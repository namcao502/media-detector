//! Downloads as they are started, followed and cancelled in the window.

mod support;

use std::path::PathBuf;

use media_app::{Backend, Detect};
use media_core::model::{
    AudioTarget, BatchSummary, DownloadLine, PlaylistLine, PlaylistTarget, Progress, StageEvent,
    VideoQuality,
};
use media_core::services::{Detection, DownloadRequest, DownloadTarget, PlaylistDownloadRequest};
use media_core::storage::settings::AppSettings;
use support::scripted::*;
use support::*;

type Downloads = Script<DownloadRequest, DownloadLine>;
type Playlists = Script<PlaylistDownloadRequest, PlaylistLine>;

const CANCELLED: &str = "Cancelled. Retry continues where it stopped.";
const BIG_BUTTON: &str = "Download (1.5 MB)";
const ALL_FORMATS: &str = "All 3 video formats";
const ALL_TRACKS: &str = "Download all 2 tracks";

/// Answers by the url: "video", "both", or a playlist named after it.
fn detect() -> Detect {
    Box::new(|url, _| {
        Box::pin(async move {
            match url.as_str() {
                "video" => full_video("A video"),
                "both" => Detection {
                    playlist: playlist("Mix", &["First", "Second"]).playlist,
                    ..full_video("A video")
                },
                "B" => playlist("List B", &["Beta one", "Beta two", "Beta three"]),
                _ => playlist("List A", &["Alpha one", "Alpha two"]),
            }
        })
    })
}

fn fakes() -> (Backend, Downloads, Playlists) {
    let (download, downloads) = scripted();
    let (playlist, playlists) = scripted();
    let backend = Backend {
        detect: detect(),
        download,
        playlist,
        ..backend()
    };
    (backend, downloads, playlists)
}

#[track_caller]
fn show(window: &mut Window, url: &str, expected: &str) {
    window.detect(url);
    window.see(expected);
}

#[test]
fn download_uses_settings_as_they_are_at_the_click() {
    let (backend, downloads, _) = fakes();
    let mut window = Window::ready(backend);
    show(&mut window, "video", "A video - Some channel");

    window.click("Settings");
    window.click("Clean names");
    window.click("Back");
    window.click("Edit file name");
    window.type_into("New file name", "My name");
    window.click("Save file name");
    assert!(window.shows("My name"), "the preview shows it");
    let folder = window.settings_path.with_file_name("chosen");
    window.harness.state_mut().choose_output_dir(&folder);
    window.type_into("YouTube link", "other");
    window.click(BIG_BUTTON);

    let request = downloads.next(&mut window).request;
    assert!(request.url == "video", "the detected url");
    assert!(!request.clean_names, "clean names as at the click");
    assert!(
        request.custom_name.as_deref() == Some("My name"),
        "typed name",
    );
    let folder = folder.display().to_string();
    assert!(request.output_dir == Some(folder), "folder");
    let format_id = "137".to_owned();
    assert!(
        request.target
            == DownloadTarget::Video {
                format_id,
                height: 1080,
            },
        "target",
    );
    assert!(!window.saved().clean_names, "the checkbox is saved");
}

#[test]
fn one_button_downloads_what_is_picked() {
    let (backend, downloads, _) = fakes();
    let mut window = Window::ready(backend);
    show(&mut window, "video", "A video - Some channel");
    assert!(window.is_picked("1080p"), "starts on 1080p");
    window.click("720p");
    window.click(BIG_BUTTON);
    let first = downloads.next(&mut window);
    let video = |format_id: &str, height| DownloadTarget::Video {
        format_id: format_id.to_owned(),
        height,
    };
    assert!(first.request.target == video("136", 720), "720p requested");
    assert!(window.shows("720p MP4"), "says what is running");
    assert!(!window.shows("1080p"), "no picking meanwhile");

    window.click("Music");
    window.see("Converted to 192 kbps");
    window.click("Download (~24.0 KB)");
    let second = downloads.next(&mut window);
    assert!(second.request.target == DownloadTarget::Mp3, "MP3 first");
    window.click("Cancel download");
    assert!(second.cancel.is_cancelled(), "music is cancelled");
    assert!(!first.cancel.is_cancelled(), "the video goes on");
    second.send(DownloadLine::Cancelled);
    drop(second);
    window.see(CANCELLED);

    window.click("Video");
    first.send(DownloadLine::Done {
        saved_path: PathBuf::from("C:\\video\\a.mp4"),
    });
    drop(first);
    window.see("Saved to C:\\video");
    assert!(!window.shows(BIG_BUTTON), "no second download");
    window.click("1080p");
    window.see(BIG_BUTTON);
}

#[test]
fn full_list_opens_and_closes() {
    let (backend, downloads, _) = fakes();
    let mut window = Window::ready(backend);
    show(&mut window, "video", "A video - Some channel");
    let av1 = "Download 1080p MP4 (2)";
    assert!(!window.shows(av1), "the list starts closed");
    window.click(ALL_FORMATS);
    window.click(av1);
    let expected = DownloadTarget::Video {
        format_id: "399".to_owned(),
        height: 1080,
    };
    let target = downloads.next(&mut window).request.target;
    assert!(target == expected, "the exact format");
    window.click("Hide the full list");
    assert!(window.shows(ALL_FORMATS), "it can open again");
    window.click("Music");
    assert!(!window.shows("Hide the full list"), "nothing more");
}

#[test]
fn cancel_stops_only_its_own_row() {
    let (backend, downloads, _) = fakes();
    let mut window = Window::ready(backend);
    show(&mut window, "video", "A video - Some channel");
    window.click(ALL_FORMATS);
    window.click("Download 1080p MP4");
    let first = downloads.next(&mut window);
    window.click("Download 720p MP4");
    let second = downloads.next(&mut window);

    window.click("Cancel 1080p MP4");
    assert!(first.cancel.is_cancelled(), "the clicked row is cancelled");
    assert!(!second.cancel.is_cancelled(), "the other one goes on");
    first.send(DownloadLine::Cancelled);
    drop(first);
    window.see(CANCELLED);
    assert!(window.shows("Cancel 720p MP4"), "720p still running");
    assert!(!window.shows("Cancel 1080p MP4"), "1080p stopped");

    second.send(DownloadLine::Done {
        saved_path: PathBuf::from("C:\\music\\a.mp4"),
    });
    window.see("Saved to C:\\music");
    assert!(window.shows("Open folder of 720p MP4"), "Open Folder");
    assert!(!window.shows("Download 720p MP4"), "no second download",);
}

#[test]
fn retry_after_cancel_downloads_again() {
    let (backend, downloads, _) = fakes();
    let mut window = Window::ready(backend);
    show(&mut window, "video", "A video - Some channel");
    window.click(ALL_FORMATS);
    window.click("Download 1080p MP4");
    let first = downloads.next(&mut window);
    window.click("Cancel 1080p MP4");
    first.send(DownloadLine::Cancelled);
    window.see(CANCELLED);

    window.click("Download 1080p MP4");
    let second = downloads.next(&mut window);
    // The first run ends only now; it must not fail the retry.
    drop(first);
    window.settle();
    assert!(window.shows("Cancel 1080p MP4"), "still running");
    assert!(!window.shows(CANCELLED), "the old state is gone");
    assert!(!second.cancel.is_cancelled(), "a fresh token");
}

#[test]
fn picking_video_requests_video_from_the_window() {
    let (backend, _, playlists) = fakes();
    let mut window = Window::ready(backend);
    show(&mut window, "A", "List A");
    window.click("Video");
    window.see("720p");
    assert!(window.shows("H.264 where available"), "explanation");
    window.click(ALL_TRACKS);
    let target = playlists.next(&mut window).request.target;
    let expected = PlaylistTarget::Video(VideoQuality::Q1080);
    assert!(target == expected, "video is requested");
}

#[test]
fn playlist_progress_reaches_the_window_and_the_summary_returns_the_picker() {
    let (backend, _, playlists) = fakes();
    let mut window = Window::ready(backend);
    show(&mut window, "A", "List A");
    assert!(window.shows("2 tracks"), "count");
    window.click(ALL_TRACKS);
    let run = playlists.next(&mut window);
    let mp3 = PlaylistTarget::Audio(AudioTarget::Mp3);
    assert!(run.request.target == mp3, "MP3 is requested");
    assert!(!window.shows(ALL_TRACKS), "picker hidden");

    run.send(PlaylistLine::Item { index: 1, total: 2 });
    let event = StageEvent::Progress(Progress {
        percent: 50.0,
        speed_bytes_per_sec: Some(1_000_000.0),
        ..Progress::default()
    });
    run.send(PlaylistLine::Track { index: 1, event });
    window.see("1 downloading . 1.0 MB/s");
    assert!(window.shows("25%"), "overall percent");
    assert!(window.shows("50%"), "track percent");
    run.send(PlaylistLine::TrackRetry {
        index: 1,
        attempt: 1,
        phase: 1,
    });
    window.see("retry 1/5");
    run.send(PlaylistLine::TrackDone {
        index: 1,
        saved_path: PathBuf::from("a.mp3"),
    });
    window.see("1 of 2 done");
    run.send(PlaylistLine::BatchDone(BatchSummary {
        folder: PathBuf::from("folder"),
        downloaded: 1,
        total: 2,
        failed: 0,
        is_cancelled: true,
    }));
    drop(run);
    window.see("Downloaded 1 of 2 -- stopped");
    assert!(window.shows("Open playlist folder"), "Open Folder");
    window.wait_until("not running", |window| !window.shows("Cancel playlist"));
    window.click("Start again");
    window.see(ALL_TRACKS);
    assert!(!window.shows("Cancelled"), "the summary is gone");
}

#[test]
fn an_old_playlist_does_not_write_into_the_new_one() {
    let (backend, _, playlists) = fakes();
    let mut window = Window::ready(backend);
    show(&mut window, "A", "List A");
    window.click(ALL_TRACKS);
    let old = playlists.next(&mut window);
    show(&mut window, "B", "List B");
    assert!(!old.cancel.is_cancelled(), "the old one keeps running");

    old.send(PlaylistLine::Item { index: 1, total: 2 });
    old.send(PlaylistLine::Error("Old failure".to_owned()));
    drop(old);
    window.settle();
    assert!(window.shows("List B"), "title of B");
    assert!(window.shows("3 tracks"), "count of B");
    assert!(window.shows("Download all 3 tracks"), "picker of B");
    assert!(!window.shows("Old failure"), "no old error");
    assert!(!window.shows("Complete"), "no old summary");
}

#[test]
fn both_results_are_reachable_for_a_watch_and_list_link() {
    let (backend, _, _) = fakes();
    let mut window = Window::ready(backend);
    show(&mut window, "both", "This video");
    assert!(window.shows(BIG_BUTTON), "starts on video");
    assert!(!window.shows(ALL_TRACKS), "playlist hidden");
    window.click("Playlist (2 tracks)");
    window.see(ALL_TRACKS);
    assert!(!window.shows(BIG_BUTTON), "video hidden");
    window.click("This video");
    window.see(BIG_BUTTON);
}

#[test]
fn concurrency_is_saved_only_when_picked() {
    let (backend, _, playlists) = fakes();
    let settings = AppSettings {
        playlist_concurrency: 3,
        ..AppSettings::default()
    };
    let mut window = Window::open_with(backend, settings);
    window.wait_ready();
    window.click("Settings");
    assert!(window.is_picked("2 at once"), "3 is shown as 2");
    assert!(!window.settings_path.exists(), "showing it saves nothing");
    window.click("10 at once");
    assert!(window.saved().playlist_concurrency == 10, "picking saves");
    window.click("Back");
    show(&mut window, "A", "List A");
    window.click(ALL_TRACKS);
    let run = playlists.next(&mut window);
    assert!(run.request.concurrency == 10, "and it is used");
}

#[test]
fn panicking_download_frees_the_row() {
    let (backend, _, _) = fakes();
    let mut window = Window::ready(Backend {
        download: Box::new(|_, _, _| Box::pin(async { panic!("expected by the test") })),
        ..backend
    });
    show(&mut window, "video", "A video - Some channel");
    window.click(ALL_FORMATS);
    window.click("Download 1080p MP4");
    window.see("Download failed unexpectedly");
    assert!(window.shows("Download 1080p MP4"), "Retry is offered");
    assert!(!window.shows("Cancel 1080p MP4"), "nothing runs");
}

#[test]
fn resting_the_mouse_on_a_name_shows_the_title_on_youtube() {
    let (backend, _, _) = fakes();
    let mut window = Window::ready(backend);
    show(&mut window, "video", "A video - Some channel");
    let hovered = window.hover("A video - Some channel", "On YouTube: A video");
    assert_eq!(hovered, [0, 1]);
    show(&mut window, "A", "Alpha one - Singer");
    assert_eq!(window.hover("Alpha one - Singer", "Alpha one"), [0, 1]);
}
