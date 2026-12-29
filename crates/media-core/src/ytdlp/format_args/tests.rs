use super::*;

const AAC: &str = "ba[ext=m4a][audio_channels<=2][protocol=https]/ba[ext=m4a][protocol=https]";

fn video(quality: VideoQuality) -> String {
    playlist_selector(PlaylistTarget::Video(quality))
}

#[test]
fn audio_targets_ask_for_a_stereo_aac_source() {
    for target in [AudioTarget::M4a, AudioTarget::Mp3] {
        assert_eq!(playlist_selector(PlaylistTarget::Audio(target)), AAC);
    }
}

#[test]
fn capped_video_takes_two_separate_files() {
    for (quality, height) in [(VideoQuality::Q1080, 1080), (VideoQuality::Q720, 720)] {
        assert_eq!(
            video(quality),
            format!(
                "bv[height<={height}][vcodec^=avc1][protocol=https]/bv[height<={height}][ext=mp4][protocol=https],{AAC}"
            )
        );
    }
}

#[test]
fn best_video_has_no_height_cap() {
    assert_eq!(
        video(VideoQuality::Best),
        format!(
            "bv[height>1080][ext=mp4][protocol=https]/bv[vcodec^=avc1][protocol=https]/bv[ext=mp4][protocol=https],{AAC}"
        )
    );
}

#[test]
fn chosen_video_format_adds_the_audio_file() {
    assert_eq!(video_selector("137"), format!("137,{AAC}"));
}

#[test]
fn folder_names_lose_illegal_characters() {
    for (input, expected) in [
        ("Normal Name", "Normal Name"),
        ("a/b:c*d?e", "a_b_c_d_e"),
        ("trailing dots...", "trailing dots"),
        ("   ", "Playlist"),
    ] {
        assert_eq!(sanitize_folder_name(input), expected);
    }
}
