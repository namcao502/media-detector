//! The current settings and where they are saved.

use std::path::PathBuf;

use media_core::storage::settings::AppSettings;

pub struct SettingsStore {
    settings: AppSettings,
    path: PathBuf,
}

impl SettingsStore {
    pub fn new(settings: AppSettings, path: PathBuf) -> Self {
        Self { settings, path }
    }

    pub fn get(&self) -> &AppSettings {
        &self.settings
    }

    /// Replaces the settings with what `change` makes of them, and saves.
    pub fn update(&mut self, change: impl FnOnce(AppSettings) -> AppSettings) {
        self.settings = change(self.settings.clone());
        self.settings.save_to(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use media_core::storage::settings::Theme;

    use super::*;

    #[test]
    fn update_replaces_the_value_and_saves_it() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.json");
        let mut store = SettingsStore::new(AppSettings::default(), path.clone());

        store.update(|settings| AppSettings {
            theme: Theme::Dark,
            ..settings
        });

        assert_eq!(store.get().theme, Theme::Dark);
        assert_eq!(AppSettings::load_from(&path), *store.get());
    }
}
