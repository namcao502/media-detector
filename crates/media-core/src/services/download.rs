//! Downloads one link into one finished file.

mod path_lock;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio_util::sync::CancellationToken;

use super::finish::{FileKind, TargetFile, finish};
use super::{Tools, pump};
use crate::log::{self, LogLevel};
use crate::media::{MediaError, video_height};
use crate::model::{AudioTarget, DownloadLine, NameParts, NameSource, PlaylistTarget, StageEvent};
use crate::naming::{
    download_stem, metadata_override_for, raw_stem, sanitize_user_stem, windows_safe,
};
use crate::process::{DEFAULT_IDLE_TIMEOUT, run_track};
use crate::storage::output_paths::ensure_created;
use crate::youtube_url::{is_youtube_url, video_key};
use crate::ytdlp::args::download_args;
use crate::ytdlp::format_args::{playlist_selector, video_selector};
use crate::ytdlp::output::PROGRESS_PREFIX;
use crate::ytdlp::translator::DownloadTranslator;

pub(super) const INVALID_URL: &str = "Invalid YouTube URL";
const HUNG: &str = "yt-dlp produced no output for 5 minutes";
const FORBIDDEN_HINT: &str =
    "Update yt-dlp, and if it still fails put node.exe into the vendor folder.";
const FORBIDDEN: &str = "HTTP Error 403";
// YouTube refuses about a third of the downloads at random; the next try usually works.
const ATTEMPTS: u32 = 5;
const RETRY_BACKOFF: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadTarget {
    Video { format_id: String, height: u32 },
    Audio { format_id: String },
    Mp3,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadRequest {
    pub url: String,
    pub target: DownloadTarget,
    pub source: NameSource,
    pub output_dir: Option<String>,
    pub clean_names: bool,
    pub custom_name: Option<String>,
}

/// The file name without extension; a preview must call this too, or the two drift apart.
pub fn stem_for(source: &NameSource, clean_names: bool, custom_name: Option<&str>) -> String {
    let stem = sanitize_user_stem(custom_name).unwrap_or_else(|| {
        if clean_names {
            download_stem(source)
        } else {
            raw_stem(source)
        }
    });
    windows_safe(&stem)
}

/// The title and artist to embed.
pub(super) fn tags_for(
    source: &NameSource,
    clean_names: bool,
    custom_name: Option<&str>,
) -> NameParts {
    metadata_override_for(source, clean_names, custom_name).unwrap_or_else(|| {
        let credits = [&source.artist, &source.uploader, &source.channel];
        let artist = credits.into_iter().flatten().find(|name| !name.is_empty());
        NameParts {
            title: source.title.clone(),
            artist: artist.cloned().unwrap_or_default(),
        }
    })
}

/// Ends with exactly one `Done`, `Error` or `Cancelled`.
pub async fn run_download(
    tools: Tools,
    request: DownloadRequest,
    output: UnboundedSender<DownloadLine>,
    cancel: CancellationToken,
) {
    // A closed receiver only means that nobody is watching.
    let send = |line| {
        let _ = output.send(line);
    };
    let job = match job_for(&request) {
        Ok(job) => job,
        Err(text) => return send(DownloadLine::Error(text)),
    };
    let mut attempt = 1;
    let result = loop {
        let (sender, events) = unbounded_channel();
        let work = download_file(&tools, &job, &sender, &cancel);
        let result = pump(work, events, |event| send(DownloadLine::Stage(event))).await;
        if !matches!(result, Err(Failure::Forbidden(_))) || attempt == ATTEMPTS {
            break result;
        }
        attempt += 1;
        send(DownloadLine::Retry {
            attempt,
            attempts: ATTEMPTS,
        });
        tokio::select! {
            () = cancel.cancelled() => break Err(Failure::Cancelled),
            () = tokio::time::sleep(RETRY_BACKOFF) => {}
        }
    };
    send(match result {
        Ok(saved_path) => DownloadLine::Done { saved_path },
        Err(Failure::Cancelled) => DownloadLine::Cancelled,
        Err(Failure::Hung) => DownloadLine::Error(HUNG.to_owned()),
        Err(Failure::Forbidden(text) | Failure::Failed(text)) => DownloadLine::Error(text),
    });
}

fn job_for(request: &DownloadRequest) -> Result<FileJob, String> {
    if !is_youtube_url(&request.url) {
        return Err(INVALID_URL.to_owned());
    }
    let dir = ensure_created(request.output_dir.as_deref())
        .map_err(|error| format!("Could not create the download folder: {error}"))?;
    let height = match request.target {
        DownloadTarget::Video { height, .. } => Some(height),
        DownloadTarget::Audio { .. } | DownloadTarget::Mp3 => None,
    };
    let (selector, kind) = match &request.target {
        DownloadTarget::Video { format_id, .. } => (video_selector(format_id), FileKind::Mp4),
        DownloadTarget::Audio { format_id } => (format_id.clone(), FileKind::M4a),
        DownloadTarget::Mp3 => (
            playlist_selector(PlaylistTarget::Audio(AudioTarget::Mp3)),
            FileKind::Mp3,
        ),
    };
    let custom_name = request.custom_name.as_deref();
    let stem = stem_for(&request.source, request.clean_names, custom_name);
    Ok(FileJob {
        url: request.url.trim().to_owned(),
        selector,
        target: TargetFile::new(dir, &stem, video_key(&request.url), kind),
        height,
        tags: tags_for(&request.source, request.clean_names, custom_name),
        label: String::new(),
    })
}

/// Everything one file needs, whichever flow asked for it.
#[derive(Clone)]
pub(super) struct FileJob {
    pub(super) url: String,
    pub(super) selector: String,
    pub(super) target: TargetFile,
    /// The exact height asked for; a file of another height then does not count as done.
    pub(super) height: Option<u32>,
    pub(super) tags: NameParts,
    /// Prefix that tells concurrent downloads apart in the log.
    pub(super) label: String,
}

pub(super) enum Failure {
    Cancelled,
    Hung,
    /// HTTP 403, which often goes away on another try.
    Forbidden(String),
    Failed(String),
}

/// Dropping the future stops yt-dlp and the blocking part too.
pub(super) async fn download_file(
    tools: &Tools,
    job: &FileJob,
    events: &UnboundedSender<StageEvent>,
    cancel: &CancellationToken,
) -> Result<PathBuf, Failure> {
    let stop = cancel.child_token();
    let _stop_on_drop = stop.clone().drop_guard();
    let mut job = job.clone();
    let mut lock = lock_target(&job, &stop).await?;
    // Only now: whoever held the lock may just have made the file.
    if let Some(height) = job.height
        && video_height(&job.target.path()).is_some_and(|existing| existing != height)
    {
        job.target = job.target.with_height(height);
        lock = lock_target(&job, &stop).await?;
    }
    let path = job.target.path();
    if path.is_file() {
        log::info(
            "download",
            &format!("{}already there: {}", job.label, path.display()),
        );
        // Whatever an earlier run could not delete.
        job.target.delete_all_temporary();
        return Ok(path);
    }

    let result = match fetch(tools, &job, events, &stop).await {
        Ok(streams) => finish_blocking(&job, streams, events, &stop, lock).await,
        Err(failure) => {
            job.target.delete_all_but_streams();
            Err(failure)
        }
    };
    log_result(&job, &result);
    result.map(|()| path)
}

async fn lock_target(
    job: &FileJob,
    cancel: &CancellationToken,
) -> Result<Arc<path_lock::PathLock>, Failure> {
    let path = job.target.path();
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(Failure::Cancelled),
        lock = path_lock::acquire(&path) => Ok(Arc::new(lock)),
    }
}

fn log_result(job: &FileJob, result: &Result<(), Failure>) {
    let label = &job.label;
    match result {
        Ok(()) => log::info(
            "download",
            &format!("{label}saved {}", job.target.path().display()),
        ),
        Err(Failure::Cancelled) => log::info("download", &format!("{label}cancelled")),
        Err(Failure::Hung) => log::error("download", &format!("{label}{HUNG}")),
        Err(Failure::Forbidden(text) | Failure::Failed(text)) => {
            log::error("download", &format!("{label}{text}"))
        }
    }
}

/// Runs yt-dlp and returns the stream files it reports.
async fn fetch(
    tools: &Tools,
    job: &FileJob,
    events: &UnboundedSender<StageEvent>,
    cancel: &CancellationToken,
) -> Result<Vec<PathBuf>, Failure> {
    let stem = job.target.download_stem();
    let args = download_args(
        &tools.ytdlp_arg(),
        tools.node_arg().as_deref(),
        &job.url,
        &job.selector,
        &stem.to_string_lossy(),
    );
    log::info(
        "download",
        &format!("{}{} -> {}", job.label, job.selector, stem.display()),
    );

    let mut translator = DownloadTranslator::default();
    let (sender, lines) = unbounded_channel();
    let run = run_track(&args, Some(DEFAULT_IDLE_TIMEOUT), &sender, cancel);
    let exit = pump(run, lines, |line: String| {
        log_line(&job.label, &line);
        for event in translator.accept(&line) {
            let _ = events.send(event);
        }
    })
    .await;

    let output = translator.finish();
    if exit.exit_code != 0 {
        return Err(match exit {
            _ if cancel.is_cancelled() => Failure::Cancelled,
            exit if exit.is_hung => Failure::Hung,
            exit => failure_of(
                output
                    .error_message
                    .unwrap_or_else(|| format!("yt-dlp exited with code {}", exit.exit_code)),
            ),
        });
    }
    let (got, wanted) = (
        output.downloaded_paths.len(),
        job.target.kind.stream_count(),
    );
    if got != wanted {
        let text = format!("yt-dlp delivered {got} file(s) instead of {wanted}");
        return Err(Failure::Failed(text));
    }
    Ok(output.downloaded_paths)
}

fn failure_of(text: String) -> Failure {
    if text.contains(FORBIDDEN) {
        Failure::Forbidden(format!("{text}. {FORBIDDEN_HINT}"))
    } else {
        Failure::Failed(text)
    }
}

// Progress lines come by the hundred and would bury everything else.
fn log_line(label: &str, line: &str) {
    if line.starts_with(PROGRESS_PREFIX) {
        return;
    }
    let write = match level_of(line) {
        LogLevel::Error => log::error,
        LogLevel::Warn => log::warn,
        LogLevel::Info | LogLevel::Debug => log::debug,
    };
    write("yt-dlp", &format!("{label}{line}"));
}

fn level_of(line: &str) -> LogLevel {
    let starts_with = |prefix: &str| {
        line.get(..prefix.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
    };
    if starts_with("ERROR:") {
        LogLevel::Error
    } else if starts_with("WARNING:") {
        LogLevel::Warn
    } else {
        LogLevel::Debug
    }
}

async fn finish_blocking(
    job: &FileJob,
    streams: Vec<PathBuf>,
    events: &UnboundedSender<StageEvent>,
    cancel: &CancellationToken,
    lock: Arc<path_lock::PathLock>,
) -> Result<(), Failure> {
    let (target, tags) = (job.target.clone(), job.tags.clone());
    let (events, cancel) = (events.clone(), cancel.clone());
    // The thread outlives a dropped future, so it holds the lock itself.
    let held = Arc::clone(&lock);
    let work = tokio::task::spawn_blocking(move || {
        let _held = held;
        finish(&target, &streams, &tags, &events, &cancel)
    });
    match work.await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(MediaError::Cancelled)) => Err(Failure::Cancelled),
        Ok(Err(error)) => Err(Failure::Failed(error.to_string())),
        Err(error) => {
            job.target.delete_all_but_streams();
            Err(Failure::Failed(format!(
                "Could not finish the file: {error}"
            )))
        }
    }
}

#[cfg(test)]
mod tests;
