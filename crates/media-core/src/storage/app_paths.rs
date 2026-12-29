//! The one home shared by `data/` and `vendor/`.

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

const APP_NAME: &str = "MediaDetector";

/// Where everything lived before the app went portable.
pub fn legacy_root() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join(APP_NAME)
}

pub fn data_root() -> PathBuf {
    app_local_or_fallback("data")
}

pub fn app_local_or_fallback(folder: &str) -> PathBuf {
    // Decided once so data/ and vendor/ can never end up in different homes.
    static HOME: OnceLock<PathBuf> = OnceLock::new();
    HOME.get_or_init(|| choose_home(&exe_dir(), &legacy_root()))
        .join(folder)
}

pub(crate) fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .unwrap_or_else(legacy_root)
}

/// The repo root in development, else beside the exe, else `fallback`.
pub(crate) fn choose_home(exe_dir: &Path, fallback: &Path) -> PathBuf {
    let repo_root = exe_dir
        .ancestors()
        .find(|dir| dir.join("Cargo.lock").is_file());
    match repo_root {
        Some(root) => root.to_path_buf(),
        None if is_writable(exe_dir) => exe_dir.to_path_buf(),
        None => fallback.to_path_buf(),
    }
}

// Probed by writing: UAC virtualization makes the permission bits unreliable.
fn is_writable(dir: &Path) -> bool {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let probe = dir.join(format!(".write-probe-{}-{nanos}", std::process::id()));
    let created = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .is_ok();
    if created {
        // A leftover empty probe file is harmless.
        let _ = fs::remove_file(&probe);
    }
    created
}

/// The file in `current`, else the one in `legacy`, else where `current` would have it.
pub(crate) fn existing_or_default(current: &Path, legacy: &Path, name: &str) -> PathBuf {
    let file = current.join(name);
    if file.is_file() {
        return file;
    }
    let old = legacy.join(name);
    if old.is_file() { old } else { file }
}
