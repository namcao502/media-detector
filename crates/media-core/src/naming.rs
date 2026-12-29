//! File and tag names built from video titles and credits.

mod show;

use std::sync::LazyLock;

use regex::Regex;

use crate::model::{NameParts, NameSource};

pub use show::{looks_like_cast, parse_show_title};

static TOPIC_SUFFIX: LazyLock<Regex> = LazyLock::new(|| constant_regex(r"(?i)\s*-\s*topic\s*$"));
static SPACE_RUN: LazyLock<Regex> = LazyLock::new(|| constant_regex(r"\s{2,}"));
static EDGE_SEPARATORS: LazyLock<Regex> =
    LazyLock::new(|| constant_regex(r"^[\s\-–—|,:]+|[\s\-–—|,:]+$"));

// Order matters. `nl` keeps a final newline, which .NET `$` matches before and Rust `$` does not.
static NOISE_RULES: LazyLock<[(Regex, &str); 5]> = LazyLock::new(|| {
    [
        (
            r"(?i)\s*[(\[][^)\]]*(?:official|lyric|audio|video|visuali[sz]er|remaster(?:ed)?|explicit|hd|hq|4k|8k|m/?v)[^)\]]*[)\]]",
            "",
        ),
        (r"(?i)\s+[(\[]?\s*(?:ft|feat)\.?\s+[^)\]]*[)\]]?\s*$", ""),
        (
            r"(?i)\s*[|\-–—]\s*(?:official|lyrics?|audio|visuali[sz]er|m/?v)\b.*(?P<nl>\n?)$",
            "${nl}",
        ),
        (
            r"(?i)\s+(?:m/?v|official\s+(?:music\s+)?video|lyrics?\s+video|visuali[sz]er)\s*$",
            "",
        ),
        (
            r"(?i)\s+(?:\d{3,4}p(?:\d{2,3})?|[248]k|uhd|fhd|hdr|\d{2,3}\s*fps|full\s+hd|hd|hq)\b",
            "",
        ),
    ]
    .map(|(pattern, replacement)| (constant_regex(pattern), replacement))
});

// NTFS allows 255; the rest is for the extensions and marks of temporary files.
const MAX_NAME_UNITS: usize = 180;
const DEVICE_NAMES: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];
const PORT_DIGITS: [char; 13] = [
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '\u{B9}', '\u{B2}', '\u{B3}',
];

fn constant_regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("constant regex is valid")
}

pub fn strip_topic_suffix(name: &str) -> String {
    TOPIC_SUFFIX.replace_all(name, "").into_owned()
}

fn tidy(value: &str) -> String {
    let collapsed = SPACE_RUN.replace_all(value, " ");
    EDGE_SEPARATORS
        .replace_all(&collapsed, "")
        .trim()
        .to_owned()
}

pub fn clean_title(title: &str) -> String {
    let cleaned = NOISE_RULES
        .iter()
        .fold(title.to_owned(), |current, (pattern, replacement)| {
            pattern.replace_all(&current, *replacement).into_owned()
        });
    tidy(&cleaned)
}

// Swaps full-width lookalikes the way yt-dlp does. C1 controls are kept, so no `is_control`.
pub fn sanitize_filename(name: &str) -> String {
    let replaced: String = name
        .chars()
        .filter(|&c| c > '\u{1F}' && c != '\u{7F}')
        .map(|c| match c {
            '/' => '\u{29F8}',
            '\\' => '\u{29F9}',
            ':' => '\u{FF1A}',
            '?' => '\u{FF1F}',
            '"' => '\u{FF02}',
            '<' => '\u{FF1C}',
            '>' => '\u{FF1E}',
            '|' => '\u{FF5C}',
            '*' => '\u{FF0A}',
            other => other,
        })
        .collect();
    match replaced.trim() {
        "" => "Untitled".to_owned(),
        cleaned => cleaned.to_owned(),
    }
}

fn strip_author_prefix(title: &str, author: &str) -> String {
    if author.is_empty() {
        return title.to_owned();
    }
    let pattern = format!(r"(?i)^\s*{}\s*[-–—]\s*", regex::escape(author));
    // Only an absurdly long author can exceed the regex size limit; the title then stays whole.
    match Regex::new(&pattern) {
        Ok(prefix) => prefix.replace(title, "").into_owned(),
        Err(_) => title.to_owned(),
    }
}

fn non_empty(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|text| !text.is_empty())
}

pub fn effective_author(source: &NameSource) -> String {
    let cast = parse_show_title(&source.title).and_then(|show| show.cast);
    if let Some(cast) = cast.filter(|cast| !cast.is_empty()) {
        return cast;
    }

    let fallback = non_empty(&source.artist)
        .or_else(|| non_empty(&source.uploader))
        .or_else(|| non_empty(&source.channel))
        .unwrap_or("");
    match strip_topic_suffix(fallback).trim() {
        "" => "Unknown".to_owned(),
        stripped => stripped.to_owned(),
    }
}

pub fn split_name(source: &NameSource) -> NameParts {
    let artist = effective_author(source);
    let title = match parse_show_title(&source.title) {
        Some(show) => show.track,
        None => {
            let base = non_empty(&source.track).unwrap_or(&source.title);
            clean_title(&strip_author_prefix(base, &artist))
        }
    };
    NameParts { title, artist }
}

pub fn download_stem(source: &NameSource) -> String {
    let NameParts { title, artist } = split_name(source);
    if !artist.is_empty() && artist != title {
        sanitize_filename(&format!("{title} - {artist}"))
    } else {
        sanitize_filename(&title)
    }
}

pub fn raw_stem(source: &NameSource) -> String {
    sanitize_filename(&source.title)
}

pub fn sanitize_user_stem(input: Option<&str>) -> Option<String> {
    let trimmed = input?.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(sanitize_filename(trimmed)).filter(|safe| !safe.chars().all(|c| c == '.'))
}

/// Shortens the name and moves it off the device names Windows reserves, like `NUL`.
pub fn windows_safe(name: &str) -> String {
    let mut units = 0;
    let short: String = name
        .chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= MAX_NAME_UNITS
        })
        .collect();
    let short = short.trim_end();
    // Windows looks only at what comes before the first dot.
    let base = short.split('.').next().unwrap_or_default().trim_end();
    if is_device_name(base) {
        format!("_{short}")
    } else {
        short.to_owned()
    }
}

fn is_device_name(base: &str) -> bool {
    let base = base.to_uppercase();
    let is_numbered = |prefix: &str| {
        base.strip_prefix(prefix)
            .is_some_and(|port| port.chars().count() == 1 && port.contains(PORT_DIGITS))
    };
    DEVICE_NAMES.contains(&base.as_str()) || is_numbered("COM") || is_numbered("LPT")
}

pub fn output_template_for(literal_path_without_ext: &str) -> String {
    format!("{}.%(ext)s", literal_path_without_ext.replace('%', "%%"))
}

/// `None` when the tags `--embed-metadata` writes by default already match.
pub fn metadata_override_for(
    source: &NameSource,
    clean_names: bool,
    custom_title: Option<&str>,
) -> Option<NameParts> {
    let typed = custom_title.map(str::trim).filter(|text| !text.is_empty());
    if typed.is_none() && !clean_names {
        return None;
    }

    let NameParts { title, artist } = split_name(source);
    Some(NameParts {
        title: typed.map_or(title, str::to_owned),
        artist,
    })
}

#[cfg(test)]
mod tests;
