//! The playlist card: its picker, its tracks and the run over all of them.

use std::path::PathBuf;
use std::time::Instant;

use media_core::display::format_speed;
use media_core::model::{
    AudioTarget, BatchSummary, PlaylistInfo, PlaylistLine, PlaylistTarget, VideoQuality,
};

use super::{idle_seconds, stalled_text};

mod track;

pub use track::{Track, TrackIcon};

pub const CONCURRENCY_CHOICES: [u32; 5] = [1, 2, 5, 10, 15];

/// The smaller one wins a tie.
pub fn nearest_concurrency(saved: u32) -> u32 {
    let nearest = CONCURRENCY_CHOICES
        .into_iter()
        .min_by_key(|choice| choice.abs_diff(saved));
    nearest.unwrap_or(saved)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Audio,
    Video,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Picker {
    pub mode: Mode,
    pub audio: AudioTarget,
    pub video: VideoQuality,
}

impl Default for Picker {
    fn default() -> Self {
        Self {
            mode: Mode::Audio,
            audio: AudioTarget::Mp3,
            video: VideoQuality::Q1080,
        }
    }
}

impl Picker {
    pub fn target(&self) -> PlaylistTarget {
        match self.mode {
            Mode::Audio => PlaylistTarget::Audio(self.audio),
            Mode::Video => PlaylistTarget::Video(self.video),
        }
    }
}

pub struct PlaylistPanel {
    title: String,
    tracks: Vec<Track>,
    pub picker: Picker,
    total: usize,
    completed: usize,
    is_running: bool,
    summary: Option<BatchSummary>,
    fatal_error: String,
    pub open_error: String,
    last_update: Option<Instant>,
    idle_seconds: u64,
}

impl PlaylistPanel {
    pub fn new(info: &PlaylistInfo, clean: bool) -> Self {
        let tracks = info.tracks.iter();
        Self {
            title: info.title.clone(),
            tracks: tracks.map(|track| Track::new(track, clean)).collect(),
            picker: Picker::default(),
            total: info.count,
            completed: 0,
            is_running: false,
            summary: None,
            fatal_error: String::new(),
            open_error: String::new(),
            last_update: None,
            idle_seconds: 0,
        }
    }

    pub fn set_clean(&mut self, clean: bool) {
        self.tracks = self.tracks.iter().map(|t| t.renamed(clean)).collect();
    }

    pub fn start(&mut self, now: Instant) {
        self.tracks = self.tracks.iter().map(Track::reset).collect();
        self.completed = 0;
        self.is_running = true;
        self.last_update = Some(now);
        self.idle_seconds = 0;
        self.start_again();
    }

    /// Clears the summary, so that the picker returns.
    pub fn start_again(&mut self) {
        self.summary = None;
        self.fatal_error.clear();
        self.open_error.clear();
    }

    pub fn finish(&mut self) {
        self.is_running = false;
    }

    /// The work panicked.
    pub fn finish_without_summary(&mut self, is_cancelled: bool) {
        self.finish();
        self.fatal_error = "The playlist download failed unexpectedly".to_owned();
        if self.summary.is_none() {
            self.summary = Some(self.counted_summary(is_cancelled));
        }
        self.settle_tracks();
    }

    pub fn tick(&mut self, now: Instant) {
        if self.is_running {
            self.idle_seconds = idle_seconds(self.last_update, now);
        }
    }

    pub fn apply(&mut self, line: &PlaylistLine, now: Instant) {
        self.last_update = Some(now);
        self.idle_seconds = 0;
        match line {
            PlaylistLine::Item { index, total } => {
                self.total = *total;
                self.change(*index, Track::begin);
            }
            PlaylistLine::Track { index, event } => self.change(*index, |t| t.stage(*event)),
            PlaylistLine::TrackRetry { index, attempt, .. } => {
                self.change(*index, |t| t.retry(*attempt));
            }
            PlaylistLine::TrackSkipped { index } => self.change(*index, Track::skip),
            PlaylistLine::TrackDone { index, .. } => {
                self.change(*index, Track::done);
                // Counted even if the row is missing, so the summary stays truthful.
                self.completed += 1;
            }
            PlaylistLine::TrackError { index, .. } => self.change(*index, Track::fail),
            PlaylistLine::BatchDone(summary) => {
                self.summary = Some(summary.clone());
                self.settle_tracks();
            }
            PlaylistLine::Error(text) => {
                self.fatal_error.clone_from(text);
                if self.summary.is_none() {
                    self.summary = Some(self.counted_summary(false));
                }
            }
        }
    }

    fn change(&mut self, index: usize, change: impl FnOnce(&Track) -> Track) {
        if let Some(track) = self.tracks.iter_mut().find(|t| t.index == index) {
            *track = change(track);
        }
    }

    fn settle_tracks(&mut self) {
        self.tracks = self.tracks.iter().map(Track::settle).collect();
    }

    fn counted_summary(&self, is_cancelled: bool) -> BatchSummary {
        BatchSummary {
            folder: PathBuf::new(),
            downloaded: self.completed,
            total: self.total,
            failed: self.total.saturating_sub(self.completed),
            is_cancelled,
        }
    }
}

mod view;

#[cfg(test)]
mod tests;
