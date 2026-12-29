//! Scriptable child process for `tests/process.rs`; the first argument picks the mode.

use std::io::{self, Write};
use std::process::{Command, ExitCode, Stdio};
use std::thread::sleep;
use std::time::Duration;

use media_core::process::run_track;
use tokio::sync::mpsc::unbounded_channel;
use tokio_util::sync::CancellationToken;

// Bounded, so a failed test cannot leave a process behind for long.
const LINGER: Duration = Duration::from_secs(30);

type Outcome = Result<ExitCode, Box<dyn std::error::Error>>;

fn say(text: &str) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{text}")?;
    stdout.flush()
}

fn bytes() -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    stdout.write_all(b"bad \xff\xfe byte\nafter one\nafter two\n")?;
    stdout.flush()
}

fn unterminated() -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    stdout.write_all(b"first\nlast")?;
    stdout.flush()
}

fn spam(count: usize) -> io::Result<()> {
    for index in 0..count {
        eprintln!("err padding line {index}");
        say(&format!("out {index}"))?;
    }
    Ok(())
}

fn ticks(count: usize, gap: Duration) -> io::Result<()> {
    for index in 0..count {
        say(&format!("tick {index}"))?;
        sleep(gap);
    }
    Ok(())
}

// The grandchild inherits our stdout and stderr, so it keeps both pipes open.
fn spawn_grandchild() -> io::Result<()> {
    let grandchild = Command::new(std::env::current_exe()?)
        .args(["sleep", &LINGER.as_millis().to_string()])
        .stdin(Stdio::null())
        .spawn()?;
    say(&grandchild.id().to_string())
}

fn host() -> Outcome {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let exe = std::env::current_exe()?.to_string_lossy().into_owned();
    runtime.block_on(async {
        let (lines, mut received) = unbounded_channel::<String>();
        let cancel = CancellationToken::new();
        let args = [exe, "tree".to_owned()];
        let print = async {
            while let Some(line) = received.recv().await {
                say(&line)?;
            }
            io::Result::Ok(())
        };
        tokio::select! {
            _ = run_track(&args, None, &lines, &cancel) => {}
            printed = print => printed?,
        }
        Ok(ExitCode::SUCCESS)
    })
}

fn main() -> Outcome {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["print", texts @ ..] => texts.iter().try_for_each(|text| say(text))?,
        ["warn", text] => eprintln!("{text}"),
        ["bytes"] => bytes()?,
        ["unterminated"] => unterminated()?,
        ["spam", count] => spam(count.parse()?)?,
        ["sleep", millis] => sleep(Duration::from_millis(millis.parse()?)),
        ["print-sleep", text] => {
            say(text)?;
            sleep(LINGER);
        }
        ["ticks", count, gap] => ticks(count.parse()?, Duration::from_millis(gap.parse()?))?,
        ["tree"] => {
            spawn_grandchild()?;
            sleep(LINGER);
        }
        ["leak", count] => {
            spawn_grandchild()?;
            ticks(count.parse()?, Duration::ZERO)?;
        }
        ["exit", code] => return Ok(ExitCode::from(code.parse::<u8>()?)),
        ["argv", rest @ ..] => rest.iter().try_for_each(|arg| say(&format!("<{arg}>")))?,
        ["host"] => return host(),
        other => return Err(format!("unknown mode: {other:?}").into()),
    }
    Ok(ExitCode::SUCCESS)
}
