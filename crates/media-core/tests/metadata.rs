// Only the box helpers are used here; the reader itself expects the muxer's exact layout.
#[allow(dead_code)]
#[path = "support/progressive_mp4.rs"]
mod progressive_mp4;

use std::{
    fs,
    path::{Path, PathBuf},
};

use lofty::{file::TaggedFileExt, probe::Probe};
use media_core::{
    media::cover_jpeg,
    metadata::{
        BackfillReport, correction_for, cover_for, find_candidates, is_taggable, read_tags, run,
        try_write_tags,
    },
    model::NameParts,
};
use progressive_mp4::{boxes, number};
use tempfile::{TempDir, tempdir};
use tokio_util::sync::CancellationToken;

const SAMPLES: [&str; 4] = [
    "tag-audio.m4a",
    "tag-video.mp4",
    "tag-audio.mp3",
    "tag-audio.flac",
];
const RAW_TITLE: &str =
    "Hài Kịch \"Bài Học Nhớ Đời\" | PBN 123 | Việt Hương, Chí Tài, Thúy Nga, Hoài Tâm";
const CAST: &str = "Việt Hương, Chí Tài, Thúy Nga, Hoài Tâm";

fn golden(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/media")
        .join(name)
}

fn copy(dir: &TempDir, sample: &str, name: &str) -> PathBuf {
    let path = dir.path().join(name);
    fs::write(&path, fs::read(golden(sample)).unwrap()).unwrap();
    path
}

fn parts(title: &str, artist: &str) -> NameParts {
    NameParts {
        title: title.to_owned(),
        artist: artist.to_owned(),
    }
}

fn jpeg(dir: &TempDir, name: &str) -> PathBuf {
    let path = dir.path().join(name);
    fs::write(&path, cover_jpeg(&golden("cover.webp")).unwrap()).unwrap();
    path
}

fn untagged_mp3(dir: &TempDir, name: &str) -> PathBuf {
    let path = dir.path().join(name);
    let bytes = fs::read(golden("tag-audio.mp3")).unwrap();
    fs::write(&path, mp3_audio(&bytes)).unwrap();
    path
}

fn pictures(path: &Path) -> usize {
    let file = Probe::new(std::io::BufReader::new(fs::File::open(path).unwrap()))
        .guess_file_type()
        .unwrap()
        .read()
        .unwrap();
    file.tags().iter().map(|tag| tag.pictures().len()).sum()
}

/// The MP3 frames without the ID3v2 header or ID3v1 trailer.
fn mp3_audio(bytes: &[u8]) -> &[u8] {
    let mut audio = bytes;
    if audio.starts_with(b"ID3") {
        let size = audio[6..10]
            .iter()
            .fold(0, |n, &b| (n << 7) | usize::from(b));
        audio = &audio[10 + size..];
    }
    match audio.len().checked_sub(128) {
        Some(at) if audio[at..].starts_with(b"TAG") => &audio[..at],
        _ => audio,
    }
}

fn flac_audio(bytes: &[u8]) -> &[u8] {
    let mut at = 4;
    loop {
        let last = bytes[at] & 0x80 != 0;
        at += 4 + number(bytes, at + 1, 3) as usize;
        if last {
            return &bytes[at..];
        }
    }
}

fn child<'a>(data: &'a [u8], path: &str) -> Option<&'a [u8]> {
    path.split('/').try_fold(data, |current, name| {
        boxes(current)
            .into_iter()
            .find(|(kind, _)| kind == name.as_bytes())
            .map(|(_, body)| body)
    })
}

/// Every track's handler, timing tables and per-sample md5; chunk offsets may move.
fn tracks(file: &[u8]) -> Vec<Vec<String>> {
    let moov = child(file, "moov").unwrap();
    let traks = boxes(moov).into_iter().filter(|(kind, _)| kind == b"trak");
    traks.map(|(_, trak)| track(file, trak)).collect()
}

fn track(file: &[u8], trak: &[u8]) -> Vec<String> {
    let stbl = child(trak, "mdia/minf/stbl").unwrap();
    let mut found = vec![format!("{:?}", &child(trak, "mdia/hdlr").unwrap()[8..12])];
    for table in [
        child(trak, "mdia/mdhd"),
        child(trak, "edts/elst"),
        child(stbl, "stts"),
        child(stbl, "ctts"),
        child(stbl, "stss"),
    ] {
        found.push(format!("{table:?}"));
    }
    let (offsets, width) = match child(stbl, "stco") {
        Some(stco) => (stco, 4),
        None => (child(stbl, "co64").unwrap(), 8),
    };
    let (stsc, stsz) = (child(stbl, "stsc").unwrap(), child(stbl, "stsz").unwrap());
    let mut sample = 0;
    for chunk in 0..number(offsets, 4, 4) as usize {
        let per_chunk = (0..number(stsc, 4, 4) as usize)
            .take_while(|i| number(stsc, 8 + i * 12, 4) as usize <= chunk + 1)
            .map(|i| number(stsc, 12 + i * 12, 4))
            .last()
            .unwrap();
        let mut at = number(offsets, 8 + chunk * width, width) as usize;
        for _ in 0..per_chunk {
            let size = match number(stsz, 4, 4) {
                0 => number(stsz, 12 + sample * 4, 4),
                uniform => uniform,
            } as usize;
            found.push(format!("{:x}", md5::compute(&file[at..at + size])));
            (at, sample) = (at + size, sample + 1);
        }
    }
    found
}

#[test]
fn tags_round_trip_in_every_format() {
    let dir = tempdir().unwrap();
    for sample in SAMPLES.into_iter().chain(["tag-audio.ogg"]) {
        let path = copy(&dir, sample, sample);
        assert_eq!(read_tags(&path), Some(parts("Raw Title", "Raw Uploader")));
        let new = parts("Bài Học", "Việt Hương");
        assert!(try_write_tags(&path, Some(&new), None), "{sample}");
        assert_eq!(read_tags(&path), Some(new), "{sample}");
    }
}

#[test]
fn vietnamese_text_round_trips() {
    let dir = tempdir().unwrap();
    let path = untagged_mp3(&dir, "song.mp3");
    let new = parts("hài kịch", "Thúy Nga");
    assert!(try_write_tags(&path, Some(&new), None));
    assert_eq!(read_tags(&path), Some(new));
}

#[test]
fn cover_alone_leaves_title_and_artist() {
    let dir = tempdir().unwrap();
    for sample in SAMPLES.into_iter().chain(["tag-audio.ogg"]) {
        let path = copy(&dir, sample, sample);
        assert!(try_write_tags(&path, None, Some(&jpeg(&dir, "cover.jpg"))));
        assert_eq!(read_tags(&path), Some(parts("Raw Title", "Raw Uploader")));
        assert_eq!(pictures(&path), 1, "{sample}");
    }
}

#[test]
fn nothing_to_write_leaves_the_file_untouched() {
    let dir = tempdir().unwrap();
    let path = copy(&dir, "tag-audio.mp3", "song.mp3");
    let before = fs::read(&path).unwrap();
    let not_an_image = dir.path().join("bad.jpg");
    fs::write(&not_an_image, "not an image at all").unwrap();
    assert!(!try_write_tags(&path, None, None));
    assert!(!try_write_tags(&path, None, Some(&not_an_image)));
    assert!(!try_write_tags(
        &path,
        None,
        Some(&dir.path().join("no.jpg"))
    ));
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn unreadable_files_are_reported_not_thrown() {
    let dir = tempdir().unwrap();
    let new = parts("T", "A");
    let junk = dir.path().join("notaudio.webm");
    fs::write(&junk, "definitely not media").unwrap();
    assert!(!try_write_tags(&junk, Some(&new), None));
    assert_eq!(read_tags(&junk), None);
    assert!(!try_write_tags(
        &dir.path().join("nope.mp3"),
        Some(&new),
        None
    ));
}

#[test]
fn untagged_file_reads_as_empty_strings() {
    let dir = tempdir().unwrap();
    let path = untagged_mp3(&dir, "song.mp3");
    assert_eq!(read_tags(&path), Some(parts("", "")));
}

#[test]
fn id3v1_and_id3v2_both_show_the_new_title() {
    let dir = tempdir().unwrap();
    let path = copy(&dir, "tag-audio.mp3", "song.mp3");
    let mut old = [0; 128];
    old[..12].copy_from_slice(b"TAGOld Title");
    let mut bytes = fs::read(&path).unwrap();
    bytes.extend_from_slice(&old);
    fs::write(&path, bytes).unwrap();

    assert!(try_write_tags(&path, Some(&parts("New", "Who")), None));
    let file = lofty::read_from_path(&path).unwrap();
    assert_eq!(file.tags().len(), 2);
    for tag in file.tags() {
        assert_eq!(tag.get_string(lofty::tag::ItemKey::TrackTitle), Some("New"));
    }
}

#[test]
fn fragmented_mp4_is_refused_and_left_byte_identical() {
    let dir = tempdir().unwrap();
    let path = copy(&dir, "audio-stereo.m4a", "song.mp3.part");
    let before = fs::read(&path).unwrap();
    assert!(!try_write_tags(&path, Some(&parts("T", "A")), None));
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn box_walk_handles_large_and_open_sizes() {
    let dir = tempdir().unwrap();
    let original = fs::read(golden("tag-audio.m4a")).unwrap();
    let large_moof = *b"\0\0\0\x01moof\0\0\0\0\0\0\0\x10";
    let open_moof = *b"\0\0\0\0moof";
    let truncated = *b"\0\0\x10\0free";
    for (i, tail) in [&large_moof[..], &open_moof, &truncated]
        .into_iter()
        .enumerate()
    {
        let path = dir.path().join(format!("{i}.m4a"));
        let bytes = [&original[..], tail].concat();
        fs::write(&path, &bytes).unwrap();
        assert!(!try_write_tags(&path, Some(&parts("T", "A")), None), "{i}");
        assert_eq!(fs::read(&path).unwrap(), bytes, "{i}");
    }
}

#[test]
fn tagging_keeps_audio_bytes_and_chapters() {
    let dir = tempdir().unwrap();
    let cover = jpeg(&dir, "cover.jpg");
    for sample in SAMPLES {
        let path = copy(&dir, sample, sample);
        let before = fs::read(&path).unwrap();
        assert!(try_write_tags(
            &path,
            Some(&parts("Bài Học", "Việt Hương")),
            Some(&cover)
        ));
        let after = fs::read(&path).unwrap();
        match path.extension().and_then(|e| e.to_str()).unwrap() {
            "mp3" => assert_eq!(mp3_audio(&after), mp3_audio(&before)),
            "flac" => assert_eq!(flac_audio(&after), flac_audio(&before)),
            _ => {
                let old = tracks(&before);
                assert_eq!(tracks(&after), old, "{sample}");
                let text = format!("{:?}", b"text");
                assert!(old.iter().any(|t| t[0] == text), "{sample}");
                let chapters = child(&before, "moov/udta/chpl");
                assert!(chapters.is_some(), "{sample}");
                assert_eq!(child(&after, "moov/udta/chpl"), chapters, "{sample}");
            }
        }
    }
}

#[test]
fn rewriting_cover_leaves_exactly_one_picture() {
    let dir = tempdir().unwrap();
    let cover = jpeg(&dir, "cover.jpg");
    for sample in SAMPLES {
        let path = copy(&dir, sample, sample);
        for _ in 0..3 {
            assert!(try_write_tags(&path, None, Some(&cover)));
            assert_eq!(pictures(&path), 1, "{sample}");
        }
    }
}

#[test]
fn part_extension_is_tagged_by_content() {
    let dir = tempdir().unwrap();
    let cover = jpeg(&dir, "cover.jpg");
    for (sample, name) in [
        ("tag-audio.mp3", "a.mp3.part"),
        ("tag-video.mp4", "a.mp4.part"),
    ] {
        let path = copy(&dir, sample, name);
        let new = parts("T", "A");
        assert!(try_write_tags(&path, Some(&new), Some(&cover)), "{name}");
        assert_eq!(read_tags(&path), Some(new));
        assert_eq!(pictures(&path), 1);
    }
}

#[test]
fn correction_recovers_title_and_cast_once() {
    let first = correction_for(&parts(RAW_TITLE, "Thuy Nga")).unwrap();
    assert_eq!(first, parts("Bài Học Nhớ Đời", CAST));
    assert_eq!(correction_for(&first), None);
}

#[test]
fn correction_replaces_the_channel_name_with_the_cast() {
    let raw = "Hài Kịch \"Cha Già Dấu Yêu\" | PBN 106 | Chí Tài, Việt Hương, Hoài Tâm, Thúy Nga";
    let correction = correction_for(&parts(raw, "Thuy Nga")).unwrap();
    assert_eq!(correction.title, "Cha Già Dấu Yêu");
    assert_ne!(correction.artist, "Thuy Nga");
}

#[test]
fn correction_is_none_when_there_is_nothing_to_fix() {
    for (title, artist) in [
        ("Bài Học Nhớ Đời", CAST),
        ("[Gala cười] Kẻ trộm đêm 30", "VTV Go"),
        ("", "VTV Go"),
        ("   ", "VTV Go"),
    ] {
        assert_eq!(correction_for(&parts(title, artist)), None, "{title}");
    }
}

#[test]
fn only_containers_tagged_on_download_are_taggable() {
    for name in ["a.m4a", "a.MP3", "a.mp4", "a.m4v", "a.flac", "a.ogg"] {
        assert!(is_taggable(Path::new(name)), "{name}");
    }
    for name in ["a.webm", "a.opus", "a.webp", "a.mka", "mp3"] {
        assert!(!is_taggable(Path::new(name)), "{name}");
    }
}

#[test]
fn candidates_are_sorted_taggable_files_of_one_folder() {
    let dir = tempdir().unwrap();
    for name in ["b.mp3", "C.m4a", "a.FLAC", "x.jpg"] {
        fs::write(dir.path().join(name), "").unwrap();
    }
    fs::create_dir(dir.path().join("sub.mp3")).unwrap();
    fs::write(dir.path().join("sub.mp3/d.mp3"), "").unwrap();
    let expected = ["a.FLAC", "b.mp3", "C.m4a"].map(|name| dir.path().join(name));
    assert_eq!(find_candidates(dir.path()).unwrap(), expected);
}

fn make_track(dir: &TempDir, stem: &str, title: &str, artist: &str) -> PathBuf {
    let path = untagged_mp3(dir, &format!("{stem}.mp3"));
    assert!(try_write_tags(&path, Some(&parts(title, artist)), None));
    jpeg(dir, &format!("{stem}.jpg"));
    path
}

fn backfill(paths: &[PathBuf]) -> BackfillReport {
    run(paths, |_| {}, &CancellationToken::new())
}

#[test]
fn cover_is_only_the_sibling_with_the_same_stem() {
    let dir = tempdir().unwrap();
    let path = untagged_mp3(&dir, "song.mp3");
    jpeg(&dir, "unrelated.jpg");
    assert_eq!(cover_for(&path), None);
    let cover = jpeg(&dir, "song.jpg");
    assert_eq!(cover_for(&path), Some(cover));
}

#[test]
fn backfill_embeds_the_stray_cover_then_deletes_it() {
    let dir = tempdir().unwrap();
    let path = make_track(&dir, "track", RAW_TITLE, "Thuy Nga");
    let mut messages = Vec::new();
    let report = run(
        std::slice::from_ref(&path),
        |m| messages.push(m.to_owned()),
        &CancellationToken::new(),
    );
    assert_eq!((report.updated, report.covers_embedded), (1, 1));
    assert_eq!(cover_for(&path), None);
    assert_eq!(pictures(&path), 1);
    assert_eq!(read_tags(&path), Some(parts("Bài Học Nhớ Đời", CAST)));
    assert_eq!(messages, [format!("Fixed: Bài Học Nhớ Đời - {CAST}")]);
}

#[test]
fn backfill_repairs_cover_art_when_the_tag_is_already_correct() {
    let dir = tempdir().unwrap();
    let path = make_track(&dir, "ok", "Bài Học Nhớ Đời", CAST);
    let report = backfill(std::slice::from_ref(&path));
    assert_eq!((report.covers_embedded, report.already_correct), (1, 0));
    assert_eq!(cover_for(&path), None);
}

#[test]
fn second_backfill_run_changes_nothing() {
    let dir = tempdir().unwrap();
    let paths = [make_track(&dir, "again", RAW_TITLE, "Thuy Nga")];
    backfill(&paths);
    let before = fs::read(&paths[0]).unwrap();
    let second = backfill(&paths);
    let expected = BackfillReport {
        scanned: 1,
        updated: 0,
        already_correct: 1,
        failed: 0,
        covers_embedded: 0,
    };
    assert_eq!(second, expected);
    assert_eq!(fs::read(&paths[0]).unwrap(), before);
}

#[test]
fn backfill_keeps_the_cover_it_could_not_embed_and_carries_on() {
    let dir = tempdir().unwrap();
    let broken = dir.path().join("broken.mp3");
    fs::write(&broken, "not audio at all").unwrap();
    let cover = jpeg(&dir, "broken.jpg");
    let bad_cover = make_track(&dir, "bad", RAW_TITLE, "Thuy Nga");
    fs::write(dir.path().join("bad.jpg"), "not an image at all").unwrap();

    let report = backfill(&[broken, bad_cover]);

    assert_eq!((report.failed, report.updated), (1, 1));
    assert_eq!(report.covers_embedded, 0);
    assert!(cover.exists() && dir.path().join("bad.jpg").exists());
}

#[test]
fn cancelled_backfill_stops_between_files() {
    let dir = tempdir().unwrap();
    let paths = ["one", "two"].map(|stem| make_track(&dir, stem, RAW_TITLE, "Thuy Nga"));
    let cancel = CancellationToken::new();
    let report = run(&paths, |_| cancel.cancel(), &cancel);
    assert_eq!((report.scanned, report.updated), (1, 1));
    assert!(cover_for(&paths[1]).is_some());
}
