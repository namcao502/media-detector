//! Vietnamese variety-show titles: genre word, track name and cast list.

use std::sync::LazyLock;

use regex::Regex;

use super::{constant_regex, tidy};
use crate::model::ShowParts;

// Diacritic forms on purpose: an ASCII lookalike must not match.
const GENRE: &str = r"(?:hài\s+kịch|tấu\s+hài|hài|kịch)";

const BRAND_SEGMENTS: [&str; 5] = [
    "thúy nga",
    "thuy nga",
    "paris by night",
    "pbn tiếu vương hội",
    "pbn",
];

const MAX_WORDS_PER_NAME: usize = 4;
const MAX_CAST_LENGTH: usize = 120;

fn genre_regex(template: &str) -> Regex {
    constant_regex(&template.replace("GENRE", GENRE))
}

// `\n?$` wherever a capture cannot take a final newline: .NET `$` matches before it.
static QUOTED_SPAN: LazyLock<Regex> =
    LazyLock::new(|| constant_regex(r#"^([^"“”]*)["“”]([^"“”]+)["“”](.*)\n?$"#));
static LEADING_CAST: LazyLock<Regex> =
    LazyLock::new(|| genre_regex(r"(?i)^\s*GENRE\s+([^|\-–—]*,[^|\-–—]*?)\s*[|\-–—]\s*(.+)\n?$"));
static TRAILING_CAST: LazyLock<Regex> =
    LazyLock::new(|| genre_regex(r"(?i)^\s*(GENRE\s+.+?)\s*[|\-–—]\s*([^|\-–—]+,[^|\-–—]+)$"));
static EPISODE: LazyLock<Regex> =
    LazyLock::new(|| constant_regex(r"(?i)\s*[|\-–—]?\s*\bPBN\s*\d*"));
// Captures the next character because the crate has no lookahead.
static LEADING_GENRE_WORD: LazyLock<Regex> = LazyLock::new(|| genre_regex(r"(?i)^\s*GENRE\s+(\S)"));
static SHOW_NUMBER: LazyLock<Regex> = LazyLock::new(|| constant_regex(r"(?i)\bPBN\s*\d*"));
static GENRE_AT_START: LazyLock<Regex> = LazyLock::new(|| genre_regex(r"(?i)^\s*GENRE\b"));
static GENRE_AFTER_DASH: LazyLock<Regex> = LazyLock::new(|| genre_regex(r"(?i)[\-–—]\s*GENRE\b"));
static DASH: LazyLock<Regex> = LazyLock::new(|| constant_regex(r"[\-–—]"));

fn drop_brand_segments(title: &str) -> String {
    if !title.contains('|') {
        return title.to_owned();
    }
    let kept: Vec<&str> = title
        .split('|')
        .filter(|segment| !BRAND_SEGMENTS.contains(&segment.trim().to_lowercase().as_str()))
        .collect();
    kept.join("|")
}

fn strip_show_furniture(segment: &str) -> String {
    let stripped = SHOW_NUMBER.replace_all(segment, "");
    let stripped = GENRE_AT_START.replace_all(&stripped, "");
    let stripped = GENRE_AFTER_DASH.replace_all(&stripped, " ");
    tidy(&DASH.replace_all(&stripped, " "))
}

// Lengths are UTF-16 units, as C# `string.Length` counts them.
fn utf16_length(value: &str) -> usize {
    value.encode_utf16().count()
}

pub fn looks_like_cast(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() || utf16_length(trimmed) > MAX_CAST_LENGTH {
        return false;
    }

    let word_counts: Vec<usize> = trimmed
        .split([',', '&'])
        .map(|name| name.split_whitespace().count())
        .filter(|&count| count != 0)
        .collect();
    if word_counts.iter().any(|&count| count > MAX_WORDS_PER_NAME) {
        return false;
    }
    word_counts.len() > 1 || word_counts.first().is_some_and(|&count| count > 1)
}

fn cast_from_remainder(remainder: &str) -> String {
    let rank = |cast: &str| (cast.matches(',').count(), utf16_length(cast));
    remainder
        .split('|')
        .map(strip_show_furniture)
        .filter(|cast| !cast.is_empty() && looks_like_cast(cast))
        // Not `max_by_key`: the first of equals must win.
        .reduce(|best, cast| {
            if rank(&cast) > rank(&best) {
                cast
            } else {
                best
            }
        })
        .unwrap_or_default()
}

fn show_with_cast(track: String, cast: String) -> Option<ShowParts> {
    (!track.is_empty() && looks_like_cast(&cast)).then_some(ShowParts {
        track,
        cast: Some(cast),
    })
}

fn parse_leading_cast(title: &str) -> Option<ShowParts> {
    let lead = LEADING_CAST.captures(title)?;
    let cast = cast_from_remainder(&lead[1]);
    let track = tidy(&EPISODE.replace_all(&lead[2], ""));
    show_with_cast(track, cast)
}

fn parse_trailing_cast(title: &str) -> Option<ShowParts> {
    let trail = TRAILING_CAST.captures(title)?;
    let cast = cast_from_remainder(&trail[2]);
    let without_episode = EPISODE.replace_all(&trail[1], "");
    let track = if without_episode.contains('|') {
        tidy(&without_episode)
    } else {
        tidy(&LEADING_GENRE_WORD.replace(&without_episode, "${1}"))
    };
    show_with_cast(track, cast)
}

pub fn parse_show_title(raw_title: &str) -> Option<ShowParts> {
    let title = drop_brand_segments(raw_title);

    if let Some(quoted) = QUOTED_SPAN.captures(&title) {
        let cast = cast_from_remainder(&format!("{} | {}", &quoted[1], &quoted[3]));
        return Some(ShowParts {
            track: tidy(&quoted[2]),
            cast: Some(cast).filter(|cast| looks_like_cast(cast)),
        });
    }

    parse_leading_cast(&title).or_else(|| parse_trailing_cast(&title))
}
