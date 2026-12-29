//! Runs the process layer against real children (`tests/support/fake_child.rs`).

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use media_core::process::{TrackExit, run, run_track};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::task::JoinHandle;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

#[path = "support/process_watch.rs"]
mod process_watch;

use process_watch::ProcessWatch;

const EXE: &str = env!("CARGO_BIN_EXE_fake-child");

// Far below the 30 s a fake child lingers, so waiting for one fails the test.
const LIMIT: Duration = Duration::from_secs(10);

fn command(args: &[&str]) -> Vec<String> {
    let exe = std::iter::once(EXE);
    exe.chain(args.iter().copied()).map(str::to_owned).collect()
}

async fn track(args: &[String], idle: Option<Duration>) -> (Vec<String>, TrackExit) {
    let (lines, mut received) = unbounded_channel();
    let cancel = CancellationToken::new();
    let exit = timeout(LIMIT, run_track(args, idle, &lines, &cancel))
        .await
        .expect("run_track ends in time");
    drop(lines);
    let mut collected = Vec::new();
    while let Some(line) = received.recv().await {
        collected.push(line);
    }
    (collected, exit)
}

struct Running {
    task: JoinHandle<TrackExit>,
    received: UnboundedReceiver<String>,
    cancel: CancellationToken,
}

fn start(args: &[&str], idle: Option<Duration>) -> Running {
    let (lines, received) = unbounded_channel();
    let cancel = CancellationToken::new();
    let (args, token) = (command(args), cancel.clone());
    let task = tokio::spawn(async move { run_track(&args, idle, &lines, &token).await });
    Running {
        task,
        received,
        cancel,
    }
}

impl Running {
    async fn next_line(&mut self) -> String {
        let line = timeout(LIMIT, self.received.recv()).await;
        line.expect("a line arrives in time")
            .expect("the child printed a line")
    }

    async fn watch_grandchild(&mut self) -> ProcessWatch {
        watch_alive(&self.next_line().await)
    }

    async fn exit(self) -> TrackExit {
        let exit = timeout(LIMIT, self.task).await;
        exit.expect("run_track ends in time")
            .expect("run_track does not panic")
    }
}

fn watch_alive(pid: &str) -> ProcessWatch {
    let watch = ProcessWatch::open(pid.trim().parse().expect("the line is a PID"));
    assert!(!watch.exits_within(Duration::ZERO), "grandchild is alive");
    watch
}

fn assert_dies(grandchild: &ProcessWatch) {
    assert!(grandchild.exits_within(Duration::from_secs(5)));
}

#[tokio::test]
async fn run_collects_stdout_and_zero_exit() {
    let result = run(&command(&["print", "hello"]), &CancellationToken::new()).await;
    assert_eq!((result.stdout.as_str(), result.exit_code), ("hello", 0));
}

#[tokio::test]
async fn run_keeps_stderr_apart() {
    let result = run(&command(&["warn", "careful"]), &CancellationToken::new()).await;
    assert_eq!(result.stdout, "");
    assert_eq!(result.stderr, "careful");
}

#[tokio::test]
async fn non_zero_exit_code_is_reported() {
    let args = command(&["exit", "7"]);
    assert_eq!(run(&args, &CancellationToken::new()).await.exit_code, 7);
    assert_eq!(track(&args, None).await.1.exit_code, 7);
}

#[tokio::test]
async fn run_honours_cancellation() {
    let cancel = CancellationToken::new();
    let args = command(&["tree"]);
    let stop = async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        cancel.cancel();
    };
    let both = async { tokio::join!(run(&args, &cancel), stop) };
    let (result, ()) = timeout(LIMIT, both).await.expect("cancel ends run");
    assert_ne!(result.exit_code, 0);
    assert_eq!(result.stderr, "cancelled");
}

#[tokio::test]
async fn blank_lines_are_skipped_and_exit_is_zero() {
    let (lines, exit) = track(&command(&["print", "a", "", "  ", "b"]), None).await;
    assert_eq!(lines, ["a", "b"]);
    assert_eq!(exit.exit_code, 0);
    assert!(!exit.is_hung);
}

#[tokio::test]
async fn stderr_joins_the_same_stream() {
    let (lines, _) = track(&command(&["warn", "careful"]), None).await;
    assert_eq!(lines, ["careful"]);
}

#[tokio::test]
async fn utf8_output_arrives_intact() {
    let args = command(&["print", "hài kịch"]);
    assert_eq!(track(&args, None).await.0, ["hài kịch"]);
    let result = run(&args, &CancellationToken::new()).await;
    assert_eq!(result.stdout, "hài kịch");
}

#[tokio::test]
async fn invalid_utf8_does_not_drop_following_lines() {
    let (lines, exit) = track(&command(&["bytes"]), None).await;
    assert_eq!(
        lines,
        ["bad \u{fffd}\u{fffd} byte", "after one", "after two"]
    );
    assert_eq!(exit.exit_code, 0);
}

#[tokio::test]
async fn large_stderr_does_not_deadlock() {
    let args = command(&["spam", "6000"]);
    let (lines, exit) = track(&args, None).await;
    assert_eq!(lines.len(), 12_000);
    assert_eq!(exit.exit_code, 0);

    let result = timeout(LIMIT, run(&args, &CancellationToken::new())).await;
    let result = result.expect("run ends in time");
    assert!(result.stderr.len() > 64 * 1024);
    assert_eq!(result.stdout.lines().count(), 6000);
}

#[tokio::test]
async fn final_line_is_delivered_before_exit() {
    for _ in 0..20 {
        let (lines, _) = track(&command(&["print", "first", "@PATH last"]), None).await;
        assert_eq!(lines, ["first", "@PATH last"]);
    }
}

#[tokio::test]
async fn unterminated_last_line_is_delivered() {
    let args = command(&["unterminated"]);
    assert_eq!(track(&args, None).await.0, ["first", "last"]);
    let result = run(&args, &CancellationToken::new()).await;
    assert_eq!(result.stdout, "first\nlast");
}

#[tokio::test]
async fn cancel_kills_grandchild() {
    let mut running = start(&["tree"], None);
    let grandchild = running.watch_grandchild().await;
    running.cancel.cancel();
    let exit = running.exit().await;
    assert_ne!(exit.exit_code, 0);
    assert!(!exit.is_hung);
    assert_dies(&grandchild);
}

#[tokio::test]
async fn dropping_the_future_kills_grandchild() {
    let mut running = start(&["tree"], None);
    let grandchild = running.watch_grandchild().await;
    running.task.abort();
    assert!((&mut running.task).await.is_err_and(|e| e.is_cancelled()));
    assert_dies(&grandchild);
}

#[tokio::test]
async fn dropped_receiver_counts_as_cancel() {
    let mut running = start(&["tree"], None);
    let grandchild = running.watch_grandchild().await;
    running.received.close();
    assert_ne!(running.exit().await.exit_code, 0);
    // Already dead, not just dying: the caller deletes partial files right after this.
    assert!(grandchild.exits_within(Duration::ZERO));
}

#[test]
fn host_killed_abruptly_kills_grandchild() {
    let mut host = Command::new(EXE)
        .arg("host")
        .stdout(Stdio::piped())
        .spawn()
        .expect("host starts");
    let mut pid = String::new();
    let stdout = host.stdout.take().expect("stdout is piped");
    BufReader::new(stdout)
        .read_line(&mut pid)
        .expect("host prints the PID");
    let grandchild = watch_alive(&pid);
    host.kill().expect("host is killed");
    host.wait().expect("host is reaped");
    assert_dies(&grandchild);
}

#[tokio::test]
async fn leaked_grandchild_does_not_block_a_normal_exit() {
    let mut running = start(&["leak", "3000"], None);
    let grandchild = running.watch_grandchild().await;
    let exit = timeout(LIMIT, &mut running.task).await;
    let exit = exit.expect("run_track ends in time").expect("no panic");
    let mut line_count = 0;
    while running.received.recv().await.is_some() {
        line_count += 1;
    }
    assert_eq!(line_count, 3000);
    assert_eq!(exit.exit_code, 0);
    assert!(!exit.is_hung);
    assert_dies(&grandchild);
}

#[tokio::test]
async fn idle_timeout_reports_hung_and_kills_the_tree() {
    let mut running = start(&["tree"], Some(Duration::from_secs(4)));
    let grandchild = running.watch_grandchild().await;
    let exit = running.exit().await;
    assert!(exit.is_hung);
    assert_ne!(exit.exit_code, 0);
    assert_dies(&grandchild);
}

#[tokio::test]
async fn each_line_rearms_the_idle_timeout() {
    let idle = Duration::from_secs(4);
    let started = Instant::now();
    let (lines, exit) = track(&command(&["ticks", "10", "500"]), Some(idle)).await;
    assert!(started.elapsed() > idle, "the run outlasts one deadline");
    assert_eq!(lines.len(), 10);
    assert_eq!(exit.exit_code, 0);
    assert!(!exit.is_hung);
}

// The exe is missing on purpose: an attempted spawn would be reported.
#[tokio::test]
async fn already_cancelled_never_spawns() {
    let cancel = CancellationToken::new();
    cancel.cancel();
    let args = [r"C:\no-such-dir\missing.exe".to_owned()];

    let (lines, mut received) = unbounded_channel();
    let exit = run_track(&args, None, &lines, &cancel).await;
    assert_ne!(exit.exit_code, 0);
    assert!(received.try_recv().is_err());

    let result = run(&args, &cancel).await;
    assert_ne!(result.exit_code, 0);
    assert_eq!(result.stderr, "cancelled");
}

async fn assert_refused(args: &[String]) {
    let (lines, exit) = track(args, None).await;
    assert_ne!(exit.exit_code, 0);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].starts_with("ERROR: "), "{lines:?}");

    let result = run(args, &CancellationToken::new()).await;
    assert_ne!(result.exit_code, 0);
    assert!(!result.stderr.is_empty());
}

#[tokio::test]
async fn missing_exe_is_a_result() {
    assert_refused(&[r"C:\no-such-dir\missing.exe".to_owned()]).await;
    assert_refused(&[]).await;
}

// cmd.exe is on every PATH, so this only passes when the lookup never happens.
#[tokio::test]
async fn relative_exe_is_refused() {
    let args = ["cmd.exe", "/c", "exit 0"].map(str::to_owned);
    assert_refused(&args).await;
}

#[tokio::test]
async fn arguments_reach_the_child_verbatim() {
    let sent = [
        "two words",
        r#"say "hi""#,
        "100%PATH%",
        "a&whoami",
        "a|b",
        r"C:\a b\",
        r"C:\ab\",
        "",
        "hài kịch",
    ];
    let args = command(&[&["argv"], sent.as_slice()].concat());
    let (lines, _) = track(&args, None).await;
    assert_eq!(lines, sent.map(|arg| format!("<{arg}>")));
}

// No child ends by itself, so one-at-a-time spawning never reaches the last "ready".
#[tokio::test]
async fn many_children_run_at_once() {
    let mut all: Vec<Running> = (0..15)
        .map(|_| start(&["print-sleep", "ready"], None))
        .collect();
    for running in &mut all {
        assert_eq!(running.next_line().await, "ready");
    }
    for running in &all {
        running.cancel.cancel();
    }
    for running in all {
        assert_ne!(running.exit().await.exit_code, 0);
    }
}
