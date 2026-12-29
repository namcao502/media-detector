use tempfile::{TempDir, tempdir};
use tokio::sync::mpsc::unbounded_channel;

use super::*;

const STREAM: &str = "Song.m4a.download.id.f140.m4a";

fn golden(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/media")
        .join(name)
}

/// A finished audio stream, a resumable one and a thumbnail that is no image.
fn downloaded() -> (TempDir, TargetFile) {
    let dir = tempdir().unwrap();
    fs::copy(golden("audio-stereo.m4a"), dir.path().join(STREAM)).unwrap();
    for name in [
        "Song.m4a.download.id.f141.m4a.part",
        "song.M4A.download.ID.webp",
        "Song.m4a.download.cover.jpg",
        "song.m4a.download.part",
        "Song.m4a.downloaded",
        "Song.jpg",
    ] {
        fs::write(dir.path().join(name), "junk").unwrap();
    }
    let target = TargetFile::new(
        dir.path().to_owned(),
        "Song",
        "id".to_owned(),
        FileKind::M4a,
    );
    (dir, target)
}

fn finish_with(target: &TargetFile, cancel: &CancellationToken) -> Result<(), MediaError> {
    let tags = NameParts {
        title: "Song".to_owned(),
        artist: "Artist".to_owned(),
    };
    let streams = [target.dir.join(STREAM)];
    finish(target, &streams, &tags, &unbounded_channel().0, cancel)
}

fn names(dir: &TempDir) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn unreadable_cover_does_not_fail_the_file() {
    let (dir, target) = downloaded();
    finish_with(&target, &CancellationToken::new()).unwrap();
    assert_eq!(names(&dir), ["Song.jpg", "Song.m4a", "Song.m4a.downloaded"]);
    let tags = crate::metadata::read_tags(&target.path()).unwrap();
    assert_eq!(tags.title, "Song");
}

#[test]
fn cancelled_finish_keeps_only_the_streams() {
    let (dir, target) = downloaded();
    let cancel = CancellationToken::new();
    cancel.cancel();
    let result = finish_with(&target, &cancel);
    assert!(matches!(result, Err(MediaError::Cancelled)));
    let streams = [STREAM, "Song.m4a.download.id.f141.m4a.part"];
    let users = ["Song.jpg", "Song.m4a.downloaded"];
    assert_eq!(names(&dir), [users[0], streams[0], streams[1], users[1]]);
}

#[test]
fn failed_tag_write_leaves_a_whole_file() {
    let dir = tempdir().unwrap();
    let part = dir.path().join("part");
    let make = || Ok(fs::write(&part, "whole")?);
    let cut_short = || {
        fs::write(&part, "wh").unwrap();
        false
    };
    make_tagged(make, cut_short).unwrap();
    assert_eq!(fs::read(&part).unwrap(), b"whole");
}

#[test]
fn publish_stops_for_a_cancel_and_for_an_existing_file() {
    let dir = tempdir().unwrap();
    let (part, path) = (dir.path().join("part"), dir.path().join("Song.m4a"));
    fs::write(&part, "ours").unwrap();
    let cancel = CancellationToken::new();
    cancel.cancel();
    let result = publish(&part, &path, &cancel);
    assert!(matches!(result, Err(MediaError::Cancelled)));
    assert!(!path.exists());

    fs::write(&path, "theirs").unwrap();
    publish(&part, &path, &CancellationToken::new()).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"theirs");
}

#[test]
fn cover_of_another_video_is_not_used() {
    let (dir, target) = downloaded();
    let other = dir.path().join("Song.m4a.download.other.webp");
    fs::copy(golden("cover.webp"), other).unwrap();
    assert_eq!(target.thumbnails().len(), 1);
}
