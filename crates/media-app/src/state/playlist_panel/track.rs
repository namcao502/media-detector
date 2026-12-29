//! One line of the track list.

use media_core::model::{DownloadPhase, NameSource, PlaylistTrack, StageEvent};
use media_core::services::stem_for;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackIcon {
    Idle,
    Active,
    Warn,
    Check,
    Error,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub index: usize,
    pub title: String,
    author: Option<String>,
    /// Kept, because building it runs regexes.
    pub name: String,
    pub icon: TrackIcon,
    pub note: String,
    pub percent: f64,
    pub speed: Option<f64>,
    /// Only a stage without a percentage.
    pub phase: Option<DownloadPhase>,
    pub is_active: bool,
}

fn name_of(title: &str, author: Option<&str>, clean: bool) -> String {
    let source = NameSource {
        title: title.to_owned(),
        uploader: author.map(str::to_owned),
        ..NameSource::default()
    };
    stem_for(&source, clean, None)
}

impl Track {
    pub fn new(track: &PlaylistTrack, clean: bool) -> Self {
        Self {
            index: track.index,
            title: track.title.clone(),
            author: track.author.clone(),
            name: name_of(&track.title, track.author.as_deref(), clean),
            icon: TrackIcon::Idle,
            note: String::new(),
            percent: 0.0,
            speed: None,
            phase: None,
            is_active: false,
        }
    }

    pub fn renamed(&self, clean: bool) -> Self {
        Self {
            name: name_of(&self.title, self.author.as_deref(), clean),
            ..self.clone()
        }
    }

    fn stopped(&self) -> Self {
        Self {
            speed: None,
            phase: None,
            is_active: false,
            ..self.clone()
        }
    }

    pub fn reset(&self) -> Self {
        Self {
            icon: TrackIcon::Idle,
            note: String::new(),
            percent: 0.0,
            ..self.stopped()
        }
    }

    pub fn begin(&self) -> Self {
        Self {
            icon: TrackIcon::Active,
            percent: 0.0,
            is_active: true,
            ..self.stopped()
        }
    }

    pub fn stage(&self, event: StageEvent) -> Self {
        match event {
            StageEvent::Progress(progress) => Self {
                percent: progress.percent,
                speed: progress.speed_bytes_per_sec,
                ..self.clone()
            },
            StageEvent::Phase(DownloadPhase::Downloading) => Self {
                phase: None,
                ..self.clone()
            },
            StageEvent::Phase(phase) => Self {
                phase: Some(phase),
                speed: None,
                ..self.clone()
            },
        }
    }

    pub fn retry(&self, attempt: u32) -> Self {
        Self {
            icon: TrackIcon::Warn,
            note: format!("retry {attempt}/5"),
            speed: None,
            phase: None,
            ..self.clone()
        }
    }

    pub fn skip(&self) -> Self {
        Self {
            note: String::new(),
            ..self.stopped()
        }
    }

    pub fn done(&self) -> Self {
        Self {
            icon: TrackIcon::Check,
            note: String::new(),
            percent: 100.0,
            ..self.stopped()
        }
    }

    pub fn fail(&self) -> Self {
        Self {
            icon: TrackIcon::Error,
            note: "failed".to_owned(),
            ..self.stopped()
        }
    }

    /// After the batch: nothing unfinished may still look busy.
    pub fn settle(&self) -> Self {
        match self.icon {
            TrackIcon::Check | TrackIcon::Error => self.stopped(),
            _ => Self {
                icon: TrackIcon::Idle,
                note: String::new(),
                ..self.stopped()
            },
        }
    }

    /// The text of the status cell; empty means the bar while active.
    pub fn status(&self) -> &str {
        match self.phase {
            Some(phase) => phase.label(),
            None => &self.note,
        }
    }
}
