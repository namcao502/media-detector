//! What the dependency panel shows. Pure, so summary and detail cannot disagree.

use std::path::PathBuf;

use super::probe::{UpdateStatus, YtdlpState};

const YTDLP_HELP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowState {
    Ok,
    Error,
    Warn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowAction {
    None,
    InstallYtdlp,
    RetryYtdlpUpdate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DependencyRow {
    pub label: &'static str,
    pub state: RowState,
    pub message: String,
    /// Compact form for the collapsed line.
    pub summary: String,
    pub action: RowAction,
    pub help_url: Option<&'static str>,
    pub resolved_from: Option<PathBuf>,
}

impl DependencyRow {
    pub fn has_action(&self) -> bool {
        self.action != RowAction::None
    }

    pub fn action_label(&self) -> &'static str {
        match self.action {
            RowAction::None => "",
            RowAction::InstallYtdlp => "Install",
            RowAction::RetryYtdlpUpdate => "Retry",
        }
    }
}

/// The leading dotted number of a version, or the whole text when it has none.
pub fn short_version(version: Option<&str>) -> String {
    let version = version.unwrap_or_default().trim();
    let bare = version.strip_prefix('v').unwrap_or(version);
    let end = bare
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(bare.len());
    let number = bare[..end].trim_end_matches('.');
    if number.starts_with(|c: char| c.is_ascii_digit()) {
        number.to_owned()
    } else {
        version.to_owned()
    }
}

pub fn build(ytdlp: &YtdlpState) -> Vec<DependencyRow> {
    vec![ytdlp_row(ytdlp)]
}

fn ytdlp_row(ytdlp: &YtdlpState) -> DependencyRow {
    let row = |state, message, summary, action| DependencyRow {
        label: "yt-dlp",
        state,
        message,
        summary,
        action,
        help_url: None,
        resolved_from: ytdlp.path.clone(),
    };
    let version = ytdlp.version.as_deref();
    let short = short_version(version);
    if !ytdlp.found {
        let message = "Not found -- required to detect and download media".to_owned();
        let missing = "yt-dlp missing".to_owned();
        return DependencyRow {
            help_url: Some(YTDLP_HELP_URL),
            ..row(RowState::Error, message, missing, RowAction::InstallYtdlp)
        };
    }
    if ytdlp.update_status == UpdateStatus::Failed {
        return row(
            RowState::Warn,
            "Update failed -- click Retry to try again".to_owned(),
            format!("yt-dlp {short} (update failed)"),
            RowAction::RetryYtdlpUpdate,
        );
    }
    let suffix = match ytdlp.update_status {
        UpdateStatus::Updated => " -- updated",
        UpdateStatus::UpToDate => " -- up to date",
        UpdateStatus::Failed | UpdateStatus::Skipped => "",
    };
    row(
        RowState::Ok,
        format!("Version {}{suffix}", version.unwrap_or_default()),
        format!("yt-dlp {short}"),
        RowAction::None,
    )
}
