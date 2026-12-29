//! The detected playlist and the download of it.

use std::time::Instant;

use media_core::model::{PlaylistInfo, PlaylistLine};
use media_core::services::PlaylistDownloadRequest;
use media_core::storage::output_paths::open_in_explorer;
use tokio_util::sync::CancellationToken;

use crate::app::App;
use crate::state::playlist_panel::{PlaylistPanel, nearest_concurrency};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistAction {
    Download,
    Cancel,
    OpenFolder,
    StartAgain,
}

pub struct PlaylistSession {
    /// Tells it from the playlist before it, whose download may still report.
    id: u64,
    url: String,
    pub panel: PlaylistPanel,
    cancel: CancellationToken,
}

impl PlaylistSession {
    pub fn new(id: u64, url: &str, info: &PlaylistInfo, clean: bool) -> Self {
        Self {
            id,
            url: url.to_owned(),
            panel: PlaylistPanel::new(info, clean),
            cancel: CancellationToken::new(),
        }
    }
}

impl App {
    pub(crate) fn run_playlist_action(&mut self, action: PlaylistAction) {
        let Some(playlist) = self.playlist.as_mut() else {
            return;
        };
        match action {
            PlaylistAction::Download => self.download_playlist(),
            PlaylistAction::Cancel => playlist.cancel.cancel(),
            PlaylistAction::StartAgain => playlist.panel.start_again(),
            PlaylistAction::OpenFolder => {
                if let Some(folder) = playlist.panel.folder() {
                    let opened = open_in_explorer(folder);
                    playlist.panel.open_error = opened.err().unwrap_or_default();
                }
            }
        }
    }

    fn download_playlist(&mut self) {
        let cancel = self.runtime.cancel_token();
        let settings = self.settings.get();
        let shown = self.playlist.as_mut();
        let Some(playlist) = shown.filter(|playlist| playlist.panel.shows_setup()) else {
            return;
        };
        let request = PlaylistDownloadRequest {
            url: playlist.url.clone(),
            target: playlist.panel.picker.target(),
            output_dir: settings.output_dir.clone(),
            clean_names: settings.clean_names,
            concurrency: nearest_concurrency(settings.playlist_concurrency),
        };
        playlist.cancel = cancel.clone();
        playlist.panel.start(Instant::now());
        let id = playlist.id;
        let work_cancel = cancel.clone();
        self.runtime.stream(
            |lines| (self.start_playlist)(request, lines, work_cancel),
            move |app, lines: Vec<PlaylistLine>| {
                let now = Instant::now();
                app.change_panel(id, |panel| {
                    lines.iter().for_each(|line| panel.apply(line, now));
                });
            },
            move |app, done: Option<()>| {
                app.change_panel(id, |panel| match done {
                    Some(()) => panel.finish(),
                    None => panel.finish_without_summary(cancel.is_cancelled()),
                });
            },
        );
    }

    fn change_panel(&mut self, id: u64, change: impl FnOnce(&mut PlaylistPanel)) {
        let shown = self.playlist.as_mut();
        if let Some(playlist) = shown.filter(|playlist| playlist.id == id) {
            change(&mut playlist.panel);
        }
    }
}
