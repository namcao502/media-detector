use super::*;
use crate::model::DownloadPhase;

const FRESH: &str = include_str!("../../../tests/golden/ytdlp/download-fresh.log");
const AGAIN: &str = include_str!("../../../tests/golden/ytdlp/download-again.log");
const UNAVAILABLE: &str = include_str!("../../../tests/golden/ytdlp/download-unavailable.log");

fn run<'a>(lines: impl IntoIterator<Item = &'a str>) -> (Vec<StageEvent>, TranslatedOutput) {
    let mut translator = DownloadTranslator::default();
    let events = lines
        .into_iter()
        .flat_map(|line| translator.accept(line))
        .collect();
    (events, translator.finish())
}

fn phases(events: &[StageEvent]) -> Vec<DownloadPhase> {
    events
        .iter()
        .filter_map(|event| match event {
            StageEvent::Phase(phase) => Some(*phase),
            StageEvent::Progress(_) => None,
        })
        .collect()
}

fn both_streams() -> Vec<PathBuf> {
    [
        r"C:\Downloads\Bài hát 100% Vol. 2.f133.mp4",
        r"C:\Downloads\Bài hát 100% Vol. 2.f140.m4a",
    ]
    .map(PathBuf::from)
    .to_vec()
}

#[test]
fn emits_progress_per_template_line() {
    let (events, _) = run([
        "@PROG 500 1000 NA NA NA NA NA",
        "@PROG 750 1000 NA NA NA NA NA",
    ]);
    assert_eq!(events.len(), 2);
}

#[test]
fn finish_collects_every_path_line() {
    assert_eq!(run(FRESH.lines()).1.downloaded_paths, both_streams());
}

#[test]
fn finish_reads_path_when_file_was_already_downloaded() {
    assert_eq!(run(AGAIN.lines()).1.downloaded_paths, both_streams());
}

#[test]
fn warnings_are_not_errors() {
    assert!(FRESH.contains("WARNING:"));
    assert_eq!(run(FRESH.lines()).1.error_message, None);
}

#[test]
fn unavailable_video_reports_the_error_text() {
    let output = run(UNAVAILABLE.lines()).1;
    assert_eq!(
        output.error_message.as_deref(),
        Some("[youtube] aaaaaaaaaaa: This video is unavailable")
    );
    assert!(output.downloaded_paths.is_empty());
}

#[test]
fn joins_multiple_errors_whatever_the_case() {
    let output = run(["ERROR: first", "error: second"]).1;
    assert_eq!(output.error_message.as_deref(), Some("first second"));
}

#[test]
fn phases_never_go_backwards_between_streams() {
    use DownloadPhase::{Downloading, Extracting};
    assert_eq!(phases(&run(FRESH.lines()).0), [Extracting, Downloading]);
}

#[test]
fn an_error_shared_by_both_streams_is_reported_once() {
    let mut translator = DownloadTranslator::default();
    for _ in 0..2 {
        translator.accept("ERROR: HTTP Error 403: Forbidden");
    }
    let message = translator.finish().error_message;
    assert_eq!(message.as_deref(), Some("HTTP Error 403: Forbidden"));
}
