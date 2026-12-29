use super::*;

#[test]
fn question_names_the_files_and_the_images_that_will_go() {
    let folder = Path::new("C:\\Music");
    let with_images = question_for(folder, 12, 3);
    assert!(with_images.starts_with(
        "Rewrite the embedded title and artist on 12 file(s) in\nC:\\Music?\n\n3 of them"
    ));
    assert!(with_images.contains("embedded as cover art and then deleted"));
    assert!(!question_for(folder, 12, 0).contains(".jpg"));
}

#[test]
fn summary_leaves_out_what_did_not_happen() {
    let quiet = BackfillReport {
        scanned: 3,
        updated: 1,
        already_correct: 2,
        ..BackfillReport::default()
    };
    assert_eq!(summary_of(&quiet), "Updated 1, already correct 2 of 3.");
    let full = BackfillReport {
        scanned: 5,
        failed: 2,
        covers_embedded: 1,
        ..quiet
    };
    assert_eq!(
        summary_of(&full),
        "Updated 1, already correct 2, cover art 1, failed 2 of 5."
    );
}
