//! In-process media work: MP4 remux, MP3 encode and cover conversion.

mod cover;
mod mp3;
mod mp4_boxes;
mod mp4_fragments;
mod mp4_read;
mod mp4_write;
mod remux;

use std::{
    fmt,
    fs::{self, File},
    io,
    path::Path,
};

use tokio_util::sync::CancellationToken;

pub use cover::cover_jpeg;
pub(crate) use cover::decode_image;
pub use mp3::encode_mp3;
pub use mp4_read::video_height;
pub use remux::remux;

#[derive(Debug)]
pub enum MediaError {
    Io(io::Error),
    Unsupported(String),
    Cancelled,
}

impl fmt::Display for MediaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "I/O error: {error}"),
            Self::Unsupported(reason) => write!(f, "unsupported media: {reason}"),
            Self::Cancelled => f.write_str("cancelled"),
        }
    }
}

impl std::error::Error for MediaError {}

impl From<io::Error> for MediaError {
    fn from(error: io::Error) -> Self {
        // A file that ends too early is bad data: reading it again will not help.
        match error.kind() {
            io::ErrorKind::UnexpectedEof => unsupported("the file ends too early"),
            _ => Self::Io(error),
        }
    }
}

fn unsupported(reason: impl Into<String>) -> MediaError {
    MediaError::Unsupported(reason.into())
}

fn check_cancel(cancel: &CancellationToken) -> Result<(), MediaError> {
    if cancel.is_cancelled() {
        return Err(MediaError::Cancelled);
    }
    Ok(())
}

/// Creates `output` and removes it again if `write` fails, so no partial file survives.
fn write_output(
    output: &Path,
    write: impl FnOnce(File) -> Result<(), MediaError>,
) -> Result<(), MediaError> {
    let result = write(File::create(output)?);
    if result.is_err() {
        // Best effort: the original error matters more than a failed cleanup.
        let _ = fs::remove_file(output);
    }
    result
}

#[cfg(test)]
mod tests;
