//! Tools are looked up in the app's own `vendor` folders only, never on PATH.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::storage::app_paths::{app_local_or_fallback, exe_dir};

pub(crate) const YTDLP_EXE: &str = "yt-dlp.exe";
const NODE_EXE: &str = "node.exe";

// Smaller than any real program this app looks for.
const MIN_EXE_BYTES: u64 = 1024;

/// A name alone is not enough: a placeholder or half download must not win the lookup.
pub fn is_executable(path: &Path) -> bool {
    let has_signature = || -> std::io::Result<bool> {
        let mut file = File::open(path)?;
        if file.metadata()?.len() < MIN_EXE_BYTES {
            return Ok(false);
        }
        let mut magic = [0; 2];
        file.read_exact(&mut magic)?;
        Ok(magic == *b"MZ")
    };
    has_signature().unwrap_or(false)
}

/// The first dir holding all of `exe_names` as real executables.
pub fn first_dir_with(dirs: &[PathBuf], exe_names: &[&str]) -> Option<PathBuf> {
    dirs.iter()
        .find(|dir| exe_names.iter().all(|exe| is_executable(&dir.join(exe))))
        .cloned()
}

/// Where downloads are written.
pub fn vendor_dir() -> PathBuf {
    app_local_or_fallback("vendor")
}

// The shipped copy stays readable when the app folder cannot be written.
pub(crate) fn tool_dirs() -> Vec<PathBuf> {
    dedup(vec![exe_dir().join("vendor"), vendor_dir()])
}

pub(crate) fn dedup(dirs: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = Vec::new();
    let mut unique = Vec::new();
    for dir in dirs {
        let key = dir.to_string_lossy().to_lowercase();
        if !seen.contains(&key) {
            seen.push(key);
            unique.push(dir);
        }
    }
    unique
}

fn resolve(exe: &str) -> Option<PathBuf> {
    first_dir_with(&tool_dirs(), &[exe]).map(|dir| dir.join(exe))
}

pub fn resolve_ytdlp_exe() -> Option<PathBuf> {
    resolve(YTDLP_EXE)
}

/// Where yt-dlp should be. Never a bare name, which would run a system install from PATH.
pub fn ytdlp_exe_or_default() -> PathBuf {
    resolve_ytdlp_exe().unwrap_or_else(|| vendor_dir().join(YTDLP_EXE))
}

pub fn resolve_node_exe() -> Option<PathBuf> {
    resolve(NODE_EXE)
}
