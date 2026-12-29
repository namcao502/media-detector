use super::*;

fn video(id: &str, height: u32, ext: &str, fps: Option<f64>) -> VideoFormat {
    VideoFormat {
        format_id: id.into(),
        ext: ext.into(),
        width: height * 16 / 9,
        height,
        fps,
        vcodec: "avc1".into(),
        filesize: None,
    }
}

fn audio(id: &str, abr: f64, ext: &str) -> AudioFormat {
    AudioFormat {
        format_id: id.into(),
        ext: ext.into(),
        abr: Some(abr),
        acodec: "mp4a".into(),
        filesize: None,
        channels: None,
    }
}

#[test]
fn is_apple_playable_matches_ios_native_containers() {
    for (ext, expected) in [
        ("m4a", true),
        ("mp3", true),
        ("aac", true),
        ("mp4", true),
        ("webm", false),
        ("opus", false),
    ] {
        assert_eq!(is_apple_playable(ext), expected, "{ext}");
    }
}

#[test]
fn sort_audio_for_apple_floats_playable_to_top_preserving_order() {
    let input = [
        audio("1", 160.0, "webm"),
        audio("2", 128.0, "m4a"),
        audio("3", 70.0, "opus"),
        audio("4", 48.0, "m4a"),
    ];
    let sorted = sort_audio_for_apple(&input);
    let ids: Vec<&str> = sorted.iter().map(|f| f.format_id.as_str()).collect();
    assert_eq!(ids, ["2", "4", "1", "3"]);
}

#[test]
fn sort_audio_for_apple_does_not_mutate_input() {
    let input = [audio("1", 160.0, "webm"), audio("2", 128.0, "m4a")];
    sort_audio_for_apple(&input);
    assert_eq!(input[0].format_id, "1");
}

#[test]
fn recommended_video_picks_highest_resolution() {
    let formats = [
        video("lo", 720, "mp4", None),
        video("hi", 1080, "mp4", None),
    ];
    assert_eq!(video_id(&formats), Some("hi"));
}

#[test]
fn recommended_video_breaks_resolution_tie_toward_mp4() {
    let formats = [
        video("webmone", 1080, "webm", None),
        video("mp4one", 1080, "mp4", None),
    ];
    assert_eq!(video_id(&formats), Some("mp4one"));
}

#[test]
fn recommended_video_breaks_container_tie_toward_higher_fps() {
    let formats = [
        video("thirty", 1080, "mp4", Some(30.0)),
        video("sixty", 1080, "mp4", Some(60.0)),
    ];
    assert_eq!(video_id(&formats), Some("sixty"));
}

#[test]
fn recommended_video_null_when_empty() {
    assert_eq!(video_id(&[]), None);
}

#[test]
fn recommended_audio_prefers_highest_bitrate_among_apple_playable() {
    let formats = [
        audio("opushigh", 160.0, "opus"),
        audio("m4ahigh", 128.0, "m4a"),
        audio("m4alow", 48.0, "m4a"),
    ];
    assert_eq!(audio_id(&formats), Some("m4ahigh"));
}

#[test]
fn recommended_audio_falls_back_when_nothing_playable() {
    let formats = [
        audio("opuslow", 70.0, "opus"),
        audio("opushigh", 160.0, "webm"),
    ];
    assert_eq!(audio_id(&formats), Some("opushigh"));
}

#[test]
fn recommended_audio_null_when_empty() {
    assert_eq!(audio_id(&[]), None);
}
