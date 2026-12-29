use super::*;

#[test]
fn format_bytes_uses_decimal_units() {
    for (bytes, expected) in [
        (0.0, "0 B"),
        (999.0, "999 B"),
        (1000.0, "1.0 KB"),
        (1_500_000.0, "1.5 MB"),
        // Midpoint: must round half away from zero.
        (1_250_000.0, "1.3 MB"),
        (1_000_000_000.0, "1.0 GB"),
    ] {
        assert_eq!(format_bytes(Some(bytes)), expected);
    }
}

#[test]
fn format_bytes_unknown_renders_placeholder() {
    assert_eq!(format_bytes(None), "--");
}

#[test]
fn format_bytes_negative_renders_placeholder() {
    assert_eq!(format_bytes(Some(-1.0)), "--");
}

#[test]
fn format_speed_appends_per_second() {
    assert_eq!(format_speed(Some(1_500_000.0)), "1.5 MB/s");
}

#[test]
fn format_speed_zero_renders_placeholder() {
    assert_eq!(format_speed(Some(0.0)), "--");
}

#[test]
fn format_duration_switches_to_hours_past_an_hour() {
    for (seconds, expected) in [(0.0, "0:00"), (65.0, "1:05"), (3661.0, "1:01:01")] {
        assert_eq!(format_duration(Some(seconds)), expected);
    }
}

#[test]
fn format_duration_unknown_renders_placeholder() {
    assert_eq!(format_duration(None), "--");
}

#[test]
fn parent_dir_preserves_separator_style() {
    for (path, expected) in [
        (r"C:\Users\Me\Music\song.m4a", r"C:\Users\Me\Music"),
        ("/home/me/music/song.m4a", "/home/me/music"),
        ("song.m4a", ""),
    ] {
        assert_eq!(parent_dir(path), expected);
    }
}
