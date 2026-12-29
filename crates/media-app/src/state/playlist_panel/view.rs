//! The texts and numbers derived from the panel.

use super::*;

impl PlaylistPanel {
    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    pub fn is_running(&self) -> bool {
        self.is_running
    }

    pub fn shows_setup(&self) -> bool {
        !self.is_running && self.summary.is_none()
    }

    pub fn shows_progress(&self) -> bool {
        self.is_running || self.summary.is_some()
    }

    pub fn has_summary(&self) -> bool {
        self.summary.is_some()
    }

    pub fn folder(&self) -> Option<&PathBuf> {
        let folder = &self.summary.as_ref()?.folder;
        (!folder.as_os_str().is_empty()).then_some(folder)
    }

    pub fn has_folder(&self) -> bool {
        self.folder().is_some()
    }

    pub fn fatal_error(&self) -> &str {
        &self.fatal_error
    }

    pub fn count_text(&self) -> String {
        let tracks = if self.total == 1 { "track" } else { "tracks" };
        format!("{} {tracks}", self.total)
    }

    pub fn headline(&self) -> String {
        match &self.summary {
            Some(summary) if summary.is_cancelled => "Cancelled".to_owned(),
            Some(_) => "Complete".to_owned(),
            None => format!("{} of {} done", self.completed, self.total),
        }
    }

    fn active(&self) -> impl Iterator<Item = &Track> {
        self.tracks.iter().filter(|track| track.is_active)
    }

    /// Only active tracks add a fraction, so a finished one is not counted twice.
    pub fn overall_percent(&self) -> f64 {
        if self.total == 0 {
            return 0.0;
        }
        let in_flight: f64 = self.active().map(|track| track.percent / 100.0).sum();
        ((self.completed as f64 + in_flight) / self.total as f64 * 100.0).min(100.0)
    }

    pub fn detail(&self) -> String {
        let count = self.active().count();
        if count == 0 {
            return String::new();
        }
        let speed = self
            .active()
            .filter_map(|track| track.speed)
            .reduce(|total, speed| total + speed);
        format!("{count} downloading . {}", format_speed(speed))
    }

    pub fn stalled_text(&self) -> String {
        stalled_text(self.is_running, self.idle_seconds)
    }

    pub fn download_label(&self) -> String {
        match self.total {
            1 => "Download 1 track".to_owned(),
            total => format!("Download all {total} tracks"),
        }
    }

    pub fn summary_label(&self) -> String {
        let Some(summary) = &self.summary else {
            return String::new();
        };
        let ending = if summary.is_cancelled {
            " -- stopped".to_owned()
        } else if summary.failed > 0 {
            format!(" ({} failed)", summary.failed)
        } else {
            String::new()
        };
        let (done, total) = (summary.downloaded, summary.total);
        format!("Downloaded {done} of {total}{ending}")
    }

    pub fn summary_has_problem(&self) -> bool {
        self.summary
            .as_ref()
            .is_some_and(|summary| summary.is_cancelled || summary.failed > 0)
    }

    pub fn restart_label(&self) -> &'static str {
        match &self.summary {
            Some(summary) if summary.is_cancelled => "Start again",
            _ => "Download again",
        }
    }
}
