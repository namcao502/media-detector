//! Interleaves the tracks of one or two sources into a new file, copying sample data by offset.

use std::{
    fs::File,
    io::{BufWriter, Read, Seek, SeekFrom, Write},
    path::Path,
};

use tokio_util::sync::CancellationToken;

use super::{
    MediaError, check_cancel,
    mp4_read::{Source, Track, read_source},
    mp4_write::{Chunk, ftyp, moov},
    unsupported, write_output,
};

const BUFFER: usize = 1 << 20;

/// A chunk of one track, before it has a place in the output.
struct Run {
    track: usize,
    first: usize,
    end: usize,
    start_seconds: f64,
    description: u32,
}

/// Merges a video and an audio fragmented MP4, or rewrites a single audio one, without re-encoding.
pub fn remux(
    inputs: &[&Path],
    output: &Path,
    cancel: &CancellationToken,
) -> Result<(), MediaError> {
    if !(1..=2).contains(&inputs.len()) {
        return Err(unsupported(
            "expected an audio file, or a video and an audio file",
        ));
    }
    let mut sources = inputs
        .iter()
        .map(|path| read_source(path, cancel))
        .collect::<Result<Vec<_>, _>>()?;
    let kinds: Vec<bool> = sources.iter().map(|s| s.track.video).collect();
    if kinds != [false] && kinds != [true, false] {
        return Err(unsupported(
            "expected an audio file, or a video and an audio file",
        ));
    }
    write_output(output, |file| write_movie(file, &mut sources, cancel))
}

/// Half-second chunks of every track, ordered by start time.
fn interleave(tracks: &[&Track]) -> Vec<Run> {
    let mut runs = Vec::new();
    for (number, track) in tracks.iter().enumerate() {
        let timescale = u64::from(track.timescale);
        let (mut first, mut clock, mut from) = (0, 0u64, 0u64);
        for (index, sample) in track.samples.iter().enumerate() {
            clock += u64::from(sample.duration);
            let next = track.samples.get(index + 1);
            let full = (clock - from).saturating_mul(2) >= timescale;
            if full || next.is_none_or(|n| n.description != sample.description) {
                runs.push(Run {
                    track: number,
                    first,
                    end: index + 1,
                    start_seconds: from as f64 / f64::from(track.timescale),
                    description: sample.description,
                });
                (first, from) = (index + 1, clock);
            }
        }
    }
    // The sort is stable, so chunks of one track keep their order.
    runs.sort_by(|a, b| {
        a.start_seconds
            .total_cmp(&b.start_seconds)
            .then(a.track.cmp(&b.track))
    });
    runs
}

/// Assigns output offsets from `base`; returns the chunks per track and the bytes they occupy.
fn place(tracks: &[&Track], runs: &[Run], base: u64) -> (Vec<Vec<Chunk>>, u64) {
    let mut chunks = vec![Vec::new(); tracks.len()];
    let mut offset = base;
    for run in runs {
        chunks[run.track].push(Chunk {
            first: run.first,
            end: run.end,
            offset,
            description: run.description,
        });
        let samples = &tracks[run.track].samples[run.first..run.end];
        offset += samples.iter().map(|s| u64::from(s.size)).sum::<u64>();
    }
    (chunks, offset - base)
}

fn write_movie(
    file: File,
    sources: &mut [Source],
    cancel: &CancellationToken,
) -> Result<(), MediaError> {
    let mut out = BufWriter::with_capacity(BUFFER, file);
    let tracks: Vec<&Track> = sources.iter().map(|s| &s.track).collect();
    let runs = interleave(&tracks);
    let ftyp = ftyp(tracks.iter().any(|t| t.video));
    // co64 keeps the moov size independent of the offsets, so a first pass can measure it.
    let head = ftyp.len() + moov(&tracks, &place(&tracks, &runs, 0).0).len() + 16;
    let (chunks, total) = place(&tracks, &runs, head as u64);
    out.write_all(&ftyp)?;
    out.write_all(&moov(&tracks, &chunks))?;
    out.write_all(&1u32.to_be_bytes())?;
    out.write_all(b"mdat")?;
    out.write_all(&(total + 16).to_be_bytes())?;

    let mut buffer = vec![0; BUFFER];
    for run in &runs {
        check_cancel(cancel)?;
        let source = &mut sources[run.track];
        copy_samples(source, run, &mut buffer, &mut out)?;
    }
    out.flush()?;
    Ok(())
}

/// Copies one chunk, reading contiguous source samples in one go.
fn copy_samples(
    source: &mut Source,
    run: &Run,
    buffer: &mut [u8],
    out: &mut impl Write,
) -> Result<(), MediaError> {
    let mut samples = source.track.samples[run.first..run.end].iter().peekable();
    while let Some(sample) = samples.next() {
        let mut length = u64::from(sample.size);
        while let Some(next) = samples.next_if(|n| n.offset == sample.offset + length) {
            length += u64::from(next.size);
        }
        source.file.seek(SeekFrom::Start(sample.offset))?;
        while length > 0 {
            let step = buffer
                .len()
                .min(usize::try_from(length).unwrap_or(usize::MAX));
            let part = &mut buffer[..step];
            source.file.read_exact(part)?;
            out.write_all(part)?;
            length -= step as u64;
        }
    }
    Ok(())
}
