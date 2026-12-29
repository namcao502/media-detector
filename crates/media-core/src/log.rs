//! A windowed app has no console: a ring buffer for the UI, and a rolling file.

use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use chrono::{DateTime, Local, Utc};

use crate::storage::app_paths;

const MAX_ENTRIES: usize = 2000;
const KEPT_FILES: usize = 10;
const FILE_PREFIX: &str = "media-detector_";
const BOM: &[u8] = b"\xEF\xBB\xBF";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

impl LogLevel {
    fn name(self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    pub timestamp: DateTime<Utc>,
    pub level: LogLevel,
    pub category: String,
    pub message: String,
}

impl LogEntry {
    pub fn format(&self) -> String {
        format!(
            "{} {:<5} [{}] {}",
            self.timestamp.with_timezone(&Local).format("%H:%M:%S%.3f"),
            self.level.name(),
            self.category,
            self.message
        )
    }
}

type Listener = Arc<dyn Fn(&LogEntry) + Send + Sync>;

enum Sink {
    Closed,
    Open(File, PathBuf),
    /// After the first file error: logging must never be why something fails.
    Failed,
}

struct State {
    entries: VecDeque<LogEntry>,
    sink: Sink,
}

struct Logger {
    state: Mutex<State>,
    listener: Mutex<Option<Listener>>,
}

// A panic elsewhere must not take logging down with it.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Logger {
    const fn new() -> Self {
        Self {
            state: Mutex::new(State {
                entries: VecDeque::new(),
                sink: Sink::Closed,
            }),
            listener: Mutex::new(None),
        }
    }

    fn write(&self, level: LogLevel, category: &str, message: &str) {
        let entry = LogEntry {
            timestamp: Utc::now(),
            level,
            category: category.to_owned(),
            message: message.to_owned(),
        };
        {
            let mut state = lock(&self.state);
            if let Sink::Open(file, _) = &mut state.sink
                && append(file, &entry).is_err()
            {
                state.sink = Sink::Failed;
            }
            state.entries.push_back(entry.clone());
            if state.entries.len() > MAX_ENTRIES {
                state.entries.pop_front();
            }
        }
        // Cloned out so the listener runs unlocked and may log itself.
        let listener = lock(&self.listener).clone();
        if let Some(listener) = listener {
            listener(&entry);
        }
    }

    fn open_in(&self, dir: &Path) {
        let mut state = lock(&self.state);
        if matches!(state.sink, Sink::Closed) {
            state.sink = match open_file(dir, &state.entries) {
                Ok((file, path)) => Sink::Open(file, path),
                Err(_) => Sink::Failed,
            };
        }
    }

    fn current_file(&self) -> Option<PathBuf> {
        match &lock(&self.state).sink {
            Sink::Open(_, path) => Some(path.clone()),
            Sink::Closed | Sink::Failed => None,
        }
    }

    fn snapshot(&self) -> Vec<LogEntry> {
        lock(&self.state).entries.iter().cloned().collect()
    }

    fn clear(&self) {
        lock(&self.state).entries.clear();
    }

    fn dump_text(&self) -> String {
        let lines: Vec<String> = lock(&self.state)
            .entries
            .iter()
            .map(LogEntry::format)
            .collect();
        lines.join("\r\n")
    }

    fn set_listener(&self, listener: impl Fn(&LogEntry) + Send + Sync + 'static) {
        *lock(&self.listener) = Some(Arc::new(listener));
    }
}

fn append(file: &mut File, entry: &LogEntry) -> io::Result<()> {
    file.write_all(format!("{}\r\n", entry.format()).as_bytes())
}

fn open_file(dir: &Path, earlier: &VecDeque<LogEntry>) -> io::Result<(File, PathBuf)> {
    fs::create_dir_all(dir)?;
    let stamp = Local::now().format("%Y-%m-%d_%H%M%S");
    let path = dir.join(format!("{FILE_PREFIX}{stamp}.log"));
    let mut file = OpenOptions::new().append(true).create(true).open(&path)?;
    // With a BOM, or Notepad and PowerShell 5.1 read Vietnamese titles as ANSI.
    if file.metadata()?.len() == 0 {
        file.write_all(BOM)?;
    }
    for entry in earlier {
        append(&mut file, entry)?;
    }
    prune(dir);
    Ok((file, path))
}

// Best effort: a locked or vanished old log is not worth failing over.
fn prune(dir: &Path) {
    let Ok(listing) = fs::read_dir(dir) else {
        return;
    };
    let mut logs: Vec<PathBuf> = listing
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| {
            let name = path.file_name().and_then(|name| name.to_str());
            name.is_some_and(|name| name.starts_with(FILE_PREFIX) && name.ends_with(".log"))
        })
        .collect();
    // The names carry the start time, so name order is age order.
    logs.sort_unstable_by(|a, b| b.cmp(a));
    for old in logs.iter().skip(KEPT_FILES) {
        let _ = fs::remove_file(old);
    }
}

static LOGGER: Logger = Logger::new();

pub fn debug(category: &str, message: &str) {
    LOGGER.write(LogLevel::Debug, category, message);
}

pub fn info(category: &str, message: &str) {
    LOGGER.write(LogLevel::Info, category, message);
}

pub fn warn(category: &str, message: &str) {
    LOGGER.write(LogLevel::Warn, category, message);
}

pub fn error(category: &str, message: &str) {
    LOGGER.write(LogLevel::Error, category, message);
}

pub fn snapshot() -> Vec<LogEntry> {
    LOGGER.snapshot()
}

pub fn clear() {
    LOGGER.clear();
}

pub fn dump_text() -> String {
    LOGGER.dump_text()
}

/// Only the app calls this; until then nothing is written to disk.
pub fn init_file() {
    LOGGER.open_in(&app_paths::data_root().join("logs"));
}

pub fn current_file() -> Option<PathBuf> {
    LOGGER.current_file()
}

pub fn set_listener(listener: impl Fn(&LogEntry) + Send + Sync + 'static) {
    LOGGER.set_listener(listener);
}

#[cfg(test)]
mod tests;
