use super::*;

fn track(samples: usize) -> Track {
    let sample = Sample {
        offset: 0,
        size: 10,
        duration: 1024,
        composition_offset: 0,
        sync: true,
        description: 1,
    };
    Track {
        video: false,
        timescale: 48_000,
        media_time: 1024,
        language: [0; 4],
        tkhd_tail: [0; 60],
        stsd: Vec::new(),
        hdlr: Vec::new(),
        media_header: Vec::new(),
        dinf: Vec::new(),
        samples: vec![sample; samples],
    }
}

#[test]
fn offsets_above_4_gib_are_written() {
    let offsets = [(1u64 << 32) + 7, 5 << 32];
    let chunks: Vec<Chunk> = offsets
        .iter()
        .enumerate()
        .map(|(i, &offset)| Chunk {
            first: i,
            end: i + 1,
            offset,
            description: 1,
        })
        .collect();
    let table = sample_table(&track(2), &chunks);

    let at = table.windows(4).position(|w| w == b"co64").unwrap() + 4;
    let written =
        [at + 8, at + 16].map(|from| u64::from_be_bytes(table[from..from + 8].try_into().unwrap()));
    assert_eq!(written, offsets);
}

#[test]
fn edit_length_is_rounded_up() {
    // 2 * 1024 - 1024 units at 48 kHz is 21.33 ms.
    assert_eq!(shown_duration(&track(2)), 22);
}
