//! One downloadable format and how its download is going.

use std::path::PathBuf;
use std::time::Instant;

use media_core::display::{format_bytes, parent_dir};
use media_core::formats;
use media_core::model::{
    AudioFormat, DownloadLine, DownloadPhase, MediaInfo, Progress, StageEvent,
};
use media_core::services::DownloadTarget;

use super::{idle_seconds, stalled_text};

const UNKNOWN_SIZE: &str = "unknown size";
// 192 kbps, the bitrate the MP3 is converted at.
const MP3_BYTES_PER_SECOND: f64 = 24_000.0;

#[derive(Debug, Clone, PartialEq)]
pub struct FormatChoice {
    pub target: DownloadTarget,
    pub badge: String,
    pub ext: String,
    pub codec: String,
    pub fps: Option<String>,
    pub size: String,
    pub is_audio: bool,
    pub plays_on_iphone: bool,
    pub is_recommended: bool,
}

impl FormatChoice {
    /// The one video codec that every player and phone can open.
    pub fn is_h264(&self) -> bool {
        self.codec.starts_with("avc1")
    }

    pub fn note(&self) -> &'static str {
        match self.target {
            DownloadTarget::Mp3 => "Converted to 192 kbps",
            DownloadTarget::Audio { .. } => "Original sound, no quality loss",
            DownloadTarget::Video { .. } if self.is_h264() => "",
            DownloadTarget::Video { .. } => "Older players may not open this quality",
        }
    }
}

// The "-drc" copies are volume-levelled duplicates of the real streams.
fn real_audio(info: &MediaInfo) -> Vec<AudioFormat> {
    let formats = info.audio_formats.iter();
    formats
        .filter(|format| !format.format_id.ends_with("-drc"))
        .cloned()
        .collect()
}

fn size_text(bytes: Option<u64>) -> String {
    match bytes {
        Some(bytes) => format_bytes(Some(bytes as f64)),
        None => UNKNOWN_SIZE.to_owned(),
    }
}

pub fn video_choices(info: &MediaInfo) -> Vec<FormatChoice> {
    let audio = real_audio(info);
    // The sound the downloader merges in: the best one that is not surround.
    let sound = audio
        .iter()
        .filter(|format| format.channels.is_none_or(|channels| channels <= 2))
        .max_by(|a, b| a.abr.unwrap_or(0.0).total_cmp(&b.abr.unwrap_or(0.0)))
        .and_then(|format| format.filesize);
    let best = formats::video_id(&info.video_formats);
    let videos = info.video_formats.iter();
    videos
        .map(|format| FormatChoice {
            target: DownloadTarget::Video {
                format_id: format.format_id.clone(),
                height: format.height,
            },
            badge: format!("{}p", format.height),
            ext: format.ext.to_uppercase(),
            codec: format.vcodec.clone(),
            fps: format.fps.map(|fps| format!("{}fps", fps.round())),
            size: size_text(
                format
                    .filesize
                    .zip(sound)
                    .map(|(video, sound)| video + sound),
            ),
            is_audio: false,
            plays_on_iphone: formats::is_apple_playable(&format.ext),
            is_recommended: best == Some(format.format_id.as_str()),
        })
        .collect()
}

pub fn audio_choices(info: &MediaInfo) -> Vec<FormatChoice> {
    let audio = real_audio(info);
    let best = formats::audio_id(&audio);
    let mut choices: Vec<FormatChoice> = formats::sort_audio_for_apple(&audio)
        .into_iter()
        .map(|format| FormatChoice {
            badge: format!("{}kbps", format.abr.unwrap_or(0.0).round()),
            ext: format.ext.to_uppercase(),
            codec: format.acodec,
            fps: None,
            size: size_text(format.filesize),
            is_audio: true,
            plays_on_iphone: formats::is_apple_playable(&format.ext),
            is_recommended: best == Some(format.format_id.as_str()),
            target: DownloadTarget::Audio {
                format_id: format.format_id,
            },
        })
        .collect();
    if !choices.is_empty() {
        choices.push(mp3_choice(info.duration));
    }
    choices
}

fn mp3_choice(duration: f64) -> FormatChoice {
    let size = if duration > 0.0 {
        format!("~{}", format_bytes(Some(duration * MP3_BYTES_PER_SECOND)))
    } else {
        UNKNOWN_SIZE.to_owned()
    };
    FormatChoice {
        target: DownloadTarget::Mp3,
        badge: "192kbps".to_owned(),
        ext: "MP3".to_owned(),
        codec: "converted from M4A".to_owned(),
        fps: None,
        size,
        is_audio: true,
        plays_on_iphone: true,
        is_recommended: false,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum RowRun {
    Idle,
    Running,
    Saved(PathBuf),
    Failed(String),
    Cancelled,
}

pub struct FormatRow {
    choice: FormatChoice,
    run: RowRun,
    percent: f64,
    phase: Option<DownloadPhase>,
    /// The running attempt and how many there can be, once the first one was refused.
    retry: Option<(u32, u32)>,
    detail: String,
    last_update: Option<Instant>,
    idle_seconds: u64,
    pub open_error: String,
}

impl FormatRow {
    pub fn new(choice: FormatChoice) -> Self {
        Self {
            choice,
            run: RowRun::Idle,
            percent: 0.0,
            phase: None,
            retry: None,
            detail: String::new(),
            last_update: None,
            idle_seconds: 0,
            open_error: String::new(),
        }
    }

    pub fn choice(&self) -> &FormatChoice {
        &self.choice
    }

    pub fn run(&self) -> &RowRun {
        &self.run
    }

    pub fn percent(&self) -> f64 {
        self.percent
    }

    pub fn detail(&self) -> &str {
        &self.detail
    }

    pub fn is_running(&self) -> bool {
        self.run == RowRun::Running
    }

    pub fn can_start(&self) -> bool {
        !matches!(self.run, RowRun::Running | RowRun::Saved(_))
    }

    pub fn button_label(&self) -> &'static str {
        match self.run {
            RowRun::Failed(_) | RowRun::Cancelled => "Retry",
            _ => "Download",
        }
    }

    /// The label of the one big button, which has no size column beside it.
    pub fn sized_button_label(&self) -> String {
        let label = self.button_label();
        if self.choice.size == UNKNOWN_SIZE {
            label.to_owned()
        } else {
            format!("{label} ({})", self.choice.size)
        }
    }

    pub fn phase_label(&self) -> String {
        match (self.phase.map(DownloadPhase::label), self.retry) {
            (None, None) => "Starting".to_owned(),
            (Some(phase), None) => phase.to_owned(),
            (None, Some((attempt, attempts))) => {
                format!("YouTube refused, trying again ({attempt} of {attempts})")
            }
            (Some(phase), Some((attempt, attempts))) => {
                format!("{phase} (try {attempt} of {attempts})")
            }
        }
    }

    pub fn stalled_text(&self) -> String {
        stalled_text(self.is_running(), self.idle_seconds)
    }

    pub fn saved_folder(&self) -> Option<String> {
        let RowRun::Saved(path) = &self.run else {
            return None;
        };
        Some(parent_dir(&path.to_string_lossy()).to_owned())
    }

    pub fn start(&mut self, now: Instant) {
        *self = Self {
            run: RowRun::Running,
            last_update: Some(now),
            ..Self::new(self.choice.clone())
        };
    }

    pub fn apply(&mut self, line: &DownloadLine, now: Instant) {
        self.last_update = Some(now);
        self.idle_seconds = 0;
        match line {
            DownloadLine::Stage(StageEvent::Progress(progress)) => {
                self.percent = progress.percent;
                self.detail = detail_of(progress);
            }
            DownloadLine::Stage(StageEvent::Phase(phase)) => {
                self.phase = Some(*phase);
                // No byte counters outside the download; old ones would look stuck.
                if *phase != DownloadPhase::Downloading {
                    self.detail.clear();
                }
            }
            DownloadLine::Retry { attempt, attempts } => {
                self.retry = Some((*attempt, *attempts));
                self.percent = 0.0;
                self.phase = None;
                self.detail.clear();
            }
            DownloadLine::Done { saved_path } => {
                self.percent = 100.0;
                self.end(RowRun::Saved(saved_path.clone()));
            }
            DownloadLine::Error(text) => self.end(RowRun::Failed(text.clone())),
            DownloadLine::Cancelled => self.end(RowRun::Cancelled),
        }
    }

    pub fn tick(&mut self, now: Instant) {
        if self.is_running() {
            self.idle_seconds = idle_seconds(self.last_update, now);
        }
    }

    /// The work ended, or panicked, without saying how.
    pub fn finish_without_result(&mut self) {
        if self.is_running() {
            self.end(RowRun::Failed("Download failed unexpectedly".to_owned()));
        }
    }

    fn end(&mut self, run: RowRun) {
        self.run = run;
        self.phase = None;
        self.detail.clear();
    }
}

/// Such as "77.0 MB of 124 MB, 9 seconds left", without what is not known.
fn detail_of(progress: &Progress) -> String {
    let bytes = |value: u64| format_bytes(Some(value as f64));
    let Some(done) = progress.downloaded_bytes.map(bytes) else {
        return String::new();
    };
    let amount = match progress.total_bytes {
        Some(total) => format!("{done} of {}", bytes(total)),
        None => done,
    };
    match progress.eta_seconds.and_then(time_left) {
        Some(left) => format!("{amount}, {left}"),
        None => amount,
    }
}

fn time_left(seconds: f64) -> Option<String> {
    if !seconds.is_finite() || seconds < 0.0 {
        return None;
    }
    let seconds = seconds.ceil() as u64;
    let (count, unit) = match seconds {
        0..60 => (seconds, "second"),
        60..3600 => (seconds.div_ceil(60), "minute"),
        _ => (seconds.div_ceil(3600), "hour"),
    };
    let ending = if count == 1 { "" } else { "s" };
    Some(format!("{count} {unit}{ending} left"))
}

#[cfg(test)]
mod tests;
