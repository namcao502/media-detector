use super::*;

#[test]
fn failed_write_removes_the_output() {
    let output = std::env::temp_dir().join(format!("media-core-partial-{}", std::process::id()));
    let result = write_output(&output, |mut file| {
        io::Write::write_all(&mut file, b"partial")?;
        Err(MediaError::Cancelled)
    });
    assert!(matches!(result, Err(MediaError::Cancelled)));
    assert!(!output.exists());
}
