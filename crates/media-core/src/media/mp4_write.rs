//! Builds the boxes of a progressive MP4. Input was validated by the reader, so nothing here fails.

use super::{mp4_boxes::Kind, mp4_fragments::Sample, mp4_read::Track};

const MOVIE_SCALE: u32 = 1000;

/// Consecutive samples of one track, stored together in `mdat`.
#[derive(Clone, Copy)]
pub(super) struct Chunk {
    pub first: usize,
    pub end: usize,
    pub offset: u64,
    pub description: u32,
}

/// Every box stays far below 4 GiB: the sample count and source metadata are capped.
fn mp4_box(kind: &Kind, parts: &[&[u8]]) -> Vec<u8> {
    let length = 8 + parts.iter().map(|p| p.len()).sum::<usize>();
    let mut data = Vec::with_capacity(length);
    data.extend((length as u32).to_be_bytes());
    data.extend(kind);
    parts.iter().for_each(|p| data.extend(*p));
    data
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

fn halves(value: u64) -> [u32; 2] {
    [(value >> 32) as u32, value as u32]
}

pub(super) fn ftyp(video: bool) -> Vec<u8> {
    let (major, compatible): (&[u8], &[u8]) = if video {
        (b"isom", b"isomiso2mp41")
    } else {
        (b"M4A ", b"M4A isomiso2")
    };
    mp4_box(b"ftyp", &[major, &words(&[0x200]), compatible])
}

/// A table of `[count, value]` runs, prefixed by the number of runs.
fn run_table(kind: &Kind, version: u32, values: impl Iterator<Item = u32>) -> Vec<u8> {
    let mut runs: Vec<[u32; 2]> = Vec::new();
    for value in values {
        match runs.last_mut() {
            Some([count, last]) if *last == value => *count += 1,
            _ => runs.push([1, value]),
        }
    }
    let header = words(&[version, runs.len() as u32]);
    mp4_box(kind, &[&header, &words(runs.as_flattened())])
}

fn sync_table(samples: &[Sample]) -> Option<Vec<u8>> {
    if samples.iter().all(|s| s.sync) {
        return None;
    }
    let keys: Vec<u32> = (1u32..)
        .zip(samples)
        .filter(|(_, s)| s.sync)
        .map(|(number, _)| number)
        .collect();
    let header = words(&[0, keys.len() as u32]);
    Some(mp4_box(b"stss", &[&header, &words(&keys)]))
}

fn chunk_tables(chunks: &[Chunk]) -> [Vec<u8>; 2] {
    let mut entries: Vec<[u32; 3]> = Vec::new();
    for (number, chunk) in (1u32..).zip(chunks) {
        let shape = [(chunk.end - chunk.first) as u32, chunk.description];
        if entries.last().is_none_or(|e| e[1..] != shape) {
            entries.push([number, shape[0], shape[1]]);
        }
    }
    let header = words(&[0, entries.len() as u32]);
    let stsc = mp4_box(b"stsc", &[&header, &words(entries.as_flattened())]);
    let offsets: Vec<u8> = chunks.iter().flat_map(|c| c.offset.to_be_bytes()).collect();
    let header = words(&[0, chunks.len() as u32]);
    [stsc, mp4_box(b"co64", &[&header, &offsets])]
}

fn sample_table(track: &Track, chunks: &[Chunk]) -> Vec<u8> {
    let samples = &track.samples;
    let mut stbl = vec![mp4_box(b"stsd", &[&track.stsd])];
    stbl.push(run_table(b"stts", 0, samples.iter().map(|s| s.duration)));
    if samples.iter().any(|s| s.composition_offset != 0) {
        let offsets = samples.iter().map(|s| s.composition_offset as u32);
        stbl.push(run_table(b"ctts", 0x0100_0000, offsets));
    }
    stbl.extend(sync_table(samples));
    let [stsc, co64] = chunk_tables(chunks);
    let sizes: Vec<u32> = samples.iter().map(|s| s.size).collect();
    let header = words(&[0, 0, sizes.len() as u32]);
    stbl.extend([stsc, mp4_box(b"stsz", &[&header, &words(&sizes)]), co64]);
    mp4_box(b"stbl", &[&stbl.concat()])
}

/// Edit length in movie units. Rounded up: a shorter edit makes players drop the last frame.
fn shown_duration(track: &Track) -> u64 {
    let (mut dts, mut end) = (0i128, 0i128);
    for sample in &track.samples {
        let shown_until = dts + i128::from(sample.composition_offset) + i128::from(sample.duration);
        end = end.max(shown_until);
        dts += i128::from(sample.duration);
    }
    let media = (end - i128::from(track.media_time)).max(0) as u128;
    let movie = (media * u128::from(MOVIE_SCALE)).div_ceil(track.timescale.into());
    u64::try_from(movie).unwrap_or(u64::MAX)
}

fn edit_list(shown: u64, media_time: u64) -> Vec<u8> {
    let mut body = words(&[0x0100_0000, 1]);
    body.extend(shown.to_be_bytes());
    body.extend(media_time.to_be_bytes());
    body.extend([0, 1, 0, 0]);
    mp4_box(b"edts", &[&mp4_box(b"elst", &[&body])])
}

fn media(track: &Track, chunks: &[Chunk]) -> Vec<u8> {
    let total: u64 = track.samples.iter().map(|s| u64::from(s.duration)).sum();
    let [high, low] = halves(total);
    let fields = words(&[0x0100_0000, 0, 0, 0, 0, track.timescale, high, low]);
    let mdhd = mp4_box(b"mdhd", &[&fields, &track.language]);
    let header_kind = if track.video { b"vmhd" } else { b"smhd" };
    let header = mp4_box(header_kind, &[&track.media_header]);
    let dinf = mp4_box(b"dinf", &[&track.dinf]);
    let minf = mp4_box(b"minf", &[&header, &dinf, &sample_table(track, chunks)]);
    mp4_box(b"mdia", &[&mdhd, &mp4_box(b"hdlr", &[&track.hdlr]), &minf])
}

fn trak(track: &Track, id: u32, chunks: &[Chunk]) -> Vec<u8> {
    let shown = shown_duration(track);
    let [high, low] = halves(shown);
    let fields = words(&[0x0100_0003, 0, 0, 0, 0, id, 0, high, low]);
    let tkhd = mp4_box(b"tkhd", &[&fields, &track.tkhd_tail]);
    let edts = edit_list(shown, track.media_time);
    mp4_box(b"trak", &[&tkhd, &edts, &media(track, chunks)])
}

/// `chunks` holds one list per track, in the same order.
pub(super) fn moov(tracks: &[&Track], chunks: &[Vec<Chunk>]) -> Vec<u8> {
    let longest = tracks.iter().map(|t| shown_duration(t)).max().unwrap_or(0);
    let [high, low] = halves(longest);
    let mut fields = words(&[0x0100_0000, 0, 0, 0, 0, MOVIE_SCALE, high, low]);
    // Rate 1.0, volume 1.0, identity matrix, then the next free track id.
    fields.extend(words(&[0x1_0000, 0x0100_0000, 0, 0]));
    fields.extend(words(&[0x1_0000, 0, 0, 0, 0x1_0000, 0, 0, 0, 0x4000_0000]));
    fields.extend(words(&[0, 0, 0, 0, 0, 0, tracks.len() as u32 + 1]));
    let mut parts = vec![mp4_box(b"mvhd", &[&fields])];
    for ((id, track), chunks) in (1u32..).zip(tracks).zip(chunks) {
        parts.push(trak(track, id, chunks));
    }
    mp4_box(b"moov", &[&parts.concat()])
}

#[cfg(test)]
mod tests;
