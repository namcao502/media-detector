//! Starts one child in its own job and pumps its output until the whole run is over.

use std::io;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use process_wrap::tokio::{ChildWrapper, CommandWrap, CreationFlags, JobObject, KillOnDrop};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::time::{Instant, sleep_until, timeout};
use tokio_util::sync::CancellationToken;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

// A leaked grandchild can hold the pipes open for ever after the child itself is done.
const LEAK_GRACE: Duration = Duration::from_secs(2);

// Bounds the wait for a killed tree to disappear.
const KILL_GRACE: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stream {
    Stdout,
    Stderr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum End {
    Exited(i32),
    Cancelled,
    Hung,
}

// A bare name would resolve through PATH and could run some other copy.
fn start(args: &[String]) -> io::Result<Box<dyn ChildWrapper>> {
    let Some((exe, rest)) = args.split_first() else {
        return Err(io::Error::other("no executable given"));
    };
    if !Path::new(exe).is_absolute() {
        return Err(io::Error::other(format!("{exe}: not an absolute path")));
    }
    CommandWrap::with_new(exe, |command| {
        command
            .args(rest)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
    })
    .wrap(KillOnDrop)
    .wrap(CreationFlags(CREATE_NO_WINDOW))
    .wrap(JobObject)
    .spawn()
    .map_err(|error| io::Error::new(error.kind(), format!("{exe}: {error}")))
}

// tokio's `lines()` fails on the first invalid byte, so lines travel as raw bytes.
async fn read_lines(
    pipe: Option<impl AsyncRead + Unpin>,
    stream: Stream,
    lines: UnboundedSender<(Stream, Vec<u8>)>,
) {
    let Some(pipe) = pipe else { return };
    let mut reader = BufReader::new(pipe);
    loop {
        let mut line = Vec::new();
        let read = reader.read_until(b'\n', &mut line).await;
        if !line.is_empty() && lines.send((stream, line)).is_err() {
            return;
        }
        if !matches!(read, Ok(count) if count != 0) {
            return;
        }
    }
}

/// Runs `args` to its end, handing over every raw line of both streams in arrival order.
///
/// `idle_timeout` limits silence, not total time. Dropping the future kills the process tree.
pub(super) async fn supervise(
    args: &[String],
    idle_timeout: Option<Duration>,
    cancel: &CancellationToken,
    mut on_line: impl FnMut(Stream, Vec<u8>),
) -> io::Result<End> {
    if cancel.is_cancelled() {
        return Ok(End::Cancelled);
    }
    let mut child = start(args)?;
    let (sender, mut lines) = unbounded_channel();
    let stdout = read_lines(child.stdout().take(), Stream::Stdout, sender.clone());
    let stderr = read_lines(child.stderr().take(), Stream::Stderr, sender);
    let readers = async { tokio::join!(stdout, stderr) };
    tokio::pin!(readers);

    let mut is_reading = true;
    let mut has_lines = true;
    let mut exit_code = None;
    let mut deadline = after(idle_timeout);

    let end = loop {
        if let (Some(code), false) = (exit_code, has_lines) {
            return Ok(End::Exited(code));
        }
        tokio::select! {
            biased;
            () = cancel.cancelled() => break End::Cancelled,
            line = lines.recv(), if has_lines => match line {
                Some((stream, line)) => {
                    on_line(stream, line);
                    if exit_code.is_none() {
                        deadline = after(idle_timeout);
                    }
                }
                None => has_lines = false,
            },
            _ = &mut readers, if is_reading => is_reading = false,
            // The job's own wait() lasts until every descendant is gone, leaked ones included.
            status = child.inner_mut().wait(), if exit_code.is_none() => {
                exit_code = Some(status?.code().unwrap_or(1));
                deadline = after(Some(LEAK_GRACE));
            }
            () = expiry(deadline) => break exit_code.map_or(End::Hung, End::Exited),
        }
    };

    kill(child.as_mut(), async {
        if is_reading {
            readers.await;
        }
    })
    .await;
    while let Ok((stream, line)) = lines.try_recv() {
        on_line(stream, line);
    }
    Ok(end)
}

// Killing the job closes the pipes, so `readers` reach the end of what is buffered.
// A failed kill is not fatal: dropping the child closes the job, which kills it too.
async fn kill(child: &mut dyn ChildWrapper, readers: impl Future<Output = ()>) {
    let _ = child.start_kill();
    let _ = timeout(KILL_GRACE, async {
        readers.await;
        child.wait().await
    })
    .await;
}

fn after(delay: Option<Duration>) -> Option<Instant> {
    delay.and_then(|delay| Instant::now().checked_add(delay))
}

async fn expiry(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}
