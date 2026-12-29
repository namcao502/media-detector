use super::*;

const EXE: &str = r"C:\app\vendor\yt-dlp.exe";
const NODE: &str = r"C:\Program Files\nodejs\node.exe";
const URL: &str = "https://www.youtube.com/watch?v=jNQXAC9IVRw";
const STEM: &str = r"C:\Downloads\Song 100% Vol. 2";

fn value_after<'a>(args: &'a [String], flag: &str) -> &'a str {
    let at = args
        .iter()
        .position(|a| a == flag)
        .expect("flag is present");
    &args[at + 1]
}

fn download(node: Option<&str>) -> Vec<String> {
    download_args(EXE, node, URL, "140", STEM)
}

fn all_commands(node: Option<&str>) -> [Vec<String>; 3] {
    [
        download(node),
        detect_video_args(EXE, node, URL),
        detect_playlist_args(EXE, node, URL),
    ]
}

#[test]
fn access_passes_the_node_path_and_solver() {
    let args = youtube_access(Some(NODE));
    assert_eq!(value_after(&args, "--js-runtimes"), format!("node:{NODE}"));
    assert_eq!(value_after(&args, "--remote-components"), "ejs:github");
}

#[test]
fn access_keeps_web_embedded_without_node() {
    for node in [None, Some("")] {
        let args = youtube_access(node);
        assert!(!args.iter().any(|a| a == "--js-runtimes"));
        assert_eq!(
            value_after(&args, "--extractor-args"),
            "youtube:player_client=web_embedded,default"
        );
    }
}

#[test]
fn every_command_starts_with_exe_encoding_and_access() {
    let mut start = vec![EXE.to_owned(), "--encoding".to_owned(), "utf-8".to_owned()];
    start.extend(youtube_access(Some(NODE)));
    for args in all_commands(Some(NODE)) {
        assert_eq!(args[..start.len()], start[..]);
    }
}

#[test]
fn url_always_follows_a_double_dash() {
    for args in all_commands(None) {
        assert_eq!(args[args.len() - 2..], ["--".to_owned(), URL.to_owned()]);
        assert_eq!(args.iter().filter(|a| *a == URL).count(), 1);
    }
}

#[test]
fn detect_args_keep_the_csharp_flags() {
    let video = detect_video_args(EXE, None, URL);
    assert!(video.iter().any(|a| a == "--dump-json"));
    assert!(video.iter().any(|a| a == "--no-playlist"));
    let playlist = detect_playlist_args(EXE, None, URL);
    for flag in ["--flat-playlist", "--dump-single-json", "--yes-playlist"] {
        assert!(playlist.iter().any(|a| a == flag), "{flag}");
    }
}

#[test]
fn detect_args_never_contain_print() {
    assert!(!detect_video_args(EXE, None, URL).contains(&"--print".to_owned()));
    assert!(!detect_playlist_args(EXE, None, URL).contains(&"--print".to_owned()));
}

#[test]
fn download_args_print_paths_without_going_quiet() {
    let args = download(None);
    assert_eq!(
        value_after(&args, "--print"),
        "after_move:@PATH %(filepath)s"
    );
    assert_eq!(value_after(&args, "--fixup"), "never");
    assert_eq!(value_after(&args, "-f"), "140");
    for flag in [
        "--no-playlist",
        "--no-quiet",
        "--no-simulate",
        "--write-thumbnail",
        "--newline",
    ] {
        assert!(args.iter().any(|a| a == flag), "{flag}");
    }
}

#[test]
fn download_args_never_need_ffmpeg() {
    use crate::model::{AudioTarget, PlaylistTarget, VideoQuality};
    use crate::ytdlp::format_args::{playlist_selector, video_selector};

    let selectors = [
        playlist_selector(PlaylistTarget::Audio(AudioTarget::M4a)),
        playlist_selector(PlaylistTarget::Audio(AudioTarget::Mp3)),
        playlist_selector(PlaylistTarget::Video(VideoQuality::Q1080)),
        playlist_selector(PlaylistTarget::Video(VideoQuality::Q720)),
        playlist_selector(PlaylistTarget::Video(VideoQuality::Best)),
        video_selector("137"),
    ];
    let banned = [
        "-x",
        "--audio-format",
        "--convert-thumbnails",
        "--merge-output-format",
        "--ffmpeg-location",
    ];
    for selector in selectors {
        assert!(!selector.contains('+'), "{selector}");
        let args = download_args(EXE, Some(NODE), URL, &selector, STEM);
        for arg in &args {
            assert!(
                !arg.starts_with("--embed-") && !banned.contains(&arg.as_str()),
                "{arg}"
            );
        }
    }
}

#[test]
fn percent_in_the_name_is_escaped_in_both_outputs() {
    let args = download(None);
    let outputs: Vec<&str> = args
        .windows(2)
        .filter(|pair| pair[0] == "-o")
        .map(|pair| pair[1].as_str())
        .collect();
    assert_eq!(
        outputs,
        [
            r"C:\Downloads\Song 100%(_|%)s Vol. 2.f%(format_id)s.%(ext)s",
            r"thumbnail:C:\Downloads\Song 100%(_|%)s Vol. 2.%(ext)s",
        ]
    );
}

#[test]
fn dollar_in_the_name_never_reaches_ytdlp_as_a_variable() {
    let args = download_args(EXE, None, URL, "140", r"C:\out\$TEMP 5%$");
    let outputs: Vec<&String> = args.iter().filter(|a| a.contains(r"C:\out")).collect();
    assert_eq!(
        outputs,
        [
            r"C:\out\%(_|$)sTEMP 5%(_|%)s%(_|$)s.f%(format_id)s.%(ext)s",
            r"thumbnail:C:\out\%(_|$)sTEMP 5%(_|%)s%(_|$)s.%(ext)s",
        ]
    );
}
