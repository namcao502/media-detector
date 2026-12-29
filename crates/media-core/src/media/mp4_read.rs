//! Reads one fragmented single-track MP4 into a sample list.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

use tokio_util::sync::CancellationToken;

use super::{
    MediaError, check_cancel,
    mp4_boxes::{TopBox, array, children, find, is_version_1, require, top_level, u32_at, u64_at},
    mp4_fragments::{Fragments, Sample},
    unsupported,
};

pub(super) struct Track {
    pub video: bool,
    pub timescale: u32,
    pub media_time: u64,
    pub language: [u8; 4],
    /// Layer, group, volume, matrix, width and height, as the source had them.
    pub tkhd_tail: [u8; 60],
    pub stsd: Vec<u8>,
    pub hdlr: Vec<u8>,
    /// `vmhd` for video, `smhd` for audio.
    pub media_header: Vec<u8>,
    pub dinf: Vec<u8>,
    pub samples: Vec<Sample>,
}

pub(super) struct Source {
    pub file: File,
    pub track: Track,
}

pub(super) fn read_source(path: &Path, cancel: &CancellationToken) -> Result<Source, MediaError> {
    check_cancel(cancel)?;
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    let boxes = top_level(&mut file, length)?;
    if !boxes.iter().any(|b| &b.kind == b"moof") {
        return Err(unsupported("input is not a fragmented MP4"));
    }
    let moov = boxes.iter().find(|b| &b.kind == b"moov");
    let moov = moov
        .ok_or_else(|| unsupported("missing moov box"))?
        .load(&mut file)?;
    let mut track = read_moov(&moov)?;
    track.samples = read_fragments(&mut file, &boxes, &moov, cancel)?;
    check_ranges(&track.samples, length)?;
    if array::<4>(&track.stsd, 12)? == *b"av01" {
        strip_temporal_delimiters(&mut file, &mut track.samples, cancel)?;
    }
    Ok(Source { file, track })
}

/// Coded height of the first video track; `None` when there is none or the file is not an MP4.
pub fn video_height(path: &Path) -> Option<u32> {
    let mut file = File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    let boxes = top_level(&mut file, length).ok()?;
    let moov = boxes.iter().find(|b| &b.kind == b"moov")?;
    let moov = moov.load(&mut file).ok()?;
    let tracks = children(&moov).ok()?;
    let heights = tracks
        .into_iter()
        .filter(|(kind, _)| kind == b"trak")
        .filter_map(|(_, trak)| {
            let mdia = require(trak, &[b"mdia"]).ok()?;
            let hdlr = require(mdia, &[b"hdlr"]).ok()?;
            if array::<4>(hdlr, 8).ok()? != *b"vide" {
                return None;
            }
            let stsd = require(mdia, &[b"minf", b"stbl", b"stsd"]).ok()?;
            array(stsd, 42).ok().map(u16::from_be_bytes)
        });
    heights.map(u32::from).next()
}

/// Everything but the samples.
fn read_moov(moov: &[u8]) -> Result<Track, MediaError> {
    if children(moov)?.iter().filter(|(k, _)| k == b"trak").count() != 1 {
        return Err(unsupported("input must have exactly one track"));
    }
    let trak = require(moov, &[b"trak"])?;
    let mdia = require(trak, &[b"mdia"])?;
    let minf = require(mdia, &[b"minf"])?;
    let hdlr = require(mdia, &[b"hdlr"])?;
    let video = match &array::<4>(hdlr, 8)? {
        b"vide" => true,
        b"soun" => false,
        _ => return Err(unsupported("track is neither video nor audio")),
    };
    let mdhd = require(mdia, &[b"mdhd"])?;
    let (timescale_at, language_at) = if is_version_1(mdhd) {
        (20, 32)
    } else {
        (12, 20)
    };
    let timescale = u32_at(mdhd, timescale_at)?;
    if timescale == 0 {
        return Err(unsupported("timescale is zero"));
    }
    let header_kind = if video { b"vmhd" } else { b"smhd" };
    let tkhd = require(trak, &[b"tkhd"])?;
    Ok(Track {
        video,
        timescale,
        media_time: media_time(trak)?,
        language: array(mdhd, language_at)?,
        tkhd_tail: *tkhd
            .last_chunk()
            .ok_or_else(|| unsupported("tkhd is too short"))?,
        stsd: require(minf, &[b"stbl", b"stsd"])?.to_vec(),
        hdlr: hdlr.to_vec(),
        media_header: require(minf, &[header_kind])?.to_vec(),
        dinf: require(minf, &[b"dinf"])?.to_vec(),
        samples: Vec::new(),
    })
}

/// Start of the presentation in media units, from the first edit list entry.
fn media_time(trak: &[u8]) -> Result<u64, MediaError> {
    let Some(elst) = find(trak, &[b"edts", b"elst"])? else {
        return Ok(0);
    };
    if u32_at(elst, 4)? == 0 {
        return Ok(0);
    }
    let time = if is_version_1(elst) {
        u64_at(elst, 16)? as i64
    } else {
        i64::from(u32_at(elst, 12)? as i32)
    };
    u64::try_from(time).map_err(|_| unsupported("empty edits are not supported"))
}

fn read_fragments(
    file: &mut File,
    boxes: &[TopBox],
    moov: &[u8],
    cancel: &CancellationToken,
) -> Result<Vec<Sample>, MediaError> {
    let stsd = require(moov, &[b"trak", b"mdia", b"minf", b"stbl", b"stsd"])?;
    let trex = require(moov, &[b"mvex", b"trex"])?;
    let mut fragments = Fragments::new(trex, u32_at(stsd, 4)?)?;
    for moof in boxes.iter().filter(|b| &b.kind == b"moof") {
        check_cancel(cancel)?;
        fragments.add_moof(&moof.load(file)?, moof.start)?;
    }
    fragments.into_samples()
}

fn check_ranges(samples: &[Sample], length: u64) -> Result<(), MediaError> {
    let mut total = 0u64;
    for sample in samples {
        let end = sample.offset.checked_add(sample.size.into());
        // Overlapping samples would let a tiny input describe an enormous output.
        total = total.saturating_add(sample.size.into());
        if end.is_none_or(|end| end > length) || total > length {
            return Err(unsupported("sample data lies outside the file"));
        }
    }
    Ok(())
}

/// ISOBMFF asks for AV1 samples without the temporal delimiter OBU.
fn strip_temporal_delimiters(
    file: &mut File,
    samples: &mut [Sample],
    cancel: &CancellationToken,
) -> Result<(), MediaError> {
    for sample in samples.iter_mut().filter(|s| s.size > 2) {
        check_cancel(cancel)?;
        let mut start = [0; 2];
        file.seek(SeekFrom::Start(sample.offset))?;
        file.read_exact(&mut start)?;
        if start == [0x12, 0x00] {
            sample.offset += 2;
            sample.size -= 2;
        }
    }
    Ok(())
}
