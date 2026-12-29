// Spike: remux fragmented MP4 tracks (YouTube DASH) into one progressive, faststart MP4.
use std::{fs::File, io::{self, BufWriter, Read, Seek, SeekFrom, Write}};

fn u32be(b: &[u8], o: usize) -> Option<u32> { Some(u32::from_be_bytes(b.get(o..o + 4)?.try_into().ok()?)) }
fn u64be(b: &[u8], o: usize) -> Option<u64> { Some(u64::from_be_bytes(b.get(o..o + 8)?.try_into().ok()?)) }
fn bad(m: &str) -> io::Error { io::Error::new(io::ErrorKind::InvalidData, m.to_owned()) }

struct BoxAt { kind: [u8; 4], start: u64, body: u64, end: u64 }
fn top_level(f: &mut File) -> io::Result<Vec<BoxAt>> {
    let len = f.metadata()?.len();
    let (mut at, mut out) = (0u64, vec![]);
    while at < len {
        let mut h = [0u8; 16];
        f.seek(SeekFrom::Start(at))?;
        f.read_exact(&mut h[..8])?;
        let (mut size, mut hdr) = (u32be(&h, 0).unwrap() as u64, 8);
        if size == 1 { f.read_exact(&mut h[8..])?; size = u64be(&h, 8).unwrap(); hdr = 16; }
        if size == 0 { size = len - at; }
        if size < hdr || at + size > len { return Err(bad("truncated box")); }
        out.push(BoxAt { kind: h[4..8].try_into().unwrap(), start: at, body: at + hdr, end: at + size });
        at += size;
    }
    Ok(out)
}
fn children(b: &[u8]) -> Vec<(&[u8], &[u8])> { // (kind, body)
    let (mut at, mut out) = (0, vec![]);
    while let Some(size) = u32be(b, at) {
        let size = size as usize;
        if size < 8 || at + size > b.len() { break; }
        out.push((&b[at + 4..at + 8], &b[at + 8..at + size]));
        at += size;
    }
    out
}
fn find<'a>(b: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter().try_fold(b, |cur, k| children(cur).into_iter().find(|(kind, _)| kind == k).map(|(_, body)| body))
}
fn load(f: &mut File, b: &BoxAt) -> io::Result<Vec<u8>> {
    let mut v = vec![0; (b.end - b.body) as usize];
    f.seek(SeekFrom::Start(b.body))?; f.read_exact(&mut v)?; Ok(v)
}

#[derive(Clone)]
struct Sample { offset: u64, size: u32, duration: u32, cto: i32, sync: bool }
struct Track { file: File, moov: Vec<u8>, timescale: u32, samples: Vec<Sample>, video: bool, media_start: u64, tfdt0: u64 }

fn read_track(path: &str) -> io::Result<Track> {
    let mut file = File::open(path)?;
    let boxes = top_level(&mut file)?;
    let moov = load(&mut file, boxes.iter().find(|b| &b.kind == b"moov").ok_or_else(|| bad("no moov"))?)?;
    if children(&moov).iter().filter(|(k, _)| *k == b"trak").count() != 1 { return Err(bad("expected one track")); }
    let mdhd = find(&moov, &[b"trak", b"mdia", b"mdhd"]).ok_or_else(|| bad("no mdhd"))?;
    let timescale = u32be(mdhd, if mdhd[0] == 1 { 20 } else { 12 }).ok_or_else(|| bad("mdhd"))?;
    let hdlr = find(&moov, &[b"trak", b"mdia", b"hdlr"]).ok_or_else(|| bad("no hdlr"))?;
    let video = hdlr.get(8..12) == Some(b"vide");
    let media_start = find(&moov, &[b"trak", b"edts", b"elst"]).and_then(|e| if e[0] == 1 { u64be(e, 16) } else { u32be(e, 12).map(u64::from) }).unwrap_or(0);
    let trex = find(&moov, &[b"mvex", b"trex"]).ok_or_else(|| bad("not fragmented"))?;
    let (d_dur, d_size, d_flags) = (u32be(trex, 12).unwrap_or(0), u32be(trex, 16).unwrap_or(0), u32be(trex, 20).unwrap_or(0));
    let (mut samples, mut tfdt0, mut clock) = (vec![], None, 0u64);
    for b in boxes.iter().filter(|b| &b.kind == b"moof") {
        let moof = load(&mut file, b)?;
        for (_, traf) in children(&moof).into_iter().filter(|(k, _)| *k == b"traf") {
            let e = || bad("traf");
            let tfhd = find(traf, &[b"tfhd"]).ok_or_else(e)?;
            let fl = u32be(tfhd, 0).ok_or_else(e)? & 0xffffff;
            let mut p = 8;
            let mut base = b.start;
            let (mut dur, mut size, mut flags) = (d_dur, d_size, d_flags);
            if fl & 1 != 0 { base = u64be(tfhd, p).ok_or_else(e)?; p += 8; }
            if fl & 2 != 0 { p += 4; }
            if fl & 8 != 0 { dur = u32be(tfhd, p).ok_or_else(e)?; p += 4; }
            if fl & 16 != 0 { size = u32be(tfhd, p).ok_or_else(e)?; p += 4; }
            if fl & 32 != 0 { flags = u32be(tfhd, p).ok_or_else(e)?; }
            if let Some(t) = find(traf, &[b"tfdt"]) {
                let t = if t[0] == 1 { u64be(t, 4) } else { u32be(t, 4).map(u64::from) }.ok_or_else(e)?;
                if tfdt0.is_none() { tfdt0 = Some(t); clock = t; }
                if t != clock { // gap or overlap between fragments: stretch the previous sample
                    let last: &mut Sample = samples.last_mut().ok_or_else(e)?;
                    let fixed = last.duration as i64 + t as i64 - clock as i64;
                    eprintln!("  tfdt jump {} -> {}", clock, t);
                    last.duration = u32::try_from(fixed).map_err(|_| bad("overlapping fragments"))?;
                    clock = t;
                }
            }
            let mut at = base;
            for (_, trun) in children(traf).into_iter().filter(|(k, _)| *k == b"trun") {
                let fl = u32be(trun, 0).ok_or_else(e)? & 0xffffff;
                let n = u32be(trun, 4).ok_or_else(e)?;
                let mut p = 8;
                if fl & 1 != 0 { at = base.wrapping_add_signed(u32be(trun, p).ok_or_else(e)? as i32 as i64); p += 4; }
                let first = if fl & 4 != 0 { p += 4; u32be(trun, p - 4) } else { None };
                for i in 0..n {
                    let mut next = |on: u32| -> io::Result<Option<u32>> { if fl & on == 0 { return Ok(None); } p += 4; u32be(trun, p - 4).map(Some).ok_or_else(|| bad("trun")) };
                    let duration = next(0x100)?.unwrap_or(dur);
                    let size = next(0x200)?.unwrap_or(size);
                    let own = next(0x400)?;
                    let cto = next(0x800)?.unwrap_or(0) as i32;
                    let f = if i == 0 { first.or(own) } else { own }.unwrap_or(flags);
                    samples.push(Sample { offset: at, size, duration, cto, sync: f & 0x10000 == 0 });
                    at += size as u64; clock += duration as u64;
                }
            }
        }
    }
    if samples.is_empty() { return Err(bad("no samples")); }
    if find(&moov, &[b"trak", b"mdia", b"minf", b"stbl", b"stsd"]).and_then(|d| d.get(12..16)) == Some(b"av01") {
        for s in samples.iter_mut().filter(|s| s.size > 2) { // drop the temporal delimiter OBU, as ISOBMFF asks
            let mut td = [0u8; 2]; file.seek(SeekFrom::Start(s.offset))?; file.read_exact(&mut td)?;
            if td == [0x12, 0] { s.offset += 2; s.size -= 2; }
        }
    }
    let len = file.metadata()?.len();
    if samples.iter().any(|s| s.offset + s.size as u64 > len) { return Err(bad("sample past end of file")); }
    Ok(Track { file, moov, timescale, samples, video, media_start, tfdt0: tfdt0.unwrap_or(0) })
}

fn bx(kind: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
    let n = 8 + parts.iter().map(|p| p.len()).sum::<usize>();
    let mut v = Vec::with_capacity(n);
    v.extend((n as u32).to_be_bytes()); v.extend(kind); parts.iter().for_each(|p| v.extend(*p)); v
}
fn words(w: &[u32]) -> Vec<u8> { w.iter().flat_map(|x| x.to_be_bytes()).collect() }
fn runs(it: impl Iterator<Item = u32>) -> Vec<u32> { // [count, value]*, prefixed by entry count
    let mut v: Vec<u32> = vec![0];
    for x in it { let n = v.len(); if n > 1 && v[n - 1] == x { v[n - 2] += 1 } else { v.extend([1, x]); v[0] += 1 } }
    v
}
const MOVIE_SCALE: u64 = 1000;
// End of the last shown frame, rounded up: a shorter edit makes players drop it.
fn shown(t: &Track) -> u64 {
    let (mut dts, mut end) = (0i64, 0i64);
    for s in &t.samples { end = end.max(dts + s.cto as i64 + s.duration as i64); dts += s.duration as i64; }
    ((end as u64).saturating_sub(t.media_start) * MOVIE_SCALE).div_ceil(t.timescale as u64)
}

fn trak(t: &Track, id: u32, chunks: &[(usize, usize, u64)]) -> Option<Vec<u8>> {
    let copy = |k: &[u8; 4], path: &[&[u8; 4]]| find(&t.moov, path).map(|b| bx(k, &[b]));
    let media: u64 = t.samples.iter().map(|s| s.duration as u64).sum();
    let shown = shown(t);
    let src = find(&t.moov, &[b"trak", b"tkhd"])?;
    let tail = &src[src.len() - 60..]; // layer, group, volume, matrix, width, height
    let tkhd = bx(b"tkhd", &[&words(&[0x0100_0003, 0, 0, 0, 0, id, 0, (shown >> 32) as u32, shown as u32]), tail]);
    let mut e = words(&[0x0100_0000, 1]); e.extend(shown.to_be_bytes()); e.extend(t.media_start.to_be_bytes()); e.extend([0, 1, 0, 0]);
    let edts = bx(b"edts", &[&bx(b"elst", &[&e])]);
    let old = find(&t.moov, &[b"trak", b"mdia", b"mdhd"])?;
    let lang = &old[if old[0] == 1 { 32 } else { 20 }..][..4];
    let mdhd = bx(b"mdhd", &[&words(&[0x0100_0000, 0, 0, 0, 0, t.timescale, (media >> 32) as u32, media as u32]), lang]);
    let mut stbl = vec![copy(b"stsd", &[b"trak", b"mdia", b"minf", b"stbl", b"stsd"])?];
    stbl.push(bx(b"stts", &[&words(&[0]), &words(&runs(t.samples.iter().map(|s| s.duration)))]));
    if t.samples.iter().any(|s| s.cto != 0) {
        stbl.push(bx(b"ctts", &[&words(&[0x0100_0000]), &words(&runs(t.samples.iter().map(|s| s.cto as u32)))]));
    }
    if t.samples.iter().any(|s| !s.sync) {
        let k: Vec<u32> = t.samples.iter().enumerate().filter(|(_, s)| s.sync).map(|(i, _)| i as u32 + 1).collect();
        stbl.push(bx(b"stss", &[&words(&[0, k.len() as u32]), &words(&k)]));
    }
    let (mut sc, mut prev) = (vec![], 0);
    for (i, (a, b, _)) in chunks.iter().enumerate() { let n = (b - a) as u32; if n != prev { sc.extend([i as u32 + 1, n, 1]); prev = n } }
    stbl.push(bx(b"stsc", &[&words(&[0, sc.len() as u32 / 3]), &words(&sc)]));
    let sizes: Vec<u32> = t.samples.iter().map(|s| s.size).collect();
    stbl.push(bx(b"stsz", &[&words(&[0, 0, sizes.len() as u32]), &words(&sizes)]));
    let co: Vec<u8> = chunks.iter().flat_map(|c| c.2.to_be_bytes()).collect();
    stbl.push(bx(b"co64", &[&words(&[0, chunks.len() as u32]), &co]));
    let head = if t.video { copy(b"vmhd", &[b"trak", b"mdia", b"minf", b"vmhd"])? } else { copy(b"smhd", &[b"trak", b"mdia", b"minf", b"smhd"])? };
    let minf = bx(b"minf", &[&head, &copy(b"dinf", &[b"trak", b"mdia", b"minf", b"dinf"])?, &bx(b"stbl", &[&stbl.concat()])]);
    let mdia = bx(b"mdia", &[&mdhd, &copy(b"hdlr", &[b"trak", b"mdia", b"hdlr"])?, &minf]);
    Some(bx(b"trak", &[&tkhd, &edts, &mdia]))
}

fn moov(tracks: &[Track], chunks: &[Vec<(usize, usize, u64)>]) -> io::Result<Vec<u8>> {
    let d = tracks.iter().map(shown).max().unwrap_or(0);
    let mvhd = bx(b"mvhd", &[&words(&[0x0100_0000, 0, 0, 0, 0, MOVIE_SCALE as u32, (d >> 32) as u32, d as u32, 0x10000, 0x0100_0000, 0, 0,
        0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000, 0, 0, 0, 0, 0, 0, tracks.len() as u32 + 1])]);
    let mut parts = vec![mvhd];
    for (i, t) in tracks.iter().enumerate() { parts.push(trak(t, i as u32 + 1, &chunks[i]).ok_or_else(|| bad("missing box"))?); }
    Ok(bx(b"moov", &[&parts.concat()]))
}

fn main() -> io::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let t0 = std::time::Instant::now();
    let mut tracks = a[2..].iter().map(|p| read_track(p)).collect::<io::Result<Vec<_>>>()?;
    for t in &tracks { println!("  video={} samples={} sync={} ts={} media_start={} tfdt0={} cto={}", t.video, t.samples.len(), t.samples.iter().filter(|s| s.sync).count(), t.timescale, t.media_start, t.tfdt0, t.samples.iter().any(|s| s.cto != 0)); }
    // Half-second chunks, interleaved by start time.
    let mut order: Vec<(f64, usize, usize, usize)> = vec![];
    for (ti, t) in tracks.iter().enumerate() {
        let (mut start, mut clock, mut from) = (0usize, 0u64, 0u64);
        for (i, s) in t.samples.iter().enumerate() {
            clock += s.duration as u64;
            if (clock - from) * 2 >= t.timescale as u64 || i + 1 == t.samples.len() { order.push((from as f64 / t.timescale as f64, ti, start, i + 1)); start = i + 1; from = clock; }
        }
    }
    order.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
    let ftyp = if tracks.iter().any(|t| t.video) { bx(b"ftyp", &[b"isom", &words(&[0x200]), b"isomiso2mp41"]) } else { bx(b"ftyp", &[b"M4A ", &words(&[0x200]), b"M4A isomiso2"]) };
    let place = |base: u64| { let mut at = base; let mut c = vec![vec![]; tracks.len()];
        for &(_, ti, s, e) in &order { c[ti].push((s, e, at)); at += tracks[ti].samples[s..e].iter().map(|x| x.size as u64).sum::<u64>(); } (c, at - base) };
    let head = ftyp.len() + moov(&tracks, &place(0).0)?.len() + 16; // co64 keeps the moov size independent of the offsets
    let (chunks, total) = place(head as u64);
    let mut out = BufWriter::with_capacity(1 << 20, File::create(&a[1])?);
    out.write_all(&ftyp)?; out.write_all(&moov(&tracks, &chunks)?)?;
    out.write_all(&words(&[1]))?; out.write_all(b"mdat")?; out.write_all(&(total + 16).to_be_bytes())?;
    let mut buf = vec![];
    for &(_, ti, s, e) in &order {
        let mut i = s;
        while i < e { // contiguous source samples are read in one go
            let from = tracks[ti].samples[i].offset; let mut end = from;
            while i < e && tracks[ti].samples[i].offset == end { end += tracks[ti].samples[i].size as u64; i += 1; }
            buf.resize((end - from) as usize, 0);
            let f = &mut tracks[ti].file; f.seek(SeekFrom::Start(from))?; f.read_exact(&mut buf)?; out.write_all(&buf)?;
        }
    }
    out.flush()?;
    println!("  {} -> {} bytes in {:?}", a[1], out.get_ref().metadata()?.len(), t0.elapsed());
    Ok(())
}
