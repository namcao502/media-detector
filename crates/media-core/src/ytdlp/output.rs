//! Reads single lines of `yt-dlp` output.

use std::path::PathBuf;
use std::sync::LazyLock;

use regex::Regex;

use crate::model::{DownloadPhase, Progress};

/// Marks our `--progress-template` line among yt-dlp's other output.
pub const PROGRESS_PREFIX: &str = "@PROG";

/// Marks the `--print` line that names a finished file.
pub const PATH_PREFIX: &str = "@PATH ";

/// Template fields in emission order, as raw numbers so no units are parsed.
pub const PROGRESS_FIELDS: [&str; 7] = [
    "downloaded_bytes",
    "total_bytes",
    "total_bytes_estimate",
    "speed",
    "eta",
    "fragment_index",
    "fragment_count",
];

static HUMAN_PROGRESS: LazyLock<Regex> =
    LazyLock::new(|| constant_regex(r"\[download\]\s+([\d.]+)%"));
static DOWNLOADING: LazyLock<Regex> =
    LazyLock::new(|| constant_regex(r"^\[download\] Destination:"));
static EXTRACTING: LazyLock<Regex> =
    LazyLock::new(|| constant_regex(r"^\[(info|generic|youtube(:\w+)?)\]"));

fn constant_regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("constant regex is valid")
}

// yt-dlp renders an unset field as "NA", which fails to parse like any other junk.
fn number(raw: Option<&str>) -> Option<f64> {
    raw?.parse::<f64>().ok().filter(|value| value.is_finite())
}

fn template_progress(fields: &str) -> Progress {
    let parts: Vec<&str> = fields.split_whitespace().collect();
    let at = |index: usize| number(parts.get(index).copied());

    let downloaded = at(0);
    // Fragmented (DASH/HLS) downloads only know an estimate.
    let total = at(1).or_else(|| at(2));
    let percent = match (downloaded, total) {
        (Some(done), Some(all)) if all > 0.0 => {
            ((done / all * 1000.0).round_ties_even() / 10.0).min(100.0)
        }
        _ => 0.0,
    };

    Progress {
        percent,
        downloaded_bytes: downloaded.map(|bytes| bytes as u64),
        total_bytes: total.map(|bytes| bytes as u64),
        speed_bytes_per_sec: at(3),
        eta_seconds: at(4),
        fragment_index: at(5).map(|index| index as u32),
        fragment_count: at(6).map(|count| count as u32),
    }
}

/// Our template line, else yt-dlp's human-readable percentage.
pub fn parse_progress(line: &str) -> Option<Progress> {
    if let Some(fields) = line.strip_prefix(PROGRESS_PREFIX) {
        return Some(template_progress(fields));
    }
    let percent = number(Some(HUMAN_PROGRESS.captures(line)?.get(1)?.as_str()))?;
    Some(Progress {
        percent,
        ..Progress::default()
    })
}

/// Only the stages yt-dlp itself goes through; the later ones are ours.
pub fn parse_phase(line: &str) -> Option<DownloadPhase> {
    if DOWNLOADING.is_match(line) {
        Some(DownloadPhase::Downloading)
    } else if EXTRACTING.is_match(line) {
        Some(DownloadPhase::Extracting)
    } else {
        None
    }
}

pub fn parse_downloaded_path(line: &str) -> Option<PathBuf> {
    let path = line.strip_prefix(PATH_PREFIX)?.trim_end();
    (!path.is_empty()).then(|| PathBuf::from(path))
}

#[cfg(test)]
mod tests;
