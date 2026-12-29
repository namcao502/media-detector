//! Asks yt-dlp what it is, and keeps the answer.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use tokio_util::sync::CancellationToken;

use super::resolver;
use crate::log;
use crate::process::{self, ExecResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateStatus {
    Updated,
    UpToDate,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YtdlpState {
    pub found: bool,
    pub version: Option<String>,
    pub update_status: UpdateStatus,
    pub path: Option<PathBuf>,
}

/// `path` without `found` is an exe that would not run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct YtdlpProbe {
    pub found: bool,
    pub version: Option<String>,
    pub path: Option<PathBuf>,
}

fn command(exe: &Path, flag: &str) -> [String; 2] {
    [exe.to_string_lossy().into_owned(), flag.to_owned()]
}

pub async fn probe_ytdlp(cancel: &CancellationToken) -> YtdlpProbe {
    let Some(exe) = resolver::resolve_ytdlp_exe() else {
        return YtdlpProbe::default();
    };
    let result = process::run(&command(&exe, "--version"), cancel).await;
    let found = result.exit_code == 0;
    YtdlpProbe {
        found,
        version: found.then_some(result.stdout),
        path: Some(exe),
    }
}

pub(crate) fn update_status_of(result: &ExecResult) -> UpdateStatus {
    if result.exit_code != 0 {
        UpdateStatus::Failed
    } else if result.stdout.to_lowercase().contains("updated yt-dlp") {
        UpdateStatus::Updated
    } else {
        UpdateStatus::UpToDate
    }
}

/// `update` runs only when yt-dlp was found.
pub async fn build_status<F>(probe: YtdlpProbe, update: impl FnOnce() -> F) -> YtdlpState
where
    F: Future<Output = UpdateStatus>,
{
    let update_status = if probe.found {
        update().await
    } else {
        UpdateStatus::Skipped
    };
    YtdlpState {
        found: probe.found,
        version: probe.version,
        update_status,
        path: probe.path,
    }
}

// yt-dlp deletes its previous exe from a delayed background command, which our job kills.
pub(crate) fn remove_previous_exe(exe: &Path) {
    let mut old = exe.as_os_str().to_owned();
    old.push(".old");
    // Usually absent.
    let _ = fs::remove_file(old);
}

/// Probes yt-dlp and, when it is there, lets it update itself.
pub async fn probe_status(cancel: CancellationToken) -> YtdlpState {
    let probe = probe_ytdlp(&cancel).await;
    let exe = probe.path.clone().unwrap_or_default();
    if probe.found {
        remove_previous_exe(&exe);
    }
    let status = build_status(probe, || async {
        update_status_of(&process::run(&command(&exe, "-U"), &cancel).await)
    })
    .await;
    log_status(&status);
    status
}

fn log_status(status: &YtdlpState) {
    let path = status.path.as_deref().map(Path::display);
    log::info(
        "deps",
        &format!(
            "ytdlp={} ({}) @ {}",
            status.found,
            status.version.as_deref().unwrap_or("-"),
            path.map_or_else(|| "-".to_owned(), |path| path.to_string()),
        ),
    );
    if let Some(node) = resolver::resolve_node_exe() {
        log::info("deps", &format!("node @ {}", node.display()));
    }
}

/// Probes once and remembers, until asked to refresh.
pub struct StatusService<P> {
    probe: P,
    cached: Mutex<Option<YtdlpState>>,
    gate: tokio::sync::Mutex<()>,
}

impl<P, F> StatusService<P>
where
    P: Fn(CancellationToken) -> F,
    F: Future<Output = YtdlpState>,
{
    pub fn new(probe: P) -> Self {
        Self {
            probe,
            cached: Mutex::new(None),
            gate: tokio::sync::Mutex::new(()),
        }
    }

    fn cache(&self) -> MutexGuard<'_, Option<YtdlpState>> {
        self.cached.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn current(&self) -> Option<YtdlpState> {
        self.cache().clone()
    }

    pub fn reset(&self) {
        *self.cache() = None;
    }

    pub async fn get(&self, refresh: bool, cancel: &CancellationToken) -> YtdlpState {
        let _one_probe_at_a_time = self.gate.lock().await;
        if !refresh && let Some(cached) = self.current() {
            return cached;
        }
        let status = (self.probe)(cancel.clone()).await;
        // A cancelled probe reads as a failure and must not stick.
        if !cancel.is_cancelled() {
            *self.cache() = Some(status.clone());
        }
        status
    }
}
