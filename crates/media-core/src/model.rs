use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NameSource {
    pub title: String,
    pub track: Option<String>,
    pub artist: Option<String>,
    pub uploader: Option<String>,
    pub channel: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameParts {
    pub title: String,
    pub artist: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShowParts {
    pub track: String,
    pub cast: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoFormat {
    pub format_id: String,
    pub ext: String,
    pub width: u32,
    pub height: u32,
    pub fps: Option<f64>,
    pub vcodec: String,
    pub filesize: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioFormat {
    pub format_id: String,
    pub ext: String,
    pub abr: Option<f64>,
    pub acodec: String,
    pub filesize: Option<u64>,
    pub channels: Option<u32>,
}

/// Declaration order is the order a download moves through, so phases compare.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DownloadPhase {
    Extracting,
    Downloading,
    Merging,
    Converting,
    Finishing,
}

impl DownloadPhase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Extracting => "Reading video page",
            Self::Downloading => "Downloading",
            Self::Merging => "Merging video and audio",
            Self::Converting => "Converting to MP3",
            Self::Finishing => "Finishing up",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Progress {
    pub percent: f64,
    pub downloaded_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub speed_bytes_per_sec: Option<f64>,
    pub eta_seconds: Option<f64>,
    pub fragment_index: Option<u32>,
    pub fragment_count: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StageEvent {
    Progress(Progress),
    Phase(DownloadPhase),
}

#[derive(Debug, Clone, PartialEq)]
pub enum DownloadLine {
    Stage(StageEvent),
    /// YouTube refused; this attempt, 1-based like the total, starts after a short wait.
    Retry {
        attempt: u32,
        attempts: u32,
    },
    Done {
        saved_path: PathBuf,
    },
    Error(String),
    Cancelled,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlaylistLine {
    Item {
        index: usize,
        total: usize,
    },
    Track {
        index: usize,
        event: StageEvent,
    },
    TrackDone {
        index: usize,
        saved_path: PathBuf,
    },
    TrackRetry {
        index: usize,
        attempt: u32,
        phase: u32,
    },
    TrackSkipped {
        index: usize,
    },
    TrackError {
        index: usize,
        title: String,
    },
    BatchDone(BatchSummary),
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchSummary {
    pub folder: PathBuf,
    pub downloaded: usize,
    pub total: usize,
    pub failed: usize,
    pub is_cancelled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioTarget {
    M4a,
    Mp3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoQuality {
    Q1080,
    Q720,
    Best,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistTarget {
    Audio(AudioTarget),
    Video(VideoQuality),
}

#[derive(Debug, Clone, PartialEq)]
pub struct MediaInfo {
    pub title: String,
    pub channel: String,
    pub duration: f64,
    pub thumbnail: String,
    pub view_count: Option<u64>,
    pub artist: Option<String>,
    pub track: Option<String>,
    pub video_formats: Vec<VideoFormat>,
    pub audio_formats: Vec<AudioFormat>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistTrack {
    /// 1-based position among the downloadable entries.
    pub index: usize,
    pub title: String,
    pub author: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistInfo {
    pub title: String,
    pub count: usize,
    pub tracks: Vec<PlaylistTrack>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistEntry {
    pub id: String,
    pub title: String,
    pub author: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistDump {
    pub title: String,
    pub entries: Vec<PlaylistEntry>,
}
