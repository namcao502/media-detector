//! Lists a playlist, then downloads every track of it as its own file.

use std::fs;
use std::path::PathBuf;

use tokio::sync::mpsc::UnboundedSender;
use tokio_util::sync::CancellationToken;

use super::Tools;
use super::detect::dump_entries;
use super::download::{Failure, FileJob, INVALID_URL, download_file, stem_for, tags_for};
use super::finish::{FileKind, TargetFile};
use super::playlist_orchestrator::{TrackDownloader, TrackJob, TrackOutcome, run_batch};
use crate::log;
use crate::model::{
    AudioTarget, BatchSummary, NameSource, PlaylistDump, PlaylistEntry, PlaylistLine,
    PlaylistTarget, StageEvent,
};
use crate::naming::windows_safe;
use crate::storage::output_paths::ensure_created;
use crate::youtube_url::is_youtube_url;
use crate::ytdlp::format_args::{playlist_selector, sanitize_folder_name};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistDownloadRequest {
    pub url: String,
    pub target: PlaylistTarget,
    pub output_dir: Option<String>,
    pub clean_names: bool,
    /// Tracks downloaded at once; clamped, so a hand-edited setting cannot ask for hundreds.
    pub concurrency: u32,
}

/// Ends with `BatchDone`, or with a single `Error` when there is no track list.
pub async fn run_playlist(
    tools: Tools,
    request: PlaylistDownloadRequest,
    output: UnboundedSender<PlaylistLine>,
    cancel: CancellationToken,
) {
    // A closed receiver only means that nobody is watching.
    let send = |line| {
        let _ = output.send(line);
    };
    let dir = match checked_dir(&request) {
        Ok(dir) => dir,
        Err(text) => return send(PlaylistLine::Error(text)),
    };
    let listed = tokio::select! {
        biased;
        () = output.closed() => return,
        listed = list(&tools, &request.url, &cancel) => listed,
    };
    let dump = match listed {
        Ok(dump) => dump,
        Err(_) if cancel.is_cancelled() => {
            return send(PlaylistLine::BatchDone(BatchSummary {
                folder: dir,
                downloaded: 0,
                total: 0,
                failed: 0,
                is_cancelled: true,
            }));
        }
        Err(text) => return send(PlaylistLine::Error(text)),
    };

    let folder = dir.join(windows_safe(&sanitize_folder_name(&dump.title)));
    let total = dump.entries.len();
    if let Err(error) = fs::create_dir_all(&folder) {
        send(PlaylistLine::Error(format!(
            "Could not create the playlist folder: {error}"
        )));
        return send(PlaylistLine::BatchDone(BatchSummary {
            folder,
            downloaded: 0,
            total,
            failed: total,
            is_cancelled: false,
        }));
    }
    let text = format!(
        "{total} tracks, {:?} -> {}",
        request.target,
        folder.display()
    );
    log::info("playlist", &text);

    let downloader = PlaylistTrackDownloader {
        tools,
        folder: folder.clone(),
        target: request.target,
        clean_names: request.clean_names,
    };
    let tracks = track_jobs(dump.entries);
    run_batch(
        tracks,
        downloader,
        folder,
        request.concurrency,
        &output,
        &cancel,
    )
    .await;
}

fn checked_dir(request: &PlaylistDownloadRequest) -> Result<PathBuf, String> {
    if !is_youtube_url(&request.url) {
        return Err(INVALID_URL.to_owned());
    }
    ensure_created(request.output_dir.as_deref())
        .map_err(|error| format!("Could not create the download folder: {error}"))
}

async fn list(
    tools: &Tools,
    url: &str,
    cancel: &CancellationToken,
) -> Result<PlaylistDump, String> {
    let dump = dump_entries(tools, url, cancel).await?;
    if dump.entries.is_empty() {
        return Err("Playlist has no downloadable tracks".to_owned());
    }
    Ok(dump)
}

fn track_jobs(entries: Vec<PlaylistEntry>) -> Vec<TrackJob> {
    let numbered = entries.into_iter().enumerate();
    numbered
        .map(|(position, entry)| TrackJob {
            id: entry.id,
            title: entry.title,
            index: position + 1,
            author: entry.author,
        })
        .collect()
}

struct PlaylistTrackDownloader {
    tools: Tools,
    folder: PathBuf,
    target: PlaylistTarget,
    clean_names: bool,
}

impl PlaylistTrackDownloader {
    /// `None` when the id is not one YouTube could have made.
    fn job_for(&self, track: TrackJob) -> Option<FileJob> {
        let is_id_char = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
        if track.id.is_empty() || !track.id.chars().all(is_id_char) {
            return None;
        }
        let kind = match self.target {
            PlaylistTarget::Video(_) => FileKind::Mp4,
            PlaylistTarget::Audio(AudioTarget::M4a) => FileKind::M4a,
            PlaylistTarget::Audio(AudioTarget::Mp3) => FileKind::Mp3,
        };
        let source = NameSource {
            title: track.title,
            uploader: track.author,
            ..NameSource::default()
        };
        let stem = stem_for(&source, self.clean_names, None);
        Some(FileJob {
            url: format!("https://www.youtube.com/watch?v={}", track.id),
            selector: playlist_selector(self.target),
            target: TargetFile::new(self.folder.clone(), &stem, track.id, kind),
            // A playlist asks for "up to" a height, so an existing file is never the wrong one.
            height: None,
            tags: tags_for(&source, self.clean_names, None),
            label: format!("track {}: ", track.index),
        })
    }
}

impl TrackDownloader for PlaylistTrackDownloader {
    async fn download(
        &self,
        track: TrackJob,
        events: UnboundedSender<StageEvent>,
        cancel: CancellationToken,
    ) -> TrackOutcome {
        let index = track.index;
        let Some(job) = self.job_for(track) else {
            log::error("playlist", &format!("track {index}: not a valid video id"));
            return TrackOutcome::Failed { can_retry: false };
        };
        match download_file(&self.tools, &job, &events, &cancel).await {
            Ok(saved_path) => TrackOutcome::Done { saved_path },
            Err(failure) => TrackOutcome::Failed {
                can_retry: !matches!(failure, Failure::Hung),
            },
        }
    }
}
