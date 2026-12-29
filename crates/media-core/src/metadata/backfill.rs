//! Repairs downloads whose tag write failed, from each file's own tag rather than its name.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use tokio_util::sync::CancellationToken;

use super::tagger::{load_cover, read_tags, try_write_tags};
use crate::{
    log,
    model::{NameParts, NameSource},
    naming::split_name,
};

// webm and opus stay out: the download path never corrects their tags either.
const TAGGABLE_EXTENSIONS: [&str; 6] = ["m4a", "mp4", "m4v", "mp3", "flac", "ogg"];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BackfillReport {
    pub scanned: usize,
    pub updated: usize,
    pub already_correct: usize,
    pub failed: usize,
    pub covers_embedded: usize,
}

pub fn is_taggable(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        TAGGABLE_EXTENSIONS
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

/// Only the exact same stem, which tells a leftover thumbnail from the user's own images.
pub fn cover_for(media_path: &Path) -> Option<PathBuf> {
    let jpg = media_path.with_extension("jpg");
    jpg.is_file().then_some(jpg)
}

/// Not recursive: a library root would get unrelated files retagged.
pub fn find_candidates(directory: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_file() && is_taggable(&path) {
            found.push(path);
        }
    }
    found.sort_by_cached_key(|path| path.to_string_lossy().to_uppercase());
    Ok(found)
}

/// `None` when there is nothing to write, which makes a repeat run a no-op.
pub fn correction_for(current: &NameParts) -> Option<NameParts> {
    if current.title.trim().is_empty() {
        return None;
    }
    let split = split_name(&NameSource {
        title: current.title.clone(),
        uploader: Some(current.artist.clone()),
        ..NameSource::default()
    });
    (split != *current).then_some(split)
}

/// One bad file never stops the rest; cancellation returns the report so far.
pub fn run(
    paths: &[PathBuf],
    mut progress: impl FnMut(&str),
    cancel: &CancellationToken,
) -> BackfillReport {
    let mut report = BackfillReport::default();
    for path in paths {
        if cancel.is_cancelled() {
            break;
        }
        report.scanned += 1;
        progress(&repair(path, &mut report));
    }
    log::info(
        "backfill",
        &format!(
            "scanned={} updated={} alreadyCorrect={} failed={} covers={}",
            report.scanned,
            report.updated,
            report.already_correct,
            report.failed,
            report.covers_embedded
        ),
    );
    report
}

/// Repairs one file, counts the outcome and returns its progress message.
fn repair(path: &Path, report: &mut BackfillReport) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let Some(tags) = read_tags(path) else {
        report.failed += 1;
        return format!("Unreadable: {name}");
    };
    // Tag and cover are independent repairs; an image that cannot be embedded must survive.
    let correction = correction_for(&tags);
    let cover = cover_for(path).filter(|cover| load_cover(cover).is_some());
    if correction.is_none() && cover.is_none() {
        report.already_correct += 1;
        return format!("Already correct: {name}");
    }
    if !try_write_tags(path, correction.as_ref(), cover.as_deref()) {
        report.failed += 1;
        return format!("Failed: {name}");
    }
    report.updated += 1;
    if let Some(cover) = cover {
        report.covers_embedded += 1;
        delete_cover(&cover);
    }
    match correction {
        Some(parts) => format!("Fixed: {} - {}", parts.title, parts.artist),
        None => format!("Cover art: {name}"),
    }
}

fn delete_cover(cover: &Path) {
    if let Err(error) = fs::remove_file(cover) {
        log::warn("backfill", &format!("could not delete cover: {error}"));
    }
}
