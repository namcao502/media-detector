//! Two-phase retry engine: failures are queued so the batch goes on, then swept once more.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use super::pump;
use crate::log;
use crate::model::{BatchSummary, PlaylistLine, StageEvent};
use crate::storage::settings::{MAX_CONCURRENCY, MIN_CONCURRENCY};

const ATTEMPTS_PER_PHASE: u32 = 5;
const RETRY_BACKOFF: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackJob {
    pub id: String,
    pub title: String,
    /// 1-based position in the playlist.
    pub index: usize,
    pub author: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackOutcome {
    Done {
        saved_path: PathBuf,
    },
    /// Without `can_retry` this phase gives up at once, as after a hang: another one
    /// would cost the full idle timeout again.
    Failed {
        can_retry: bool,
    },
}

pub trait TrackDownloader: Send + Sync + 'static {
    fn download(
        &self,
        track: TrackJob,
        events: UnboundedSender<StageEvent>,
        cancel: CancellationToken,
    ) -> impl Future<Output = TrackOutcome> + Send;
}

/// Always ends with `BatchDone`. A closed `output` stops the workers like a cancel.
pub async fn run_batch<D: TrackDownloader>(
    tracks: Vec<TrackJob>,
    downloader: D,
    folder: PathBuf,
    concurrency: u32,
    output: &UnboundedSender<PlaylistLine>,
    cancel: &CancellationToken,
) {
    let stop = cancel.child_token();
    let _stop_on_drop = stop.clone().drop_guard();
    let total = tracks.len();
    let batch = Arc::new(Batch {
        downloader,
        total,
        output: output.clone(),
        cancel: stop.clone(),
    });
    let width = concurrency.clamp(MIN_CONCURRENCY, MAX_CONCURRENCY);

    let work = batch.run(tracks, width);
    tokio::pin!(work);
    let downloaded = tokio::select! {
        biased;
        () = output.closed() => {
            stop.cancel();
            work.await
        }
        downloaded = &mut work => downloaded,
    };
    send(
        output,
        PlaylistLine::BatchDone(BatchSummary {
            folder,
            downloaded,
            total,
            failed: total - downloaded,
            is_cancelled: stop.is_cancelled(),
        }),
    );
}

// A closed receiver is noticed by `run_batch`, not here.
fn send(output: &UnboundedSender<PlaylistLine>, line: PlaylistLine) {
    let _ = output.send(line);
}

struct Batch<D> {
    downloader: D,
    total: usize,
    output: UnboundedSender<PlaylistLine>,
    cancel: CancellationToken,
}

/// What one worker, or a whole phase, got done.
#[derive(Default)]
struct Tally {
    downloaded: usize,
    failures: Vec<TrackJob>,
}

impl<D: TrackDownloader> Batch<D> {
    async fn run(self: &Arc<Self>, tracks: Vec<TrackJob>, width: u32) -> usize {
        let first = self.run_phase(tracks, 1, width).await;
        let mut failures = first.failures;
        // Concurrent failures come in any order; the second sweep follows the playlist.
        failures.sort_by_key(|track| track.index);
        let second = self.run_phase(failures, 2, width).await;
        first.downloaded + second.downloaded
    }

    async fn run_phase(self: &Arc<Self>, tracks: Vec<TrackJob>, phase: u32, width: u32) -> Tally {
        let tracks: Arc<[TrackJob]> = tracks.into();
        // A shared cursor, not a fixed share: one slow track then delays only itself.
        let cursor = Arc::new(AtomicUsize::new(0));
        let mut workers = JoinSet::new();
        for _ in 0..tracks.len().min(width as usize) {
            let batch = Arc::clone(self);
            let (tracks, cursor) = (Arc::clone(&tracks), Arc::clone(&cursor));
            workers.spawn(async move { batch.work(&tracks, &cursor, phase).await });
        }
        let mut tally = Tally::default();
        while let Some(worker) = workers.join_next().await {
            match worker {
                Ok(done) => {
                    tally.downloaded += done.downloaded;
                    tally.failures.extend(done.failures);
                }
                Err(error) => log::error("playlist", &format!("worker failed: {error}")),
            }
        }
        tally
    }

    async fn work(
        self: &Arc<Self>,
        tracks: &[TrackJob],
        cursor: &AtomicUsize,
        phase: u32,
    ) -> Tally {
        let mut tally = Tally::default();
        while !self.cancel.is_cancelled() {
            let Some(track) = tracks.get(cursor.fetch_add(1, Ordering::Relaxed)) else {
                break;
            };
            let index = track.index;
            let total = self.total;
            send(&self.output, PlaylistLine::Item { index, total });
            match self.attempt_all(track, phase).await {
                TrackOutcome::Done { saved_path } => {
                    tally.downloaded += 1;
                    send(&self.output, PlaylistLine::TrackDone { index, saved_path });
                }
                TrackOutcome::Failed { .. } if self.cancel.is_cancelled() => {}
                TrackOutcome::Failed { .. } if phase == 1 => {
                    tally.failures.push(track.clone());
                    send(&self.output, PlaylistLine::TrackSkipped { index });
                }
                TrackOutcome::Failed { .. } => {
                    let title = track.title.clone();
                    send(&self.output, PlaylistLine::TrackError { index, title });
                }
            }
        }
        tally
    }

    async fn attempt_all(self: &Arc<Self>, track: &TrackJob, phase: u32) -> TrackOutcome {
        let mut attempt = 1;
        loop {
            let outcome = self.attempt_once(track).await;
            let is_final = !matches!(outcome, TrackOutcome::Failed { can_retry: true });
            if is_final || attempt == ATTEMPTS_PER_PHASE || self.cancel.is_cancelled() {
                return outcome;
            }
            let index = track.index;
            let retry = PlaylistLine::TrackRetry {
                index,
                attempt,
                phase,
            };
            send(&self.output, retry);
            tokio::select! {
                () = self.cancel.cancelled() => return outcome,
                () = tokio::time::sleep(RETRY_BACKOFF) => {}
            }
            attempt += 1;
        }
    }

    async fn attempt_once(self: &Arc<Self>, track: &TrackJob) -> TrackOutcome {
        let (sender, events) = unbounded_channel();
        let (batch, job) = (Arc::clone(self), track.clone());
        // Its own task, so a panic costs one attempt; the set aborts it when dropped.
        let mut task = JoinSet::new();
        task.spawn(async move {
            let cancel = batch.cancel.clone();
            batch.downloader.download(job, sender, cancel).await
        });
        let index = track.index;
        let joined = pump(task.join_next(), events, |event| {
            send(&self.output, PlaylistLine::Track { index, event });
        })
        .await;
        match joined {
            Some(Ok(outcome)) => outcome,
            Some(Err(error)) => {
                log::error("playlist", &format!("track {index}: {error}"));
                TrackOutcome::Failed { can_retry: true }
            }
            None => TrackOutcome::Failed { can_retry: true },
        }
    }
}

#[cfg(test)]
mod tests;
