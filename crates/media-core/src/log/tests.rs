use std::fs;
use std::sync::{Arc, Mutex};

use super::{LogLevel, Logger};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn entry_format_pads_the_level() {
    let logger = Logger::new();
    logger.write(LogLevel::Warn, "deps", "hello");
    let text = logger.dump_text();
    // "HH:mm:ss.fff" is 12 characters.
    assert_eq!(&text[12..], " WARN  [deps] hello");
    assert_eq!(&text[2..3], ":");
    assert_eq!(&text[8..9], ".");
}

#[test]
fn buffer_keeps_the_last_2000_and_clears() {
    let logger = Logger::new();
    for index in 0..2005 {
        logger.write(LogLevel::Info, "t", &index.to_string());
    }
    let entries = logger.snapshot();
    assert_eq!(entries.len(), 2000);
    assert_eq!(entries[0].message, "5");
    logger.clear();
    assert!(logger.snapshot().is_empty());
}

#[test]
fn listener_may_log_and_read_back() {
    let logger = Arc::new(Logger::new());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (inner, sink) = (Arc::downgrade(&logger), Arc::clone(&seen));
    logger.set_listener(move |entry| {
        let count = inner.upgrade().map_or(0, |logger| logger.snapshot().len());
        if let Ok(mut sink) = sink.lock() {
            sink.push((entry.message.clone(), count));
        }
    });
    logger.write(LogLevel::Info, "t", "one");
    assert!(
        seen.lock()
            .is_ok_and(|seen| *seen == [("one".to_owned(), 1)])
    );
}

#[test]
fn log_does_not_touch_disk_before_init() {
    let logger = Logger::new();
    logger.write(LogLevel::Error, "t", "early");
    assert_eq!(logger.current_file(), None);
    assert_eq!(super::current_file(), None);
}

#[test]
fn log_file_has_bom_and_keeps_ten() -> TestResult {
    let dir = tempfile::tempdir()?;
    for day in 10..22 {
        let name = format!("media-detector_2000-01-{day}_000000.log");
        fs::write(dir.path().join(name), "old")?;
    }
    let logger = Logger::new();
    logger.write(LogLevel::Info, "t", "early");
    logger.open_in(dir.path());
    logger.write(LogLevel::Info, "t", "Nh\u{1ea1}c");

    let file = logger.current_file().ok_or("no log file")?;
    let bytes = fs::read(file)?;
    assert!(bytes.starts_with(b"\xEF\xBB\xBF"));
    let text = String::from_utf8(bytes)?;
    assert!(text.contains("[t] early\r\n"));
    assert!(text.ends_with("[t] Nh\u{1ea1}c\r\n"));
    assert_eq!(fs::read_dir(dir.path())?.count(), 10);
    assert!(
        !dir.path()
            .join("media-detector_2000-01-12_000000.log")
            .exists()
    );
    Ok(())
}

#[test]
fn first_file_error_disables_the_sink() -> TestResult {
    let dir = tempfile::tempdir()?;
    let not_a_folder = dir.path().join("file");
    fs::write(&not_a_folder, "")?;
    let logger = Logger::new();
    logger.write(LogLevel::Info, "t", "one");
    logger.open_in(&not_a_folder);
    logger.open_in(&dir.path().join("logs"));
    assert_eq!(logger.current_file(), None);
    assert!(!dir.path().join("logs").exists());
    Ok(())
}
