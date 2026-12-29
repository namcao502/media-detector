use super::*;

const VIDEO: &str = include_str!("../../../tests/golden/ytdlp/detect-video.json");
const PLAYLIST: &str = include_str!("../../../tests/golden/ytdlp/detect-playlist.json");

fn video_ids(info: &MediaInfo) -> Vec<&str> {
    info.video_formats
        .iter()
        .map(|f| f.format_id.as_str())
        .collect()
}

fn audio_ids(info: &MediaInfo) -> Vec<&str> {
    info.audio_formats
        .iter()
        .map(|f| f.format_id.as_str())
        .collect()
}

#[test]
fn detect_video_lists_only_mergeable_formats() {
    let info = parse_media_info(VIDEO).expect("real output parses");
    assert_eq!(info.title, "Me at the zoo");
    assert_eq!(info.channel, "jawed");
    assert_eq!(info.duration, 19.0);
    assert_eq!(info.view_count, Some(453_008_848));
    assert_eq!(info.artist, None);
    assert_eq!(video_ids(&info), ["134", "133", "395", "160"]);
    assert_eq!(audio_ids(&info), ["140", "140-drc", "139", "139-drc"]);
}

#[test]
fn filters_and_sorts_formats() {
    let json = r#"{"formats":[
        {"format_id":"lo","ext":"mp4","protocol":"https","width":1280,"height":720.0,"vcodec":"avc1","acodec":"none","filesize":10.7},
        {"format_id":"hi","ext":"mp4","protocol":"https","width":1920,"height":1080,"vcodec":"avc1","fps":null},
        {"format_id":"muxed","ext":"mp4","protocol":"https","width":640,"height":360,"vcodec":"avc1","acodec":"mp4a"},
        {"format_id":"webm","ext":"webm","protocol":"https","width":640,"height":360,"vcodec":"vp9","acodec":"none"},
        {"format_id":"a0","ext":"m4a","protocol":"https","vcodec":"none","acodec":"mp4a","abr":null},
        {"format_id":"a129","ext":"m4a","protocol":"https","vcodec":"none","acodec":"mp4a","abr":129,"width":1,"audio_channels":6},
        {"format_id":"hls","ext":"m4a","protocol":"m3u8_native","vcodec":"none","acodec":"mp4a"},
        null
    ]}"#;
    let info = parse_media_info(json).expect("parses");
    assert_eq!(video_ids(&info), ["hi", "lo"]);
    assert_eq!(audio_ids(&info), ["a129", "a0"]);
    assert_eq!(info.video_formats[1].filesize, Some(10));
    let channels: Vec<_> = info.audio_formats.iter().map(|f| f.channels).collect();
    assert_eq!(channels, [Some(6), None]);
}

#[test]
fn dubbed_sound_is_left_out() {
    let audio = |id: &str, abr: f64, language: &str| {
        format!(
            r#"{{"format_id":"{id}","ext":"m4a","protocol":"https","vcodec":"none","acodec":"mp4a","abr":{abr}{language}}}"#
        )
    };
    let ids = |formats: [String; 3]| {
        let json = format!(r#"{{"formats":[{}]}}"#, formats.join(","));
        let info = parse_media_info(&json).expect("parses");
        let ids = info.audio_formats.into_iter().map(|f| f.format_id);
        ids.collect::<Vec<_>>()
    };
    let (dub, original) = (
        r#","language_preference":-1"#,
        r#","language_preference":10"#,
    );

    let dubbed = [
        audio("140-0", 129.483, dub),
        audio("139-9", 48.0, original),
        audio("140-9", 129.478, original),
    ];
    assert_eq!(ids(dubbed), ["140-9", "139-9"]);
    let unmarked = [
        audio("a", 3.0, ""),
        audio("b", 2.0, dub),
        audio("c", 1.0, r#","language_preference":null"#),
    ];
    assert_eq!(ids(unmarked), ["a", "b", "c"]);
}

#[test]
fn defaults_missing_fields() {
    let info = parse_media_info(r#"{"formats":[]}"#).expect("parses");
    assert_eq!(info.title, "Unknown");
    assert_eq!(info.channel, "Unknown");
    assert_eq!(info.thumbnail, "");
    assert_eq!(info.artist, None);
}

#[test]
fn detect_playlist_reads_real_output() {
    let info = parse_playlist_info(PLAYLIST).expect("parses");
    let dump = parse_playlist_entries(PLAYLIST).expect("parses");
    assert_eq!(info.title, "hài kịch Hoài Linh");
    assert_eq!(info.count, 4);
    assert_eq!(info.tracks[1].author.as_deref(), Some("Thuy Nga"));
    assert_eq!(dump.entries[0].id, "9eWVH6cFBOE");
    assert_eq!(dump.title, info.title);
}

#[test]
fn playlist_info_and_entries_number_tracks_identically_when_an_entry_is_null() {
    let json = r#"{"title":"My List","entries":[
        {"id":"a","title":"One","channel":"Chan"}, null, {"title":"no id"}, {"id":"b"}]}"#;
    let info = parse_playlist_info(json).expect("parses");
    let dump = parse_playlist_entries(json).expect("parses");
    let ids: Vec<&str> = dump.entries.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["a", "b"]);
    assert_eq!(info.count, 2);
    for (position, (track, entry)) in info.tracks.iter().zip(&dump.entries).enumerate() {
        assert_eq!(track.index, position + 1);
        assert_eq!(track.title, entry.title);
        assert_eq!(track.author, entry.author);
    }
    assert_eq!(info.tracks[1].title, "Track 2");
    assert_eq!(dump.entries[0].author.as_deref(), Some("Chan"));
}

#[test]
fn playlist_falls_back_to_placeholder_titles() {
    let info = parse_playlist_info(r#"{"entries":[{"id":"a"}]}"#).expect("parses");
    assert_eq!(info.title, "Playlist");
    assert_eq!(info.tracks[0].title, "Track 1");
}

#[test]
fn malformed_json_is_an_error() {
    for text in ["", "{", "not json", "[]", "null"] {
        assert!(parse_media_info(text).is_err(), "{text}");
        assert!(parse_playlist_info(text).is_err(), "{text}");
        assert!(parse_playlist_entries(text).is_err(), "{text}");
    }
}
