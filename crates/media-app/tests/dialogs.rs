//! The Fix metadata and About pages, on real files.

mod support;

use std::fs;
use std::path::{Path, PathBuf};

use eframe::egui::Key;
use media_core::metadata::{read_tags, try_write_tags};
use media_core::model::NameParts;
use support::*;

fn golden(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../media-core/tests/golden/media")
        .join(name)
}

fn parts(title: &str, artist: &str) -> NameParts {
    NameParts {
        title: title.to_owned(),
        artist: artist.to_owned(),
    }
}

/// A real file in `folder` that carries this title and artist.
#[track_caller]
fn tagged(folder: &Path, name: &str, tags: &NameParts) -> PathBuf {
    let path = folder.join(name);
    fs::copy(golden("tag-audio.mp3"), &path).expect("sample copied");
    assert!(try_write_tags(&path, Some(tags), None), "sample tagged");
    path
}

fn open_metadata() -> Window {
    let mut window = Window::ready(backend());
    window.click("Settings");
    window.click("Fix metadata");
    window
}

fn choose_file(window: &mut Window, path: &Path) {
    window.harness.state_mut().choose_metadata_file(path);
    // Shows that it is busy.
    window.harness.step();
}

fn value(window: &Window, label: &str) -> String {
    window.element(label).value().unwrap_or_default()
}

#[test]
fn one_file_shows_its_tag_and_saves_the_edit() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = tagged(dir.path(), "bài hát.mp3", &parts("Raw title", "Channel"));
    let mut window = open_metadata();
    assert!(window.shows("No file chosen"));
    assert!(!window.is_enabled("Title"), "no typing without a file");
    assert!(!window.is_enabled("Save"), "no saving without a file");

    choose_file(&mut window, &path);
    window.wait_until("the tag is read", |window| {
        window.shows("Title") && value(window, "Title") == "Raw title"
    });
    assert_eq!(value(&window, "Artist"), "Channel");
    assert!(window.shows("bài hát.mp3") && window.is_enabled("Save"));
    window.type_into("Title", "   ");
    assert!(!window.is_enabled("Save"), "a blank title cannot be saved");
    window.type_into("Title", "  Người ấy ");
    window.type_into("Artist", "Hoài Linh");
    window.click("Save");
    window.see("Saved.");
    let saved = read_tags(&path);
    assert_eq!(saved, Some(parts("Người ấy", "Hoài Linh")), "trimmed");
}

#[test]
fn fragmented_mp4_is_refused_and_unchanged() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("raw.mp4");
    fs::copy(golden("video-h264.mp4"), &path).expect("sample copied");
    let before = fs::read(&path).expect("sample");
    let mut window = open_metadata();
    choose_file(&mut window, &path);
    window.wait_until("the file is read", |window| {
        window.is_enabled("Choose file...")
    });
    window.type_into("Title", "New");
    window.click("Save");
    window.see("Could not write metadata for this file.");
    assert_eq!(fs::read(&path).ok(), Some(before), "not one byte changed");
}

#[test]
fn unreadable_file_says_so() {
    let mut window = open_metadata();
    choose_file(&mut window, &golden("cover.webp"));
    window.see("Could not read the metadata of this file.");
}

#[test]
fn folder_is_repaired_only_after_ok() {
    let dir = tempfile::tempdir().expect("temp dir");
    let raw = parts("Song (Official Video)", "Band - Topic");
    let path = tagged(dir.path(), "a.mp3", &raw);
    let right = tagged(dir.path(), "b.mp3", &parts("Other", "Singer"));
    let image = dir.path().join("a.jpg");
    let jpeg = media_core::media::cover_jpeg(&golden("cover.webp")).expect("cover");
    fs::write(&image, jpeg).expect("image written");
    let question = format!(
        "Rewrite the embedded title and artist on 2 file(s) in\n{}?\n\n1 of them have a leftover \
         .jpg beside them. Those images will be embedded as cover art and then deleted.\n\n\
         Files whose tag is already correct are left untouched.",
        dir.path().display()
    );

    let mut window = open_metadata();
    window
        .harness
        .state_mut()
        .choose_metadata_folder(dir.path());
    window.see(&question);
    window.click("Cancel");
    assert!(window.shows("Choose folder..."));
    assert_eq!(read_tags(&path), Some(raw), "Cancel writes nothing");
    assert!(image.exists(), "Cancel deletes nothing");

    window
        .harness
        .state_mut()
        .choose_metadata_folder(dir.path());
    window.see(&question);
    window.click("OK");
    window.see("Updated 1, already correct 1, cover art 1 of 2.");
    assert_eq!(read_tags(&path), Some(parts("Song", "Band")), "repaired");
    assert_eq!(read_tags(&right), Some(parts("Other", "Singer")), "kept");
    assert!(!image.exists(), "the embedded image is gone");
}

#[test]
fn folder_without_media_asks_nothing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut window = open_metadata();
    window
        .harness
        .state_mut()
        .choose_metadata_folder(dir.path());
    window.see("No taggable audio or video files in that folder.");
    assert!(!window.shows("OK"), "no question");
}

#[test]
fn reopened_page_starts_empty() {
    let mut window = open_metadata();
    choose_file(&mut window, &golden("tag-audio.mp3"));
    window.see("tag-audio.mp3");
    window.wait_until("idle", |window| window.is_enabled("Choose file..."));
    window.click("Back");
    window.click("Fix metadata");
    assert!(window.shows("No file chosen") && !window.shows("tag-audio.mp3"));
}

#[test]
fn about_names_the_versions_and_licenses() {
    let mut window = Window::ready(backend());
    window.click("Settings");
    window.click("About");
    for text in [
        concat!("Version ", env!("CARGO_PKG_VERSION")),
        "yt-dlp 2026.01.02",
        "MP3 files are made with LAME, which is licensed under the LGPL.",
        "LAME website",
    ] {
        assert!(window.shows(text), "{text}");
    }
}

#[test]
fn escape_goes_back_one_page_at_a_time() {
    let mut window = Window::ready(backend());
    window.click("Settings");
    window.click("About");
    window.harness.key_press(Key::Escape);
    window.harness.run_steps(3);
    assert!(window.shows("Appearance"), "the settings");
    window.harness.key_press(Key::Escape);
    window.harness.run_steps(3);
    assert!(window.shows("Paste a YouTube link"), "the first page");
}
