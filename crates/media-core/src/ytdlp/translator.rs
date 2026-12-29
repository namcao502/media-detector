//! Turns one run's raw output into stage events and its end result.

use std::path::PathBuf;

use crate::model::{DownloadPhase, StageEvent};
use crate::ytdlp::output::{parse_downloaded_path, parse_phase, parse_progress};

const ERROR_PREFIX: &str = "ERROR:";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TranslatedOutput {
    pub downloaded_paths: Vec<PathBuf>,
    pub error_message: Option<String>,
}

#[derive(Debug, Default)]
pub struct DownloadTranslator {
    last_phase: Option<DownloadPhase>,
    downloaded_paths: Vec<PathBuf>,
    errors: Vec<String>,
}

fn error_text(line: &str) -> Option<&str> {
    let (prefix, rest) = line.split_at_checked(ERROR_PREFIX.len())?;
    prefix
        .eq_ignore_ascii_case(ERROR_PREFIX)
        .then(|| rest.trim())
}

impl DownloadTranslator {
    pub fn accept(&mut self, line: &str) -> Vec<StageEvent> {
        let mut events = Vec::new();
        events.extend(parse_progress(line).map(StageEvent::Progress));

        // The second stream logs `[info]` again, which must not read as going back.
        if let Some(phase) = parse_phase(line)
            && Some(phase) > self.last_phase
        {
            self.last_phase = Some(phase);
            events.push(StageEvent::Phase(phase));
        }

        self.downloaded_paths.extend(parse_downloaded_path(line));
        // Two streams of one video usually fail with the same words.
        if let Some(text) = error_text(line)
            && !self.errors.iter().any(|seen| seen == text)
        {
            self.errors.push(text.to_owned());
        }
        events
    }

    pub fn finish(self) -> TranslatedOutput {
        TranslatedOutput {
            downloaded_paths: self.downloaded_paths,
            error_message: (!self.errors.is_empty()).then(|| self.errors.join(" ")),
        }
    }
}

#[cfg(test)]
mod tests;
