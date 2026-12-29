//! Draws every page into image files, to be looked at. Run by hand:
//! `cargo test -p media-app --test pictures -- --ignored`

mod support;

use std::path::PathBuf;

use media_app::{Backend, Detect};
use media_core::model::{
    BatchSummary, DownloadLine, DownloadPhase, PlaylistLine, Progress, StageEvent,
};
use media_core::services::Detection;
use media_core::storage::settings::Theme;
use media_core::thumbnail::Thumbnail;
use support::scripted::*;
use support::*;

const SONGS: [&str; 18] = [
    "Hài kịch: Người ấy đã cười | Thúy Nga Paris By Night",
    "日本語のタイトル (Official Video)",
    "Bản tình ca đầu tiên",
    "한국어 노래 제목",
    "A very long title that goes on and on until it does not fit into one line of the list at all",
    "Song six",
    "Song seven",
    "Song eight",
    "Song nine",
    "Song ten",
    "Song eleven",
    "Song twelve",
    "Song thirteen",
    "Song fourteen",
    "Song fifteen",
    "Song sixteen",
    "Song seventeen",
    "Last song",
];

fn picture() -> Thumbnail {
    let (width, height) = (256_u32, 144_u32);
    let pixel = |x: u32, y: u32| [(x / 2) as u8 + 60, (y / 2) as u8 + 40, 150, 255];
    let rows = (0..height).flat_map(|y| (0..width).flat_map(move |x| pixel(x, y)));
    Thumbnail {
        width,
        height,
        rgba: rows.collect(),
    }
}

fn detect() -> Detect {
    Box::new(|url, _| {
        Box::pin(async move {
            let title = "Hài kịch: Người ấy đã cười rất lâu trong một đêm mưa ở Sài Gòn, và không ai \
                         biết vì sao cho đến tận sáng hôm sau, phần 1";
            match url.as_str() {
                "both" => Detection {
                    playlist: playlist("Nhạc trữ tình", &SONGS).playlist,
                    ..full_video(title)
                },
                "list" => playlist("Nhạc trữ tình", &SONGS),
                "bad" => {
                    failure("This video is private. Sign in if you've been granted access to it.")
                }
                _ => full_video(title),
            }
        })
    })
}

struct Studio {
    window: Window,
    theme: &'static str,
}

impl Studio {
    fn shoot(&mut self, name: &str) {
        self.window.harness.remove_cursor();
        self.window.harness.run_steps(20);
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui/egui");
        std::fs::create_dir_all(&folder).expect("folder");
        let image = self.window.harness.render().expect("drawn");
        let path = folder.join(format!("{name}-{}.png", self.theme));
        image.save(path).expect("saved");
    }
}

fn session(theme: Theme, name: &'static str) {
    let (download, downloads) = scripted();
    let (start_playlist, playlists) = scripted();
    let backend = Backend {
        detect: detect(),
        thumbnail: Box::new(|_| Box::pin(async { Some(picture()) })),
        download,
        playlist: start_playlist,
        ..backend()
    };
    let mut studio = Studio {
        window: Window::open(backend),
        theme: name,
    };
    studio.window.magnify(1.5);
    studio.window.wait_ready();
    studio.window.pick_theme(theme);
    studio.shoot("1-idle");
    studio.window.detect("video");
    studio.window.see("Some channel");
    studio.shoot("2-video");
    studio.window.click("Edit file name");
    studio.shoot("3-rename");
    studio.window.click("Cancel editing");

    studio.window.click("Download (1.5 MB)");
    let run = downloads.next(&mut studio.window);
    run.send(DownloadLine::Stage(StageEvent::Phase(
        DownloadPhase::Downloading,
    )));
    run.send(DownloadLine::Stage(StageEvent::Progress(Progress {
        percent: 62.1,
        downloaded_bytes: Some(77_000_000),
        total_bytes: Some(124_000_000),
        eta_seconds: Some(9.0),
        ..Progress::default()
    })));
    studio.shoot("4-downloading");
    run.send(DownloadLine::Done {
        saved_path: PathBuf::from("C:\\Music\\a.mp4"),
    });
    studio.window.see("Saved to C:\\Music");
    studio.window.click("All 3 video formats");
    studio.shoot("5-saved-full-list");
    studio.window.click("Music");
    studio.shoot("6-music");

    studio.window.detect("both");
    studio.window.see("This video");
    studio.window.click("Playlist (18 tracks)");
    studio.shoot("7-playlist");
    studio.window.click("Download all 18 tracks");
    let run = playlists.next(&mut studio.window);
    for index in 1..=5 {
        run.send(PlaylistLine::Item { index, total: 18 });
        let event = StageEvent::Progress(Progress {
            percent: 18.0 * index as f64,
            speed_bytes_per_sec: Some(3_660_000.0),
            ..Progress::default()
        });
        run.send(PlaylistLine::Track { index, event });
    }
    run.send(PlaylistLine::TrackRetry {
        index: 2,
        attempt: 1,
        phase: 1,
    });
    run.send(PlaylistLine::TrackDone {
        index: 1,
        saved_path: PathBuf::from("a.mp3"),
    });
    studio.shoot("8-playlist-running");
    run.send(PlaylistLine::BatchDone(BatchSummary {
        folder: PathBuf::from("folder"),
        downloaded: 17,
        total: 18,
        failed: 1,
        is_cancelled: false,
    }));
    drop(run);
    studio.shoot("9-playlist-done");
    studio.window.click("Download again");
    studio.window.harness.set_size([560.0, 560.0].into());
    studio.window.harness.step();
    studio.shoot("15-smallest-playlist");
    studio.window.click("This video");
    studio.window.click("All 3 video formats");
    studio.shoot("16-smallest-video");
    studio.window.magnify(1.5);

    studio.window.detect("bad");
    studio.window.see("Dismiss");
    studio.shoot("10-error");
    studio.window.click("Settings");
    studio.shoot("11-settings");
    studio.window.click("Fix metadata");
    studio.shoot("12-metadata");
    studio.window.click("Back");
    studio.window.click("About");
    studio.shoot("13-about");
}

fn missing(theme: Theme, name: &'static str) {
    let backend = probe_in_turn(backend(), [false, false]);
    let mut studio = Studio {
        window: Window::open(backend),
        theme: name,
    };
    studio.window.magnify(1.5);
    studio.window.pick_theme(theme);
    studio.window.see("Install");
    studio.window.click("Install");
    studio.shoot("14-missing");
}

#[test]
#[ignore = "writes image files"]
fn every_page() {
    for (theme, name) in [(Theme::Light, "light"), (Theme::Dark, "dark")] {
        session(theme, name);
        missing(theme, name);
    }
}
