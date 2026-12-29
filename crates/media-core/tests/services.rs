//! Whole downloads against a fake yt-dlp (`tests/support/fake_ytdlp.rs`), without network.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use lofty::{file::TaggedFileExt, probe::Probe};
use media_core::media::cover_jpeg;
use media_core::metadata::read_tags;
use media_core::model::{DownloadLine, DownloadPhase, NameSource, StageEvent};
use media_core::services::{Detection, DownloadTarget, detect, run_download};
use tokio::sync::mpsc::unbounded_channel;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

#[path = "services/playlist.rs"]
mod playlist;
#[path = "support/process_watch.rs"]
mod process_watch;
#[path = "support/service_sandbox.rs"]
mod service_sandbox;

use process_watch::ProcessWatch;
use service_sandbox::{LIMIT, Sandbox, collect, names, wait_for, watch_url};

/// Of every video in `tests/golden/media`.
const SAMPLE_HEIGHT: u32 = 72;

fn golden(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/media")
        .join(name)
}

fn m4a() -> DownloadTarget {
    DownloadTarget::Audio {
        format_id: "140".to_owned(),
    }
}

fn video(format_id: &str) -> DownloadTarget {
    DownloadTarget::Video {
        format_id: format_id.to_owned(),
        height: SAMPLE_HEIGHT,
    }
}

/// The one line that ends the sequence.
fn end(lines: &[DownloadLine]) -> &DownloadLine {
    let (last, before) = lines.split_last().expect("at least one line");
    let is_end =
        |line: &DownloadLine| !matches!(line, DownloadLine::Stage(_) | DownloadLine::Retry { .. });
    assert!(is_end(last) && !before.iter().any(is_end), "{lines:?}");
    last
}

fn error(lines: &[DownloadLine]) -> &str {
    match end(lines) {
        DownloadLine::Error(text) => text,
        other => panic!("expected an error, not {other:?}"),
    }
}

fn saved(lines: &[DownloadLine]) -> &Path {
    match end(lines) {
        DownloadLine::Done { saved_path } => saved_path,
        other => panic!("expected a finished file, not {other:?}"),
    }
}

fn retries(lines: &[DownloadLine]) -> Vec<u32> {
    let attempt = |line: &DownloadLine| match line {
        DownloadLine::Retry { attempt, .. } => Some(*attempt),
        _ => None,
    };
    lines.iter().filter_map(attempt).collect()
}

fn phases(lines: &[DownloadLine]) -> Vec<DownloadPhase> {
    let phase = |line: &DownloadLine| match line {
        DownloadLine::Stage(StageEvent::Phase(phase)) => Some(*phase),
        _ => None,
    };
    lines.iter().filter_map(phase).collect()
}

fn assert_tagged(path: &Path, title: &str, artist: &str) {
    let tags = read_tags(path).unwrap();
    assert_eq!((tags.title.as_str(), tags.artist.as_str()), (title, artist));
    let file = Probe::open(path)
        .unwrap()
        .guess_file_type()
        .unwrap()
        .read()
        .unwrap();
    let covers: Vec<_> = file.tags().iter().flat_map(|tag| tag.pictures()).collect();
    assert_eq!(covers.len(), 1);
    assert_eq!(covers[0].data(), cover_jpeg(&golden("cover.webp")).unwrap());
}

#[tokio::test]
async fn finished_download_leaves_only_the_final_file() {
    use DownloadPhase::{Converting, Downloading, Extracting, Finishing, Merging};
    let cases = [
        (video("137"), "mp4", vec![Merging, Finishing]),
        (video("399"), "mp4", vec![Merging, Finishing]),
        (m4a(), "m4a", vec![Finishing]),
        (DownloadTarget::Mp3, "mp3", vec![Converting, Finishing]),
    ];
    for (target, ext, own_phases) in cases {
        let sandbox = Sandbox::new();
        let users_files = ["Song - Artist.jpg", "Song - Artist.webp"];
        for name in users_files {
            fs::write(sandbox.out().join(name), "mine").unwrap();
        }
        let lines = sandbox.download(sandbox.request("ok", target)).await;
        let file = format!("Song - Artist.{ext}");
        assert_eq!(saved(&lines), sandbox.out().join(&file));
        assert_tagged(saved(&lines), "Song", "Artist");
        assert_eq!(
            phases(&lines),
            [vec![Extracting, Downloading], own_phases].concat()
        );
        let mut expected = vec![file, users_files[0].to_owned(), users_files[1].to_owned()];
        expected.sort();
        assert_eq!(names(&sandbox.out()), expected);
        for name in users_files {
            assert_eq!(fs::read(sandbox.out().join(name)).unwrap(), b"mine");
        }
    }
}

#[tokio::test]
async fn clean_names_off_tags_the_raw_title_and_first_credit() {
    let sandbox = Sandbox::new();
    let mut request = sandbox.request("ok", m4a());
    request.clean_names = false;
    request.source = NameSource {
        title: "Song (Official Video)".to_owned(),
        artist: Some(String::new()),
        uploader: Some("Uploader - Topic".to_owned()),
        channel: Some("Channel".to_owned()),
        ..NameSource::default()
    };
    let lines = sandbox.download(request).await;
    assert_eq!(names(&sandbox.out()), ["Song (Official Video).m4a"]);
    assert_tagged(saved(&lines), "Song (Official Video)", "Uploader - Topic");
}

#[tokio::test]
async fn title_with_dot_percent_and_vietnamese() {
    let sandbox = Sandbox::new();
    let mut request = sandbox.request("ok", video("137"));
    request.custom_name = Some("Bài hát 100% %(title)s Vol. 2".to_owned());
    let lines = sandbox.download(request).await;
    assert_eq!(names(&sandbox.out()), ["Bài hát 100% %(title)s Vol. 2.mp4"]);
    assert_tagged(saved(&lines), "Bài hát 100% %(title)s Vol. 2", "Artist");
}

#[tokio::test]
async fn existing_file_is_skipped_without_spawning_ytdlp() {
    // The video's height cannot be read, which is no proof that it is another one.
    for (target, ext) in [(m4a(), "m4a"), (video("137"), "mp4")] {
        let sandbox = Sandbox::new();
        let name = format!("Song - Artist.{ext}");
        let path = sandbox.out().join(&name);
        fs::write(&path, "untouched").unwrap();
        let leftover = sandbox.out().join(format!("{name}.download.ok.webp"));
        fs::write(leftover, "from a crash").unwrap();
        let lines = sandbox.download(sandbox.request("ok", target)).await;
        let saved_path = path.clone();
        assert_eq!(lines, [DownloadLine::Done { saved_path }]);
        assert_eq!(fs::read(path).unwrap(), b"untouched");
        assert_eq!(names(&sandbox.out()), [name]);
        assert!(sandbox.spawns().is_empty());
    }
}

#[tokio::test]
async fn failed_remux_leaves_no_file_with_the_final_name() {
    for target in [video("137"), m4a(), DownloadTarget::Mp3] {
        let sandbox = Sandbox::new();
        let lines = sandbox.download(sandbox.request("broken", target)).await;
        assert!(error(&lines).contains("unsupported media"), "{lines:?}");
        assert!(names(&sandbox.out()).is_empty());
    }
}

#[tokio::test]
async fn unsupported_streams_are_deleted_so_a_retry_can_succeed() {
    let sandbox = Sandbox::new();
    let request = sandbox.request("broken", video("137"));
    error(&sandbox.download(request.clone()).await);
    saved(&sandbox.download(request).await);
    assert_eq!(names(&sandbox.out()), ["Song - Artist.mp4"]);
}

#[tokio::test]
async fn video_request_without_audio_stream_is_an_error() {
    let sandbox = Sandbox::new();
    let lines = sandbox
        .download(sandbox.request("silent", video("137")))
        .await;
    assert!(error(&lines).contains("1 file"), "{lines:?}");
    assert_eq!(
        names(&sandbox.out()),
        ["Song - Artist.mp4.download.silent.f137.mp4"]
    );
}

#[tokio::test]
async fn ytdlp_failure_shows_its_error_and_keeps_the_streams() {
    let sandbox = Sandbox::new();
    let lines = sandbox.download(sandbox.request("late", m4a())).await;
    assert_eq!(
        error(&lines),
        "[youtube] late: failed after the last stream"
    );
    assert_eq!(sandbox.spawns().len(), 1);
    assert_eq!(
        names(&sandbox.out()),
        ["Song - Artist.m4a.download.late.f140.m4a"]
    );
}

#[tokio::test]
async fn http_403_adds_what_to_do_about_it() {
    let sandbox = Sandbox::new();
    let lines = sandbox.download(sandbox.request("forbidden", m4a())).await;
    let text = error(&lines);
    assert!(text.contains("HTTP Error 403: Forbidden"), "{text}");
    assert!(
        text.contains("node.exe") && text.contains("vendor"),
        "{text}"
    );
    assert_eq!(retries(&lines), [2, 3, 4, 5]);
    assert_eq!(sandbox.spawns().len(), 5);
}

#[tokio::test]
async fn refused_download_is_tried_again() {
    let sandbox = Sandbox::new();
    let request = sandbox.request("refused", video("137"));
    let lines = sandbox.download(request).await;
    assert_tagged(saved(&lines), "Song", "Artist");
    assert_eq!(retries(&lines), [2, 3]);
    assert_eq!(names(&sandbox.out()), ["Song - Artist.mp4"]);
}

#[tokio::test]
async fn cancel_between_attempts_stops_at_once() {
    let sandbox = Sandbox::new();
    let cancel = CancellationToken::new();
    let mut lines = sandbox.start(sandbox.request("forbidden", m4a()), &cancel);
    wait_for(&mut lines, |l| matches!(l, DownloadLine::Retry { .. })).await;
    cancel.cancel();
    assert_eq!(collect(lines).await, [DownloadLine::Cancelled]);
    assert_eq!(sandbox.spawns().len(), 1);
}

#[tokio::test]
async fn a_video_id_with_403_in_it_is_not_a_refusal() {
    let sandbox = Sandbox::new();
    let request = sandbox.request("unavailable403", m4a());
    let lines = sandbox.download(request).await;
    let text = "[youtube] unavailable403: This video is unavailable";
    assert_eq!(error(&lines), text);
    assert_eq!(sandbox.spawns().len(), 1);
}

#[tokio::test]
async fn another_height_gets_a_file_of_its_own() {
    let sandbox = Sandbox::new();
    let request = |height| {
        let format_id = "137".to_owned();
        sandbox.request("ok", DownloadTarget::Video { format_id, height })
    };
    let (plain, other) = ("Song - Artist.mp4", "Song - Artist (1440p).mp4");
    // Height asked for, where it ends up, downloads made so far.
    let steps = [
        (SAMPLE_HEIGHT, plain, 1),
        (1440, other, 2),
        (1440, other, 2),
        (SAMPLE_HEIGHT, plain, 2),
    ];
    for (height, name, spawns) in steps {
        let lines = sandbox.download(request(height)).await;
        assert_eq!(saved(&lines), sandbox.out().join(name));
        assert_eq!(sandbox.spawns().len(), spawns, "{height} {name}");
    }
    assert_eq!(names(&sandbox.out()), [other, plain]);
}

#[tokio::test]
async fn invalid_requests_end_with_one_error() {
    let sandbox = Sandbox::new();
    let mut request = sandbox.request("ok", m4a());
    request.url = "https://evil.com/watch?v=ok".to_owned();
    assert_eq!(
        error(&sandbox.download(request).await),
        "Invalid YouTube URL"
    );

    let file = sandbox.out().join("file");
    fs::write(&file, "").unwrap();
    let mut request = sandbox.request("ok", m4a());
    request.output_dir = Some(file.to_string_lossy().into_owned());
    error(&sandbox.download(request).await);
    assert!(sandbox.spawns().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn same_target_twice_downloads_once() {
    let sandbox = Sandbox::new();
    let first = sandbox.request("ok", video("137"));
    let mut second = sandbox.request("ok2", video("399"));
    second.source.title = "SONG".to_owned();
    let (first, second) = tokio::join!(sandbox.download(first), sandbox.download(second));
    saved(&first);
    saved(&second);
    assert_eq!(sandbox.spawns().len(), 1);
    assert_eq!(names(&sandbox.out()).len(), 1);
}

const SLOW_LEFTOVERS: [&str; 2] = [
    "Song - Artist.mp4.download.slow.f137.mp4",
    "Song - Artist.mp4.download.slow.f140.m4a.part",
];

fn is_progress(line: &DownloadLine) -> bool {
    matches!(line, DownloadLine::Stage(StageEvent::Progress(p)) if p.percent == 50.0)
}

#[tokio::test]
async fn cancel_mid_download_keeps_streams_and_removes_the_image() {
    let sandbox = Sandbox::new();
    let cancel = CancellationToken::new();
    let mut lines = sandbox.start(sandbox.request("slow", video("137")), &cancel);
    // Once for the video, once for the audio that never finishes.
    wait_for(&mut lines, is_progress).await;
    wait_for(&mut lines, is_progress).await;
    assert!(names(&sandbox.out()).contains(&"Song - Artist.mp4.download.slow.webp".to_owned()));

    // A second request for the same file waits, and that wait can be cancelled too.
    let waiting = CancellationToken::new();
    let second = sandbox.start(sandbox.request("slow", video("137")), &waiting);
    tokio::time::sleep(Duration::from_millis(50)).await;
    waiting.cancel();
    assert_eq!(collect(second).await, [DownloadLine::Cancelled]);

    cancel.cancel();
    assert_eq!(end(&collect(lines).await), &DownloadLine::Cancelled);
    assert_eq!(names(&sandbox.out()), SLOW_LEFTOVERS);
    assert_eq!(sandbox.spawns().len(), 1);
}

#[tokio::test]
async fn streams_of_another_video_with_the_same_name_are_not_used() {
    let sandbox = Sandbox::new();
    let cancel = CancellationToken::new();
    let mut lines = sandbox.start(sandbox.request("slow", video("137")), &cancel);
    wait_for(&mut lines, is_progress).await;
    wait_for(&mut lines, is_progress).await;
    cancel.cancel();
    collect(lines).await;
    // Using this one would fail the merge.
    let leftover = sandbox.out().join(SLOW_LEFTOVERS[0]);
    fs::write(leftover, "the other video").unwrap();

    let lines = sandbox.download(sandbox.request("ok", video("137"))).await;
    assert_tagged(saved(&lines), "Song", "Artist");
    assert_eq!(names(&sandbox.out()), ["Song - Artist.mp4"]);
}

#[tokio::test]
async fn title_with_dollar_signs_leaves_no_temporary_files() {
    let sandbox = Sandbox::new();
    let mut request = sandbox.request("ok", m4a());
    request.custom_name = Some("$TEMP $$ 5%$".to_owned());
    assert_tagged(
        saved(&sandbox.download(request).await),
        "$TEMP $$ 5%$",
        "Artist",
    );
    assert_eq!(names(&sandbox.out()), ["$TEMP $$ 5%$.m4a"]);
}

#[tokio::test]
async fn dropping_the_future_kills_ytdlp() {
    let sandbox = Sandbox::new();
    let (output, mut lines) = unbounded_channel();
    let request = sandbox.request("slow", m4a());
    let task = tokio::spawn(run_download(
        sandbox.tools(),
        request,
        output,
        CancellationToken::new(),
    ));
    wait_for(&mut lines, is_progress).await;
    let ytdlp = ProcessWatch::open(sandbox.pids()[0]);
    assert!(!ytdlp.exits_within(Duration::ZERO));
    task.abort();
    // Not awaited on this thread: the runtime needs it to drop the task.
    wait_until(|| ytdlp.exits_within(Duration::ZERO)).await;
}

async fn detected(sandbox: &Sandbox, url: &str) -> Detection {
    let cancel = CancellationToken::new();
    let tools = sandbox.tools();
    let detection = detect(&tools, url, &cancel);
    timeout(LIMIT, detection).await.expect("ends in time")
}

const TWO_TRACKS: &str = r#"{"title":"L","entries":[{"id":"a","title":"One"},{"id":"b"}]}"#;
const VIDEO: &str = r#"{"title":"Song","uploader":"Chan","formats":[]}"#;

#[tokio::test]
async fn detect_never_spawns_for_other_links() {
    let sandbox = Sandbox::new();
    for url in [
        "",
        "https://evil.com/watch?v=abc",
        "https://www.youtube.com/",
    ] {
        let error = detected(&sandbox, url).await.error;
        assert_eq!(
            error.as_deref(),
            Some("Enter a YouTube video or playlist link")
        );
    }
    assert!(sandbox.spawns().is_empty());
}

#[tokio::test]
async fn detect_runs_both_kinds_at_once() {
    let sandbox = Sandbox::new();
    sandbox.answer("together1", VIDEO);
    sandbox.answer("together2", TWO_TRACKS);
    let found = detected(&sandbox, &(watch_url("together1") + "&list=together2")).await;
    assert_eq!(found.error, None);
    assert_eq!(found.media.unwrap().title, "Song");
    assert_eq!(found.playlist.unwrap().count, 2);
}

#[tokio::test]
async fn detect_playlist_error_shows_only_without_a_video() {
    let sandbox = Sandbox::new();
    let url = "https://www.youtube.com/playlist?list=gone";
    let alone = detected(&sandbox, url).await;
    let text = Some("[youtube] gone: This video is unavailable");
    assert_eq!(alone.error.as_deref(), text);

    sandbox.answer("abc", VIDEO);
    let beside_video = detected(&sandbox, &(watch_url("abc") + "&list=gone")).await;
    assert!(beside_video.media.is_some());
    assert_eq!(beside_video.error, None);
}

#[tokio::test]
async fn detect_keeps_the_video_error() {
    let sandbox = Sandbox::new();
    sandbox.answer("list", TWO_TRACKS);
    for list in ["list", "gone"] {
        let found = detected(&sandbox, &(watch_url("dead") + "&list=" + list)).await;
        let text = Some("[youtube] dead: This video is unavailable");
        assert_eq!(found.error.as_deref(), text);
        assert_eq!(found.playlist.is_some(), list == "list");
    }
}

#[tokio::test]
async fn detect_handles_unparseable_json() {
    let sandbox = Sandbox::new();
    sandbox.answer("junk", "not json at all");
    let video = detected(&sandbox, &watch_url("junk")).await;
    assert_eq!(video.error.as_deref(), Some("Failed to parse media info"));
    let list = detected(&sandbox, "https://www.youtube.com/playlist?list=junk").await;
    assert_eq!(list.error.as_deref(), Some("Failed to parse playlist"));
}

async fn wait_until(condition: impl Fn() -> bool) {
    let poll = async {
        while !condition() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    timeout(LIMIT, poll).await.expect("happens in time");
}
