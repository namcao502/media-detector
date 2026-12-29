//! The dependency card: what it says about the last probe, and what its buttons do.

use std::fs;
use std::sync::Arc;

use media_core::storage::output_paths::open_in_explorer;
use media_core::tools::probe::{StatusService, YtdlpState};
use media_core::tools::resolver::vendor_dir;
use media_core::tools::rows::{self, DependencyRow, RowAction, RowState};

use crate::app::App;
use crate::backend::Probe;
use crate::ui::widgets::StatusKind;

#[derive(Debug, Clone, PartialEq)]
pub struct StatusView {
    pub headline: String,
    pub subline: String,
    pub icon: StatusKind,
    pub healthy: bool,
    pub rows: Vec<DependencyRow>,
}

/// `None` while the first probe is still running.
pub fn view(state: Option<&YtdlpState>) -> StatusView {
    let Some(state) = state else {
        return StatusView {
            headline: "Checking dependencies...".to_owned(),
            subline: String::new(),
            icon: StatusKind::Idle,
            healthy: false,
            rows: Vec::new(),
        };
    };
    let rows = rows::build(state);
    let problems = rows.iter().filter(|row| row.state != RowState::Ok).count();
    let headline = match problems {
        0 => "Ready".to_owned(),
        1 => "1 problem".to_owned(),
        count => format!("{count} problems"),
    };
    let icon = if problems == 0 {
        StatusKind::Check
    } else if rows.iter().any(|row| row.state == RowState::Error) {
        StatusKind::Error
    } else {
        StatusKind::Warn
    };
    let summaries: Vec<&str> = rows.iter().map(|row| row.summary.as_str()).collect();
    StatusView {
        headline,
        subline: summaries.join(" . "),
        icon,
        healthy: problems == 0,
        rows,
    }
}

pub struct Status {
    service: Arc<StatusService<Probe>>,
    pub view: StatusView,
    /// yt-dlp is there, so a link can be read.
    pub is_ready: bool,
    pub is_busy: bool,
    pub log: Vec<String>,
    pub vendor_hint: String,
    pub vendor_error: String,
    /// Opened by hand; a problem is always open.
    pub shows_details: bool,
}

impl Status {
    pub fn new(probe: Probe) -> Self {
        Self {
            service: Arc::new(StatusService::new(probe)),
            view: view(None),
            is_ready: false,
            is_busy: false,
            log: Vec::new(),
            vendor_hint: format!("Copy into: {}", vendor_dir().display()),
            vendor_error: String::new(),
            shows_details: false,
        }
    }

    pub fn has_problem(&self) -> bool {
        !self.view.healthy && (!self.view.rows.is_empty() || !self.log.is_empty())
    }

    fn apply(&mut self, state: Option<&YtdlpState>) {
        self.is_busy = false;
        match state {
            Some(state) => {
                self.view = view(Some(state));
                self.is_ready = state.found;
            }
            None => self
                .log
                .push("Error: the dependency check failed".to_owned()),
        }
    }
}

impl App {
    pub(crate) fn check_dependencies(&mut self, refresh: bool) {
        self.status.is_busy = true;
        let service = self.status.service.clone();
        let cancel = self.runtime.cancel_token();
        self.runtime.run(
            async move { service.get(refresh, &cancel).await },
            |app, state| {
                let was_ready = app.status.is_ready;
                app.status.apply(state.as_ref());
                if app.status.is_ready && !was_ready {
                    app.focus_link();
                }
            },
        );
    }

    pub(crate) fn run_dependency_action(&mut self, action: RowAction) {
        if action == RowAction::None || self.status.is_busy {
            return;
        }
        self.status.is_busy = true;
        self.status.log.clear();
        let cancel = self.runtime.cancel_token();
        self.runtime.stream(
            |sender| (self.act)(action, sender, cancel),
            |app, lines: Vec<String>| app.status.log.extend(lines),
            |app, worked| match worked {
                Some(_) => app.check_dependencies(true),
                None => {
                    let text = "Error: the action failed unexpectedly";
                    app.status.log.push(text.to_owned());
                    app.status.is_busy = false;
                }
            },
        );
    }

    pub(crate) fn open_dependency_help(&mut self, url: &str) {
        let opened = open::that_detached(url);
        let error = opened.map_err(|error| format!("Could not open the link: {error}"));
        self.status.vendor_error = error.err().unwrap_or_default();
    }

    pub(crate) fn open_vendor_folder(&mut self) {
        let dir = vendor_dir();
        let opened = fs::create_dir_all(&dir)
            .map_err(|error| format!("Could not create {}: {error}", dir.display()))
            .and_then(|()| open_in_explorer(&dir));
        self.status.vendor_error = opened.err().unwrap_or_default();
    }
}

#[cfg(test)]
mod tests;
