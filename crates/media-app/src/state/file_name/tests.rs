use super::*;

fn source() -> NameSource {
    NameSource {
        title: "Some Song (Official Video)".to_owned(),
        uploader: Some("Some Singer".to_owned()),
        ..NameSource::default()
    }
}

#[test]
fn preview_equals_the_name_on_disk() {
    let mut name = FileName::new(source(), true);
    name.edit();
    name.commit("  a/b.  ");
    assert_eq!(name.shown(), stem_for(&source(), true, Some("a/b.")));
    assert!(!name.shown().contains('/'), "{}", name.shown());
    assert!(!name.is_editing());
}

#[test]
fn turning_clean_names_off_closes_the_editor_and_keeps_the_typed_name() {
    let mut name = FileName::new(source(), true);
    name.commit("Mine");
    name.edit();
    assert_eq!(name.draft(), "Mine");
    name.set_clean(false);
    assert!(!name.is_editing());
    assert_eq!(name.custom(), Some("Mine"));
    assert_eq!(name.shown(), "Mine");
}

#[test]
fn an_empty_or_unchanged_draft_is_no_custom_name() {
    let mut name = FileName::new(source(), true);
    for draft in ["   ", &name.shown()] {
        name.commit(draft);
        assert_eq!(name.custom(), None);
    }
}
