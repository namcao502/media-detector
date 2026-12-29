//! Turns downloaded streams into the finished file, and cleans up around it.

use std::fs;
use std::path::{Path, PathBuf};

use tokio::sync::mpsc::UnboundedSender;
use tokio_util::sync::CancellationToken;

use crate::log;
use crate::media::{MediaError, cover_jpeg, encode_mp3, remux};
use crate::metadata::try_write_tags;
use crate::model::{DownloadPhase, NameParts, StageEvent};

const IMAGE_EXTS: [&str; 4] = ["webp", "jpg", "jpeg", "png"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FileKind {
    Mp4,
    M4a,
    Mp3,
}

impl FileKind {
    fn ext(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::M4a => "m4a",
            Self::Mp3 => "mp3",
        }
    }

    /// How many separate files yt-dlp must deliver.
    pub(super) fn stream_count(self) -> usize {
        match self {
            Self::Mp4 => 2,
            Self::M4a | Self::Mp3 => 1,
        }
    }
}

/// The finished file; every temporary file is named `<its name>.download.*`,
/// and those of yt-dlp also carry the video, since two videos can have the same title.
#[derive(Debug, Clone)]
pub(super) struct TargetFile {
    dir: PathBuf,
    stem: String,
    name: String,
    video_key: String,
    pub(super) kind: FileKind,
}

impl TargetFile {
    // `format!`, not `with_extension`: a title may end in "Vol. 2".
    pub(super) fn new(dir: PathBuf, stem: &str, video_key: String, kind: FileKind) -> Self {
        Self {
            dir,
            stem: stem.to_owned(),
            name: format!("{stem}.{}", kind.ext()),
            video_key,
            kind,
        }
    }

    /// The same file under a name that also tells its height.
    pub(super) fn with_height(&self, height: u32) -> Self {
        let stem = format!("{} ({height}p)", self.stem);
        Self::new(self.dir.clone(), &stem, self.video_key.clone(), self.kind)
    }

    pub(super) fn path(&self) -> PathBuf {
        self.dir.join(&self.name)
    }

    /// Where yt-dlp puts its files, before it adds the extensions.
    pub(super) fn download_stem(&self) -> PathBuf {
        let name = format!("{}.download.{}", self.name, self.video_key);
        self.dir.join(name)
    }

    fn part(&self) -> PathBuf {
        self.dir.join(format!("{}.download.part", self.name))
    }

    fn cover(&self) -> PathBuf {
        self.dir.join(format!("{}.download.cover.jpg", self.name))
    }

    fn temporary_files(&self) -> Vec<PathBuf> {
        self.files_starting_with(&format!("{}.download.", self.name))
    }

    /// Case-insensitive like the file system: an earlier run may have used other capitals.
    fn files_starting_with(&self, prefix: &str) -> Vec<PathBuf> {
        let prefix = prefix.to_lowercase();
        let listing = match fs::read_dir(&self.dir) {
            Ok(listing) => listing,
            Err(error) => {
                log::warn("download", &format!("cannot list the folder: {error}"));
                return Vec::new();
            }
        };
        let mut files: Vec<PathBuf> = listing
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                name.to_lowercase().starts_with(&prefix)
            })
            .collect();
        files.sort_unstable();
        files
    }

    fn thumbnails(&self) -> Vec<PathBuf> {
        let prefix = format!("{}.download.{}.", self.name, self.video_key);
        let mut files = self.files_starting_with(&prefix);
        files.retain(|path| is_image(path));
        files
    }

    pub(super) fn delete_all_temporary(&self) {
        delete(&self.temporary_files());
    }

    /// Keeps yt-dlp's stream files, so the next attempt resumes.
    pub(super) fn delete_all_but_streams(&self) {
        let mut files = self.temporary_files();
        files.retain(|path| is_image(path) || is_same(path, &self.part()));
        delete(&files);
    }
}

fn is_image(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        IMAGE_EXTS
            .iter()
            .any(|image| ext.eq_ignore_ascii_case(image))
    })
}

fn is_same(path: &Path, other: &Path) -> bool {
    path.as_os_str().eq_ignore_ascii_case(other)
}

// Best effort: a file held by a virus scanner must not fail the download.
fn delete(files: &[PathBuf]) {
    for file in files {
        if let Err(error) = fs::remove_file(file) {
            let text = format!("could not delete {}: {error}", file.display());
            log::warn("download", &text);
        }
    }
}

/// Blocking. Leaves either the complete file under its final name, or none.
pub(super) fn finish(
    target: &TargetFile,
    streams: &[PathBuf],
    tags: &NameParts,
    events: &UnboundedSender<StageEvent>,
    cancel: &CancellationToken,
) -> Result<(), MediaError> {
    let result = build(target, streams, tags, events, cancel);
    match result {
        // Unsupported streams would fail every later attempt the same way.
        Ok(()) | Err(MediaError::Unsupported(_)) => target.delete_all_temporary(),
        Err(_) => target.delete_all_but_streams(),
    }
    result
}

fn build(
    target: &TargetFile,
    streams: &[PathBuf],
    tags: &NameParts,
    events: &UnboundedSender<StageEvent>,
    cancel: &CancellationToken,
) -> Result<(), MediaError> {
    // A closed receiver only means that nobody is watching.
    let enter = |phase| {
        let _ = events.send(StageEvent::Phase(phase));
    };
    let part = target.part();
    let make = || {
        make_media(target.kind, streams, &part, cancel, &enter)?;
        enter(DownloadPhase::Finishing);
        Ok(())
    };
    let tag = || {
        let cover = write_cover(target);
        try_write_tags(&part, Some(tags), cover.as_deref())
    };
    make_tagged(make, tag)?;
    publish(&part, &target.path(), cancel)
}

/// A failed tag write may have cut the file short, so it is made again and stays untagged.
fn make_tagged(
    make: impl Fn() -> Result<(), MediaError>,
    tag: impl FnOnce() -> bool,
) -> Result<(), MediaError> {
    make()?;
    if tag() {
        return Ok(());
    }
    log::warn("download", "made again without tags");
    make()
}

/// Last, so a file with the final name is always complete.
fn publish(part: &Path, path: &Path, cancel: &CancellationToken) -> Result<(), MediaError> {
    if cancel.is_cancelled() {
        return Err(MediaError::Cancelled);
    }
    // Somebody else made it during the download; a rename would replace theirs.
    if path.exists() {
        log::warn("download", &format!("kept existing {}", path.display()));
        return Ok(());
    }
    fs::rename(part, path)?;
    Ok(())
}

fn make_media(
    kind: FileKind,
    streams: &[PathBuf],
    part: &Path,
    cancel: &CancellationToken,
    enter: &impl Fn(DownloadPhase),
) -> Result<(), MediaError> {
    let inputs: Vec<&Path> = streams.iter().map(PathBuf::as_path).collect();
    match (kind, inputs.as_slice()) {
        (FileKind::Mp3, [audio]) => {
            enter(DownloadPhase::Converting);
            encode_mp3(audio, part, cancel)
        }
        (FileKind::Mp4, _) => {
            enter(DownloadPhase::Merging);
            remux(&inputs, part, cancel)
        }
        _ => remux(&inputs, part, cancel),
    }
}

fn write_cover(target: &TargetFile) -> Option<PathBuf> {
    let thumbnails = target.thumbnails();
    if thumbnails.is_empty() {
        log::warn("download", &format!("no cover image for {}", target.name));
    }
    let jpeg = thumbnails.iter().find_map(|image| {
        cover_jpeg(image)
            .inspect_err(|error| warn_cover(target, error))
            .ok()
    })?;
    let cover = target.cover();
    fs::write(&cover, jpeg)
        .inspect_err(|error| warn_cover(target, error))
        .ok()?;
    Some(cover)
}

fn warn_cover(target: &TargetFile, error: &dyn std::fmt::Display) {
    let text = format!("cover failed for {}: {error}", target.name);
    log::warn("download", &text);
}

#[cfg(test)]
mod tests;
