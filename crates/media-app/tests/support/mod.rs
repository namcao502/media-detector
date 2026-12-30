//! The app over fake functions and a temp settings file, drawn without a window.

// Each test binary uses its own part of these.
#![allow(dead_code)]

pub mod scripted;

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use eframe::egui::{Role, Theme};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, Node};
use egui_system_font_provider::SystemFontProvider;
use media_app::{App, Backend, Runtime, SettingsStore};
use media_core::model::MediaInfo;
use media_core::services::Detection;
use media_core::storage::settings::AppSettings;
use media_core::tools::probe::{UpdateStatus, YtdlpState};
use tokio::sync::watch;

const WAIT_LIMIT: Duration = Duration::from_secs(5);
/// As the real window opens.
const SIZE: [f32; 2] = [640.0, 660.0];

pub fn ytdlp(found: bool) -> YtdlpState {
    YtdlpState {
        found,
        version: found.then(|| "2026.01.02".to_owned()),
        update_status: if found {
            UpdateStatus::UpToDate
        } else {
            UpdateStatus::Skipped
        },
        path: None,
    }
}

pub fn video(title: &str) -> Detection {
    Detection {
        media: Some(MediaInfo {
            title: title.to_owned(),
            channel: "Some channel".to_owned(),
            duration: 1.0,
            thumbnail: String::new(),
            view_count: None,
            artist: None,
            track: None,
            video_formats: Vec::new(),
            audio_formats: Vec::new(),
        }),
        ..Detection::default()
    }
}

pub fn failure(error: &str) -> Detection {
    Detection {
        error: Some(error.to_owned()),
        ..Detection::default()
    }
}

/// yt-dlp is found, installing does nothing, nothing is copied, and every link fails.
pub fn backend() -> Backend {
    Backend {
        probe: Box::new(|_| Box::pin(async { ytdlp(true) })),
        act: Box::new(|_, _, _| Box::pin(async { true })),
        detect: Box::new(|_, _| Box::pin(async { failure("not scripted") })),
        thumbnail: Box::new(|_| Box::pin(async { None })),
        download: Box::new(|_, _, _| Box::pin(async {})),
        playlist: Box::new(|_, _, _| Box::pin(async {})),
        clipboard: Box::new(|| None),
    }
}

/// Answers with `held` only once something is sent.
pub fn held_probe(backend: Backend) -> (Backend, watch::Sender<Option<YtdlpState>>) {
    let (sender, receiver) = watch::channel(None);
    let probe: media_app::Probe = Box::new(move |_| {
        let mut receiver = receiver.clone();
        Box::pin(async move {
            let state = receiver.wait_for(Option::is_some).await;
            state.ok().and_then(|state| state.clone()).expect("answer")
        })
    });
    (Backend { probe, ..backend }, sender)
}

/// Each probe gets the next of `answers`, then the last one again.
pub fn probe_in_turn(backend: Backend, answers: [bool; 2]) -> Backend {
    let calls = Arc::new(AtomicUsize::new(0));
    Backend {
        probe: Box::new(move |_| {
            let call = calls.fetch_add(1, Ordering::SeqCst).min(1);
            Box::pin(async move { ytdlp(answers[call]) })
        }),
        ..backend
    }
}

pub struct Window {
    pub harness: Harness<'static, App>,
    pub settings_path: PathBuf,
    runtime: Rc<Runtime<App>>,
    _dir: tempfile::TempDir,
}

impl Window {
    pub fn open(backend: Backend) -> Self {
        Self::open_with(backend, AppSettings::default())
    }

    pub fn open_with(backend: Backend, settings: AppSettings) -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let settings_path = dir.path().join("settings.json");
        let settings = SettingsStore::new(settings, settings_path.clone());
        let runtime = Rc::new(Runtime::new().expect("runtime"));
        let owned = runtime.clone();
        let harness = Harness::builder()
            .with_size(SIZE)
            .with_theme(Theme::Light)
            // As eframe does for the real window.
            .with_context_setup(|ctx| {
                ctx.add_font_provider(Arc::new(SystemFontProvider::new()));
            })
            .build_eframe(move |creation| App::new(creation, owned, settings, backend));
        Self {
            harness,
            settings_path,
            runtime,
            _dir: dir,
        }
    }

    /// The same page on a screen with a higher resolution.
    pub fn magnify(&mut self, scale: f32) {
        self.harness.set_pixels_per_point(scale);
        self.harness.step();
        self.harness.set_size(SIZE.into());
        self.harness.step();
    }

    /// yt-dlp is found, so a link can be typed.
    pub fn ready(backend: Backend) -> Self {
        let mut window = Self::open(backend);
        window.wait_ready();
        window
    }

    pub fn wait_ready(&mut self) {
        self.wait_until("ready", |window| window.is_enabled("YouTube link"));
    }

    pub fn saved(&self) -> AppSettings {
        AppSettings::load_from(&self.settings_path)
    }

    /// A control wins over a caption with the same text.
    pub fn find<'a>(&'a self, label: &'a str) -> Option<Node<'a>> {
        self.harness
            .query_all_by_label(label)
            .min_by_key(|node| node.accesskit_node().role() == Role::Label)
    }

    #[track_caller]
    pub fn element<'a>(&'a self, label: &'a str) -> Node<'a> {
        self.find(label)
            .unwrap_or_else(|| panic!("nothing is labelled '{label}'"))
    }

    pub fn shows(&self, label: &str) -> bool {
        self.find(label).is_some()
    }

    pub fn is_enabled(&self, label: &str) -> bool {
        self.find(label)
            .is_some_and(|node| !node.accesskit_node().is_disabled())
    }

    pub fn is_picked(&self, label: &str) -> bool {
        let toggled = self.element(label).accesskit_node().toggled();
        toggled == Some(eframe::egui::accesskit::Toggled::True)
    }

    /// With the mouse, so a covered or clipped button fails the test.
    #[track_caller]
    pub fn click(&mut self, label: &str) {
        self.element(label).click();
        self.harness.run_steps(3);
    }

    /// How many times `label` shows, before and after the mouse rests on `target`.
    #[track_caller]
    pub fn hover(&mut self, target: &str, label: &str) -> [usize; 2] {
        let before = self.harness.query_all_by_label(label).count();
        self.element(target).hover();
        self.harness.run_steps(8);
        [before, self.harness.query_all_by_label(label).count()]
    }

    #[track_caller]
    pub fn type_into(&mut self, label: &str, text: &str) {
        self.element(label).set_text_value_accesskit(text);
        self.harness.run_steps(2);
    }

    #[track_caller]
    pub fn detect(&mut self, url: &str) {
        self.type_into("YouTube link", url);
        self.click("Detect");
    }

    #[track_caller]
    pub fn wait_until(&mut self, what: &str, condition: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !condition(self) {
            assert!(
                start.elapsed() < WAIT_LIMIT,
                "timed out waiting until {what}"
            );
            std::thread::sleep(Duration::from_millis(5));
            self.harness.step();
        }
    }

    #[track_caller]
    pub fn see(&mut self, label: &str) {
        self.wait_until(&format!("'{label}' shows"), |window| window.shows(label));
    }

    /// For asserting that nothing happens: gives queued lines time to arrive.
    pub fn settle(&mut self) {
        let start = Instant::now();
        self.wait_until("settled", |_| start.elapsed() > Duration::from_millis(200));
    }

    /// In the settings: the harness sets its own theme over the one the app starts with.
    pub fn pick_theme(&mut self, theme: media_core::storage::settings::Theme) {
        self.click("Settings");
        self.click(&format!("{theme:?}"));
        self.click("Back");
    }

    pub fn is_dark(&self) -> bool {
        self.harness.ctx.theme() == Theme::Dark
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.runtime.shutdown();
    }
}
