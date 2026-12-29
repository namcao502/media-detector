use media_core::tools::probe::{UpdateStatus, YtdlpState};

use super::view;
use crate::ui::widgets::StatusKind;

fn state(found: bool, update_status: UpdateStatus) -> YtdlpState {
    YtdlpState {
        found,
        version: found.then(|| "2026.01.02".to_owned()),
        update_status,
        path: None,
    }
}

#[test]
fn checking_before_the_first_probe() {
    let view = view(None);
    assert_eq!(view.headline, "Checking dependencies...");
    assert_eq!(view.icon, StatusKind::Idle);
    assert!(!view.healthy && view.rows.is_empty());
}

#[test]
fn ready_when_every_row_is_ok() {
    let view = view(Some(&state(true, UpdateStatus::UpToDate)));
    assert_eq!(view.headline, "Ready");
    assert_eq!(view.subline, "yt-dlp 2026.01.02");
    assert_eq!(view.icon, StatusKind::Check);
    assert!(view.healthy);
}

#[test]
fn missing_is_an_error() {
    let view = view(Some(&state(false, UpdateStatus::Skipped)));
    assert_eq!(view.headline, "1 problem");
    assert_eq!(view.subline, "yt-dlp missing");
    assert_eq!(view.icon, StatusKind::Error);
    assert!(!view.healthy);
}

#[test]
fn failed_update_is_a_warning() {
    let view = view(Some(&state(true, UpdateStatus::Failed)));
    assert_eq!(view.headline, "1 problem");
    assert_eq!(view.subline, "yt-dlp 2026.01.02 (update failed)");
    assert_eq!(view.icon, StatusKind::Warn);
}
