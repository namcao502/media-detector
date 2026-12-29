//! Stands in for yt-dlp.exe: no network, and the video id in the URL picks the scenario.
//!
//! The folder of the `node.exe` argument is the test's sandbox: every start appends
//! `<kind> <id> <pid>` to `spawns.log` there, and `<id>.json` there answers a detection.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread::sleep;
use std::time::{Duration, Instant};

use media_core::ytdlp::args::{detect_playlist_args, detect_video_args, download_args};

// Bounded, so a failed test cannot leave a process behind for long.
const LINGER: Duration = Duration::from_secs(30);

type Outcome = Result<ExitCode, Box<dyn std::error::Error>>;

fn say(text: &str) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{text}")?;
    stdout.flush()
}

fn fail(id: &str, reason: &str) -> Outcome {
    eprintln!("ERROR: [youtube] {id}: {reason}");
    Ok(ExitCode::FAILURE)
}

struct Call {
    args: Vec<String>,
    sandbox: PathBuf,
    url: String,
    id: String,
}

impl Call {
    fn read() -> Result<Self, String> {
        let args: Vec<String> = std::env::args().collect();
        let node = value_after(&args, "--js-runtimes")?;
        let node = node.strip_prefix("node:").ok_or("not a node runtime")?;
        let sandbox = Path::new(node).parent().ok_or("node has no folder")?;
        let url = args.last().ok_or("no url")?.clone();
        let is_playlist = args.iter().any(|arg| arg == "--flat-playlist");
        let key = if is_playlist { "list=" } else { "v=" };
        let (_, rest) = url.split_once(key).ok_or("no id in the url")?;
        let id = rest.split('&').next().unwrap_or(rest).to_owned();
        Ok(Self {
            sandbox: sandbox.to_owned(),
            url,
            id,
            args,
        })
    }

    fn node(&self) -> String {
        self.sandbox.join("node.exe").to_string_lossy().into_owned()
    }

    /// Any argument the app would not have built is a failure.
    fn check(&self, expected: &[String]) -> Result<(), String> {
        if self.args == expected {
            return Ok(());
        }
        Err(format!("unexpected arguments: {:?}", self.args))
    }

    fn spawns(&self) -> io::Result<String> {
        fs::read_to_string(self.sandbox.join("spawns.log"))
    }

    /// How often this id was started before, the current start excluded.
    fn log_spawn(&self, kind: &str) -> io::Result<usize> {
        let mut log = OpenOptions::new()
            .append(true)
            .create(true)
            .open(self.sandbox.join("spawns.log"))?;
        let start = format!("{kind} {} ", self.id);
        log.write_all(format!("{start}{}\n", std::process::id()).as_bytes())?;
        let spawns = self.spawns()?;
        Ok(spawns
            .lines()
            .filter(|line| line.starts_with(&start))
            .count()
            - 1)
    }
}

fn value_after(args: &[String], flag: &str) -> Result<String, String> {
    let at = args.iter().position(|arg| arg == flag);
    let value = at.and_then(|at| args.get(at + 1));
    value.cloned().ok_or(format!("{flag} is missing"))
}

fn detect(call: &Call) -> Outcome {
    match call.id.as_str() {
        id if id.contains("slow") => sleep(LINGER),
        // Succeeds only while the other detection of the same link runs too.
        id if id.contains("together") => {
            let started = Instant::now();
            while call.spawns()?.lines().count() < 2 {
                if started.elapsed() > Duration::from_secs(5) {
                    return fail(id, "the other detection never started");
                }
                sleep(Duration::from_millis(10));
            }
        }
        _ => {}
    }
    match fs::read_to_string(call.sandbox.join(format!("{}.json", call.id))) {
        Ok(json) => say(&json)?,
        Err(_) => {
            eprintln!("WARNING: [youtube] {}: not the cause", call.id);
            return fail(&call.id, "This video is unavailable");
        }
    }
    Ok(ExitCode::SUCCESS)
}

struct Stream {
    format_id: String,
    ext: &'static str,
    sample: &'static str,
}

fn stream(selector: &str) -> Stream {
    let (format_id, ext, sample) = match selector {
        "399" => ("399", "mp4", "video-av1.mp4"),
        "139" => ("139", "m4a", "audio-mono.m4a"),
        audio if audio == "140" || audio.starts_with("ba[") => ("140", "m4a", "audio-stereo.m4a"),
        _ => ("137", "mp4", "video-h264.mp4"),
    };
    Stream {
        format_id: format_id.to_owned(),
        ext,
        sample,
    }
}

fn golden(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/media")
        .join(name)
}

fn thumbnail(stem: &str, format_id: &str) -> io::Result<()> {
    let first = format!("{stem}.f{format_id}.webp");
    let last = format!("{stem}.webp");
    say("[info] Downloading video thumbnail 42 ...")?;
    fs::copy(golden("cover.webp"), &first)?;
    say(&format!("[info] Writing video thumbnail 42 to: {first}"))?;
    fs::rename(&first, &last)?;
    say(&format!(
        "[MoveFiles] Moving file \"{first}\" to \"{last}\""
    ))
}

fn fetch(stem: &str, stream: &Stream, sample: &str, is_slow: bool) -> io::Result<()> {
    let path = format!("{stem}.f{}.{}", stream.format_id, stream.ext);
    thumbnail(stem, &stream.format_id)?;
    if Path::new(&path).exists() {
        say(&format!("[download] {path} has already been downloaded"))?;
        say("@PROG NA 1000 NA NA NA NA NA")?;
        return say(&format!("@PATH {path}"));
    }
    say(&format!("[download] Destination: {path}"))?;
    fs::write(format!("{path}.part"), b"half")?;
    say("@PROG 500 1000 NA 1000.5 1 NA NA")?;
    if is_slow {
        sleep(LINGER);
    }
    fs::copy(golden(sample), format!("{path}.part"))?;
    fs::rename(format!("{path}.part"), &path)?;
    say("@PROG 1000 1000 NA 1000.5 NA NA NA")?;
    say(&format!("@PATH {path}"))
}

fn download(call: &Call, earlier: usize, stem: &str, selector: &str) -> Outcome {
    let id = call.id.as_str();
    say(&format!("[youtube] {id}: Downloading webpage"))?;
    if id.contains("unavailable") || (id.contains("flaky") && earlier == 0) {
        return fail(id, "This video is unavailable");
    }
    if id.contains("forbidden") || (id.contains("refused") && earlier < 2) {
        return fail(
            id,
            "unable to download video data: HTTP Error 403: Forbidden",
        );
    }
    let mut streams: Vec<Stream> = selector.split(',').map(stream).collect();
    if id.contains("silent") {
        streams.retain(|stream| stream.ext == "mp4");
    }
    say(&format!(
        "[info] {id}: Downloading {} format(s)",
        streams.len()
    ))?;
    let last = streams.len() - 1;
    for (position, stream) in streams.iter().enumerate() {
        let is_bad = id.contains("broken") && earlier == 0 && position == last;
        let sample = if is_bad {
            "progressive.mp4"
        } else {
            stream.sample
        };
        let is_slow = id.contains("slow") && position == last;
        fetch(stem, stream, sample, is_slow)?;
    }
    if id.contains("late") {
        return fail(id, "failed after the last stream");
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> Outcome {
    let call = Call::read()?;
    let (exe, node) = (call.args[0].clone(), call.node());
    let has = |flag: &str| call.args.iter().any(|arg| arg == flag);
    if has("--flat-playlist") {
        call.check(&detect_playlist_args(&exe, Some(&node), &call.url))?;
        call.log_spawn("playlist")?;
        return detect(&call);
    }
    if has("--dump-json") {
        call.check(&detect_video_args(&exe, Some(&node), &call.url))?;
        call.log_spawn("video")?;
        return detect(&call);
    }
    let selector = value_after(&call.args, "-f")?;
    let output = value_after(&call.args, "-o")?;
    let stem = output.strip_suffix(".f%(format_id)s.%(ext)s");
    let stem = stem
        .ok_or("unexpected -o")?
        .replace("%(_|$)s", "$")
        .replace("%(_|%)s", "%");
    call.check(&download_args(
        &exe,
        Some(&node),
        &call.url,
        &selector,
        &stem,
    ))?;
    let earlier = call.log_spawn("download")?;
    download(&call, earlier, &stem, &selector)
}
