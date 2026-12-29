//! The small picture shown beside a detected video.

use std::error::Error;
use std::io::Cursor;
use std::time::Duration;

use crate::media::decode_image;

const TIMEOUT: Duration = Duration::from_secs(10);
const MAX_BYTES: usize = 8 << 20;
/// Twice the size on screen, for high-density displays.
const WIDTH: u32 = 256;
const HEIGHT: u32 = 144;

type Failure = Box<dyn Error + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    /// Four bytes per pixel, rows from the top.
    pub rgba: Vec<u8>,
}

/// `None` when there is no picture to show; the reason is only logged.
pub async fn fetch(url: &str) -> Option<Thumbnail> {
    if url.is_empty() {
        return None;
    }
    match load(url, true).await {
        Ok(thumbnail) => Some(thumbnail),
        Err(error) => {
            crate::log::warn("ui", &format!("no thumbnail: {error}"));
            None
        }
    }
}

async fn load(url: &str, https_only: bool) -> Result<Thumbnail, Failure> {
    let mut client = reqwest::Client::builder()
        .https_only(https_only)
        .timeout(TIMEOUT);
    if !https_only {
        // Plain http is only the local test server, which no proxy can reach.
        client = client.no_proxy();
    }
    let mut response = client.build()?.get(url).send().await?.error_for_status()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if bytes.len() + chunk.len() > MAX_BYTES {
            return Err("the picture is too large".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    tokio::task::spawn_blocking(move || decode(&bytes)).await?
}

fn decode(bytes: &[u8]) -> Result<Thumbnail, Failure> {
    let small = decode_image(Cursor::new(bytes))?
        .thumbnail(WIDTH, HEIGHT)
        .into_rgba8();
    Ok(Thumbnail {
        width: small.width(),
        height: small.height(),
        rgba: small.into_raw(),
    })
}

#[cfg(test)]
mod tests;
