use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio_util::sync::CancellationToken;

use super::probe::{
    StatusService, UpdateStatus, YtdlpProbe, YtdlpState, build_status, remove_previous_exe,
    update_status_of,
};
use super::resolver::{self, first_dir_with, is_executable};
use super::rows::{self, RowAction, RowState, short_version};
use crate::process::ExecResult;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn exe_stub() -> Vec<u8> {
    let mut bytes = vec![0; 2048];
    bytes[..2].copy_from_slice(b"MZ");
    bytes
}

fn make_dir(root: &Path, name: &str, files: &[(&str, &[u8])]) -> std::io::Result<PathBuf> {
    let dir = root.join(name);
    fs::create_dir_all(&dir)?;
    for (file, content) in files {
        fs::write(dir.join(file), content)?;
    }
    Ok(dir)
}

#[test]
fn first_dir_with_returns_the_first_dir_holding_the_exe() -> TestResult {
    let root = tempfile::tempdir()?;
    let empty = make_dir(root.path(), "empty", &[])?;
    let has = make_dir(root.path(), "node", &[("node.exe", &exe_stub())])?;
    let found = first_dir_with(&[empty.clone(), has.clone()], &["node.exe"]);
    assert_eq!(found, Some(has));
    assert_eq!(first_dir_with(&[empty], &["node.exe"]), None);
    Ok(())
}

#[test]
fn first_dir_with_rejects_a_file_that_is_not_an_executable() -> TestResult {
    let root = tempfile::tempdir()?;
    let junk = make_dir(root.path(), "junk", &[("yt-dlp.exe", b"dummy")])?;
    let real = make_dir(root.path(), "real", &[("yt-dlp.exe", &exe_stub())])?;
    let found = first_dir_with(&[junk, real.clone()], &["yt-dlp.exe"]);
    assert_eq!(found, Some(real));
    Ok(())
}

#[test]
fn first_dir_with_rejects_a_truncated_executable() -> TestResult {
    let root = tempfile::tempdir()?;
    let cut = make_dir(root.path(), "cut", &[("node.exe", b"MZ\0\0")])?;
    assert_eq!(first_dir_with(&[cut], &["node.exe"]), None);
    Ok(())
}

#[test]
fn is_executable_rejects_missing_and_empty_files() -> TestResult {
    let root = tempfile::tempdir()?;
    let path = root.path().join("probe.exe");
    assert!(!is_executable(&path));
    fs::write(&path, "")?;
    assert!(!is_executable(&path));
    Ok(())
}

#[test]
fn tool_dirs_are_app_local_vendor_folders_without_duplicates() {
    let dirs = resolver::tool_dirs();
    let shipped = crate::storage::app_paths::exe_dir().join("vendor");
    assert_eq!(dirs.first(), Some(&shipped));
    assert!(dirs.iter().all(|dir| dir.ends_with("vendor")));
    assert!(dirs.contains(&resolver::vendor_dir()));
    let path = std::env::var_os("PATH").unwrap_or_default();
    assert!(std::env::split_paths(&path).all(|entry| !dirs.contains(&entry)));
}

#[test]
fn duplicate_dirs_are_dropped_ignoring_case() {
    let dirs = [r"C:\App\vendor", r"c:\app\VENDOR", r"C:\Other\vendor"].map(PathBuf::from);
    assert_eq!(resolver::dedup(dirs.to_vec()).len(), 2);
}

#[test]
fn ytdlp_exe_or_default_is_always_an_absolute_command() {
    let exe = resolver::ytdlp_exe_or_default();
    assert!(exe.is_absolute());
    assert!(exe.ends_with("yt-dlp.exe"));
}

fn state(found: bool, update_status: UpdateStatus) -> YtdlpState {
    YtdlpState {
        found,
        version: found.then(|| "2026.08.01".to_owned()),
        update_status,
        path: found.then(|| PathBuf::from(r"C:\app\vendor\yt-dlp.exe")),
    }
}

#[tokio::test]
async fn status_is_cached_until_refresh_or_reset() {
    let calls = AtomicUsize::new(0);
    let service = StatusService::new(|_| {
        calls.fetch_add(1, Ordering::SeqCst);
        std::future::ready(state(true, UpdateStatus::UpToDate))
    });
    let cancel = CancellationToken::new();
    assert_eq!(service.current(), None);
    service.get(false, &cancel).await;
    service.get(false, &cancel).await;
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    service.get(true, &cancel).await;
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    service.reset();
    service.get(false, &cancel).await;
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn a_cancelled_probe_is_not_cached() {
    let service = StatusService::new(|_| std::future::ready(state(false, UpdateStatus::Skipped)));
    let cancel = CancellationToken::new();
    cancel.cancel();
    service.get(false, &cancel).await;
    assert_eq!(service.current(), None);
}

#[tokio::test]
async fn probe_skips_update_when_ytdlp_missing() {
    let probe = YtdlpProbe::default();
    let calls = AtomicUsize::new(0);
    let status = build_status(probe, || {
        calls.fetch_add(1, Ordering::SeqCst);
        std::future::ready(UpdateStatus::Updated)
    })
    .await;
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(!status.found);
    assert_eq!(status.update_status, UpdateStatus::Skipped);
}

#[tokio::test]
async fn probe_runs_update_when_ytdlp_present() {
    let probe = YtdlpProbe {
        found: true,
        version: Some("2026.08.01".to_owned()),
        path: None,
    };
    let status = build_status(probe, || std::future::ready(UpdateStatus::Updated)).await;
    assert_eq!(status.update_status, UpdateStatus::Updated);
}

#[test]
fn previous_exe_is_removed_and_the_current_one_kept() -> TestResult {
    let root = tempfile::tempdir()?;
    let files: [(&str, &[u8]); 2] = [("yt-dlp.exe", b"new"), ("yt-dlp.exe.old", b"old")];
    let dir = make_dir(root.path(), "vendor", &files)?;
    remove_previous_exe(&dir.join("yt-dlp.exe"));
    assert!(dir.join("yt-dlp.exe").exists());
    assert!(!dir.join("yt-dlp.exe.old").exists());
    Ok(())
}

#[test]
fn update_output_decides_the_status() {
    let of = |stdout: &str, exit_code| {
        update_status_of(&ExecResult {
            stdout: stdout.to_owned(),
            stderr: String::new(),
            exit_code,
        })
    };
    assert_eq!(of("updated YT-DLP to 2", 0), UpdateStatus::Updated);
    assert_eq!(of("yt-dlp is up to date", 0), UpdateStatus::UpToDate);
    assert_eq!(of("Updated yt-dlp", 1), UpdateStatus::Failed);
}

fn row(status: &YtdlpState) -> Option<rows::DependencyRow> {
    let mut built = rows::build(status);
    assert_eq!(built.len(), 1);
    built.pop()
}

#[test]
fn missing_node_and_ffmpeg_are_not_problems() -> TestResult {
    let row = row(&state(true, UpdateStatus::UpToDate)).ok_or("no row")?;
    assert_eq!(row.label, "yt-dlp");
    assert_eq!(row.state, RowState::Ok);
    assert_eq!(row.summary, "yt-dlp 2026.08.01");
    assert_eq!(row.message, "Version 2026.08.01 -- up to date");
    assert!(!row.has_action());
    assert_eq!(row.resolved_from, state(true, UpdateStatus::UpToDate).path);
    Ok(())
}

#[test]
fn missing_ytdlp_is_an_error_offering_an_install() -> TestResult {
    let row = row(&state(false, UpdateStatus::Skipped)).ok_or("no row")?;
    assert_eq!(row.state, RowState::Error);
    assert_eq!(row.action, RowAction::InstallYtdlp);
    assert_eq!(row.action_label(), "Install");
    assert!(row.help_url.is_some());
    assert_eq!(row.resolved_from, None);
    Ok(())
}

#[test]
fn failed_update_is_a_warning_offering_retry() -> TestResult {
    let row = row(&state(true, UpdateStatus::Failed)).ok_or("no row")?;
    assert_eq!(row.state, RowState::Warn);
    assert_eq!(row.action, RowAction::RetryYtdlpUpdate);
    assert_eq!(row.action_label(), "Retry");
    assert_eq!(row.summary, "yt-dlp 2026.08.01 (update failed)");
    Ok(())
}

#[test]
fn short_version_keeps_only_the_leading_version_number() {
    let cases = [
        (Some("8.1.2-full_build-www.gyan.dev"), "8.1.2"),
        (Some("2026.08.01"), "2026.08.01"),
        (Some("v22.11.0"), "22.11.0"),
        (Some("7.1"), "7.1"),
        (Some("N-119346-g1a2b3c"), "N-119346-g1a2b3c"),
        (Some(""), ""),
        (None, ""),
    ];
    for (input, expected) in cases {
        assert_eq!(short_version(input), expected, "{input:?}");
    }
}
