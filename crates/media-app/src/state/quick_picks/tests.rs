use super::*;

fn choice(target: DownloadTarget, ext: &str, codec: &str, is_recommended: bool) -> FormatChoice {
    FormatChoice {
        is_audio: !matches!(target, DownloadTarget::Video { .. }),
        target,
        badge: String::new(),
        ext: ext.to_owned(),
        codec: codec.to_owned(),
        fps: None,
        size: String::new(),
        plays_on_iphone: true,
        is_recommended,
    }
}

fn videos(formats: &[(u32, &str)]) -> Vec<FormatChoice> {
    let formats = formats.iter();
    formats
        .map(|(height, codec)| {
            let target = DownloadTarget::Video {
                format_id: format!("{height}-{codec}"),
                height: *height,
            };
            choice(target, "MP4", codec, false)
        })
        .collect()
}

fn shown(picks: &QuickPicks) -> Vec<(&str, usize)> {
    let options = picks.options.iter();
    options.map(|o| (o.label.as_str(), o.row)).collect()
}

#[test]
fn one_option_per_height_prefers_h264_and_starts_on_the_highest_of_those() {
    let choices = videos(&[
        (2160, "av01.0.12M.08"),
        (1080, "av01.0.08M.08"),
        (1080, "avc1.640028"),
        (720, "avc1.4D401F"),
        (240, "avc1.4D4015"),
    ]);
    let picks = video_picks(&choices);
    assert_eq!(shown(&picks), [("4K", 0), ("1080p", 2), ("720p", 3)]);
    assert_eq!(picks.selected, 1);
}

#[test]
fn heights_are_sorted_and_tiny_ones_only_show_alone() {
    let unsorted = video_picks(&videos(&[(480, "avc1"), (1440, "av01")]));
    assert_eq!(shown(&unsorted), [("1440p", 1), ("480p", 0)]);
    let tiny = video_picks(&videos(&[(240, "avc1"), (144, "avc1")]));
    assert_eq!(shown(&tiny), [("240p", 0), ("144p", 1)]);
}

#[test]
fn without_h264_the_highest_is_selected() {
    let picks = video_picks(&videos(&[(720, "av01"), (1080, "av01")]));
    assert_eq!(shown(&picks), [("1080p", 1), ("720p", 0)]);
    assert_eq!(picks.selected, 0);
    assert_eq!(video_picks(&[]), QuickPicks::default());
}

#[test]
fn music_offers_mp3_first_then_the_best_original() {
    let audio = |id: &str| DownloadTarget::Audio {
        format_id: id.to_owned(),
    };
    let choices = [
        choice(audio("139"), "M4A", "mp4a", false),
        choice(audio("140"), "M4A", "mp4a", true),
        choice(DownloadTarget::Mp3, "MP3", "converted", false),
    ];
    let picks = audio_picks(&choices);
    assert_eq!(shown(&picks), [("MP3", 2), ("M4A", 1)]);
    assert_eq!(picks.selected, 0);
    assert!(audio_picks(&[]).options.is_empty());
}
