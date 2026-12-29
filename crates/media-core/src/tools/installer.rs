//! Downloads or updates yt-dlp.exe in the vendor folder, reporting in plain lines.

use std::error::Error;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;
use tokio_util::sync::CancellationToken;

use super::resolver::{self, YTDLP_EXE};
use crate::process::run_track;

pub const YTDLP_RELEASE_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
// Silence, not total time, so a slow link can still finish.
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const PROGRESS_STEP_BYTES: u64 = 4 * 1024 * 1024;
const DONE: &str = "Done. Click Recheck to pick it up.";

type Failure = Box<dyn Error + Send + Sync>;

pub fn progress_line(label: &str, received: u64, total: Option<u64>) -> String {
    #[expect(clippy::cast_precision_loss, reason = "shown with one decimal")]
    let megabytes = |bytes: u64| bytes as f64 / (1024.0 * 1024.0);
    match total {
        Some(total) => format!(
            "{label}: {:.1} / {:.1} MB",
            megabytes(received),
            megabytes(total)
        ),
        None => format!("{label}: {:.1} MB", megabytes(received)),
    }
}

// A closed receiver only means nobody is reading any more.
fn say(lines: &UnboundedSender<String>, line: String) {
    let _ = lines.send(line);
}

/// `false` means the existing exe, if any, is untouched and `lines` says why.
pub async fn install_ytdlp(lines: &UnboundedSender<String>, cancel: &CancellationToken) -> bool {
    let dir = resolver::vendor_dir();
    install_from(YTDLP_RELEASE_URL, &dir, true, lines, cancel).await
}

/// `-U` updates in place; with no exe yet, installs one.
pub async fn update_ytdlp(lines: &UnboundedSender<String>, cancel: &CancellationToken) -> bool {
    let Some(exe) = resolver::resolve_ytdlp_exe() else {
        return install_ytdlp(lines, cancel).await;
    };
    let args = [exe.to_string_lossy().into_owned(), "-U".to_owned()];
    let exit = run_track(&args, None, lines, cancel).await;
    if cancel.is_cancelled() {
        say(lines, "Cancelled.".to_owned());
    }
    exit.exit_code == 0
}

pub(crate) async fn install_from(
    url: &str,
    dir: &Path,
    https_only: bool,
    lines: &UnboundedSender<String>,
    cancel: &CancellationToken,
) -> bool {
    let part = dir.join(format!("{YTDLP_EXE}.part"));
    // Dropping the download on cancel also drops a stalled connection.
    let outcome = tokio::select! {
        biased;
        () = cancel.cancelled() => None,
        outcome = download(url, dir, &part, https_only, lines) => Some(outcome),
    };
    let reason = match outcome {
        Some(Ok(())) => {
            say(lines, DONE.to_owned());
            return true;
        }
        Some(Err(error)) => format!("Failed: {}", describe(error.as_ref())),
        None => "Cancelled.".to_owned(),
    };
    // Usually absent; a leftover is overwritten by the next attempt.
    let _ = fs::remove_file(&part);
    say(lines, reason);
    let hint = format!("Download it by hand and put it in {}.", dir.display());
    say(lines, hint);
    false
}

// The top-level message of an HTTP error rarely says what went wrong.
fn describe(error: &dyn Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text = format!("{text}: {cause}");
        source = cause.source();
    }
    text
}

async fn download(
    url: &str,
    dir: &Path,
    part: &Path,
    https_only: bool,
    lines: &UnboundedSender<String>,
) -> Result<(), Failure> {
    fs::create_dir_all(dir)?;
    say(
        lines,
        format!("Downloading {YTDLP_EXE} to {}...", dir.display()),
    );
    let mut client = reqwest::Client::builder()
        .https_only(https_only)
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT);
    if !https_only {
        // Plain http is only the local test server, which no proxy can reach.
        client = client.no_proxy();
    }
    let response = client.build()?.get(url).send().await?.error_for_status()?;
    save_body(response, part, lines).await?;
    if !resolver::is_executable(part) {
        return Err("the download is not a Windows program".into());
    }
    fs::rename(part, dir.join(YTDLP_EXE))?;
    Ok(())
}

// Staged in `part`: a truncated exe must never sit where the resolver looks.
async fn save_body(
    mut response: reqwest::Response,
    part: &Path,
    lines: &UnboundedSender<String>,
) -> Result<(), Failure> {
    let total = response.content_length();
    let mut file = File::create(part)?;
    let (mut received, mut reported) = (0_u64, 0_u64);
    while let Some(chunk) = response.chunk().await? {
        // Split, so one large chunk still reports each step it crosses.
        for piece in chunk.chunks(64 * 1024) {
            file.write_all(piece)?;
            received += piece.len() as u64;
            if received - reported >= PROGRESS_STEP_BYTES {
                reported = received;
                say(lines, progress_line(YTDLP_EXE, received, total));
            }
        }
    }
    if let Some(total) = total.filter(|total| *total != received) {
        return Err(format!("got {received} of {total} bytes").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
