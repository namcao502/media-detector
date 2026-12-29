//! Runs the services from a terminal: `cargo run --example smoke -- <command> ... <folder>`.

use std::process::ExitCode;

use media_core::formats::audio_id;
use media_core::log::{self, LogLevel};
use media_core::model::{
    AudioTarget, DownloadLine, MediaInfo, NameSource, PlaylistLine, PlaylistTarget, StageEvent,
    VideoQuality,
};
use media_core::services::{
    DownloadRequest, DownloadTarget, PlaylistDownloadRequest, Tools, detect, run_download,
    run_playlist,
};
use media_core::storage::settings::DEFAULT_CONCURRENCY;
use tokio::sync::mpsc::unbounded_channel;
use tokio_util::sync::CancellationToken;

const USAGE: &str = "usage: smoke detect <url>
       smoke video <url> <format-id> <folder>
       smoke audio <url> <m4a|mp3> <folder>
       smoke playlist <url> <m4a|mp3|720|1080|best> [concurrency] <folder>";

/// Hides progress until it has moved by ten percent.
#[derive(Default)]
struct Printer {
    shown: f64,
}

impl Printer {
    fn event(&mut self, label: &str, event: StageEvent) {
        match event {
            StageEvent::Phase(phase) => println!("{label}{}", phase.label()),
            StageEvent::Progress(progress) => {
                // A drop means the next stream, or a new attempt, has begun.
                let moved = progress.percent - self.shown;
                if moved >= 10.0 || moved < 0.0 {
                    self.shown = progress.percent;
                    println!("{label}{:.0}%", progress.percent);
                }
            }
        }
    }
}

async fn media(tools: &Tools, url: &str, cancel: &CancellationToken) -> Result<MediaInfo, String> {
    let detection = detect(tools, url, cancel).await;
    let missing = "the link has no video".to_owned();
    detection.media.ok_or(detection.error.unwrap_or(missing))
}

async fn show(url: &str, cancel: &CancellationToken) -> Result<(), String> {
    let detection = detect(&Tools::resolve(), url, cancel).await;
    if let Some(media) = &detection.media {
        println!("{media:#?}");
    }
    if let Some(playlist) = &detection.playlist {
        println!("{playlist:#?}");
    }
    detection.error.map_or(Ok(()), Err)
}

async fn single(
    url: &str,
    format: &str,
    is_video: bool,
    folder: &str,
    cancel: CancellationToken,
) -> Result<(), String> {
    let tools = Tools::resolve();
    let media = media(&tools, url, &cancel).await?;
    let format_id = format.to_owned();
    let target = match (is_video, format) {
        (true, _) => DownloadTarget::Video {
            height: media
                .video_formats
                .iter()
                .find(|video| video.format_id == format_id)
                .ok_or("no such video format")?
                .height,
            format_id,
        },
        (false, "mp3") => DownloadTarget::Mp3,
        (false, "m4a") => DownloadTarget::Audio {
            format_id: audio_id(&media.audio_formats)
                .ok_or("no audio format")?
                .to_owned(),
        },
        _ => return Err(USAGE.to_owned()),
    };
    let request = DownloadRequest {
        url: url.to_owned(),
        target,
        source: NameSource {
            title: media.title,
            track: media.track,
            artist: media.artist,
            uploader: Some(media.channel),
            channel: None,
        },
        output_dir: Some(absolute(folder)?),
        clean_names: true,
        custom_name: None,
    };
    let (output, mut lines) = unbounded_channel();
    let run = tokio::spawn(run_download(tools, request, output, cancel));
    let mut printer = Printer::default();
    let mut result = Err("the download ended without a result".to_owned());
    while let Some(line) = lines.recv().await {
        match line {
            DownloadLine::Stage(event) => printer.event("", event),
            DownloadLine::Error(text) => result = Err(text),
            end => {
                println!("{end:?}");
                result = match end {
                    DownloadLine::Done { .. } => Ok(()),
                    _ => Err("cancelled".to_owned()),
                };
            }
        }
    }
    run.await.map_err(|error| error.to_string())?;
    result
}

fn playlist_target(name: &str) -> Result<PlaylistTarget, String> {
    Ok(match name {
        "m4a" => PlaylistTarget::Audio(AudioTarget::M4a),
        "mp3" => PlaylistTarget::Audio(AudioTarget::Mp3),
        "720" => PlaylistTarget::Video(VideoQuality::Q720),
        "1080" => PlaylistTarget::Video(VideoQuality::Q1080),
        "best" => PlaylistTarget::Video(VideoQuality::Best),
        _ => return Err(USAGE.to_owned()),
    })
}

async fn playlist(
    url: &str,
    target: &str,
    concurrency: u32,
    folder: &str,
    cancel: CancellationToken,
) -> Result<(), String> {
    let request = PlaylistDownloadRequest {
        url: url.to_owned(),
        target: playlist_target(target)?,
        output_dir: Some(absolute(folder)?),
        clean_names: true,
        concurrency,
    };
    let (output, mut lines) = unbounded_channel();
    let run = tokio::spawn(run_playlist(Tools::resolve(), request, output, cancel));
    let mut printers = std::collections::HashMap::<usize, Printer>::new();
    let mut result = Ok(());
    while let Some(line) = lines.recv().await {
        match line {
            PlaylistLine::Track { index, event } => {
                let printer = printers.entry(index).or_default();
                printer.event(&format!("track {index}: "), event);
            }
            PlaylistLine::Error(text) => result = Err(text),
            line => {
                println!("{line:?}");
                if let PlaylistLine::BatchDone(batch) = line
                    && batch.failed != 0
                {
                    result = result.and(Err(format!("{} tracks missing", batch.failed)));
                }
            }
        }
    }
    run.await.map_err(|error| error.to_string())?;
    result
}

// A relative folder would be refused by the services, in favour of Documents.
fn absolute(folder: &str) -> Result<String, String> {
    let path = std::path::absolute(folder).map_err(|error| error.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

async fn run(args: &[&str], cancel: CancellationToken) -> Result<(), String> {
    match args {
        ["detect", url] => show(url, &cancel).await,
        ["video", url, format_id, folder] => single(url, format_id, true, folder, cancel).await,
        ["audio", url, format, folder] => single(url, format, false, folder, cancel).await,
        ["playlist", url, target, folder] => {
            playlist(url, target, DEFAULT_CONCURRENCY, folder, cancel).await
        }
        ["playlist", url, target, concurrency, folder] => {
            let concurrency = concurrency.parse().map_err(|_| USAGE.to_owned())?;
            playlist(url, target, concurrency, folder, cancel).await
        }
        _ => Err(USAGE.to_owned()),
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    log::set_listener(|entry| {
        if entry.level >= LogLevel::Warn {
            eprintln!("{}", entry.format());
        }
    });
    let cancel = CancellationToken::new();
    let on_ctrl_c = cancel.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            on_ctrl_c.cancel();
        }
    });
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match run(&args, cancel).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(text) => {
            eprintln!("error: {text}");
            ExitCode::FAILURE
        }
    }
}
