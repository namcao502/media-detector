//! What a download will be called, and the editor that changes it.

use media_core::model::NameSource;
use media_core::services::stem_for;

pub struct FileName {
    source: NameSource,
    clean: bool,
    custom: Option<String>,
    is_editing: bool,
    draft: String,
}

impl FileName {
    pub fn new(source: NameSource, clean: bool) -> Self {
        Self {
            source,
            clean,
            custom: None,
            is_editing: false,
            draft: String::new(),
        }
    }

    pub fn source(&self) -> &NameSource {
        &self.source
    }

    pub fn custom(&self) -> Option<&str> {
        self.custom.as_deref()
    }

    pub fn is_editing(&self) -> bool {
        self.is_editing
    }

    pub fn draft(&self) -> &str {
        &self.draft
    }

    /// The same function the download uses, so the preview equals the file on disk.
    pub fn shown(&self) -> String {
        stem_for(&self.source, self.clean, self.custom())
    }

    pub fn set_clean(&mut self, clean: bool) {
        self.clean = clean;
        self.is_editing = false;
    }

    pub fn edit(&mut self) {
        self.draft = self.shown();
        self.is_editing = true;
    }

    pub fn commit(&mut self, draft: &str) {
        let typed = draft.trim();
        let generated = stem_for(&self.source, self.clean, None);
        self.custom = (!typed.is_empty() && typed != generated).then(|| typed.to_owned());
        self.is_editing = false;
    }

    pub fn cancel_edit(&mut self) {
        self.is_editing = false;
    }

    pub fn reset(&mut self) {
        self.custom = None;
    }
}

#[cfg(test)]
mod tests;
