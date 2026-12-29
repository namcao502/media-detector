use super::*;

fn source(title: &str, artist: Option<&str>) -> NameSource {
    NameSource {
        title: title.to_owned(),
        artist: artist.map(str::to_owned),
        ..NameSource::default()
    }
}

#[test]
fn stem_uses_the_clean_name() {
    let source = source("Song (Official Video)", Some("Artist"));
    assert_eq!(stem_for(&source, true, None), "Song - Artist");
}

#[test]
fn stem_keeps_the_raw_title_with_clean_names_off() {
    let source = source("Song (Official Video)", Some("Artist"));
    assert_eq!(stem_for(&source, false, None), "Song (Official Video)");
}

#[test]
fn typed_name_wins_unless_blank() {
    let source = source("Song", Some("Artist"));
    assert_eq!(stem_for(&source, true, Some("My Name")), "My Name");
    assert_eq!(stem_for(&source, true, Some("   ")), "Song - Artist");
}

#[test]
fn stem_is_a_name_windows_accepts() {
    let source = source("Song", None);
    assert_eq!(stem_for(&source, true, Some("nul")), "_nul");
    assert_eq!(stem_for(&source, true, Some(&"a".repeat(300))).len(), 180);
}

#[test]
fn typed_name_cannot_escape_the_output_folder() {
    let stem = stem_for(
        &source("Song", None),
        true,
        Some("../../Windows/System32/evil"),
    );
    assert!(!stem.contains(['/', '\\']), "{stem}");
}
