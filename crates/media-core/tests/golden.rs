//! Compares with outputs exported from the earlier C# app, which commit c14e3a1 still holds.

use std::path::PathBuf;

use media_core::display::{format_bytes, format_duration, format_speed, parent_dir};
use media_core::model::{NameParts, NameSource};
use media_core::naming;
use media_core::ytdlp::args::{progress_template, youtube_access};
use media_core::ytdlp::format_args::sanitize_folder_name;
use serde_json::{Value, json};

const MAX_REPORTED: usize = 20;

type NumberFormat = fn(Option<f64>) -> String;

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name)
}

fn load(name: &str) -> Value {
    let text = std::fs::read_to_string(golden_path(name)).expect("golden file is readable");
    serde_json::from_str(&text).expect("golden file is JSON")
}

fn report(mismatches: &[String]) {
    let shown = &mismatches[..mismatches.len().min(MAX_REPORTED)];
    assert!(
        mismatches.is_empty(),
        "{} mismatches:\n{}",
        mismatches.len(),
        shown.join("\n")
    );
}

fn name_source(input: &Value) -> NameSource {
    let text = |key: &str| input[key].as_str().map(str::to_owned);
    NameSource {
        title: text("title").expect("title is a string"),
        track: text("track"),
        artist: text("artist"),
        uploader: text("uploader"),
        channel: text("channel"),
    }
}

fn parts_json(parts: Option<NameParts>) -> Value {
    parts.map_or(
        Value::Null,
        |p| json!({"title": p.title, "artist": p.artist}),
    )
}

fn actual_entry(input: &Value) -> Value {
    let source = name_source(input);
    let show = naming::parse_show_title(&source.title)
        .map_or(Value::Null, |s| json!({"track": s.track, "cast": s.cast}));
    let stem = naming::download_stem(&source);
    let tags = |clean, custom| parts_json(naming::metadata_override_for(&source, clean, custom));
    json!({
        "input": input,
        "show": show,
        "clean_title": naming::clean_title(&source.title),
        "split": parts_json(Some(naming::split_name(&source))),
        "download_stem": stem,
        "raw_stem": naming::raw_stem(&source),
        "sanitize_user_stem": naming::sanitize_user_stem(Some(&source.title)),
        "output_template": naming::output_template_for(&stem),
        "metadata_clean_on": tags(true, None),
        "metadata_clean_off": tags(false, None),
        "metadata_clean_off_custom": tags(false, Some(" Typed: name ")),
    })
}

fn check_names(file: &str) {
    let golden = load(file);
    let entries = golden.as_array().expect("an array of entries");
    assert!(!entries.is_empty(), "{file} is empty");
    let mut mismatches = Vec::new();
    for expected in entries {
        let actual = actual_entry(&expected["input"]);
        let fields = expected.as_object().expect("an entry object");
        for (field, value) in fields {
            if actual[field] != *value {
                mismatches.push(format!(
                    "title {} field {field}: expected {value} actual {}",
                    expected["input"]["title"], actual[field]
                ));
            }
        }
    }
    report(&mismatches);
}

#[test]
fn golden_names_match_csharp() {
    check_names("names.json");
}

#[test]
fn local_names_match_csharp() {
    if !golden_path("names.local.json").exists() {
        println!("skipped: names.local.json is absent");
        return;
    }
    check_names("names.local.json");
}

#[test]
fn golden_display_matches_csharp() {
    let golden = load("display.json");
    let number_formats: [(&str, NumberFormat); 3] = [
        ("format_bytes", format_bytes),
        ("format_speed", format_speed),
        ("format_duration", format_duration),
    ];
    let mut mismatches = Vec::new();
    for (name, format) in number_formats {
        for case in golden[name].as_array().expect("an array of cases") {
            let actual = format(case["input"].as_f64());
            if case["expected"] != actual.as_str() {
                mismatches.push(format!("{name} {case}: actual {actual}"));
            }
        }
    }
    for case in golden["parent_dir"].as_array().expect("an array of cases") {
        let actual = parent_dir(case["input"].as_str().expect("a path"));
        if case["expected"] != actual {
            mismatches.push(format!("parent_dir {case}: actual {actual}"));
        }
    }
    report(&mismatches);
}

#[test]
fn golden_access_and_progress_args_match_csharp() {
    let golden = load("args.json");
    let mut mismatches = Vec::new();
    for case in golden["youtube_access"]
        .as_array()
        .expect("an array of cases")
    {
        let actual = json!(youtube_access(case["node"].as_str()));
        if case["args"] != actual {
            mismatches.push(format!("youtube_access {case}: actual {actual}"));
        }
    }
    let template = json!(progress_template());
    if golden["progress_template"] != template {
        mismatches.push(format!("progress_template: actual {template}"));
    }
    let folders = golden["sanitize_folder_name"].as_array();
    for case in folders.expect("an array of cases") {
        let actual = sanitize_folder_name(case["input"].as_str().expect("a name"));
        if case["expected"] != actual.as_str() {
            mismatches.push(format!("sanitize_folder_name {case}: actual {actual}"));
        }
    }
    report(&mismatches);
}
