//! iPhone compatibility and the "Best" pick among detected formats.

use crate::model::{AudioFormat, VideoFormat};

// Containers iOS plays natively; Opus-in-webm is not one.
const APPLE_NATIVE_EXTS: [&str; 4] = ["m4a", "mp3", "aac", "mp4"];

pub fn is_apple_playable(ext: &str) -> bool {
    APPLE_NATIVE_EXTS
        .iter()
        .any(|native| native.eq_ignore_ascii_case(ext))
}

/// Playable formats first, keeping the incoming order within each group.
pub fn sort_audio_for_apple(formats: &[AudioFormat]) -> Vec<AudioFormat> {
    let mut sorted = formats.to_vec();
    sorted.sort_by_key(|format| !is_apple_playable(&format.ext));
    sorted
}

fn beats(candidate: &VideoFormat, winner: &VideoFormat) -> bool {
    let rank = |format: &VideoFormat| (format.height, format.ext.eq_ignore_ascii_case("mp4"));
    if rank(candidate) != rank(winner) {
        return rank(candidate) > rank(winner);
    }
    candidate.fps.unwrap_or(0.0) > winner.fps.unwrap_or(0.0)
}

/// Highest resolution, ties going to mp4 and then fps.
pub fn video_id(formats: &[VideoFormat]) -> Option<&str> {
    formats
        .iter()
        // Not `max_by_key`: the first of equals must win.
        .reduce(|winner, candidate| {
            if beats(candidate, winner) {
                candidate
            } else {
                winner
            }
        })
        .map(|best| best.format_id.as_str())
}

/// Highest bitrate among Apple-playable formats, else the highest overall.
pub fn audio_id(formats: &[AudioFormat]) -> Option<&str> {
    let any_playable = formats.iter().any(|f| is_apple_playable(&f.ext));
    formats
        .iter()
        .filter(|f| !any_playable || is_apple_playable(&f.ext))
        .reduce(|winner, candidate| {
            if candidate.abr.unwrap_or(0.0) > winner.abr.unwrap_or(0.0) {
                candidate
            } else {
                winner
            }
        })
        .map(|best| best.format_id.as_str())
}

#[cfg(test)]
mod tests;
