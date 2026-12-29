//! Runs external programs without a shell, each in a job so its whole process tree dies with it.

pub mod exec;
mod spawn;
pub mod track_runner;

pub use exec::{ExecResult, run};
pub use track_runner::{DEFAULT_IDLE_TIMEOUT, TrackExit, run_track};
