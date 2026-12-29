//! Thumbnail to JPEG.

use std::{
    fs::File,
    io::{BufRead, BufReader, Seek},
    path::Path,
};

use image::{DynamicImage, ImageError, ImageReader, Limits, codecs::jpeg::JpegEncoder};

use super::{MediaError, unsupported};

const MAX_SIDE: u32 = 8192;
const MAX_DECODE_BYTES: u64 = 256 << 20;
const QUALITY: u8 = 90;

fn media_error(error: ImageError) -> MediaError {
    match error {
        ImageError::IoError(error) => MediaError::Io(error),
        other => unsupported(other.to_string()),
    }
}

/// A WebP, PNG or JPEG, recognised by content.
pub(crate) fn decode_image(data: impl BufRead + Seek) -> Result<DynamicImage, MediaError> {
    let mut reader = ImageReader::new(data).with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    reader.limits(limits);
    reader.decode().map_err(media_error)
}

/// Re-encodes a thumbnail as an RGB JPEG.
pub fn cover_jpeg(image_path: &Path) -> Result<Vec<u8>, MediaError> {
    let image = decode_image(BufReader::new(File::open(image_path)?))?.into_rgb8();
    let mut jpeg = Vec::new();
    image
        .write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, QUALITY))
        .map_err(media_error)?;
    Ok(jpeg)
}
