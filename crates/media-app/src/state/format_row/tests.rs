use std::time::Duration;

use media_core::model::{AudioFormat, MediaInfo, Progress, VideoFormat};

use super::*;

fn audio(id: &str, abr: f64, size: u64, channels: Option<u32>) -> AudioFormat {
    AudioFormat {
        format_id: id.to_owned(),
        ext: "m4a".to_owned(),
        abr: Some(abr),
        acodec: "mp4a".to_owned(),
        filesize: Some(size),
        channels,
    }
}

fn info(audio_formats: Vec<AudioFormat>) -> MediaInfo {
    MediaInfo {
        title: "T".to_owned(),
        channel: "C".to_owned(),
        duration: 100.0,
        thumbnail: String::new(),
        view_count: None,
        artist: None,
        track: None,
        video_formats: vec![VideoFormat {
            format_id: "137".to_owned(),
            ext: "mp4".to_owned(),
            width: 1920,
            height: 1080,
            fps: Some(60.0),
            vcodec: "avc1".to_owned(),
            filesize: Some(10_000_000),
        }],
        audio_formats,
    }
}

fn row() -> FormatRow {
    FormatRow::new(video_choices(&info(Vec::new())).remove(0))
}

fn progress() -> DownloadLine {
    DownloadLine::Stage(StageEvent::Progress(Progress {
        percent: 50.0,
        downloaded_bytes: Some(1_000_000),
        total_bytes: Some(2_000_000),
        speed_bytes_per_sec: Some(1_000_000.0),
        eta_seconds: Some(61.0),
        fragment_index: Some(2),
        fragment_count: Some(4),
    }))
}

#[test]
fn drc_formats_are_hidden() {
    let info = info(vec![
        audio("140-drc", 500.0, 9_000_000, Some(2)),
        audio("140", 129.0, 1_000_000, Some(2)),
    ]);
    let rows = audio_choices(&info);
    let badges: Vec<&str> = rows.iter().map(|row| row.badge.as_str()).collect();
    assert_eq!(badges, ["129kbps", "192kbps"]);
    assert!(rows[0].is_recommended);
    assert_eq!(video_choices(&info)[0].size, "11.0 MB");
}

#[test]
fn video_size_includes_the_stereo_sound() {
    let rows = video_choices(&info(vec![
        audio("258", 388.0, 30_000_000, Some(6)),
        audio("140", 129.0, 2_000_000, Some(2)),
        audio("139", 48.0, 1_000_000, None),
    ]));
    assert_eq!(rows[0].size, "12.0 MB");
    assert_eq!(rows[0].fps.as_deref(), Some("60fps"));
    assert_eq!(video_choices(&info(Vec::new()))[0].size, "unknown size");
}

#[test]
fn mp3_row_follows_the_m4a_rows() {
    let rows = audio_choices(&info(vec![audio("140", 129.0, 1_000_000, None)]));
    let last = rows.last().expect("rows");
    assert_eq!(last.target, DownloadTarget::Mp3);
    assert_eq!((last.ext.as_str(), last.badge.as_str()), ("MP3", "192kbps"));
    assert_eq!(last.size, "~2.4 MB");
    assert!(!last.is_recommended);
    assert!(audio_choices(&info(Vec::new())).is_empty());
}

#[test]
fn row_is_stalled_after_five_silent_seconds() {
    let start = Instant::now();
    let mut row = row();
    row.start(start);
    row.tick(start + Duration::from_secs(4));
    assert_eq!(row.stalled_text(), "");
    row.tick(start + Duration::from_secs(5));
    assert_eq!(row.stalled_text(), "no update for 5s");
    row.apply(&progress(), start + Duration::from_secs(6));
    assert_eq!(row.stalled_text(), "");
}

#[test]
fn leaving_the_download_phase_clears_the_byte_counters() {
    let now = Instant::now();
    let mut row = row();
    row.start(now);
    row.apply(&progress(), now);
    assert_eq!(row.detail(), "1.0 MB of 2.0 MB, 2 minutes left");
    let merging = StageEvent::Phase(DownloadPhase::Merging);
    row.apply(&DownloadLine::Stage(merging), now);
    assert_eq!(row.detail(), "");
    assert_eq!(row.phase_label(), "Merging video and audio");
}

#[test]
fn detail_leaves_out_what_is_not_known() {
    let mut progress = Progress::default();
    assert_eq!(detail_of(&progress), "");
    progress.downloaded_bytes = Some(5_000_000);
    assert_eq!(detail_of(&progress), "5.0 MB");
    let cases = [
        (0.0, "0 seconds left"),
        (0.4, "1 second left"),
        (59.0, "59 seconds left"),
        (60.0, "1 minute left"),
        (3601.0, "2 hours left"),
    ];
    for (eta, left) in cases {
        progress.eta_seconds = Some(eta);
        assert_eq!(detail_of(&progress), format!("5.0 MB, {left}"));
    }
    progress.eta_seconds = Some(f64::NAN);
    assert_eq!(detail_of(&progress), "5.0 MB");
}

#[test]
fn refused_row_says_which_attempt_is_running() {
    let now = Instant::now();
    let mut row = row();
    row.start(now);
    row.apply(&progress(), now);
    let retry = DownloadLine::Retry {
        attempt: 2,
        attempts: 5,
    };
    row.apply(&retry, now);
    assert!(row.is_running());
    assert_eq!((row.percent(), row.detail()), (0.0, ""));
    assert_eq!(row.phase_label(), "YouTube refused, trying again (2 of 5)");
    let extracting = StageEvent::Phase(DownloadPhase::Extracting);
    row.apply(&DownloadLine::Stage(extracting), now);
    assert_eq!(row.phase_label(), "Reading video page (try 2 of 5)");
    row.apply(&DownloadLine::Cancelled, now);
    row.start(now);
    assert_eq!(row.phase_label(), "Starting");
}

#[test]
fn big_button_names_the_size_only_when_known() {
    let sound = vec![audio("140", 129.0, 2_000_000, Some(2))];
    let known = video_choices(&info(sound)).remove(0);
    let label = |choice| FormatRow::new(choice).sized_button_label();
    assert_eq!(label(known), "Download (12.0 MB)");
    assert_eq!(row().sized_button_label(), "Download");
}

#[test]
fn only_other_codecs_warn_about_old_players() {
    let h264 = video_choices(&info(Vec::new())).remove(0);
    assert_eq!(h264.note(), "");
    let av1 = FormatChoice {
        codec: "av01.0.12M.08".to_owned(),
        ..h264
    };
    assert_eq!(av1.note(), "Older players may not open this quality");
}

#[test]
fn cancelled_row_offers_retry() {
    let now = Instant::now();
    let mut row = row();
    assert_eq!(row.button_label(), "Download");
    row.start(now);
    assert!(!row.can_start());
    row.apply(&DownloadLine::Cancelled, now);
    assert_eq!(*row.run(), RowRun::Cancelled);
    assert_eq!(row.button_label(), "Retry");
    assert!(row.can_start());
    row.start(now);
    row.finish_without_result();
    let failed = RowRun::Failed("Download failed unexpectedly".to_owned());
    assert_eq!(*row.run(), failed);
}
