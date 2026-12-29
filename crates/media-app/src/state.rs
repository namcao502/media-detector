//! What the download views show, with nothing drawn; time is passed in.

use std::time::Instant;

pub mod file_name;
pub mod format_row;
pub mod playlist_panel;
pub mod quick_picks;

// yt-dlp reports about every 100ms while bytes move, so a longer gap is worth saying.
const STALL_AFTER_SECONDS: u64 = 5;

fn idle_seconds(last_update: Option<Instant>, now: Instant) -> u64 {
    last_update.map_or(0, |last| now.saturating_duration_since(last).as_secs())
}

fn stalled_text(is_running: bool, idle_seconds: u64) -> String {
    if is_running && idle_seconds >= STALL_AFTER_SECONDS {
        format!("no update for {idle_seconds}s")
    } else {
        String::new()
    }
}
