use super::*;

#[test]
fn is_youtube_url_accepts_allowed_hosts() {
    for url in [
        "https://www.youtube.com/watch?v=abc123",
        "https://youtube.com/watch?v=abc123",
        "https://music.youtube.com/watch?v=abc123",
        "https://youtu.be/abc123",
    ] {
        assert!(is_youtube_url(url), "{url}");
    }
}

#[test]
fn is_youtube_url_rejects_everything_else() {
    for url in [
        "",
        "not a url",
        "https://vimeo.com/12345",
        "https://evil.com/watch?v=abc",
        // A lookalike host must not pass on a suffix match.
        "https://notyoutube.com/watch?v=abc",
    ] {
        assert!(!is_youtube_url(url), "{url}");
    }
}

fn kind(has_video: bool, has_playlist: bool) -> YouTubeUrlKind {
    YouTubeUrlKind {
        has_video,
        has_playlist,
    }
}

#[test]
fn get_kind_watch_url_is_video_only() {
    let url = "https://www.youtube.com/watch?v=abc123";
    assert_eq!(get_kind(url), kind(true, false));
}

#[test]
fn get_kind_watch_plus_list_is_both() {
    let url = "https://www.youtube.com/watch?v=abc&list=PL123";
    assert_eq!(get_kind(url), kind(true, true));
}

#[test]
fn get_kind_excludes_radio_mix_playlists() {
    let url = "https://www.youtube.com/watch?v=abc&list=RDabc";
    assert_eq!(get_kind(url), kind(true, false));
}

#[test]
fn get_kind_short_link_is_video() {
    assert!(get_kind("https://youtu.be/abc123").has_video);
}

#[test]
fn get_kind_bare_short_link_host_is_not_video() {
    assert!(!get_kind("https://youtu.be/").has_video);
}

#[test]
fn get_kind_non_you_tube_is_neither() {
    assert_eq!(get_kind("https://vimeo.com/1"), kind(false, false));
}

#[test]
fn video_key_is_the_id_in_every_kind_of_link() {
    for link in [
        "https://www.youtube.com/watch?v=jNQXAC9IVRw&list=PL1",
        "https://youtu.be/jNQXAC9IVRw?t=3",
        "https://www.youtube.com/shorts/jNQXAC9IVRw",
    ] {
        assert_eq!(video_key(link), "jNQXAC9IVRw");
    }
}

#[test]
fn video_key_is_safe_in_a_file_name() {
    let link = r"https://www.youtube.com/watch?v=..%2F..%5Ca%3Ab.exe-0123456789";
    assert_eq!(video_key(link), "abexe-0123456789");
    assert_eq!(video_key("https://evil.com/watch?v=abc"), "");
}
