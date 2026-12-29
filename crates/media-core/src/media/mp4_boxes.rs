//! Bounds-checked access to MP4 boxes, on disk and in memory.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
};

use super::{MediaError, unsupported};

/// Real `moov` and `moof` boxes are far smaller; the cap stops hostile sizes from exhausting memory.
const MAX_METADATA_BOX: u64 = 64 << 20;
const MAX_TOP_LEVEL_BOXES: usize = 1 << 20;

pub(super) type Kind = [u8; 4];

pub(super) fn array<const N: usize>(data: &[u8], at: usize) -> Result<[u8; N], MediaError> {
    data.get(at..)
        .and_then(|rest| rest.first_chunk::<N>())
        .copied()
        .ok_or_else(|| unsupported("box is too short"))
}

pub(super) fn u32_at(data: &[u8], at: usize) -> Result<u32, MediaError> {
    array(data, at).map(u32::from_be_bytes)
}

pub(super) fn u64_at(data: &[u8], at: usize) -> Result<u64, MediaError> {
    array(data, at).map(u64::from_be_bytes)
}

pub(super) fn is_version_1(data: &[u8]) -> bool {
    data.first() == Some(&1)
}

pub(super) fn children(data: &[u8]) -> Result<Vec<(Kind, &[u8])>, MediaError> {
    let mut found = Vec::new();
    let mut rest = data;
    while rest.len() >= 8 {
        let size = u32_at(rest, 0)? as usize;
        let kind = array(rest, 4)?;
        let (Some(body), Some(next)) = (rest.get(8..size), rest.get(size..)) else {
            return Err(unsupported("box size does not fit its parent"));
        };
        found.push((kind, body));
        rest = next;
    }
    Ok(found)
}

pub(super) fn find<'a>(data: &'a [u8], path: &[&Kind]) -> Result<Option<&'a [u8]>, MediaError> {
    let mut current = data;
    for &name in path {
        match children(current)?
            .into_iter()
            .find(|(kind, _)| kind == name)
        {
            Some((_, body)) => current = body,
            None => return Ok(None),
        }
    }
    Ok(Some(current))
}

pub(super) fn require<'a>(data: &'a [u8], path: &[&Kind]) -> Result<&'a [u8], MediaError> {
    find(data, path)?.ok_or_else(|| {
        let name = path
            .last()
            .map_or_else(Default::default, |k| k.escape_ascii().to_string());
        unsupported(format!("missing {name} box"))
    })
}

pub(super) struct TopBox {
    pub kind: Kind,
    pub start: u64,
    body: u64,
    end: u64,
}

impl TopBox {
    pub fn load(&self, file: &mut File) -> Result<Vec<u8>, MediaError> {
        let length = self.end - self.body;
        if length > MAX_METADATA_BOX {
            return Err(unsupported("metadata box is implausibly large"));
        }
        let mut data = vec![0; length as usize];
        file.seek(SeekFrom::Start(self.body))?;
        file.read_exact(&mut data)?;
        Ok(data)
    }
}

pub(super) fn top_level(file: &mut File, length: u64) -> Result<Vec<TopBox>, MediaError> {
    let mut found = Vec::new();
    let mut start = 0;
    while start < length {
        if found.len() == MAX_TOP_LEVEL_BOXES {
            return Err(unsupported("too many boxes"));
        }
        let mut header = [0; 8];
        file.seek(SeekFrom::Start(start))?;
        file.read_exact(&mut header)?;
        let mut size = u64::from(u32_at(&header, 0)?);
        let mut header_length = 8;
        if size == 1 {
            let mut large = [0; 8];
            file.read_exact(&mut large)?;
            size = u64::from_be_bytes(large);
            header_length = 16;
        } else if size == 0 {
            size = length - start;
        }
        let end = start.checked_add(size).filter(|&end| end <= length);
        let Some(end) = end.filter(|_| size >= header_length) else {
            return Err(unsupported("truncated file"));
        };
        let kind = array(&header, 4)?;
        let body = start + header_length;
        found.push(TopBox {
            kind,
            start,
            body,
            end,
        });
        start = end;
    }
    Ok(found)
}
