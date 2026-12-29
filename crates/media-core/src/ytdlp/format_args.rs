//! `-f` selectors and folder names. Nothing here may need ffmpeg.

use std::sync::LazyLock;

use regex::Regex;

use crate::model::{AudioTarget, PlaylistTarget, VideoQuality};

// Stereo AAC first: the 5.1 track is three times the bytes.
const AUDIO: &str = "ba[ext=m4a][audio_channels<=2][protocol=https]/ba[ext=m4a][protocol=https]";

static ILLEGAL_FOLDER_CHARS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"[\\/:*?"<>|\x00-\x1f]"#).expect("constant regex is valid"));

fn capped_video(height: u32) -> String {
    format!(
        "bv[height<={height}][vcodec^=avc1][protocol=https]/bv[height<={height}][ext=mp4][protocol=https]"
    )
}

// A comma, not `+`: two separate files, merged later without ffmpeg.
fn with_audio(video: &str) -> String {
    format!("{video},{AUDIO}")
}

pub fn playlist_selector(target: PlaylistTarget) -> String {
    match target {
        // MP3 is converted from the same source after the download.
        PlaylistTarget::Audio(AudioTarget::M4a | AudioTarget::Mp3) => AUDIO.to_owned(),
        PlaylistTarget::Video(VideoQuality::Q1080) => with_audio(&capped_video(1080)),
        PlaylistTarget::Video(VideoQuality::Q720) => with_audio(&capped_video(720)),
        PlaylistTarget::Video(VideoQuality::Best) => with_audio(
            "bv[height>1080][ext=mp4][protocol=https]/bv[vcodec^=avc1][protocol=https]/bv[ext=mp4][protocol=https]",
        ),
    }
}

pub fn video_selector(video_format_id: &str) -> String {
    with_audio(video_format_id)
}

// The folder name goes into the path literally, so yt-dlp never sanitises it.
pub fn sanitize_folder_name(name: &str) -> String {
    let replaced = ILLEGAL_FOLDER_CHARS.replace_all(name, "_");
    let cleaned = replaced.trim().trim_end_matches(['.', ' ']);
    if cleaned.is_empty() {
        "Playlist".to_owned()
    } else {
        cleaned.to_owned()
    }
}

#[cfg(test)]
mod tests;
