//! Fix metadata: one file by hand, or a whole folder from its own tags.

use std::path::{Path, PathBuf};

use media_core::metadata::{self, BackfillReport};
use media_core::model::NameParts;

use crate::app::App;

// Matroska is missing on purpose: its tags cannot be written.
pub const EXTENSIONS: [&str; 8] = ["mp3", "m4a", "mp4", "m4v", "opus", "ogg", "flac", "wav"];
const UNEXPECTED: &str = "Failed unexpectedly.";

/// A line under what it is about; empty when there is nothing to say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    pub text: String,
    pub is_error: bool,
}

impl Outcome {
    fn good(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            is_error: false,
        }
    }

    fn bad(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            is_error: true,
        }
    }
}

/// Asked before a folder is rewritten, since that cannot be undone.
pub struct Question {
    pub text: String,
    files: Vec<PathBuf>,
}

#[derive(Default)]
pub struct MetadataFix {
    pub file: Option<PathBuf>,
    pub title: String,
    pub artist: String,
    pub outcome: Outcome,
    pub folder_outcome: Outcome,
    pub question: Option<Question>,
    pub is_busy: bool,
    repaired: usize,
}

impl MetadataFix {
    pub fn file_name(&self) -> Option<String> {
        let name = self.file.as_ref()?.file_name()?;
        Some(name.to_string_lossy().into_owned())
    }

    pub fn can_save(&self) -> bool {
        self.file.is_some() && !self.title.trim().is_empty() && !self.is_busy
    }

    fn show_tags(&mut self, tags: Option<NameParts>) {
        if tags.is_none() {
            self.outcome = Outcome::bad("Could not read the metadata of this file.");
        }
        let (title, artist) = tags.map(|t| (t.title, t.artist)).unwrap_or_default();
        self.title = title;
        self.artist = artist;
        self.is_busy = false;
    }

    fn ask(&mut self, folder: &Path, found: Option<std::io::Result<(Vec<PathBuf>, usize)>>) {
        self.is_busy = false;
        match found {
            Some(Ok((files, _))) if files.is_empty() => {
                self.folder_outcome =
                    Outcome::bad("No taggable audio or video files in that folder.");
            }
            Some(Ok((files, covers))) => {
                self.question = Some(Question {
                    text: question_for(folder, files.len(), covers),
                    files,
                });
            }
            Some(Err(error)) => {
                self.folder_outcome = Outcome::bad(format!("Could not read that folder: {error}"));
            }
            None => self.folder_outcome = Outcome::bad(UNEXPECTED),
        }
    }
}

fn question_for(folder: &Path, files: usize, covers: usize) -> String {
    let images = if covers == 0 {
        String::new()
    } else {
        format!(
            "{covers} of them have a leftover .jpg beside them. Those images will be \
             embedded as cover art and then deleted.\n\n"
        )
    };
    format!(
        "Rewrite the embedded title and artist on {files} file(s) in\n{}?\n\n{images}\
         Files whose tag is already correct are left untouched.",
        folder.display()
    )
}

fn summary_of(report: &BackfillReport) -> String {
    let optional = |label: &str, count: usize| match count {
        0 => String::new(),
        count => format!(", {label} {count}"),
    };
    format!(
        "Updated {}, already correct {}{}{} of {}.",
        report.updated,
        report.already_correct,
        optional("cover art", report.covers_embedded),
        optional("failed", report.failed),
        report.scanned
    )
}

/// The files of a folder that can be repaired, and how many have an image to embed.
fn look_into(folder: &Path) -> std::io::Result<(Vec<PathBuf>, usize)> {
    let files = metadata::find_candidates(folder)?;
    let covers = files
        .iter()
        .filter(|file| metadata::cover_for(file).is_some())
        .count();
    Ok((files, covers))
}

impl App {
    /// What the file picker does with its answer: shows the tag the file has now.
    pub fn choose_metadata_file(&mut self, path: &Path) {
        if self.metadata.is_busy {
            return;
        }
        self.metadata.file = Some(path.to_owned());
        self.metadata.outcome = Outcome::default();
        self.metadata.is_busy = true;
        let path = path.to_owned();
        self.runtime.run_blocking(
            move || metadata::read_tags(&path),
            |app, tags| app.metadata.show_tags(tags.flatten()),
        );
    }

    pub(crate) fn save_metadata(&mut self) {
        if !self.metadata.can_save() {
            return;
        }
        let Some(path) = self.metadata.file.clone() else {
            return;
        };
        let parts = NameParts {
            title: self.metadata.title.trim().to_owned(),
            artist: self.metadata.artist.trim().to_owned(),
        };
        self.metadata.is_busy = true;
        self.runtime.run_blocking(
            move || metadata::try_write_tags(&path, Some(&parts), None),
            |app, saved| {
                app.metadata.outcome = match saved {
                    Some(true) => Outcome::good("Saved."),
                    _ => Outcome::bad("Could not write metadata for this file."),
                };
                app.metadata.is_busy = false;
            },
        );
    }

    /// What the folder picker does with its answer: asks before anything is written.
    pub fn choose_metadata_folder(&mut self, folder: &Path) {
        if self.metadata.is_busy {
            return;
        }
        self.metadata.folder_outcome = Outcome::default();
        self.metadata.is_busy = true;
        let (shown, folder) = (folder.to_owned(), folder.to_owned());
        self.runtime.run_blocking(
            move || look_into(&folder),
            move |app, found| app.metadata.ask(&shown, found),
        );
    }

    pub(crate) fn repair_folder(&mut self) {
        if self.metadata.is_busy {
            return;
        }
        let Some(Question { files, .. }) = self.metadata.question.take() else {
            return;
        };
        self.metadata.is_busy = true;
        self.metadata.repaired = 0;
        let total = files.len();
        let cancel = self.runtime.cancel_token();
        self.runtime.stream(
            |sender| async move {
                let work = tokio::task::spawn_blocking(move || {
                    let tell = |line: &str| {
                        // A closed receiver only means that nobody is watching.
                        let _ = sender.send(line.to_owned());
                    };
                    metadata::run(&files, tell, &cancel)
                });
                work.await.ok()
            },
            move |app, lines: Vec<String>| {
                app.metadata.repaired += lines.len();
                let done = app.metadata.repaired;
                app.metadata.folder_outcome =
                    Outcome::good(format!("Repairing {done} of {total}..."));
            },
            |app, report| {
                app.metadata.folder_outcome = match report.flatten() {
                    Some(report) => Outcome {
                        text: summary_of(&report),
                        is_error: report.failed != 0,
                    },
                    None => Outcome::bad(UNEXPECTED),
                };
                app.metadata.is_busy = false;
            },
        );
    }
}

#[cfg(test)]
mod tests;
