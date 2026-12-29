use media_core::model::{PlaylistInfo, PlaylistTrack, Progress, StageEvent};

use super::*;

fn panel(count: usize) -> PlaylistPanel {
    let tracks = (1..=count).map(|index| PlaylistTrack {
        index,
        title: format!("Song {index}"),
        author: Some("Singer".to_owned()),
    });
    PlaylistPanel::new(
        &PlaylistInfo {
            title: "List".to_owned(),
            count,
            tracks: tracks.collect(),
        },
        true,
    )
}

fn started(count: usize) -> PlaylistPanel {
    let mut panel = panel(count);
    let now = Instant::now();
    panel.start(now);
    for index in 1..=count {
        let item = PlaylistLine::Item {
            index,
            total: count,
        };
        panel.apply(&item, now);
    }
    panel
}

fn apply(panel: &mut PlaylistPanel, line: PlaylistLine) {
    panel.apply(&line, Instant::now());
}

fn done(index: usize) -> PlaylistLine {
    PlaylistLine::TrackDone {
        index,
        saved_path: PathBuf::from("a.m4a"),
    }
}

fn batch(downloaded: usize, is_cancelled: bool) -> PlaylistLine {
    PlaylistLine::BatchDone(BatchSummary {
        folder: PathBuf::from("folder"),
        downloaded,
        total: 2,
        failed: 2 - downloaded,
        is_cancelled,
    })
}

#[test]
fn finished_track_is_not_counted_twice() {
    let mut panel = started(2);
    let event = StageEvent::Progress(Progress {
        percent: 100.0,
        ..Progress::default()
    });
    apply(&mut panel, PlaylistLine::Track { index: 1, event });
    assert_eq!(panel.overall_percent(), 50.0);
    apply(&mut panel, done(1));
    assert_eq!(panel.overall_percent(), 50.0);
    assert_eq!(panel.headline(), "1 of 2 done");
}

#[test]
fn retry_note_clears_when_the_track_finishes() {
    let mut panel = started(1);
    let retry = PlaylistLine::TrackRetry {
        index: 1,
        attempt: 2,
        phase: 1,
    };
    apply(&mut panel, retry);
    assert_eq!(panel.tracks()[0].note, "retry 2/5");
    assert_eq!(panel.tracks()[0].icon, TrackIcon::Warn);
    apply(&mut panel, done(1));
    assert_eq!(panel.tracks()[0].note, "");
    assert_eq!(panel.tracks()[0].icon, TrackIcon::Check);
}

#[test]
fn cancelled_batch_leaves_no_track_active() {
    let mut panel = started(2);
    apply(&mut panel, done(1));
    apply(&mut panel, batch(1, true));
    assert!(panel.tracks().iter().all(|track| !track.is_active));
    assert_eq!(panel.tracks()[0].icon, TrackIcon::Check);
    assert_eq!(panel.tracks()[1].icon, TrackIcon::Idle);
    assert_eq!(panel.headline(), "Cancelled");
    assert_eq!(panel.summary_label(), "Downloaded 1 of 2 -- stopped");
    assert_eq!(panel.restart_label(), "Start again");
    panel.finish();
    panel.start_again();
    assert!(panel.shows_setup());
}

#[test]
fn error_then_batch_done_keeps_the_error() {
    let mut panel = started(2);
    apply(&mut panel, PlaylistLine::Error("No folder".to_owned()));
    assert_eq!(panel.summary_label(), "Downloaded 0 of 2 (2 failed)");
    assert!(!panel.has_folder());
    apply(&mut panel, batch(0, false));
    assert_eq!(panel.summary_label(), "Downloaded 0 of 2 (2 failed)");
    assert_eq!(panel.fatal_error(), "No folder");
    assert!(panel.has_folder());
}

#[test]
fn saved_concurrency_snaps_to_nearest_choice() {
    let cases = [(0, 1), (3, 2), (4, 5), (7, 5), (8, 10), (12, 10), (13, 15)];
    for (saved, choice) in cases.into_iter().chain([(99, 15), (u32::MAX, 15)]) {
        assert_eq!(nearest_concurrency(saved), choice, "{saved}");
    }
}

#[test]
fn download_label_counts_the_tracks() {
    assert_eq!(panel(1).download_label(), "Download 1 track");
    assert_eq!(panel(3).download_label(), "Download all 3 tracks");
}

#[test]
fn picking_video_requests_video() {
    let mut picker = Picker::default();
    assert_eq!(picker.target(), PlaylistTarget::Audio(AudioTarget::Mp3));
    picker.mode = Mode::Video;
    assert_eq!(picker.target(), PlaylistTarget::Video(VideoQuality::Q1080));
}
