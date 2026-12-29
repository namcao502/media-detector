//! The detected video: its formats, its file name, and the downloads of it.

use std::path::Path;
use std::time::Instant;

use eframe::egui::TextureHandle;
use media_core::model::{DownloadLine, MediaInfo, NameSource};
use media_core::services::DownloadRequest;
use media_core::storage::output_paths::open_in_explorer;
use tokio_util::sync::CancellationToken;

use crate::app::App;
use crate::state::file_name::FileName;
use crate::state::format_row::{FormatChoice, FormatRow, audio_choices, video_choices};
use crate::state::quick_picks::{QuickPicks, audio_picks, video_picks};

pub struct Slot {
    pub row: FormatRow,
    /// Tells the row apart in the button labels.
    pub name: String,
    cancel: CancellationToken,
    /// Counts the starts, so a finished run cannot touch the retry after it.
    run: u32,
}

pub struct Tab {
    pub picks: QuickPicks,
    pub slots: Vec<Slot>,
}

impl Tab {
    fn new(choices: Vec<FormatChoice>, picks: QuickPicks) -> Self {
        let names = row_names(&choices);
        let slots = choices.into_iter().zip(names).map(|(choice, name)| Slot {
            row: FormatRow::new(choice),
            name,
            cancel: CancellationToken::new(),
            run: 0,
        });
        Self {
            picks,
            slots: slots.collect(),
        }
    }

    /// The row the one big button stands for.
    pub fn picked_row(&self) -> Option<usize> {
        let picked = self.picks.options.get(self.picks.selected);
        picked.map(|option| option.row)
    }

    fn tick(&mut self, now: Instant) {
        for slot in &mut self.slots {
            slot.row.tick(now);
        }
    }

    fn is_running(&self) -> bool {
        self.slots.iter().any(|slot| slot.row.is_running())
    }
}

/// Where a format is: which list, and which row of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct At {
    pub is_audio: bool,
    pub index: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoAction {
    Download(At),
    Cancel(At),
    OpenFolder(At),
}

pub struct VideoSession {
    /// Tells it from the video before it, whose downloads may still report.
    id: u64,
    url: String,
    pub title: String,
    pub channel: String,
    pub picture: Option<TextureHandle>,
    pub file_name: FileName,
    pub draft: String,
    /// Kept, because building it runs regexes.
    pub shown_name: String,
    pub is_audio: bool,
    pub shows_all: bool,
    pub video: Tab,
    pub audio: Tab,
}

impl VideoSession {
    pub fn new(id: u64, url: &str, media: &MediaInfo, clean: bool) -> Self {
        let source = NameSource {
            title: media.title.clone(),
            track: media.track.clone(),
            artist: media.artist.clone(),
            uploader: Some(media.channel.clone()),
            channel: None,
        };
        let file_name = FileName::new(source, clean);
        let (videos, sounds) = (video_choices(media), audio_choices(media));
        let (video_options, audio_options) = (video_picks(&videos), audio_picks(&sounds));
        Self {
            id,
            url: url.to_owned(),
            title: media.title.clone(),
            channel: media.channel.clone(),
            picture: None,
            shown_name: file_name.shown(),
            file_name,
            draft: String::new(),
            // Straight to music when there is nothing else.
            is_audio: video_options.options.is_empty() && !audio_options.options.is_empty(),
            shows_all: false,
            video: Tab::new(videos, video_options),
            audio: Tab::new(sounds, audio_options),
        }
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    /// The list on show.
    pub fn tab(&self) -> &Tab {
        if self.is_audio {
            &self.audio
        } else {
            &self.video
        }
    }

    pub fn tab_mut(&mut self) -> &mut Tab {
        if self.is_audio {
            &mut self.audio
        } else {
            &mut self.video
        }
    }

    pub fn change_name(&mut self, change: impl FnOnce(&mut FileName)) {
        change(&mut self.file_name);
        self.shown_name = self.file_name.shown();
    }

    pub fn tick(&mut self, now: Instant) {
        self.video.tick(now);
        self.audio.tick(now);
    }

    pub fn is_running(&self) -> bool {
        self.video.is_running() || self.audio.is_running()
    }

    fn slot_mut(&mut self, at: At) -> Option<&mut Slot> {
        let tab = if at.is_audio {
            &mut self.audio
        } else {
            &mut self.video
        };
        tab.slots.get_mut(at.index)
    }
}

// Two codecs can share a size and container; the button labels must still differ.
fn row_names(choices: &[FormatChoice]) -> Vec<String> {
    let plain: Vec<String> = choices
        .iter()
        .map(|choice| format!("{} {}", choice.badge, choice.ext))
        .collect();
    let numbered = plain.iter().enumerate().map(|(position, name)| {
        let same = plain[..position].iter().filter(|other| *other == name);
        match same.count() {
            0 => name.clone(),
            earlier => format!("{name} ({})", earlier + 1),
        }
    });
    numbered.collect()
}

impl App {
    pub(crate) fn run_video_action(&mut self, action: VideoAction) {
        match action {
            VideoAction::Download(at) => self.download(at),
            VideoAction::Cancel(at) => {
                if let Some(slot) = self.video.as_mut().and_then(|video| video.slot_mut(at)) {
                    slot.cancel.cancel();
                }
            }
            VideoAction::OpenFolder(at) => self.open_saved_folder(at),
        }
    }

    fn download(&mut self, at: At) {
        let cancel = self.runtime.cancel_token();
        let settings = self.settings.get();
        let Some(video) = self.video.as_mut() else {
            return;
        };
        let (id, url) = (video.id, video.url.clone());
        let source = video.file_name.source().clone();
        let custom_name = video.file_name.custom().map(str::to_owned);
        let Some(slot) = video.slot_mut(at).filter(|slot| slot.row.can_start()) else {
            return;
        };
        slot.row.start(Instant::now());
        slot.cancel = cancel.clone();
        slot.run += 1;
        let run = slot.run;
        let request = DownloadRequest {
            url,
            target: slot.row.choice().target.clone(),
            source,
            output_dir: settings.output_dir.clone(),
            clean_names: settings.clean_names,
            custom_name,
        };
        self.runtime.stream(
            |lines| (self.start_download)(request, lines, cancel),
            move |app, lines: Vec<DownloadLine>| {
                let now = Instant::now();
                app.change_row(id, at, run, |row| {
                    lines.iter().for_each(|line| row.apply(line, now));
                });
            },
            move |app, _: Option<()>| {
                app.change_row(id, at, run, FormatRow::finish_without_result);
            },
        );
    }

    fn change_row(&mut self, id: u64, at: At, run: u32, change: impl FnOnce(&mut FormatRow)) {
        let video = self.video.as_mut().filter(|video| video.id == id);
        let slot = video.and_then(|video| video.slot_mut(at));
        if let Some(slot) = slot.filter(|slot| slot.run == run) {
            change(&mut slot.row);
        }
    }

    fn open_saved_folder(&mut self, at: At) {
        let Some(slot) = self.video.as_mut().and_then(|video| video.slot_mut(at)) else {
            return;
        };
        if let Some(folder) = slot.row.saved_folder() {
            let opened = open_in_explorer(Path::new(&folder));
            slot.row.open_error = opened.err().unwrap_or_default();
        }
    }
}
