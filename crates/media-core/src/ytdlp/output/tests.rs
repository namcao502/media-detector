use super::*;

fn progress(line: &str) -> Progress {
    parse_progress(line).expect("a progress line")
}

#[test]
fn reads_template_line() {
    let parsed = progress("@PROG 500 1000 NA 250.5 2 NA NA");
    assert_eq!(parsed.percent, 50.0);
    assert_eq!(parsed.downloaded_bytes, Some(500));
    assert_eq!(parsed.total_bytes, Some(1000));
    assert_eq!(parsed.speed_bytes_per_sec, Some(250.5));
    assert_eq!(parsed.eta_seconds, Some(2.0));
}

#[test]
fn na_fields_are_none() {
    let parsed = progress("@PROG 500 NA NA NA NA NA NA");
    assert_eq!(parsed.total_bytes, None);
    assert_eq!(parsed.speed_bytes_per_sec, None);
    assert_eq!(parsed.percent, 0.0);
}

#[test]
fn falls_back_to_the_estimated_total() {
    let parsed = progress("@PROG 250 NA 1000 NA NA 3 10");
    assert_eq!(parsed.total_bytes, Some(1000));
    assert_eq!(parsed.percent, 25.0);
    assert_eq!(parsed.fragment_index, Some(3));
    assert_eq!(parsed.fragment_count, Some(10));
}

#[test]
fn clamps_at_one_hundred() {
    assert_eq!(progress("@PROG 2000 1000 NA NA NA NA NA").percent, 100.0);
}

#[test]
fn rounds_halves_to_even_like_dotnet() {
    assert_eq!(progress("@PROG 1 2000 NA NA NA NA NA").percent, 0.0);
    assert_eq!(progress("@PROG 3 2000 NA NA NA NA NA").percent, 0.2);
}

#[test]
fn garbage_numbers_are_ignored() {
    let parsed = progress("@PROG abc inf nan -- 1e999");
    assert_eq!(parsed, Progress::default());
    assert_eq!(parse_progress("[download]  1.2.3% of 1MiB"), None);
}

#[test]
fn falls_back_to_the_human_readable_line() {
    assert_eq!(
        progress("[download]  42.3% of 3.29MiB at 1.23MiB/s").percent,
        42.3
    );
}

#[test]
fn unrelated_line_is_not_progress() {
    assert_eq!(parse_progress("some unrelated text"), None);
}

#[test]
fn maps_stage_prefixes() {
    for (line, phase) in [
        (
            r"[download] Destination: C:\out\a.m4a",
            DownloadPhase::Downloading,
        ),
        (
            "[youtube] abc: Downloading webpage",
            DownloadPhase::Extracting,
        ),
        ("[youtube:tab] Extracting URL", DownloadPhase::Extracting),
        (
            "[info] abc: Downloading 2 format(s): 133, 140",
            DownloadPhase::Extracting,
        ),
        ("[generic] Extracting URL", DownloadPhase::Extracting),
    ] {
        assert_eq!(parse_phase(line), Some(phase), "{line}");
    }
    for line in [
        "something else",
        "[MoveFiles] Moving file",
        "[Merger] Merging formats",
    ] {
        assert_eq!(parse_phase(line), None, "{line}");
    }
}

#[test]
fn phases_have_labels() {
    use DownloadPhase::*;
    let labels =
        [Extracting, Downloading, Merging, Converting, Finishing].map(DownloadPhase::label);
    assert_eq!(
        labels,
        [
            "Reading video page",
            "Downloading",
            "Merging video and audio",
            "Converting to MP3",
            "Finishing up"
        ]
    );
}

#[test]
fn reads_only_path_lines() {
    assert_eq!(
        parse_downloaded_path("@PATH C:\\out\\a b.m4a\r"),
        Some(PathBuf::from(r"C:\out\a b.m4a"))
    );
    assert_eq!(parse_downloaded_path("@PATH "), None);
    assert_eq!(
        parse_downloaded_path(r"[download] Destination: C:\out\a.m4a"),
        None
    );
}
