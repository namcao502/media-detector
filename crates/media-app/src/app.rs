//! The window: everything it knows, and what its pages can ask for.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use eframe::egui::{self, ColorImage, Context, Key, TextureOptions, Ui};
use eframe::{CreationContext, Frame};
use media_core::log;
use media_core::services::Detection;
use media_core::storage::output_paths::{self, open_in_explorer};
use media_core::storage::settings::{AppSettings, Theme};
use media_core::thumbnail::Thumbnail;

use crate::backend::{
    Act, Backend, Detect, Download, DownloadPlaylist, FetchThumbnail, ReadClipboard,
};
use crate::metadata_fix::{EXTENSIONS, MetadataFix};
use crate::playlist::PlaylistSession;
use crate::runtime::Runtime;
use crate::settings_store::SettingsStore;
use crate::status::Status;
use crate::ui::text_box::TextBox;
use crate::ui::{about_page, main_page, metadata_page, settings_page, theme};
use crate::video::VideoSession;

/// How often the "no update for" text is brought up to date.
const TICK: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Main,
    Settings,
    Metadata,
    About,
}

/// What a file dialog was opened for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    OutputDir,
    MetadataFile,
    MetadataFolder,
}

pub struct App {
    ctx: Context,
    pub(crate) runtime: Rc<Runtime<App>>,
    pub(crate) settings: SettingsStore,
    pub(crate) act: Act,
    detect: Detect,
    fetch_thumbnail: FetchThumbnail,
    pub(crate) start_download: Download,
    pub(crate) start_playlist: DownloadPlaylist,
    clipboard: ReadClipboard,

    pub(crate) page: Page,
    pub(crate) status: Status,
    pub(crate) url: String,
    /// The link the results on show belong to.
    detected_url: String,
    pub(crate) is_detecting: bool,
    pub(crate) error: String,
    pub(crate) video: Option<VideoSession>,
    pub(crate) playlist: Option<PlaylistSession>,
    /// Which of the two shows for a link that is both.
    pub(crate) shows_playlist: bool,
    sessions: u64,
    pub(crate) output_dir: String,
    pub(crate) open_error: String,
    pub(crate) metadata: MetadataFix,
    pub(crate) link_error: String,
    pub(crate) pick: Option<Pick>,
}

impl App {
    /// The dependency check starts at once.
    pub fn new(
        creation: &CreationContext<'_>,
        runtime: Rc<Runtime<App>>,
        settings: SettingsStore,
        backend: Backend,
    ) -> Self {
        let ctx = creation.egui_ctx.clone();
        theme::install(&ctx);
        theme::pick(&ctx, settings.get().theme);
        let window = ctx.clone();
        runtime.wake_with(move || window.request_repaint());
        let mut app = Self {
            ctx,
            runtime,
            settings,
            act: backend.act,
            detect: backend.detect,
            fetch_thumbnail: backend.thumbnail,
            start_download: backend.download,
            start_playlist: backend.playlist,
            clipboard: backend.clipboard,
            page: Page::Main,
            status: Status::new(backend.probe),
            url: String::new(),
            detected_url: String::new(),
            is_detecting: false,
            error: String::new(),
            video: None,
            playlist: None,
            shows_playlist: false,
            sessions: 0,
            output_dir: String::new(),
            open_error: String::new(),
            metadata: MetadataFix::default(),
            link_error: String::new(),
            pick: None,
        };
        app.show_output_dir();
        app.check_dependencies(false);
        app
    }

    pub(crate) fn has_result(&self) -> bool {
        self.video.is_some() || self.playlist.is_some()
    }

    /// Nothing to show yet: the link box sits in the middle.
    pub(crate) fn is_idle(&self) -> bool {
        !self.has_result()
            && !self.is_detecting
            && self.error.is_empty()
            && !self.status.has_problem()
    }

    /// There is no new link to read, so the button brings one in.
    pub(crate) fn pastes(&self) -> bool {
        self.url.is_empty() || (self.has_result() && self.url == self.detected_url)
    }

    /// Paste reads the copied link right away. An empty clipboard, or the same link
    /// again, changes nothing.
    pub(crate) fn paste_or_detect(&mut self) {
        if self.pastes() {
            let copied = (self.clipboard)().unwrap_or_default();
            if copied.trim().is_empty() {
                return;
            }
            // A text box holds one line.
            self.url = copied.trim().replace(['\r', '\n'], " ");
        }
        if !self.pastes() {
            self.detect();
        }
    }

    pub(crate) fn detect(&mut self) {
        if !self.status.is_ready || self.is_detecting {
            return;
        }
        self.is_detecting = true;
        self.error.clear();
        self.video = None;
        self.playlist = None;
        // Kept with the results: the box may be edited before Download is clicked.
        let url = self.url.clone();
        self.detected_url.clone_from(&url);
        let work = (self.detect)(url.clone(), self.runtime.cancel_token());
        self.runtime
            .run(work, move |app, found| app.show(&url, found));
    }

    fn show(&mut self, url: &str, found: Option<Detection>) {
        self.is_detecting = false;
        let Some(found) = found else {
            self.error = "Detection failed unexpectedly".to_owned();
            return;
        };
        self.error = found.error.unwrap_or_default();
        self.shows_playlist = false;
        self.sessions += 1;
        let (id, clean) = (self.sessions, self.settings.get().clean_names);
        let playlist = found.playlist.as_ref();
        self.playlist = playlist.map(|list| PlaylistSession::new(id, url, list, clean));
        if let Some(media) = found.media {
            self.video = Some(VideoSession::new(id, url, &media, clean));
            self.load_picture(id, media.thumbnail);
        }
    }

    // Shown once it is there; the download does not wait for it.
    fn load_picture(&self, id: u64, url: String) {
        let work = (self.fetch_thumbnail)(url);
        self.runtime.run(work, move |app, fetched| {
            if let Some(picture) = fetched.flatten() {
                app.show_picture(id, &picture);
            }
        });
    }

    fn show_picture(&mut self, id: u64, picture: &Thumbnail) {
        let Some(video) = self.video.as_mut().filter(|video| video.id() == id) else {
            return;
        };
        let size = [picture.width as usize, picture.height as usize];
        let image = ColorImage::from_rgba_unmultiplied(size, &picture.rgba);
        let texture = self
            .ctx
            .load_texture("thumbnail", image, TextureOptions::LINEAR);
        video.picture = Some(texture);
    }

    /// The size of the thumbnail on show.
    pub fn picture_size(&self) -> Option<[usize; 2]> {
        let picture = self.video.as_ref()?.picture.as_ref();
        picture.map(eframe::egui::TextureHandle::resolution)
    }

    pub(crate) fn pick_theme(&mut self, theme: Theme) {
        theme::pick(&self.ctx, theme);
        self.settings
            .update(|settings| AppSettings { theme, ..settings });
    }

    pub(crate) fn set_clean_names(&mut self, clean_names: bool) {
        self.settings.update(|settings| AppSettings {
            clean_names,
            ..settings
        });
        if let Some(video) = &mut self.video {
            video.change_name(|name| name.set_clean(clean_names));
        }
        if let Some(playlist) = &mut self.playlist {
            playlist.panel.set_clean(clean_names);
        }
    }

    pub(crate) fn pick_concurrency(&mut self, playlist_concurrency: u32) {
        self.settings.update(|settings| AppSettings {
            playlist_concurrency,
            ..settings
        });
    }

    fn resolved_output_dir(&self) -> PathBuf {
        output_paths::resolve(self.settings.get().output_dir.as_deref())
    }

    fn show_output_dir(&mut self) {
        self.output_dir = self.resolved_output_dir().display().to_string();
        self.open_error.clear();
    }

    /// What Browse does with the folder it was given.
    // The default is stored as none, so it follows the user's Documents folder.
    pub fn choose_output_dir(&mut self, dir: &Path) {
        let output_dir =
            (dir != output_paths::default_dir()).then(|| dir.to_string_lossy().into_owned());
        self.settings.update(|settings| AppSettings {
            output_dir,
            ..settings
        });
        self.show_output_dir();
    }

    pub(crate) fn open_output_dir(&mut self) {
        let custom = self.settings.get().output_dir.clone();
        // Created first: before the first download the default folder does not exist.
        let opened = output_paths::ensure_created(custom.as_deref())
            .map_err(|error| format!("Could not create the folder: {error}"))
            .and_then(|dir| open_in_explorer(&dir));
        self.open_error = opened.err().unwrap_or_default();
    }

    /// Starts empty, unless a file or folder is still being worked on.
    pub(crate) fn open_metadata(&mut self) {
        if !self.metadata.is_busy {
            self.metadata = MetadataFix::default();
        }
        self.page = Page::Metadata;
    }

    pub(crate) fn open_about(&mut self) {
        self.link_error.clear();
        self.page = Page::About;
    }

    pub(crate) fn go_back(&mut self) {
        self.page = match self.page {
            Page::Metadata | Page::About => Page::Settings,
            Page::Settings | Page::Main => Page::Main,
        };
    }

    // The dialogs run on their own thread and hold this window until they close.
    fn open_picker(&self, pick: Pick, frame: &Frame) {
        let dialog = rfd::AsyncFileDialog::new().set_parent(frame);
        match pick {
            Pick::OutputDir => {
                let dialog = dialog.set_directory(self.resolved_output_dir());
                self.when_picked(dialog.pick_folder(), Self::choose_output_dir);
            }
            Pick::MetadataFile => {
                let dialog = dialog
                    .add_filter("Audio/Video files", &EXTENSIONS)
                    .add_filter("All files", &["*"]);
                self.when_picked(dialog.pick_file(), Self::choose_metadata_file);
            }
            Pick::MetadataFolder => {
                let dialog = dialog.set_title("Choose the folder to repair");
                self.when_picked(dialog.pick_folder(), Self::choose_metadata_folder);
            }
        }
    }

    fn when_picked(
        &self,
        picked: impl Future<Output = Option<rfd::FileHandle>> + Send + 'static,
        chosen: fn(&mut Self, &Path),
    ) {
        let picked = async move { picked.await.map(|handle| handle.path().to_owned()) };
        self.runtime.run(picked, move |app, path| match path {
            Some(Some(path)) => chosen(app, &path),
            Some(None) => {}
            None => log::error("ui", "the file dialog failed"),
        });
    }

    fn tick(&mut self) {
        let now = Instant::now();
        let mut is_running = false;
        if let Some(video) = &mut self.video {
            video.tick(now);
            is_running |= video.is_running();
        }
        if let Some(playlist) = &mut self.playlist {
            playlist.panel.tick(now);
            is_running |= playlist.panel.is_running();
        }
        if is_running {
            self.ctx.request_repaint_after(TICK);
        }
    }

    /// So that a link can be typed or pasted as soon as it can be read.
    pub(crate) fn focus_link(&self) {
        if self.page == Page::Main {
            let id = TextBox::id("YouTube link");
            self.ctx.memory_mut(|memory| memory.request_focus(id));
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, _ctx: &Context, _frame: &mut Frame) {
        for update in self.runtime.updates() {
            update(self);
        }
        self.tick();
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame) {
        // Asked first: a menu or text box takes the key while it is drawn.
        let is_escaped =
            !egui::Popup::is_any_open(ui.ctx()) && ui.input(|input| input.key_pressed(Key::Escape));
        let page = self.page;
        match page {
            Page::Main => main_page::show(ui, self),
            Page::Settings => settings_page::show(ui, self),
            Page::Metadata => metadata_page::show(ui, self),
            Page::About => about_page::show(ui, self),
        }
        if is_escaped {
            self.go_back();
        }
        if self.page != page {
            // Drawn right away, or a click would seem to do nothing.
            ui.ctx().request_repaint();
        }
        if let Some(pick) = self.pick.take() {
            self.open_picker(pick, frame);
        }
    }
}
