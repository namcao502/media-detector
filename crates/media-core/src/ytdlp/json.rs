//! Parses `--dump-json` output, read loosely because fields are often absent or null.

use std::fmt;

use serde_json::Value;

use crate::model::{
    AudioFormat, MediaInfo, PlaylistDump, PlaylistEntry, PlaylistInfo, PlaylistTrack, VideoFormat,
};

#[derive(Debug)]
pub enum JsonError {
    Invalid(serde_json::Error),
    NotAnObject,
}

impl fmt::Display for JsonError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(error) => write!(formatter, "invalid JSON: {error}"),
            Self::NotAnObject => formatter.write_str("JSON is not an object"),
        }
    }
}

impl std::error::Error for JsonError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Invalid(error) => Some(error),
            Self::NotAnObject => None,
        }
    }
}

fn root_object(json: &str) -> Result<Value, JsonError> {
    let root: Value = serde_json::from_str(json).map_err(JsonError::Invalid)?;
    if root.is_object() {
        Ok(root)
    } else {
        Err(JsonError::NotAnObject)
    }
}

fn text<'a>(value: &'a Value, name: &str) -> Option<&'a str> {
    value.get(name)?.as_str()
}

fn owned_text(value: &Value, name: &str) -> Option<String> {
    text(value, name).map(str::to_owned)
}

fn number(value: &Value, name: &str) -> Option<f64> {
    value.get(name)?.as_f64()
}

// yt-dlp may report byte and view counts as floats.
fn count(value: &Value, name: &str) -> Option<u64> {
    number(value, name).map(|n| n as u64)
}

fn dimension(value: &Value, name: &str) -> Option<u32> {
    number(value, name)
        .map(|n| n as u32)
        .filter(|&pixels| pixels > 0)
}

fn items<'a>(root: &'a Value, name: &str) -> &'a [Value] {
    root.get(name)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

// Video-only https mp4: the only streams the app can merge itself.
fn video_format(format: &Value) -> Option<VideoFormat> {
    let vcodec = text(format, "vcodec").filter(|codec| !codec.is_empty() && *codec != "none")?;
    let is_mergeable = text(format, "ext") == Some("mp4")
        && text(format, "protocol") == Some("https")
        && text(format, "acodec").is_none_or(|codec| codec == "none");
    if !is_mergeable {
        return None;
    }
    Some(VideoFormat {
        format_id: owned_text(format, "format_id").unwrap_or_default(),
        ext: "mp4".to_owned(),
        width: dimension(format, "width")?,
        height: dimension(format, "height")?,
        fps: number(format, "fps"),
        vcodec: vcodec.to_owned(),
        filesize: count(format, "filesize"),
    })
}

fn audio_format(format: &Value) -> Option<AudioFormat> {
    let acodec = text(format, "acodec").filter(|codec| !codec.is_empty() && *codec != "none")?;
    // OR, not AND: a format reporting only one dimension still counts as audio.
    let lacks_picture =
        dimension(format, "width").is_none() || dimension(format, "height").is_none();
    let is_mergeable = lacks_picture
        && text(format, "ext") == Some("m4a")
        && text(format, "protocol") == Some("https")
        && text(format, "vcodec") == Some("none");
    is_mergeable.then(|| AudioFormat {
        format_id: owned_text(format, "format_id").unwrap_or_default(),
        ext: "m4a".to_owned(),
        abr: number(format, "abr"),
        acodec: acodec.to_owned(),
        filesize: count(format, "filesize"),
        channels: dimension(format, "audio_channels"),
    })
}

// Dubs come at the same bitrate as the original, so nothing else could tell them apart.
fn original_audio(formats: &[Value]) -> Vec<AudioFormat> {
    // yt-dlp's own default for a format without a mark.
    let preference = |format: &Value| number(format, "language_preference").unwrap_or(-1.0);
    let ranked: Vec<(f64, AudioFormat)> = formats
        .iter()
        .filter_map(|format| Some((preference(format), audio_format(format)?)))
        .collect();
    let best = ranked.iter().map(|(rank, _)| *rank).max_by(f64::total_cmp);
    ranked
        .into_iter()
        .filter(|(rank, _)| Some(*rank) == best)
        .map(|(_, format)| format)
        .collect()
}

pub fn parse_media_info(json: &str) -> Result<MediaInfo, JsonError> {
    let root = root_object(json)?;
    let formats = items(&root, "formats");

    let mut video_formats: Vec<VideoFormat> = formats.iter().filter_map(video_format).collect();
    video_formats.sort_by_key(|format| std::cmp::Reverse(format.height));
    let mut audio_formats = original_audio(formats);
    audio_formats.sort_by(|a, b| b.abr.unwrap_or(0.0).total_cmp(&a.abr.unwrap_or(0.0)));

    Ok(MediaInfo {
        title: owned_text(&root, "title").unwrap_or_else(|| "Unknown".to_owned()),
        channel: owned_text(&root, "uploader")
            .or_else(|| owned_text(&root, "channel"))
            .unwrap_or_else(|| "Unknown".to_owned()),
        duration: number(&root, "duration").unwrap_or(0.0),
        thumbnail: owned_text(&root, "thumbnail").unwrap_or_default(),
        view_count: count(&root, "view_count"),
        artist: owned_text(&root, "artist"),
        track: owned_text(&root, "track"),
        video_formats,
        audio_formats,
    })
}

// Both playlist parsers number from this, so a shown row and its download always agree.
fn downloadable_entries(root: &Value) -> Vec<PlaylistEntry> {
    items(root, "entries")
        .iter()
        .filter_map(|entry| Some((text(entry, "id")?, entry)))
        .enumerate()
        .map(|(position, (id, entry))| PlaylistEntry {
            id: id.to_owned(),
            title: owned_text(entry, "title").unwrap_or_else(|| format!("Track {}", position + 1)),
            author: owned_text(entry, "uploader").or_else(|| owned_text(entry, "channel")),
        })
        .collect()
}

pub fn parse_playlist_entries(json: &str) -> Result<PlaylistDump, JsonError> {
    let root = root_object(json)?;
    Ok(PlaylistDump {
        title: owned_text(&root, "title").unwrap_or_else(|| "Playlist".to_owned()),
        entries: downloadable_entries(&root),
    })
}

pub fn parse_playlist_info(json: &str) -> Result<PlaylistInfo, JsonError> {
    let dump = parse_playlist_entries(json)?;
    let tracks: Vec<PlaylistTrack> = dump
        .entries
        .into_iter()
        .enumerate()
        .map(|(position, entry)| PlaylistTrack {
            index: position + 1,
            title: entry.title,
            author: entry.author,
        })
        .collect();
    Ok(PlaylistInfo {
        title: dump.title,
        count: tracks.len(),
        tracks,
    })
}

#[cfg(test)]
mod tests;
