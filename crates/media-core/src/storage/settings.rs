//! `settings.json`, in the format the C# app wrote.

use std::fs;
use std::io;
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::app_paths::{data_root, existing_or_default, legacy_root};
use crate::log;

const FILE_NAME: &str = "settings.json";

pub const MIN_CONCURRENCY: u32 = 1;
pub const MAX_CONCURRENCY: u32 = 15;
pub const DEFAULT_CONCURRENCY: u32 = 5;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct AppSettings {
    pub theme: Theme,
    pub clean_names: bool,
    pub output_dir: Option<String>,
    pub playlist_concurrency: u32,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            clean_names: true,
            output_dir: None,
            playlist_concurrency: DEFAULT_CONCURRENCY,
        }
    }
}

impl AppSettings {
    pub fn load() -> Self {
        Self::load_from(&existing_or_default(
            &data_root(),
            &legacy_root(),
            FILE_NAME,
        ))
    }

    /// Never fails: a bad settings file must not stop the app launching.
    pub fn load_from(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(text) => parse(&text),
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    log::warn("settings", &format!("could not read settings: {error}"));
                }
                Self::default()
            }
        }
    }

    pub fn save(&self) {
        self.save_to(&data_root().join(FILE_NAME));
    }

    pub fn save_to(&self, path: &Path) {
        if let Err(error) = self.write(path) {
            log::warn("settings", &format!("could not save settings: {error}"));
        }
    }

    fn write(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, serde_json::to_string_pretty(self)?)
    }
}

// Key by key, so one bad value does not lose the other settings.
fn parse(text: &str) -> AppSettings {
    let value: Value = match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(value) => value,
        Err(error) => {
            log::warn("settings", &format!("settings are not valid JSON: {error}"));
            return AppSettings::default();
        }
    };
    let defaults = AppSettings::default();
    AppSettings {
        theme: field(&value, "Theme").unwrap_or(defaults.theme),
        clean_names: field(&value, "CleanNames").unwrap_or(defaults.clean_names),
        output_dir: field(&value, "OutputDir").unwrap_or(defaults.output_dir),
        playlist_concurrency: field(&value, "PlaylistConcurrency")
            .unwrap_or(defaults.playlist_concurrency),
    }
}

fn field<T: DeserializeOwned>(object: &Value, key: &str) -> Option<T> {
    T::deserialize(object.get(key)?).ok()
}
