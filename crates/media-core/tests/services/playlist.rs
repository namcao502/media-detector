//! Whole playlists against the fake yt-dlp.

use std::fs;
use std::time::Duration;

use media_core::model::{AudioTarget, PlaylistLine, PlaylistTarget, StageEvent, VideoQuality};
use media_core::services::run_playlist;
use tokio::sync::mpsc::unbounded_channel;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

use super::process_watch::ProcessWatch;
use super::service_sandbox::{LIMIT, Sandbox, collect, names, wait_for};
use super::{assert_tagged, wait_until};

fn summary(lines: &[PlaylistLine]) -> (usize, usize, bool) {
    match lines.last() {
        Some(PlaylistLine::BatchDone(batch)) => {
            (batch.downloaded, batch.failed, batch.is_cancelled)
        }
        other => panic!("the last line is {other:?}"),
    }
}

fn downloads(sandbox: &Sandbox) -> usize {
    let is_download = |line: &&String| line.starts_with("download");
    sandbox.spawns().iter().filter(is_download).count()
}

#[tokio::test(flavor = "multi_thread")]
async fn playlist_rerun_spawns_nothing_but_the_dump() {
    let sandbox = Sandbox::new();
    // Two entries share a name, so only one of them is downloaded.
    let tracks = [("a", "One"), ("b", "Two"), ("c", "Two"), ("d", "Vol. 3")];
    let request = sandbox.playlist("PL", &tracks);
    let first = sandbox.download_playlist(request.clone()).await;
    assert_eq!(summary(&first), (4, 0, false));
    assert_eq!(downloads(&sandbox), 3);
    let folder = sandbox.out().join("My_ List");
    let files = ["One - Band.m4a", "Two - Band.m4a", "Vol. 3 - Band.m4a"];
    assert_eq!(names(&folder), files);
    assert_tagged(&folder.join(files[2]), "Vol. 3", "Band");

    let spawned = sandbox.spawns().len();
    assert_eq!(
        summary(&sandbox.download_playlist(request).await),
        (4, 0, false)
    );
    assert_eq!(sandbox.spawns().len(), spawned + 1);
    assert!(sandbox.spawns()[spawned].starts_with("playlist"));
}

#[tokio::test(flavor = "multi_thread")]
async fn playlist_downloads_every_kind_and_retries() {
    let targets = [
        (PlaylistTarget::Audio(AudioTarget::Mp3), "mp3"),
        (PlaylistTarget::Video(VideoQuality::Q720), "mp4"),
    ];
    for (target, ext) in targets {
        let sandbox = Sandbox::new();
        let mut request = sandbox.playlist("PL", &[("a", "One"), ("flaky", "Two")]);
        request.target = target;
        let lines = sandbox.download_playlist(request).await;
        assert_eq!(summary(&lines), (2, 0, false));
        let retry = PlaylistLine::TrackRetry {
            index: 2,
            attempt: 1,
            phase: 1,
        };
        assert!(lines.contains(&retry));
        let files = [format!("One - Band.{ext}"), format!("Two - Band.{ext}")];
        assert_eq!(names(&sandbox.out().join("My_ List")), files);
    }
}

#[tokio::test]
async fn playlist_errors_before_the_list_are_one_line() {
    let sandbox = Sandbox::new();
    let empty = sandbox.playlist("empty", &[]);
    let mut gone = empty.clone();
    gone.url = "https://www.youtube.com/playlist?list=gone".to_owned();
    let mut foreign = empty.clone();
    foreign.url = "https://evil.com/playlist?list=PL".to_owned();
    for (request, text) in [
        (empty, "Playlist has no downloadable tracks"),
        (gone, "[youtube] gone: This video is unavailable"),
        (foreign, "Invalid YouTube URL"),
    ] {
        let lines = sandbox.download_playlist(request).await;
        assert_eq!(lines, [PlaylistLine::Error(text.to_owned())]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_video_id_fails_without_ytdlp_or_backoff() {
    let sandbox = Sandbox::new();
    let request = sandbox.playlist("PL", &[("../x", "One"), ("b", "Two")]);
    let lines = sandbox.download_playlist(request).await;
    assert_eq!(summary(&lines), (1, 1, false));
    assert_eq!(downloads(&sandbox), 1);
    let is_retry = |line: &PlaylistLine| matches!(line, PlaylistLine::TrackRetry { .. });
    assert!(!lines.iter().any(is_retry));
}

#[tokio::test]
async fn playlist_folder_that_cannot_be_made_still_ends_with_a_summary() {
    let sandbox = Sandbox::new();
    let request = sandbox.playlist("PL", &[("a", "One")]);
    fs::write(sandbox.out().join("My_ List"), "a file in the way").unwrap();
    let lines = sandbox.download_playlist(request).await;
    assert!(matches!(lines[0], PlaylistLine::Error(_)));
    assert_eq!(summary(&lines), (0, 1, false));
}

#[tokio::test]
async fn cancel_during_the_playlist_dump_is_reported() {
    let sandbox = Sandbox::new();
    let cancel = CancellationToken::new();
    let lines = sandbox.start_playlist(sandbox.playlist("slowlist", &[("a", "One")]), &cancel);
    wait_until(|| !sandbox.spawns().is_empty()).await;
    cancel.cancel();
    let lines = collect(lines).await;
    assert_eq!(lines.len(), 1);
    assert_eq!(summary(&lines), (0, 0, true));
}

fn is_half_way(line: &PlaylistLine) -> bool {
    matches!(line, PlaylistLine::Track { event: StageEvent::Progress(p), .. } if p.percent == 50.0)
}

#[tokio::test]
async fn closing_the_playlist_receiver_stops_every_ytdlp() {
    let sandbox = Sandbox::new();
    let tracks = [("slow1", "One"), ("slow2", "Two"), ("slow3", "Three")];
    let mut request = sandbox.playlist("PL", &tracks);
    request.concurrency = 2;
    let (output, mut lines) = unbounded_channel();
    let run = run_playlist(sandbox.tools(), request, output, CancellationToken::new());
    let task = tokio::spawn(run);
    wait_for(&mut lines, is_half_way).await;
    wait_for(&mut lines, is_half_way).await;
    let ytdlps: Vec<_> = sandbox.pids()[1..]
        .iter()
        .map(|&pid| ProcessWatch::open(pid))
        .collect();
    assert_eq!(ytdlps.len(), 2);
    drop(lines);
    timeout(LIMIT, task).await.expect("ends in time").unwrap();
    assert!(
        ytdlps
            .iter()
            .all(|ytdlp| ytdlp.exits_within(Duration::ZERO))
    );
    assert_eq!(downloads(&sandbox), 2);
}

#[tokio::test]
async fn dropping_the_playlist_future_kills_every_ytdlp() {
    let sandbox = Sandbox::new();
    let request = sandbox.playlist("PL", &[("slow1", "One"), ("slow2", "Two")]);
    let (output, mut lines) = unbounded_channel();
    let run = run_playlist(sandbox.tools(), request, output, CancellationToken::new());
    let task = tokio::spawn(run);
    wait_for(&mut lines, is_half_way).await;
    wait_for(&mut lines, is_half_way).await;
    let ytdlps: Vec<_> = sandbox.pids()[1..]
        .iter()
        .map(|&pid| ProcessWatch::open(pid))
        .collect();
    task.abort();
    wait_until(|| {
        ytdlps
            .iter()
            .all(|ytdlp| ytdlp.exits_within(Duration::ZERO))
    })
    .await;
}
