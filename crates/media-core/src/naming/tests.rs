use super::*;
use crate::model::ShowParts;

fn source(title: &str) -> NameSource {
    NameSource {
        title: title.into(),
        ..NameSource::default()
    }
}

fn by_artist(title: &str, artist: &str) -> NameSource {
    NameSource {
        artist: Some(artist.into()),
        ..source(title)
    }
}

fn parts(title: &str, artist: &str) -> NameParts {
    NameParts {
        title: title.into(),
        artist: artist.into(),
    }
}

fn assert_show(title: &str, track: &str, cast: &str) {
    let expected = ShowParts {
        track: track.into(),
        cast: Some(cast.into()),
    };
    assert_eq!(parse_show_title(title), Some(expected));
}

#[test]
fn artist_goes_after_title() {
    let stem = download_stem(&by_artist("Instant Crush", "Daft Punk"));
    assert_eq!(stem, "Instant Crush - Daft Punk");
}

#[test]
fn duplicated_author_prefix_is_dropped() {
    let input = NameSource {
        uploader: Some("Daft Punk".into()),
        ..source("Daft Punk - Instant Crush")
    };
    assert_eq!(download_stem(&input), "Instant Crush - Daft Punk");
}

#[test]
fn topic_suffix_stripped() {
    assert_eq!(strip_topic_suffix("Son Tung M-TP - Topic"), "Son Tung M-TP");
}

#[test]
fn quoted_name_with_cast_either_side() {
    let title = "PBN 66 | Hài kịch \"Trần Trừng Trị\" - Kiều Linh, Chí Tài";
    assert_show(title, "Trần Trừng Trị", "Kiều Linh, Chí Tài");
}

#[test]
fn genre_then_leading_cast_then_name() {
    let title = "Hài Hoài Linh, Chí Tài - Con Sáo Sang Sông";
    assert_show(title, "Con Sáo Sang Sông", "Hoài Linh, Chí Tài");
}

#[test]
fn trailing_cast_list() {
    let title = "Hài Kịch Chuyện Ba Người - Hoài Linh, Long Đẹp Trai, Tú Tri";
    assert_show(title, "Chuyện Ba Người", "Hoài Linh, Long Đẹp Trai, Tú Tri");
}

#[test]
fn ascii_lookalike_does_not_match() {
    assert_eq!(parse_show_title("Hai Phong, Ha Noi - Trip"), None);
}

#[test]
fn brand_segments_dropped_but_name_survives_in_cast_list() {
    let title = "Hài Chí Tài, Thúy Nga - Áo Em | Thúy Nga | Paris By Night";
    assert_show(title, "Áo Em", "Chí Tài, Thúy Nga");
}

#[test]
fn series_label_kept_out_of_the_cast() {
    let title = "Hài Kịch \"Tệ Hơn Vợ Thằng Đậu\" | Phi Nhung, Bảo Chung | Về Quê Em 1";
    assert_show(title, "Tệ Hơn Vợ Thằng Đậu", "Phi Nhung, Bảo Chung");
}

#[test]
fn genre_word_inside_a_longer_phrase_survives() {
    let show = parse_show_title("Hài Kịch Mới || Cổ Tích Một Tình Yêu || Hoài Linh, Chí Tài");
    let track = show.map(|s| s.track);
    assert_eq!(
        track.as_deref(),
        Some("Hài Kịch Mới || Cổ Tích Một Tình Yêu")
    );
}

#[test]
fn promo_copy_is_not_a_cast() {
    assert!(!looks_like_cast(
        "Vở hài kịch lấy nhiều nước mắt khán giả của Xuân Bắc, Tự Long"
    ));
    assert!(!looks_like_cast(
        "Chí Tài Xem Đi Xem lại 10000 Lần Không Chán"
    ));
    assert!(!looks_like_cast("Hot"));
    assert!(looks_like_cast("Kiều Linh, Trang Thanh Lan, Chí Tài"));
    assert!(looks_like_cast("Hồng Đào & Quang Minh"));
}

#[test]
fn blurb_tail_does_not_invert_the_title() {
    assert_eq!(
        parse_show_title(
            "Hài Hoài Linh, Chí Tài Xem Đi Xem lại 10000 Lần Không Chán - Hài Kịch Không Xem Tiếc Cả Đời"
        ),
        None
    );
    assert_eq!(
        parse_show_title(
            "HÀI TẾT MỚI NHẤT -BÍ MẬT CỦA MẸ - Vở hài kịch lấy nhiều nước mắt khán giả của Xuân Bắc, Tự Long"
        ),
        None
    );
}

#[test]
fn daft_punk_survives_the_ft_rule() {
    assert_eq!(clean_title("Daft Punk"), "Daft Punk");
}

#[test]
fn bare_year_survives_the_quality_rule() {
    assert_eq!(clean_title("Blade Runner 2049"), "Blade Runner 2049");
}

#[test]
fn quality_markers_stripped() {
    assert_eq!(clean_title("Song 1080p 60fps 4K"), "Song");
}

#[test]
fn bracketed_promo_stripped() {
    assert_eq!(clean_title("Song (Official Music Video)"), "Song");
}

#[test]
fn full_width_substitutions() {
    for (input, expected) in [
        ("a/b", "a\u{29F8}b"),
        ("a\\b", "a\u{29F9}b"),
        ("a:b", "a\u{FF1A}b"),
        ("a?b", "a\u{FF1F}b"),
        ("a|b", "a\u{FF5C}b"),
    ] {
        assert_eq!(sanitize_filename(input), expected);
    }
}

#[test]
fn c1_control_characters_are_kept() {
    assert_eq!(sanitize_filename("a\u{85}b"), "a\u{85}b");
}

#[test]
fn ascii_control_characters_are_stripped() {
    assert_eq!(sanitize_filename("a\u{1}b"), "ab");
}

#[test]
fn user_stem_cannot_escape_the_folder() {
    for evil in ["../../etc/passwd", "..\\..\\Windows\\System32"] {
        let safe = sanitize_user_stem(Some(evil)).expect("a usable stem");
        assert!(!safe.contains(['/', '\\']), "{safe}");
    }
}

#[test]
fn unusable_user_stems_rejected() {
    for input in ["", "   ", ".", ".."] {
        assert_eq!(sanitize_user_stem(Some(input)), None, "{input:?}");
    }
    assert_eq!(sanitize_user_stem(None), None);
}

#[test]
fn percent_is_doubled() {
    let template = output_template_for(r"C:\out\100% Song");
    assert_eq!(template, r"C:\out\100%% Song.%(ext)s");
}

#[test]
fn empty_artist_falls_through_to_uploader() {
    let input = NameSource {
        uploader: Some("Some Channel".into()),
        ..by_artist("Song", "")
    };
    assert_eq!(download_stem(&input), "Song - Some Channel");
}

#[test]
fn empty_track_falls_through_to_title() {
    let input = NameSource {
        track: Some(String::new()),
        ..by_artist("Real Title", "A")
    };
    assert_eq!(download_stem(&input), "Real Title - A");
}

#[test]
fn all_credits_empty_gives_unknown() {
    let input = NameSource {
        uploader: Some(String::new()),
        channel: Some(String::new()),
        ..by_artist("T", "")
    };
    assert_eq!(effective_author(&input), "Unknown");
}

#[test]
fn non_breaking_space_counts_as_a_word_separator() {
    assert!(!looks_like_cast("A\u{A0}B\u{A0}C\u{A0}D\u{A0}E"));
}

#[test]
fn split_name_matches_the_two_pieces_download_stem_joins() {
    let input = by_artist("Instant Crush", "Daft Punk");
    assert_eq!(split_name(&input), parts("Instant Crush", "Daft Punk"));
    assert_eq!(download_stem(&input), "Instant Crush - Daft Punk");
}

#[test]
fn split_name_uses_the_show_track_for_a_vietnamese_show_title() {
    let input = source("Hài Hoài Linh, Chí Tài - Con Sáo Sang Sông");
    let expected = parts("Con Sáo Sang Sông", "Hoài Linh, Chí Tài");
    assert_eq!(split_name(&input), expected);
}

#[test]
fn metadata_override_is_skipped_when_raw_name_already_matches_the_default_embed() {
    let input = by_artist("Song", "Daft Punk");
    assert_eq!(metadata_override_for(&input, false, None), None);
}

#[test]
fn metadata_override_uses_the_split_when_clean_names_is_on() {
    let input = by_artist("Instant Crush", "Daft Punk");
    let expected = parts("Instant Crush", "Daft Punk");
    assert_eq!(metadata_override_for(&input, true, None), Some(expected));
}

#[test]
fn metadata_override_uses_the_typed_title_untouched_by_filename_sanitization() {
    let input = by_artist("Song", "Daft Punk");
    let tags = metadata_override_for(&input, false, Some("  a: b  "));
    assert_eq!(tags, Some(parts("a: b", "Daft Punk")));
}

#[test]
fn device_names_are_moved_aside() {
    for name in ["NUL", "con", "Con. Live", "COM1", "lpt\u{B2}.x", "aux "] {
        assert_eq!(windows_safe(name), format!("_{}", name.trim_end()));
    }
    for name in ["Console", "CON - Artist", "COM", "COM12", "Null", ".con"] {
        assert_eq!(windows_safe(name), name);
    }
}

#[test]
fn long_names_are_cut_between_characters() {
    assert_eq!(windows_safe(&"\u{1EA1}".repeat(500)).chars().count(), 180);
    // Two UTF-16 units each, after one that shifts them off the limit.
    let emoji = format!("a{}", "\u{1F3B5}".repeat(200));
    assert_eq!(windows_safe(&emoji).encode_utf16().count(), 179);
    let spaced = format!("{} b", "a".repeat(179));
    assert_eq!(windows_safe(&spaced), "a".repeat(179));
}
