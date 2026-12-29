//! Reads an ordinary MP4 independently of the library, so the muxer is not checked against itself.

#[derive(Debug, PartialEq)]
pub struct Packet {
    pub pts: i64,
    pub dts: i64,
    pub duration: u32,
    pub size: u32,
    pub key: bool,
    pub md5: String,
}

pub struct Track {
    pub handler: [u8; 4],
    pub packets: Vec<Packet>,
    /// Edit list length converted to media timescale units.
    pub edit_length: i64,
}

pub fn number(bytes: &[u8], at: usize, width: usize) -> u64 {
    bytes[at..at + width]
        .iter()
        .fold(0, |n, &b| (n << 8) | u64::from(b))
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    number(bytes, at, 4) as u32
}

pub fn boxes(data: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut found = Vec::new();
    let mut at = 0;
    while at + 8 <= data.len() {
        let (mut size, mut header) = (number(data, at, 4) as usize, 8);
        if size == 1 {
            (size, header) = (number(data, at + 8, 8) as usize, 16);
        }
        let kind = data[at + 4..at + 8].try_into().unwrap();
        found.push((kind, &data[at + header..at + size]));
        at += size;
    }
    found
}

fn find<'a>(data: &'a [u8], path: &str) -> Option<&'a [u8]> {
    path.split('/').try_fold(data, |current, name| {
        boxes(current)
            .into_iter()
            .find(|(kind, _)| kind == name.as_bytes())
            .map(|(_, body)| body)
    })
}

/// Expands a `[count, value]` run table such as stts or ctts.
fn runs(table: &[u8]) -> Vec<u32> {
    (0..u32_at(table, 4) as usize)
        .flat_map(|i| {
            let count = u32_at(table, 8 + i * 8) as usize;
            std::iter::repeat_n(u32_at(table, 12 + i * 8), count)
        })
        .collect()
}

/// File offset of every sample, from stsc, stsz and co64.
fn offsets(stbl: &[u8], sizes: &[u32]) -> Vec<u64> {
    let stsc = find(stbl, "stsc").unwrap();
    let co64 = find(stbl, "co64").unwrap();
    let mut offsets = Vec::new();
    for chunk in 0..u32_at(co64, 4) {
        let per_chunk = (0..u32_at(stsc, 4) as usize)
            .take_while(|i| u32_at(stsc, 8 + i * 12) <= chunk + 1)
            .map(|i| u32_at(stsc, 12 + i * 12))
            .last()
            .unwrap();
        let mut at = number(co64, 8 + chunk as usize * 8, 8);
        for _ in 0..per_chunk {
            offsets.push(at);
            at += u64::from(sizes[offsets.len() - 1]);
        }
    }
    offsets
}

fn track(file: &[u8], trak: &[u8], movie_scale: i64) -> Track {
    let stbl = find(trak, "mdia/minf/stbl").unwrap();
    let stsz = find(stbl, "stsz").unwrap();
    let sizes: Vec<u32> = (0..u32_at(stsz, 8) as usize)
        .map(|i| u32_at(stsz, 12 + i * 4))
        .collect();
    let durations = runs(find(stbl, "stts").unwrap());
    let ctos = find(stbl, "ctts").map_or_else(|| vec![0; sizes.len()], runs);
    let keys: Option<Vec<u32>> = find(stbl, "stss").map(|s| {
        (0..u32_at(s, 4) as usize)
            .map(|i| u32_at(s, 8 + i * 4))
            .collect()
    });
    let elst = find(trak, "edts/elst").unwrap();
    assert_eq!(elst[0], 1, "elst version");
    let (shown, media_time) = (number(elst, 8, 8) as i64, number(elst, 16, 8) as i64);
    let mdhd = find(trak, "mdia/mdhd").unwrap();
    let timescale = i64::from(u32_at(mdhd, 20));

    assert_eq!(durations.len(), sizes.len());
    assert_eq!(ctos.len(), sizes.len());
    let offsets = offsets(stbl, &sizes);
    assert_eq!(offsets.len(), sizes.len());

    let mut dts = -media_time;
    let packets = (0..sizes.len())
        .map(|i| {
            let data = &file[offsets[i] as usize..][..sizes[i] as usize];
            let packet = Packet {
                pts: dts + i64::from(ctos[i] as i32),
                dts,
                duration: durations[i],
                size: sizes[i],
                key: keys.as_ref().is_none_or(|k| k.contains(&(i as u32 + 1))),
                md5: format!("{:x}", md5::compute(data)),
            };
            dts += i64::from(durations[i]);
            packet
        })
        .collect();
    Track {
        handler: find(trak, "mdia/hdlr").unwrap()[8..12].try_into().unwrap(),
        packets,
        edit_length: shown * timescale / movie_scale,
    }
}

pub fn read(file: &[u8]) -> Vec<Track> {
    let kinds: Vec<[u8; 4]> = boxes(file).iter().map(|b| b.0).collect();
    assert_eq!(kinds, [*b"ftyp", *b"moov", *b"mdat"]);
    let moov = find(file, "moov").unwrap();
    let movie_scale = i64::from(u32_at(find(moov, "mvhd").unwrap(), 20));
    boxes(moov)
        .into_iter()
        .filter(|(kind, _)| kind == b"trak")
        .map(|(_, trak)| track(file, trak, movie_scale))
        .collect()
}
