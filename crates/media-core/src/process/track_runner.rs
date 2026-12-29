//! One long yt-dlp run whose lines are wanted as they arrive.

use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;
use tokio_util::sync::CancellationToken;

use super::spawn::{End, supervise};

/// Long silence is the only sign of a wedged run.
pub const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_mins(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackExit {
    /// Never zero after a cancel or a hang.
    pub exit_code: i32,
    pub is_hung: bool,
}

/// Sends stdout and stderr to `lines` as one stream, without blank lines.
///
/// `idle_timeout` limits silence, not total time. A closed `lines` counts as a cancel, and
/// dropping the future kills the process tree.
pub async fn run_track(
    args: &[String],
    idle_timeout: Option<Duration>,
    lines: &UnboundedSender<String>,
    cancel: &CancellationToken,
) -> TrackExit {
    // A failed send needs no handling here: `closed()` below stops the run.
    let send = |raw: &[u8]| {
        let line = String::from_utf8_lossy(raw);
        let line = line.trim_end_matches(['\r', '\n']);
        if !line.trim().is_empty() {
            let _ = lines.send(line.to_owned());
        }
    };

    let stop = cancel.child_token();
    let supervised = supervise(args, idle_timeout, &stop, |_, raw| send(&raw));
    tokio::pin!(supervised);
    let end = tokio::select! {
        biased;
        // Cancelling, not dropping, waits for the tree to die and release its files.
        () = lines.closed() => {
            stop.cancel();
            supervised.await
        }
        end = &mut supervised => end,
    };
    let exit_code = match end {
        Ok(End::Exited(code)) => code,
        Ok(End::Cancelled | End::Hung) => 1,
        Err(ref error) => {
            send(format!("ERROR: {error}").as_bytes());
            1
        }
    };
    TrackExit {
        exit_code,
        is_hung: matches!(end, Ok(End::Hung)),
    }
}
