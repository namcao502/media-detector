use std::fs;
use std::path::Path;

use super::app_paths::{choose_home, existing_or_default};
use super::output_paths;
use super::settings::{AppSettings, DEFAULT_CONCURRENCY, Theme};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn loaded(bytes: &[u8]) -> Result<AppSettings, std::io::Error> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("settings.json");
    fs::write(&file, bytes)?;
    Ok(AppSettings::load_from(&file))
}

#[test]
fn load_returns_defaults_when_file_missing() -> TestResult {
    let dir = tempfile::tempdir()?;
    let settings = AppSettings::load_from(&dir.path().join("none.json"));
    assert_eq!(settings.theme, Theme::System);
    assert!(settings.clean_names);
    assert_eq!(settings.output_dir, None);
    assert_eq!(settings.playlist_concurrency, DEFAULT_CONCURRENCY);
    Ok(())
}

#[test]
fn save_then_load_round_trips() -> TestResult {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("data").join("settings.json");
    let settings = AppSettings {
        theme: Theme::Dark,
        clean_names: false,
        output_dir: Some(r"C:\Music".to_owned()),
        playlist_concurrency: 2,
    };
    settings.save_to(&file);
    assert_eq!(AppSettings::load_from(&file), settings);
    Ok(())
}

#[test]
fn load_returns_defaults_for_corrupt_json() -> TestResult {
    assert_eq!(loaded(b"{ not json")?, AppSettings::default());
    Ok(())
}

#[test]
fn load_accepts_settings_written_by_csharp() -> TestResult {
    let text = "{\r\n  \"Theme\": \"Light\",\r\n  \"CleanNames\": true,\r\n  \
                \"OutputDir\": \"C:\\\\Nh\\u1ea1c\",\r\n  \"PlaylistConcurrency\": 8\r\n}";
    let settings = loaded(text.as_bytes())?;
    assert_eq!(settings.theme, Theme::Light);
    assert!(settings.clean_names);
    assert_eq!(settings.output_dir.as_deref(), Some("C:\\Nh\u{1ea1}c"));
    assert_eq!(settings.playlist_concurrency, 8);
    Ok(())
}

#[test]
fn load_accepts_utf8_bom() -> TestResult {
    let settings = loaded(b"\xEF\xBB\xBF{\"Theme\":\"Dark\"}")?;
    assert_eq!(settings.theme, Theme::Dark);
    Ok(())
}

#[test]
fn one_bad_value_keeps_the_other_settings() -> TestResult {
    let settings = loaded(br#"{"Theme":"Purple","CleanNames":false,"Extra":1}"#)?;
    assert_eq!(settings.theme, Theme::System);
    assert!(!settings.clean_names);
    assert_eq!(settings.playlist_concurrency, DEFAULT_CONCURRENCY);
    Ok(())
}

#[test]
fn saved_file_uses_the_csharp_keys() -> TestResult {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("settings.json");
    AppSettings::default().save_to(&file);
    let expected = "{\n  \"Theme\": \"System\",\n  \"CleanNames\": true,\n  \
                    \"OutputDir\": null,\n  \"PlaylistConcurrency\": 5\n}";
    assert_eq!(fs::read_to_string(file)?, expected);
    Ok(())
}

#[test]
fn legacy_file_is_read_only_until_the_new_one_exists() -> TestResult {
    let (current, legacy) = (tempfile::tempdir()?, tempfile::tempdir()?);
    let pick = || existing_or_default(current.path(), legacy.path(), "settings.json");
    assert_eq!(pick(), current.path().join("settings.json"));
    fs::write(legacy.path().join("settings.json"), "{}")?;
    assert_eq!(pick(), legacy.path().join("settings.json"));
    fs::write(current.path().join("settings.json"), "{}")?;
    assert_eq!(pick(), current.path().join("settings.json"));
    Ok(())
}

#[test]
fn home_is_the_folder_holding_cargo_lock() -> TestResult {
    let root = tempfile::tempdir()?;
    fs::write(root.path().join("Cargo.lock"), "")?;
    let exe_dir = root.path().join("target").join("debug");
    fs::create_dir_all(&exe_dir)?;
    assert_eq!(choose_home(&exe_dir, Path::new("unused")), root.path());
    Ok(())
}

#[test]
fn home_is_beside_a_writable_exe_without_cargo_lock() -> TestResult {
    let exe_dir = tempfile::tempdir()?;
    assert_eq!(
        choose_home(exe_dir.path(), Path::new("unused")),
        exe_dir.path()
    );
    assert_eq!(fs::read_dir(exe_dir.path())?.count(), 0);
    Ok(())
}

#[test]
fn home_falls_back_when_the_exe_folder_cannot_be_written() -> TestResult {
    let dir = tempfile::tempdir()?;
    let not_a_folder = dir.path().join("file");
    fs::write(&not_a_folder, "")?;
    let fallback = dir.path().join("fallback");
    assert_eq!(choose_home(&not_a_folder, &fallback), fallback);
    Ok(())
}

#[test]
fn default_dir_is_documents_media_detector() {
    let dir = output_paths::default_dir();
    assert!(dir.ends_with("MediaDetector"));
    assert!(dir.is_absolute());
}

#[test]
fn resolve_falls_back_to_default_for_unusable_input() {
    for custom in [
        None,
        Some(""),
        Some("   "),
        Some(r"relative\path"),
        Some(".."),
    ] {
        assert_eq!(output_paths::resolve(custom), output_paths::default_dir());
    }
}

#[test]
fn resolve_honours_an_absolute_path() -> TestResult {
    let dir = tempfile::tempdir()?;
    let text = dir.path().to_string_lossy();
    assert_eq!(output_paths::resolve(Some(&text)), dir.path());
    Ok(())
}

#[test]
fn ensure_created_creates_the_directory() -> TestResult {
    let dir = tempfile::tempdir()?;
    let target = dir.path().join("a").join("b");
    let made = output_paths::ensure_created(Some(&target.to_string_lossy()))?;
    assert_eq!(made, target);
    assert!(target.is_dir());
    Ok(())
}

#[test]
fn open_in_explorer_reports_a_missing_folder() {
    let missing = Path::new(r"C:\definitely\not\a\real\folder\xyz");
    let error = output_paths::open_in_explorer(missing)
        .err()
        .unwrap_or_default();
    assert!(error.contains("no longer exists"));
    assert!(output_paths::open_in_explorer(Path::new("")).is_err());
}
