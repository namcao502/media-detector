//! Command lines for `yt-dlp.exe`; element 0 is the executable.

use crate::ytdlp::output::{PATH_PREFIX, PROGRESS_FIELDS, PROGRESS_PREFIX};

// Each is the default value of a field that does not exist. `$$` and `%%` are not enough:
// yt-dlp expands `$NAME` itself, and misreads `%%` right before a field.
const DOLLAR: &str = "%(_|$)s";
const PERCENT: &str = "%(_|%)s";

fn owned(args: &[&str]) -> Vec<String> {
    args.iter().map(|&arg| arg.to_owned()).collect()
}

// All three fight HTTP 403: the JS challenges need a runtime and the EJS script,
// and yt-dlp's default client 403s on every video (yt-dlp#17456).
pub fn youtube_access(node_exe: Option<&str>) -> Vec<String> {
    let mut args = Vec::new();
    if let Some(node) = node_exe.filter(|node| !node.is_empty()) {
        args.push("--js-runtimes".to_owned());
        args.push(format!("node:{node}"));
    }
    args.extend(owned(&[
        "--remote-components",
        "ejs:github",
        "--extractor-args",
        "youtube:player_client=web_embedded,default",
    ]));
    args
}

pub fn progress_template() -> Vec<String> {
    let fields = PROGRESS_FIELDS
        .map(|field| format!("%(progress.{field})s"))
        .join(" ");
    vec![
        "--newline".to_owned(),
        "--progress-template".to_owned(),
        format!("download:{PROGRESS_PREFIX} {fields}"),
    ]
}

// The frozen exe ignores PYTHONIOENCODING, so only --encoding keeps non-ASCII paths intact.
// `--` stops a url from ever being read as a flag.
fn command(ytdlp_exe: &str, node_exe: Option<&str>, flags: Vec<String>, url: &str) -> Vec<String> {
    let mut args = owned(&[ytdlp_exe, "--encoding", "utf-8"]);
    args.extend(youtube_access(node_exe));
    args.extend(flags);
    args.extend(owned(&["--", url]));
    args
}

pub fn detect_video_args(ytdlp_exe: &str, node_exe: Option<&str>, url: &str) -> Vec<String> {
    let flags = owned(&["--dump-json", "--no-playlist"]);
    command(ytdlp_exe, node_exe, flags, url)
}

// --flat-playlist avoids probing every video's formats, which keeps long lists fast.
pub fn detect_playlist_args(ytdlp_exe: &str, node_exe: Option<&str>, url: &str) -> Vec<String> {
    let flags = owned(&["--flat-playlist", "--dump-single-json", "--yes-playlist"]);
    command(ytdlp_exe, node_exe, flags, url)
}

/// `path` as an output template that yields exactly `path`.
fn literal(path: &str) -> String {
    path.replace('%', PERCENT).replace('$', DOLLAR)
}

/// A comma in `selector` downloads separate files, each tagged with its format id.
pub fn download_args(
    ytdlp_exe: &str,
    node_exe: Option<&str>,
    url: &str,
    selector: &str,
    path_without_ext: &str,
) -> Vec<String> {
    let stem = literal(path_without_ext);
    let media = format!("{stem}.f%(format_id)s.%(ext)s");
    let thumbnail = format!("thumbnail:{stem}.%(ext)s");

    let mut flags = owned(&["--no-playlist"]);
    flags.extend(progress_template());
    // --print alone turns on quiet and simulate, hence the two --no- flags.
    let print = format!("after_move:{PATH_PREFIX}%(filepath)s");
    flags.extend(owned(&["--no-quiet", "--no-simulate", "--print", &print]));
    flags.extend(owned(&["--fixup", "never", "--write-thumbnail"]));
    flags.extend(owned(&["-f", selector, "-o", &media, "-o", &thumbnail]));
    command(ytdlp_exe, node_exe, flags, url)
}

#[cfg(test)]
mod tests;
