//! Where downloads go: the user's own folder, never inside the app.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::app_paths::legacy_root;

pub fn default_dir() -> PathBuf {
    dirs::document_dir().map_or_else(legacy_root, |documents| documents.join("MediaDetector"))
}

/// The validation boundary: only a non-empty absolute `custom` path is used.
pub fn resolve(custom: Option<&str>) -> PathBuf {
    custom
        .filter(|text| !text.trim().is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(default_dir)
}

pub fn ensure_created(custom: Option<&str>) -> io::Result<PathBuf> {
    let dir = resolve(custom);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

// Not through `process`: its job object would kill the Explorer window on return.
pub fn open_in_explorer(folder: &Path) -> Result<(), String> {
    if folder.as_os_str().is_empty() {
        return Err("No folder to open".to_owned());
    }
    if !folder.is_dir() {
        return Err(format!("Folder no longer exists: {}", folder.display()));
    }
    open::that_detached(folder).map_err(|error| format!("Could not open the folder: {error}"))
}
