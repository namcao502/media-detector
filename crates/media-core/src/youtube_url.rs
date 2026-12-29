//! Recognises YouTube links and what they point at.

use url::{Url, form_urlencoded};

const ALLOWED_HOSTS: [&str; 4] = [
    "www.youtube.com",
    "youtube.com",
    "music.youtube.com",
    "youtu.be",
];

// An id has 11 characters; anything longer is no id, and must not make the file name too long.
const MAX_KEY_LENGTH: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YouTubeUrlKind {
    pub has_video: bool,
    pub has_playlist: bool,
}

fn parse(input: &str) -> Option<Url> {
    let url = Url::parse(input.trim()).ok()?;
    // Exact host match, never a suffix.
    let allowed = url
        .host_str()
        .is_some_and(|host| ALLOWED_HOSTS.contains(&host));
    allowed.then_some(url)
}

// Matches .NET ParseQueryString: keys ignore case, repeats join with ',', a bare key has no value.
fn query_value(url: &Url, key: &str) -> String {
    let values: Vec<String> = url
        .query()
        .unwrap_or("")
        .split('&')
        .filter(|pair| pair.contains('='))
        .flat_map(|pair| form_urlencoded::parse(pair.as_bytes()))
        .filter(|(name, _)| name.eq_ignore_ascii_case(key))
        .map(|(_, value)| value.into_owned())
        .collect();
    values.join(",")
}

pub fn is_youtube_url(input: &str) -> bool {
    parse(input).is_some()
}

pub fn get_kind(input: &str) -> YouTubeUrlKind {
    let Some(url) = parse(input) else {
        return YouTubeUrlKind {
            has_video: false,
            has_playlist: false,
        };
    };

    let list = query_value(&url, "list");
    // RD* is an auto-generated radio mix, effectively endless.
    let has_playlist = !list.is_empty() && !list.starts_with("RD");
    let is_short_link = url.host_str() == Some("youtu.be") && url.path().len() > 1;
    YouTubeUrlKind {
        has_video: !query_value(&url, "v").is_empty() || is_short_link,
        has_playlist,
    }
}

/// Tells one video's link from another's; letters, digits, `-` and `_` only.
pub fn video_key(input: &str) -> String {
    let Some(url) = parse(input) else {
        return String::new();
    };
    let id = match query_value(&url, "v") {
        id if id.is_empty() => url.path().rsplit('/').next().unwrap_or_default().to_owned(),
        id => id,
    };
    id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .take(MAX_KEY_LENGTH)
        .collect()
}

#[cfg(test)]
mod tests;
