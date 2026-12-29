//! Asks yt-dlp what a link points at.

use tokio_util::sync::CancellationToken;

use super::Tools;
use crate::log;
use crate::model::{MediaInfo, PlaylistDump, PlaylistInfo};
use crate::process::run;
use crate::youtube_url::get_kind;
use crate::ytdlp::args::{detect_playlist_args, detect_video_args};
use crate::ytdlp::json::{
    JsonError, parse_media_info, parse_playlist_entries, parse_playlist_info,
};
use crate::ytdlp::translator::DownloadTranslator;

const CANCELLED: &str = "Cancelled";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Detection {
    pub media: Option<MediaInfo>,
    pub playlist: Option<PlaylistInfo>,
    pub error: Option<String>,
}

/// A link to a video inside a playlist finds both; then only the video's failure is reported.
pub async fn detect(tools: &Tools, url: &str, cancel: &CancellationToken) -> Detection {
    let kind = get_kind(url);
    if !kind.has_video && !kind.has_playlist {
        return Detection {
            error: Some("Enter a YouTube video or playlist link".to_owned()),
            ..Detection::default()
        };
    }
    let video = async {
        match kind.has_video {
            true => Some(detect_video(tools, url, cancel).await),
            false => None,
        }
    };
    let playlist = async {
        match kind.has_playlist {
            true => Some(dump_playlist(tools, url, cancel, parse_playlist_info).await),
            false => None,
        }
    };
    let (video, playlist) = tokio::join!(video, playlist);
    let (media, video_error) = split(video);
    let (playlist, playlist_error) = split(playlist);
    Detection {
        media,
        playlist,
        error: video_error.or(playlist_error.filter(|_| !kind.has_video)),
    }
}

fn split<T>(result: Option<Result<T, String>>) -> (Option<T>, Option<String>) {
    match result {
        Some(Ok(value)) => (Some(value), None),
        Some(Err(error)) => (None, Some(error)),
        None => (None, None),
    }
}

/// The tracks of a playlist, for downloading them.
pub(super) async fn dump_entries(
    tools: &Tools,
    url: &str,
    cancel: &CancellationToken,
) -> Result<PlaylistDump, String> {
    dump_playlist(tools, url, cancel, parse_playlist_entries).await
}

async fn detect_video(
    tools: &Tools,
    url: &str,
    cancel: &CancellationToken,
) -> Result<MediaInfo, String> {
    let args = detect_video_args(&tools.ytdlp_arg(), tools.node_arg().as_deref(), url.trim());
    let json = dump(&args, "Failed to fetch media info", cancel).await?;
    parsed(parse_media_info(&json), "Failed to parse media info")
}

async fn dump_playlist<T>(
    tools: &Tools,
    url: &str,
    cancel: &CancellationToken,
    parse: impl Fn(&str) -> Result<T, JsonError>,
) -> Result<T, String> {
    let args = detect_playlist_args(&tools.ytdlp_arg(), tools.node_arg().as_deref(), url.trim());
    let json = dump(&args, "Failed to fetch playlist", cancel).await?;
    parsed(parse(&json), "Failed to parse playlist")
}

fn parsed<T>(result: Result<T, JsonError>, message: &str) -> Result<T, String> {
    result.map_err(|error| {
        log::error("detect", &format!("{message}: {error}"));
        message.to_owned()
    })
}

async fn dump(
    args: &[String],
    fallback: &str,
    cancel: &CancellationToken,
) -> Result<String, String> {
    let result = run(args, cancel).await;
    if result.exit_code == 0 && !result.stdout.is_empty() {
        return Ok(result.stdout);
    }
    if cancel.is_cancelled() {
        return Err(CANCELLED.to_owned());
    }
    // The UI shows one line; the cause is often in the rest.
    let text = format!("exit {}: {}", result.exit_code, result.stderr);
    log::error("detect", &text);
    Err(error_lines(&result.stderr).unwrap_or_else(|| {
        // No `ERROR:` line, as when yt-dlp.exe itself is missing.
        let whole = result.stderr;
        if whole.is_empty() {
            fallback.to_owned()
        } else {
            whole
        }
    }))
}

fn error_lines(stderr: &str) -> Option<String> {
    let mut translator = DownloadTranslator::default();
    for line in stderr.lines() {
        translator.accept(line);
    }
    translator.finish().error_message
}
