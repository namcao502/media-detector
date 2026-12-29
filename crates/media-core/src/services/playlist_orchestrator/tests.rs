use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::sync::watch;
use tokio::time::{Instant, timeout};

use super::*;
use crate::model::Progress;

const LIMIT: Duration = Duration::from_secs(10);

/// Adapts a closure returning a future to the trait.
struct Fake<F>(F);

impl<F, R> TrackDownloader for Fake<F>
where
    F: Fn(TrackJob, UnboundedSender<StageEvent>, CancellationToken) -> R + Send + Sync + 'static,
    R: Future<Output = TrackOutcome> + Send,
{
    fn download(
        &self,
        track: TrackJob,
        events: UnboundedSender<StageEvent>,
        cancel: CancellationToken,
    ) -> impl Future<Output = TrackOutcome> + Send {
        (self.0)(track, events, cancel)
    }
}

const FAILED: TrackOutcome = TrackOutcome::Failed { can_retry: true };

fn done() -> TrackOutcome {
    TrackOutcome::Done {
        saved_path: PathBuf::from(r"C:\out\a.m4a"),
    }
}

fn progress(percent: f64) -> StageEvent {
    StageEvent::Progress(Progress {
        percent,
        ..Progress::default()
    })
}

fn tracks(count: usize) -> Vec<TrackJob> {
    (1..=count)
        .map(|index| TrackJob {
            id: format!("id{index}"),
            title: format!("Track {index}"),
            index,
            author: None,
        })
        .collect()
}

async fn collect(mut lines: UnboundedReceiver<PlaylistLine>) -> Vec<PlaylistLine> {
    let mut collected = Vec::new();
    while let Some(line) = lines.recv().await {
        collected.push(line);
    }
    collected
}

async fn run_with(
    count: usize,
    concurrency: u32,
    cancel: &CancellationToken,
    downloader: impl TrackDownloader,
) -> Vec<PlaylistLine> {
    let (output, lines) = unbounded_channel();
    let folder = PathBuf::from(r"C:\out\List");
    run_batch(
        tracks(count),
        downloader,
        folder,
        concurrency,
        &output,
        cancel,
    )
    .await;
    drop(output);
    collect(lines).await
}

async fn run(count: usize, concurrency: u32, fake: impl TrackDownloader) -> Vec<PlaylistLine> {
    run_with(count, concurrency, &CancellationToken::new(), fake).await
}

/// Also checks that the summary is the last line and the only one.
fn summary(lines: &[PlaylistLine]) -> &BatchSummary {
    let is_summary = |line: &&PlaylistLine| matches!(line, PlaylistLine::BatchDone(_));
    assert_eq!(lines.iter().filter(is_summary).count(), 1);
    match lines.last() {
        Some(PlaylistLine::BatchDone(summary)) => summary,
        other => panic!("the last line is {other:?}"),
    }
}

fn count(lines: &[PlaylistLine], matches: impl Fn(&PlaylistLine) -> bool) -> usize {
    lines.iter().filter(|line| matches(line)).count()
}

fn errors(lines: &[PlaylistLine]) -> usize {
    count(lines, |line| {
        matches!(line, PlaylistLine::TrackError { .. })
    })
}

#[tokio::test(start_paused = true)]
async fn all_succeed_emits_item_and_done_per_track_then_summary() {
    let lines = run(3, 1, Fake(|_, _, _| async { done() })).await;
    let expected = BatchSummary {
        folder: PathBuf::from(r"C:\out\List"),
        downloaded: 3,
        total: 3,
        failed: 0,
        is_cancelled: false,
    };
    assert_eq!(summary(&lines), &expected);
    assert_eq!(
        lines[..2],
        [
            PlaylistLine::Item { index: 1, total: 3 },
            PlaylistLine::TrackDone {
                index: 1,
                saved_path: PathBuf::from(r"C:\out\a.m4a")
            },
        ]
    );
    assert_eq!(lines.len(), 7);
}

#[tokio::test(start_paused = true)]
async fn phase_one_failure_retries_then_skips_and_continues() {
    let fake =
        Fake(|track: TrackJob, _, _| async move { if track.index == 1 { FAILED } else { done() } });
    let lines = run(2, 1, fake).await;
    let retries: Vec<u32> = lines
        .iter()
        .filter_map(|line| match line {
            PlaylistLine::TrackRetry {
                index: 1,
                attempt,
                phase: 1,
            } => Some(*attempt),
            _ => None,
        })
        .collect();
    assert_eq!(retries, [1, 2, 3, 4]);
    assert!(lines.contains(&PlaylistLine::TrackSkipped { index: 1 }));
    assert_eq!(summary(&lines).downloaded, 1);
}

#[tokio::test(start_paused = true)]
async fn phase_two_recovery_counts_as_downloaded() {
    let calls = AtomicUsize::new(0);
    let fake = Fake(move |_, _, _| {
        let call = calls.fetch_add(1, SeqCst) + 1;
        async move { if call > 5 { done() } else { FAILED } }
    });
    let lines = run(1, 1, fake).await;
    assert!(lines.contains(&PlaylistLine::TrackSkipped { index: 1 }));
    assert_eq!(summary(&lines).downloaded, 1);
    assert_eq!(errors(&lines), 0);
}

/// Attempts per track, in track order, and the lines of the run.
async fn failing_run(
    track_count: usize,
    concurrency: u32,
    can_retry: bool,
) -> (Vec<usize>, Vec<PlaylistLine>) {
    let attempts: Arc<Vec<AtomicUsize>> =
        Arc::new((0..track_count).map(|_| AtomicUsize::new(0)).collect());
    let seen = Arc::clone(&attempts);
    let fake = Fake(move |track: TrackJob, _, _| {
        seen[track.index - 1].fetch_add(1, SeqCst);
        async move { TrackOutcome::Failed { can_retry } }
    });
    let lines = run(track_count, concurrency, fake).await;
    let attempts = attempts.iter().map(|count| count.load(SeqCst)).collect();
    (attempts, lines)
}

#[tokio::test(start_paused = true)]
async fn permanent_failure_is_attempted_ten_times_with_backoff() {
    let started = Instant::now();
    let (attempts, lines) = failing_run(1, 1, true).await;
    assert_eq!(attempts, [10]);
    assert_eq!(started.elapsed().as_secs(), 8);
    let error = PlaylistLine::TrackError {
        index: 1,
        title: "Track 1".to_owned(),
    };
    assert!(lines.contains(&error));
    assert_eq!(summary(&lines).failed, 1);
}

#[tokio::test(start_paused = true)]
async fn permanent_failure_under_concurrency_still_caps_at_ten_attempts() {
    let (attempts, lines) = failing_run(4, 3, true).await;
    assert_eq!(attempts, [10; 4]);
    assert_eq!(errors(&lines), 4);
    assert_eq!(summary(&lines).failed, 4);
}

#[tokio::test(start_paused = true)]
async fn hung_track_gets_one_attempt_per_phase() {
    let (attempts, lines) = failing_run(1, 1, false).await;
    assert_eq!(attempts, [2]);
    assert_eq!(errors(&lines), 1);
}

#[tokio::test(start_paused = true)]
async fn second_phase_goes_in_playlist_order() {
    // The first track fails last in phase one.
    let fake = Fake(|track: TrackJob, _, _| async move {
        tokio::time::sleep(Duration::from_secs(20 - 5 * track.index as u64)).await;
        TrackOutcome::Failed { can_retry: false }
    });
    let lines = run(3, 3, fake).await;
    let items: Vec<usize> = lines
        .iter()
        .filter_map(|line| match line {
            PlaylistLine::Item { index, .. } => Some(*index),
            _ => None,
        })
        .collect();
    let first_skip = lines
        .iter()
        .find(|line| matches!(line, PlaylistLine::TrackSkipped { .. }));
    assert_eq!(first_skip, Some(&PlaylistLine::TrackSkipped { index: 3 }));
    assert_eq!(items[3..], [1, 2, 3]);
}

#[tokio::test(start_paused = true)]
async fn cancel_stops_at_once_and_flags_the_summary() {
    for concurrency in [1, 4] {
        let cancel = CancellationToken::new();
        let token = cancel.clone();
        let fake = Fake(move |_, events: UnboundedSender<StageEvent>, _| {
            let token = token.clone();
            async move {
                events.send(progress(50.0)).unwrap();
                token.cancel();
                FAILED
            }
        });
        let lines = run_with(20, concurrency, &cancel, fake).await;
        assert!(summary(&lines).is_cancelled);
        assert_eq!(errors(&lines), 0);
        let started = count(&lines, |line| matches!(line, PlaylistLine::Item { .. }));
        assert!(started <= concurrency as usize);
    }
}

#[tokio::test(start_paused = true)]
async fn cancel_interrupts_the_backoff() {
    let cancel = CancellationToken::new();
    let token = cancel.clone();
    let started = Instant::now();
    tokio::spawn(async move {
        tokio::time::sleep(RETRY_BACKOFF / 4).await;
        token.cancel();
    });
    let lines = run_with(1, 1, &cancel, Fake(|_, _, _| async { FAILED })).await;
    assert!(summary(&lines).is_cancelled);
    assert!(started.elapsed() < RETRY_BACKOFF);
}

#[tokio::test(start_paused = true)]
async fn cancelled_before_start_still_emits_batch_done() {
    let cancel = CancellationToken::new();
    cancel.cancel();
    let lines = run_with(3, 2, &cancel, Fake(|_, _, _| async { done() })).await;
    assert_eq!(lines.len(), 1);
    assert!(summary(&lines).is_cancelled);
}

#[tokio::test(start_paused = true)]
async fn panicking_worker_still_emits_batch_done() {
    let fake = Fake(|track: TrackJob, _, _| async move {
        assert_ne!(track.index, 1, "a downloader bug");
        done()
    });
    let lines = run(2, 1, fake).await;
    assert_eq!(errors(&lines), 1);
    assert_eq!(summary(&lines).downloaded, 1);
    assert_eq!(summary(&lines).failed, 1);
}

#[tokio::test]
async fn progress_arrives_before_the_track_completes() {
    let (seen, was_seen) = watch::channel(false);
    let fake = Fake(move |_, events: UnboundedSender<StageEvent>, _| {
        let mut was_seen = was_seen.clone();
        async move {
            events.send(progress(50.0)).unwrap();
            // Only the consumer below releases this.
            match timeout(LIMIT, was_seen.wait_for(|&seen| seen)).await {
                Ok(_) => done(),
                Err(_) => TrackOutcome::Failed { can_retry: false },
            }
        }
    });
    let (output, mut lines) = unbounded_channel();
    let consumer = tokio::spawn(async move {
        let mut is_done = false;
        while let Some(line) = lines.recv().await {
            match line {
                PlaylistLine::Track { .. } => seen.send(true).unwrap(),
                PlaylistLine::TrackDone { .. } => is_done = true,
                _ => {}
            }
        }
        is_done
    });
    let cancel = CancellationToken::new();
    run_batch(tracks(1), fake, PathBuf::new(), 1, &output, &cancel).await;
    drop(output);
    assert!(consumer.await.unwrap());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn runs_that_many_tracks_at_once() {
    const WIDTH: usize = 3;
    let in_flight = Arc::new(watch::channel(0usize).0);
    let (peak, peak_seen) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (current, highest) = (Arc::clone(&in_flight), Arc::clone(&peak));
    let released = Arc::clone(&peak_seen);
    let fake = Fake(move |_, _, _| {
        let (current, highest) = (Arc::clone(&current), Arc::clone(&highest));
        let released = Arc::clone(&released);
        async move {
            current.send_modify(|running| {
                *running += 1;
                highest.fetch_max(*running, SeqCst);
            });
            let mut watcher = current.subscribe();
            let full = watcher.wait_for(|_| highest.load(SeqCst) >= WIDTH);
            let is_full = timeout(Duration::from_secs(3), full).await.is_ok();
            released.fetch_add(usize::from(is_full), SeqCst);
            current.send_modify(|running| *running -= 1);
            if is_full {
                done()
            } else {
                TrackOutcome::Failed { can_retry: false }
            }
        }
    });
    let lines = run(6, WIDTH as u32, fake).await;
    assert_eq!(summary(&lines).downloaded, 6);
    assert_eq!(peak.load(SeqCst), WIDTH);
    assert_eq!(peak_seen.load(SeqCst), 6);
}

async fn peak_width(track_count: usize, concurrency: u32) -> usize {
    let (running, peak) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let highest = Arc::clone(&peak);
    let fake = Fake(move |_, _, _| {
        let (running, highest) = (Arc::clone(&running), Arc::clone(&highest));
        async move {
            highest.fetch_max(running.fetch_add(1, SeqCst) + 1, SeqCst);
            tokio::time::sleep(Duration::from_millis(10)).await;
            running.fetch_sub(1, SeqCst);
            done()
        }
    });
    run(track_count, concurrency, fake).await;
    peak.load(SeqCst)
}

#[tokio::test(start_paused = true)]
async fn concurrency_is_never_exceeded_and_is_clamped() {
    assert_eq!(peak_width(30, 2).await, 2);
    assert_eq!(peak_width(30, 500).await, 15);
    assert_eq!(peak_width(3, 0).await, 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn events_carry_their_track_and_never_follow_its_end() {
    let fake = Fake(
        |track: TrackJob, events: UnboundedSender<StageEvent>, _| async move {
            for _ in 0..50 {
                events.send(progress(track.index as f64)).unwrap();
            }
            // A sender that outlives its download must not get a late event through.
            tokio::spawn(async move {
                for _ in 0..50 {
                    let _ = events.send(progress(track.index as f64));
                    tokio::task::yield_now().await;
                }
            });
            done()
        },
    );
    let lines = run(8, 4, fake).await;
    let mut ended = Vec::new();
    for line in &lines {
        match line {
            PlaylistLine::Track { index, event } => {
                assert_eq!(event, &progress(*index as f64));
                assert!(!ended.contains(index), "late event of track {index}");
            }
            PlaylistLine::TrackDone { index, .. } => ended.push(*index),
            _ => {}
        }
    }
    let events = count(&lines, |line| matches!(line, PlaylistLine::Track { .. }));
    assert!(events >= 8 * 50);
}

#[tokio::test]
async fn closed_receiver_stops_the_workers() {
    let (started, stopped) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (starts, stops) = (Arc::clone(&started), Arc::clone(&stopped));
    let fake = Fake(
        move |_, events: UnboundedSender<StageEvent>, cancel: CancellationToken| {
            let (starts, stops) = (Arc::clone(&starts), Arc::clone(&stops));
            async move {
                starts.fetch_add(1, SeqCst);
                events.send(progress(1.0)).unwrap();
                cancel.cancelled().await;
                tokio::time::sleep(Duration::from_millis(50)).await;
                stops.fetch_add(1, SeqCst);
                FAILED
            }
        },
    );
    let (output, mut lines) = unbounded_channel();
    let consumer = tokio::spawn(async move {
        while let Some(line) = lines.recv().await {
            if matches!(line, PlaylistLine::Track { .. }) {
                break;
            }
        }
    });
    let cancel = CancellationToken::new();
    let batch = run_batch(tracks(20), fake, PathBuf::new(), 2, &output, &cancel);
    timeout(LIMIT, batch).await.expect("the batch ends");
    consumer.await.unwrap();
    assert!(started.load(SeqCst) <= 2);
    assert_eq!(stopped.load(SeqCst), started.load(SeqCst));
    assert!(!cancel.is_cancelled(), "the caller's token is left alone");
}
