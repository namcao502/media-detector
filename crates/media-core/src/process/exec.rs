//! One-shot commands whose whole output is wanted at once.

use tokio_util::sync::CancellationToken;

use super::spawn::{End, Stream, supervise};

/// Output is trimmed. A failure to start or a cancel is told in `stderr`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecResult {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
}

fn failure(message: &str) -> ExecResult {
    ExecResult {
        stdout: String::new(),
        stderr: message.to_owned(),
        exit_code: 1,
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim().to_owned()
}

/// Dropping the future kills the process tree.
pub async fn run(args: &[String], cancel: &CancellationToken) -> ExecResult {
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let collect = |stream, line: Vec<u8>| match stream {
        Stream::Stdout => stdout.extend(line),
        Stream::Stderr => stderr.extend(line),
    };
    match supervise(args, None, cancel, collect).await {
        Ok(End::Exited(exit_code)) => ExecResult {
            stdout: text(&stdout),
            stderr: text(&stderr),
            exit_code,
        },
        Ok(End::Cancelled | End::Hung) => failure("cancelled"),
        Err(error) => failure(&error.to_string()),
    }
}
