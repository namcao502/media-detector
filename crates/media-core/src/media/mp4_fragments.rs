//! Collects the samples described by every `moof`.

use super::{
    MediaError,
    mp4_boxes::{children, find, is_version_1, require, u32_at, u64_at},
    unsupported,
};

/// Far beyond a day of audio or video; a `trun` without per-sample fields is otherwise unbounded.
const MAX_SAMPLES: usize = 8_000_000;

#[derive(Clone, Copy)]
pub(super) struct Sample {
    pub offset: u64,
    pub size: u32,
    pub duration: u32,
    pub composition_offset: i32,
    pub sync: bool,
    pub description: u32,
}

#[derive(Clone, Copy)]
struct Defaults {
    description: u32,
    duration: u32,
    size: u32,
    flags: u32,
}

/// The fixed part of a `trun`, before its per-sample entries.
struct RunHeader {
    flags: u32,
    count: usize,
    data_offset: Option<i32>,
    first_flags: Option<u32>,
    /// Where the per-sample entries start.
    entries: usize,
}

impl RunHeader {
    /// `room` is how many more samples are accepted, checked before any is stored.
    fn read(trun: &[u8], room: usize) -> Result<Self, MediaError> {
        let flags = u32_at(trun, 0)? & 0x00ff_ffff;
        let count = u32_at(trun, 4)? as usize;
        let mut at = 8;
        let mut optional = |flag: u32| -> Result<Option<u32>, MediaError> {
            if flags & flag == 0 {
                return Ok(None);
            }
            at += 4;
            u32_at(trun, at - 4).map(Some)
        };
        let data_offset = optional(0x01)?.map(|v| v as i32);
        let first_flags = optional(0x04)?;
        let width = 4 * (flags & 0x0f00).count_ones() as usize;
        let needed = count.checked_mul(width);
        if needed.is_none_or(|n| n > trun.len().saturating_sub(at)) || count > room {
            return Err(unsupported("implausible sample count"));
        }
        Ok(Self {
            flags,
            count,
            data_offset,
            first_flags,
            entries: at,
        })
    }
}

pub(super) struct Fragments {
    trex: Defaults,
    descriptions: u32,
    samples: Vec<Sample>,
    /// Decode time of the next sample.
    clock: Option<u64>,
}

impl Fragments {
    pub fn new(trex: &[u8], descriptions: u32) -> Result<Self, MediaError> {
        let trex = Defaults {
            description: u32_at(trex, 8)?,
            duration: u32_at(trex, 12)?,
            size: u32_at(trex, 16)?,
            flags: u32_at(trex, 20)?,
        };
        Ok(Self {
            trex,
            descriptions,
            samples: Vec::new(),
            clock: None,
        })
    }

    pub fn into_samples(self) -> Result<Vec<Sample>, MediaError> {
        if self.samples.is_empty() {
            return Err(unsupported("input has no samples"));
        }
        Ok(self.samples)
    }

    pub fn add_moof(&mut self, moof: &[u8], moof_start: u64) -> Result<(), MediaError> {
        let mut data_end = moof_start;
        for (_, traf) in children(moof)?.into_iter().filter(|(k, _)| k == b"traf") {
            let tfhd = require(traf, &[b"tfhd"])?;
            let (base, defaults) = self.read_tfhd(tfhd, moof_start, data_end)?;
            if let Some(tfdt) = find(traf, &[b"tfdt"])? {
                self.apply_decode_time(tfdt)?;
            }
            data_end = base;
            for (_, trun) in children(traf)?.into_iter().filter(|(k, _)| k == b"trun") {
                self.add_run(trun, base, &mut data_end, defaults)?;
            }
        }
        Ok(())
    }

    /// Returns the base data offset and the sample defaults of one `traf`.
    fn read_tfhd(
        &self,
        tfhd: &[u8],
        moof_start: u64,
        previous_end: u64,
    ) -> Result<(u64, Defaults), MediaError> {
        let flags = u32_at(tfhd, 0)? & 0x00ff_ffff;
        let mut at = 8;
        let mut defaults = self.trex;
        // Without an explicit base or default-base-is-moof, data follows the previous traf.
        let mut base = if flags & 0x02_0000 != 0 {
            moof_start
        } else {
            previous_end
        };
        if flags & 0x01 != 0 {
            base = u64_at(tfhd, at)?;
            at += 8;
        }
        let fields = [
            (0x02, &mut defaults.description),
            (0x08, &mut defaults.duration),
            (0x10, &mut defaults.size),
            (0x20, &mut defaults.flags),
        ];
        for (flag, field) in fields {
            if flags & flag != 0 {
                *field = u32_at(tfhd, at)?;
                at += 4;
            }
        }
        if defaults.description == 0 || defaults.description > self.descriptions {
            return Err(unsupported("sample description index is out of range"));
        }
        Ok((base, defaults))
    }

    fn apply_decode_time(&mut self, tfdt: &[u8]) -> Result<(), MediaError> {
        let time = if is_version_1(tfdt) {
            u64_at(tfdt, 4)?
        } else {
            u32_at(tfdt, 4)?.into()
        };
        if let Some(clock) = self.clock {
            let gap = time
                .checked_sub(clock)
                .ok_or_else(|| unsupported("fragments overlap in time"))?;
            if let Some(last) = self.samples.last_mut() {
                last.duration = u32::try_from(gap)
                    .ok()
                    .and_then(|gap| last.duration.checked_add(gap))
                    .ok_or_else(|| unsupported("gap between fragments is too long"))?;
            }
        }
        self.clock = Some(time);
        Ok(())
    }

    fn add_run(
        &mut self,
        trun: &[u8],
        base: u64,
        offset: &mut u64,
        defaults: Defaults,
    ) -> Result<(), MediaError> {
        let run = RunHeader::read(trun, MAX_SAMPLES - self.samples.len())?;
        if let Some(relative) = run.data_offset {
            *offset = base
                .checked_add_signed(relative.into())
                .ok_or_else(|| unsupported("data offset is out of range"))?;
        }
        let (flags, count, mut at) = (run.flags, run.count, run.entries);
        for index in 0..count {
            let mut field = |flag: u32| -> Result<Option<u32>, MediaError> {
                if flags & flag == 0 {
                    return Ok(None);
                }
                at += 4;
                u32_at(trun, at - 4).map(Some)
            };
            let duration = field(0x100)?.unwrap_or(defaults.duration);
            let size = field(0x200)?.unwrap_or(defaults.size);
            let own_flags = field(0x400)?;
            let composition_offset = field(0x800)?.unwrap_or(0) as i32;
            let first = run.first_flags.filter(|_| index == 0);
            let sample_flags = first.or(own_flags).unwrap_or(defaults.flags);
            self.push(Sample {
                offset: *offset,
                size,
                duration,
                composition_offset,
                sync: sample_flags & 0x1_0000 == 0,
                description: defaults.description,
            })?;
            *offset = offset
                .checked_add(size.into())
                .ok_or_else(|| unsupported("data offset is out of range"))?;
        }
        Ok(())
    }

    fn push(&mut self, sample: Sample) -> Result<(), MediaError> {
        let clock = self.clock.unwrap_or(0).checked_add(sample.duration.into());
        self.clock = Some(clock.ok_or_else(|| unsupported("decode time overflows"))?);
        self.samples.push(sample);
        Ok(())
    }
}
