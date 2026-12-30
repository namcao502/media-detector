//! Drives the whole window: the link box, the settings and yt-dlp's state.

mod support;

use media_app::Backend;
use media_core::storage::output_paths;
use media_core::storage::settings::Theme;
use media_core::thumbnail::Thumbnail;
use support::*;
use tokio::sync::watch;

/// Finds a video titled like its link.
fn echo() -> media_app::Detect {
    Box::new(|url, _| Box::pin(async move { video(&url) }))
}

#[test]
fn detect_is_disabled_until_dependencies_are_ready() {
    let (backend, answer) = held_probe(backend());
    let mut window = Window::open(backend);
    window.see("Checking dependencies...");
    assert!(!window.is_enabled("YouTube link") && !window.is_enabled("Paste"));
    answer.send(Some(ytdlp(true))).expect("probe waits");
    window.wait_until("both are enabled", |window| {
        window.is_enabled("YouTube link") && window.is_enabled("Paste")
    });
    assert!(!window.shows("Recheck"), "no card when all is well");
    window.click("Settings");
    assert!(window.shows("Ready"), "the settings say so");
}

#[test]
fn a_missing_ytdlp_shows_its_card_on_the_first_page() {
    let mut window = Window::open(probe_in_turn(backend(), [false, false]));
    window.see("1 problem");
    assert!(!window.is_enabled("YouTube link") && !window.is_enabled("Paste"));
    assert!(window.is_enabled("Install"), "the open card offers Install");
}

#[test]
fn playlist_only_failure_shows_the_error_banner() {
    let detect: media_app::Detect =
        Box::new(|_, _| Box::pin(async { failure("Playlist is private") }));
    let mut window = Window::ready(Backend {
        detect,
        ..backend()
    });
    window.detect("https://www.youtube.com/playlist?list=x");
    window.see("Playlist is private");
    window.click("Dismiss");
    assert!(!window.shows("Playlist is private") && !window.shows("Dismiss"));
}

#[test]
fn detected_video_shows_its_title() {
    let (release, held) = watch::channel(false);
    let detect: media_app::Detect = Box::new(move |url, _| {
        let mut held = held.clone();
        Box::pin(async move {
            if url == "slow" {
                let _ = held.wait_for(|released| *released).await;
                return video("Second title");
            }
            media_core::services::Detection {
                error: Some("Partly failed".to_owned()),
                ..video("First title")
            }
        })
    });
    let mut window = Window::ready(Backend {
        detect,
        ..backend()
    });
    window.detect("first");
    window.see("First title - Some channel");
    assert!(window.shows("Some channel") && window.shows("Partly failed"));

    window.detect("slow");
    window.see("Reading the link...");
    assert!(!window.shows("First title - Some channel") && !window.shows("Partly failed"));
    assert!(!window.is_enabled("Detect") && !window.is_enabled("Paste"));
    release.send(true).expect("detect waits");
    window.see("Second title - Some channel");
}

#[test]
fn a_link_can_be_typed_at_once() {
    let mut window = Window::ready(Backend {
        detect: echo(),
        ..backend()
    });
    window.settle();
    let text = eframe::egui::Event::Text("typed".to_owned());
    window.harness.event(text);
    window.harness.run_steps(2);
    window.harness.key_press(eframe::egui::Key::Enter);
    window.see("typed - Some channel");
}

#[test]
fn enter_in_the_link_box_detects() {
    let mut window = Window::ready(Backend {
        detect: echo(),
        ..backend()
    });
    window.click("YouTube link");
    window.element("YouTube link").type_text("typed");
    window.harness.run_steps(2);
    window.harness.key_press(eframe::egui::Key::Enter);
    window.see("typed - Some channel");
}

#[test]
fn paste_reads_the_link_and_detects_it() {
    let copied = std::sync::Arc::new(std::sync::Mutex::new(None::<String>));
    let clipboard = copied.clone();
    let mut window = Window::ready(Backend {
        detect: echo(),
        clipboard: Box::new(move || clipboard.lock().expect("clipboard").clone()),
        ..backend()
    });
    window.click("Paste");
    assert!(
        !window.shows("Reading the link..."),
        "an empty one does nothing"
    );

    *copied.lock().expect("clipboard") = Some(" copied\r\n".to_owned());
    window.click("Paste");
    window.see("copied - Some channel");
    let value = window.element("YouTube link").value();
    assert_eq!(value.as_deref(), Some("copied"), "the link is in the box");

    assert!(!window.shows("Detect"), "nothing new to detect");
    window.click("Paste");
    window.settle();
    assert!(
        window.shows("copied - Some channel"),
        "the same link stays as it is"
    );
    window.detect("typed");
    window.see("typed - Some channel");
    window.click("Paste");
    window.see("copied - Some channel");
}

#[test]
fn the_link_box_has_a_menu_for_the_clipboard() {
    use eframe::egui::ViewportCommand;
    let mut window = Window::ready(backend());
    window.type_into("YouTube link", "some link");
    window.element("YouTube link").click_secondary();
    window.harness.run_steps(3);
    window.click("Select all");
    window.element("YouTube link").click_secondary();
    window.harness.run_steps(3);
    window.element("Copy").click();
    let mut is_asked = false;
    for _ in 0..4 {
        window.harness.step();
        let viewports = &window.harness.output().viewport_output;
        let mut commands = viewports.values().flat_map(|output| &output.commands);
        is_asked |= commands.any(|command| *command == ViewportCommand::RequestCopy);
    }
    assert!(is_asked, "the window is asked to copy");
    window.harness.event(eframe::egui::Event::Copy);
    window.harness.step();
    let mut commands = window.harness.output().platform_output.commands.iter();
    let copied = eframe::egui::OutputCommand::CopyText("some link".to_owned());
    assert!(
        commands.any(|command| *command == copied),
        "the selection survives the menu"
    );
}

#[test]
fn thumbnail_shows_and_a_late_one_is_dropped() {
    let detect: media_app::Detect = Box::new(|url, _| {
        Box::pin(async move {
            let mut found = video(&url);
            if let Some(media) = found.media.as_mut() {
                media.thumbnail = url;
            }
            found
        })
    });
    let (release, held) = watch::channel(false);
    let thumbnail: media_app::FetchThumbnail = Box::new(move |url| {
        let mut held = held.clone();
        Box::pin(async move {
            if url == "none" {
                return None;
            }
            let width = if url == "late" { 2 } else { 1 };
            if url == "late" {
                let _ = held.wait_for(|released| *released).await;
            }
            Some(Thumbnail {
                width,
                height: 1,
                rgba: vec![0; width as usize * 4],
            })
        })
    });
    let mut window = Window::ready(Backend {
        detect,
        thumbnail,
        ..backend()
    });
    let size = |window: &Window| window.harness.state().picture_size();
    window.detect("late");
    window.see("late - Some channel");
    assert_eq!(size(&window), None, "no picture yet");
    window.detect("quick");
    window.wait_until("the picture shows", |window| size(window) == Some([1, 1]));
    release.send(true).expect("the late one waits");
    window.settle();
    assert_eq!(size(&window), Some([1, 1]), "the late picture is dropped");
    window.detect("none");
    window.see("none - Some channel");
    assert_eq!(size(&window), None, "the old picture is gone");
}

#[test]
fn picked_theme_persists() {
    let mut window = Window::ready(backend());
    assert!(!window.is_dark(), "the test starts light");
    window.click("Settings");
    window.click("Dark");
    assert!(window.is_dark());
    assert_eq!(window.saved().theme, Theme::Dark);
    window.click("Light");
    assert!(!window.is_dark());
    assert_eq!(window.saved().theme, Theme::Light);
    window.click("System");
    assert_eq!(window.saved().theme, Theme::System);
    window.click("Back");
    assert!(window.shows("YouTube link"), "the main page is back");
}

#[test]
fn output_dir_persists_and_default_is_stored_as_none() {
    let mut window = Window::ready(backend());
    let chosen = window.settings_path.with_file_name("downloads");
    window.harness.state_mut().choose_output_dir(&chosen);
    let text = chosen.display().to_string();
    assert_eq!(window.saved().output_dir.as_deref(), Some(text.as_str()));
    window.see(&text);
    window.click("Settings");
    window.click("Reset");
    assert!(window.saved().output_dir.is_none(), "Reset stores none");
    let state = window.harness.state_mut();
    state.choose_output_dir(&chosen);
    state.choose_output_dir(&output_paths::default_dir());
    assert!(
        window.saved().output_dir.is_none(),
        "the default stores none"
    );
}

#[test]
fn resting_the_mouse_explains_buttons_and_cut_texts() {
    let mut window = Window::ready(backend());
    let folder = window.settings_path.with_file_name("long ".repeat(30));
    window.harness.state_mut().choose_output_dir(&folder);
    let path = folder.display().to_string();
    window.see(&path);
    assert_eq!(window.hover(&path, &path), [1, 2], "the whole path");
    assert_eq!(window.hover("Settings", "Settings"), [1, 2]);
    window.click("Settings");
    let about = "Rewrite the title/artist tag on an already-downloaded file";
    assert_eq!(window.hover("Fix metadata", about), [0, 1]);
}

#[test]
fn install_streams_its_log_then_rechecks() {
    let act: media_app::Act = Box::new(|_, lines, _| {
        Box::pin(async move {
            for line in ["Downloading...", "Done."] {
                let _ = lines.send(line.to_owned());
            }
            true
        })
    });
    let backend = Backend { act, ..backend() };
    let mut window = Window::open(probe_in_turn(backend, [false, true]));
    window.wait_until("Install is offered", |window| window.is_enabled("Install"));
    window.click("Install");
    window.wait_ready();
    assert!(!window.shows("Recheck"), "the problem card is gone");
    window.click("Settings");
    assert!(window.shows("Ready"), "the recheck found it");
    assert!(window.shows("Downloading...") && window.shows("Done."));
    window.wait_until("no longer busy", |window| window.is_enabled("Recheck"));
}

#[test]
fn dependency_details_open_and_close() {
    let mut window = Window::ready(backend());
    window.click("Settings");
    assert!(!window.shows("yt-dlp"), "closed when all is well");
    window.click("Show dependency details");
    assert!(window.shows("yt-dlp"));
    window.click("Show dependency details");
    assert!(!window.shows("yt-dlp"));
}

#[test]
fn panicking_detect_gives_an_error_and_frees_the_button() {
    let detect: media_app::Detect =
        Box::new(|_, _| Box::pin(async { panic!("expected by the test") }));
    let mut window = Window::ready(Backend {
        detect,
        ..backend()
    });
    window.detect("anything");
    window.see("Detection failed unexpectedly");
    assert!(window.is_enabled("Detect"), "Detect usable again");
}
