//! Reads and writes the embedded title, artist and cover of one file.

use std::{
    fs::{self, File},
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::Path,
};

use lofty::{
    config::WriteOptions,
    error::FileParseError,
    file::{AudioFile, TaggedFile, TaggedFileExt},
    picture::{MimeType, Picture, PictureType},
    probe::Probe,
    tag::{Accessor, Tag, TagType},
};

use crate::{log, model::NameParts};

/// Writes what is given and keeps everything else; `false` when nothing was written.
pub fn try_write_tags(
    media_path: &Path,
    title_artist: Option<&NameParts>,
    cover_image_path: Option<&Path>,
) -> bool {
    let cover = cover_image_path.and_then(load_cover);
    if title_artist.is_none() && cover.is_none() {
        return false;
    }
    match write_tags(media_path, title_artist, cover) {
        Ok(()) => true,
        Err(error) => {
            warn("tag write failed for", media_path, &error);
            false
        }
    }
}

/// `None` means the file could not be read; missing fields are empty strings.
pub fn read_tags(media_path: &Path) -> Option<NameParts> {
    let file = match open(media_path) {
        Ok(file) => file,
        Err(error) => {
            warn("tag read failed for", media_path, &error);
            return None;
        }
    };
    let primary = file.primary_tag_type();
    let mut tags: Vec<&Tag> = file.tags().iter().collect();
    tags.sort_by_key(|tag| tag.tag_type() != primary);
    let title = tags.iter().find_map(|tag| tag.title());
    let artist = tags.iter().find_map(|tag| tag.artist());
    Some(NameParts {
        title: title.map(Into::into).unwrap_or_default(),
        artist: artist.map(Into::into).unwrap_or_default(),
    })
}

fn warn(what: &str, path: &Path, error: &dyn std::fmt::Display) {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    log::warn("metadata", &format!("{what} {name}: {error}"));
}

/// The picture at `path`, only when it exists and its content is JPEG or PNG.
pub(super) fn load_cover(path: &Path) -> Option<Picture> {
    let data = fs::read(path)
        .inspect_err(|error| warn("cover unreadable:", path, error))
        .ok()?;
    let mut picture = Picture::from_reader(&mut data.as_slice())
        .inspect_err(|error| warn("cover rejected:", path, error))
        .ok()?;
    if !matches!(picture.mime_type(), Some(MimeType::Jpeg | MimeType::Png)) {
        warn("cover rejected:", path, &"not a JPEG or PNG");
        return None;
    }
    picture.set_pic_type(PictureType::CoverFront);
    Some(picture)
}

/// Goes by content, never by extension: downloads are tagged while still named `*.part`.
fn open(path: &Path) -> Result<TaggedFile, FileParseError> {
    let reader = BufReader::new(File::open(path)?);
    Probe::new(reader).guess_file_type()?.read()
}

fn write_tags(
    path: &Path,
    title_artist: Option<&NameParts>,
    cover: Option<Picture>,
) -> Result<(), Box<dyn std::error::Error>> {
    // lofty corrupts fragmented MP4, so this must run before anything opens the file for writing.
    if is_fragmented_mp4(&mut File::open(path)?)? {
        return Err("fragmented MP4 cannot be tagged".into());
    }
    let mut file = open(path)?;
    let primary = file.primary_tag_type();
    if file.primary_tag().is_none() {
        file.insert_tag(Tag::new(primary));
    }
    if let Some(parts) = title_artist {
        set_names(&mut file, parts);
    }
    if let Some(cover) = cover {
        let tag = file.primary_tag_mut().ok_or("format takes no tag")?;
        set_cover(tag, cover);
    }
    // ID3v2.3, as the C# app wrote: older players and Windows versions skip 2.4 tags.
    file.save_to_path(path, WriteOptions::default().use_id3v23(true))?;
    Ok(())
}

/// Every tag kind is updated, or a player preferring an old ID3v1 would show the old title.
fn set_names(file: &mut TaggedFile, parts: &NameParts) {
    let kinds: Vec<TagType> = file.tags().iter().map(Tag::tag_type).collect();
    for kind in kinds {
        if let Some(tag) = file.tag_mut(kind) {
            tag.set_title(parts.title.clone());
            tag.set_artist(parts.artist.clone());
        }
    }
}

fn set_cover(tag: &mut Tag, cover: Picture) {
    // lofty reads MP4 pictures as `Other`, so removing only the front cover would keep the old one.
    if tag.tag_type() == TagType::Mp4Ilst {
        while tag.picture_count() > 0 {
            tag.remove_picture(0);
        }
    } else {
        tag.remove_picture_type(PictureType::CoverFront);
    }
    tag.push_picture(cover);
}

/// Walks top-level box headers of an MP4-family file; a malformed walk is an error.
fn is_fragmented_mp4(file: &mut File) -> io::Result<bool> {
    let length = file.metadata()?.len();
    let mut header = [0; 8];
    if length < 8 {
        return Ok(false);
    }
    file.read_exact(&mut header)?;
    if header[4..] != *b"ftyp" {
        return Ok(false);
    }
    let mut start = 0;
    while start < length {
        let (kind, size) = box_header(file, start, length)?;
        if kind == *b"moof" {
            return Ok(true);
        }
        start += size;
    }
    Ok(false)
}

fn box_header(file: &mut File, start: u64, length: u64) -> io::Result<([u8; 4], u64)> {
    let mut header = [0; 8];
    file.seek(SeekFrom::Start(start))?;
    file.read_exact(&mut header)?;
    let [a, b, c, d, kind @ ..] = header;
    let (size, header_length) = match u32::from_be_bytes([a, b, c, d]) {
        0 => (length - start, 8),
        1 => {
            let mut large = [0; 8];
            file.read_exact(&mut large)?;
            (u64::from_be_bytes(large), 16)
        }
        size => (u64::from(size), 8),
    };
    if size < header_length || size > length - start {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "malformed MP4 box",
        ));
    }
    Ok((kind, size))
}
