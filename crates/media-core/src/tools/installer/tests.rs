use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::time::Duration;

use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::{YTDLP_RELEASE_URL, install_from, progress_line};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const MIB: u64 = 1024 * 1024;

fn exe_bytes(len: usize) -> Vec<u8> {
    let mut bytes = vec![0; len];
    bytes[..2].copy_from_slice(b"MZ");
    bytes
}

/// Answers one request, then holds the connection open for `stall`.
fn serve(status: &str, declared: usize, body: Vec<u8>, stall: Duration) -> std::io::Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let url = format!("http://{}/yt-dlp.exe", listener.local_addr()?);
    let head =
        format!("HTTP/1.1 {status}\r\nContent-Length: {declared}\r\nConnection: close\r\n\r\n");
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let _ = stream.read(&mut [0; 4096]);
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(&body);
        let _ = stream.flush();
        std::thread::sleep(stall);
    });
    Ok(url)
}

async fn install(url: &str, dir: &Path, cancel: &CancellationToken) -> (bool, Vec<String>) {
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let done = install_from(url, dir, false, &sender, cancel).await;
    drop(sender);
    let mut lines = Vec::new();
    while let Some(line) = receiver.recv().await {
        lines.push(line);
    }
    (done, lines)
}

fn file_names(dir: &Path) -> std::io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir)? {
        names.push(entry?.file_name().to_string_lossy().into_owned());
    }
    Ok(names)
}

#[tokio::test]
async fn interrupted_download_leaves_no_exe() -> TestResult {
    let dir = tempfile::tempdir()?;
    let url = serve("200 OK", 10_000, exe_bytes(3000), Duration::ZERO)?;
    let (done, lines) = install(&url, dir.path(), &CancellationToken::new()).await;
    assert!(!done);
    assert!(file_names(dir.path())?.is_empty());
    assert!(lines.iter().any(|line| line.starts_with("Failed: ")));
    assert!(lines.iter().any(|line| line.contains("by hand")));
    Ok(())
}

#[tokio::test]
async fn failed_download_keeps_the_existing_exe() -> TestResult {
    let dir = tempfile::tempdir()?;
    fs::write(dir.path().join("yt-dlp.exe"), "old")?;
    for (status, body) in [
        ("404 Not Found", exe_bytes(2048)),
        ("200 OK", vec![b'<'; 2048]),
    ] {
        let url = serve(status, body.len(), body, Duration::ZERO)?;
        let (done, _) = install(&url, dir.path(), &CancellationToken::new()).await;
        assert!(!done, "{status}");
        assert_eq!(file_names(dir.path())?, ["yt-dlp.exe"]);
        assert_eq!(fs::read_to_string(dir.path().join("yt-dlp.exe"))?, "old");
    }
    Ok(())
}

#[tokio::test]
async fn cancel_interrupts_a_stalled_download() -> TestResult {
    let dir = tempfile::tempdir()?;
    let url = serve("200 OK", 10_000, exe_bytes(3000), Duration::from_secs(20))?;
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        trigger.cancel();
    });
    let run = install(&url, dir.path(), &cancel);
    let (done, lines) = tokio::time::timeout(Duration::from_secs(5), run).await?;
    assert!(!done);
    assert!(file_names(dir.path())?.is_empty());
    assert!(lines.iter().any(|line| line == "Cancelled."));
    Ok(())
}

#[tokio::test]
async fn completed_download_replaces_the_exe() -> TestResult {
    let dir = tempfile::tempdir()?;
    let target = dir.path().join("vendor");
    fs::create_dir_all(&target)?;
    fs::write(target.join("yt-dlp.exe"), "old")?;
    let body = exe_bytes(9 * 1024 * 1024);
    let url = serve("200 OK", body.len(), body.clone(), Duration::ZERO)?;
    let (done, lines) = install(&url, &target, &CancellationToken::new()).await;
    assert!(done, "{lines:?}");
    assert_eq!(fs::read(target.join("yt-dlp.exe"))?, body);
    assert_eq!(file_names(&target)?, ["yt-dlp.exe"]);
    let progress = lines.iter().filter(|line| line.ends_with("MB")).count();
    assert_eq!(progress, 2, "{lines:?}");
    Ok(())
}

#[test]
fn release_url_points_at_the_latest_standalone_exe() {
    assert!(YTDLP_RELEASE_URL.starts_with("https://"));
    assert!(YTDLP_RELEASE_URL.ends_with("/yt-dlp.exe"));
    assert!(YTDLP_RELEASE_URL.contains("/releases/latest/"));
}

#[test]
fn progress_line_shows_the_total_when_the_server_sent_one() {
    let with_total = progress_line("yt-dlp.exe", 4 * MIB, Some(80 * MIB));
    assert_eq!(with_total, "yt-dlp.exe: 4.0 / 80.0 MB");
    assert_eq!(
        progress_line("yt-dlp.exe", 4 * MIB, None),
        "yt-dlp.exe: 4.0 MB"
    );
}
