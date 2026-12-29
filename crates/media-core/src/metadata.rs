//! Embedded title, artist and cover art, and the bulk repair of a folder.

mod backfill;
mod tagger;

pub use backfill::{BackfillReport, correction_for, cover_for, find_candidates, is_taggable, run};
pub use tagger::{read_tags, try_write_tags};
