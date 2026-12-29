#[path = "support/progressive_mp4.rs"]
mod progressive_mp4;

use std::{
    fs,
    io::{Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use media_core::media::{MediaError, cover_jpeg, encode_mp3, remux, video_height};
use progressive_mp4::{Packet, Track};
use tokio_util::sync::CancellationToken;

fn sample(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/media")
        .join(name)
}

/// A fresh directory per test, so parallel tests never share files.
fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("media")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn merge(inputs: &[&str], output: &Path) -> Result<(), MediaError> {
    let paths: Vec<PathBuf> = inputs.iter().map(|name| sample(name)).collect();
    let paths: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
    remux(&paths, output, &CancellationToken::new())
}

fn cancelled() -> CancellationToken {
    let token = CancellationToken::new();
    token.cancel();
    token
}

/// Returns each golden packet and whether ffmpeg marked it as hidden by the edit list.
fn golden(csv: &str) -> Vec<(Packet, bool)> {
    fs::read_to_string(sample(csv))
        .unwrap()
        .lines()
        .map(|line| {
            let f: Vec<&str> = line.split(',').collect();
            let packet = Packet {
                pts: f[0].parse().unwrap(),
                dts: f[1].parse().unwrap(),
                duration: f[2].parse().unwrap(),
                size: f[3].parse().unwrap(),
                key: f[4].contains('K'),
                md5: f[5].trim_start_matches("MD5:").to_owned(),
            };
            (packet, f[4].contains('D'))
        })
        .collect()
}

fn hidden(packet: &Packet, edit_length: i64) -> bool {
    packet.pts + i64::from(packet.duration) <= 0 || packet.pts >= edit_length
}

fn assert_matches(track: &Track, csv: &str) {
    let expected = golden(csv);
    assert_eq!(track.packets.len(), expected.len(), "{csv} packet count");
    for (i, (packet, (want, discard))) in track.packets.iter().zip(&expected).enumerate() {
        assert_eq!(packet, want, "{csv} packet {i}");
        assert_eq!(
            hidden(packet, track.edit_length),
            *discard,
            "{csv} packet {i}"
        );
    }
}

#[test]
fn remux_matches_ffmpeg_packets() {
    let dir = scratch("matches");
    for codec in ["h264", "av1"] {
        let output = dir.join(format!("{codec}.mp4"));
        let video = format!("video-{codec}.mp4");
        merge(&[&video, "audio-stereo.m4a"], &output).unwrap();

        let file = fs::read(&output).unwrap();
        assert_eq!(&file[8..12], b"isom");
        let tracks = progressive_mp4::read(&file);
        assert_eq!(tracks.len(), 2);
        assert_eq!(&tracks[0].handler, b"vide");
        assert_eq!(&tracks[1].handler, b"soun");
        assert_matches(&tracks[0], &format!("packets-video-{codec}.csv"));
        assert_matches(&tracks[1], "packets-audio-stereo.csv");
    }
}

#[test]
fn single_audio_input_becomes_an_m4a() {
    let output = scratch("m4a").join("out.m4a");
    merge(&["audio-stereo.m4a"], &output).unwrap();

    let file = fs::read(&output).unwrap();
    assert_eq!(&file[8..12], b"M4A ");
    let tracks = progressive_mp4::read(&file);
    assert_eq!(tracks.len(), 1);
    assert_matches(&tracks[0], "packets-audio-stereo.csv");
}

#[test]
fn last_frame_is_inside_the_edit_list() {
    let dir = scratch("edit-list");
    for codec in ["h264", "av1"] {
        let output = dir.join(format!("{codec}.mp4"));
        let video = format!("video-{codec}.mp4");
        merge(&[&video, "audio-stereo.m4a"], &output).unwrap();

        for track in progressive_mp4::read(&fs::read(&output).unwrap()) {
            let end = track
                .packets
                .iter()
                .map(|p| p.pts + i64::from(p.duration))
                .max()
                .unwrap();
            assert!(
                track.edit_length >= end,
                "{codec}: {} < {end}",
                track.edit_length
            );
        }
    }
}

/// Remuxes `bytes` as the audio input and returns the result.
#[test]
fn video_height_of_finished_files() {
    let output = scratch("height").join("merged.mp4");
    merge(&["video-av1.mp4", "audio-stereo.m4a"], &output).unwrap();
    assert_eq!(video_height(&output), Some(72));
    // Made by ffmpeg, as the older app did.
    assert_eq!(video_height(&sample("progressive.mp4")), Some(72));
    for other in ["audio-stereo.m4a", "cover.webp", "missing.mp4"] {
        assert_eq!(video_height(&sample(other)), None, "{other}");
    }
}

fn remux_bytes(dir: &Path, bytes: &[u8]) -> Result<(), MediaError> {
    let input = dir.join("input");
    fs::write(&input, bytes).unwrap();
    remux(&[&input], &dir.join("output"), &CancellationToken::new())
}

/// Start of the first top-level box of this kind.
fn box_start(data: &[u8], kind: &[u8; 4]) -> usize {
    let mut at = 0;
    loop {
        if &data[at + 4..at + 8] == kind {
            return at;
        }
        at += progressive_mp4::number(data, at, 4) as usize;
    }
}

#[test]
fn truncated_input_is_an_error() {
    let dir = scratch("truncated");
    let data = fs::read(sample("audio-stereo.m4a")).unwrap();
    let moov = box_start(&data, b"moov");
    let moof = box_start(&data, b"moof");
    let mdat = box_start(&data, b"mdat");
    let cuts = [
        0,
        4,
        moov + 20,
        moof + 4,
        moof + 8,
        moof + 40,
        mdat,
        mdat + 4,
        mdat + 100,
    ];
    for cut in cuts {
        assert!(remux_bytes(&dir, &data[..cut]).is_err(), "cut at {cut}");
        assert!(!dir.join("output").exists(), "output left after cut {cut}");
    }
}

#[test]
fn truncated_mp3_source_is_unsupported() {
    let dir = scratch("truncated-mp3");
    let data = fs::read(sample("audio-stereo.m4a")).unwrap();
    let (input, output) = (dir.join("input"), dir.join("out.mp3"));
    for cut in [0, 4, 100, box_start(&data, b"moof") + 8] {
        fs::write(&input, &data[..cut]).unwrap();
        let result = encode_mp3(&input, &output, &CancellationToken::new());
        assert!(
            matches!(result, Err(MediaError::Unsupported(_))),
            "cut at {cut}: {result:?}"
        );
        assert!(!output.exists());
    }
}

/// Flips the same bits of every byte before the first `mdat`, one byte at a time.
fn corrupt_every_header_byte(name: &str, flip: u8) {
    let input = scratch(&format!("corrupted-{name}-{flip}")).join("input");
    let data = fs::read(sample(name)).unwrap();
    fs::write(&input, &data).unwrap();
    let mut file = fs::File::options().write(true).open(&input).unwrap();
    let mut put = |at: usize, byte: u8| {
        file.seek(SeekFrom::Start(at as u64)).unwrap();
        file.write_all(&[byte]).unwrap();
    };
    let audio = sample("audio-stereo.m4a");
    let inputs: &[&Path] = if name.starts_with("video") {
        &[&input, &audio]
    } else {
        &[&input]
    };
    // Editing in place and writing to NUL avoids creating thousands of files.
    let output = Path::new(r"\\.\NUL");
    remux(inputs, output, &CancellationToken::new()).unwrap();
    let headers = &data[..box_start(&data, b"mdat")];
    for (at, &byte) in headers.iter().enumerate() {
        put(at, byte ^ flip);
        // Either outcome is fine; the point is that it returns.
        let _ = remux(inputs, output, &CancellationToken::new());
        put(at, byte);
    }
    remux(inputs, output, &CancellationToken::new()).unwrap();
}

#[test]
fn corrupted_bytes_never_panic() {
    std::thread::scope(|scope| {
        for name in ["video-h264.mp4", "video-av1.mp4", "audio-stereo.m4a"] {
            for flip in [0x01, 0x80, 0xff] {
                scope.spawn(move || corrupt_every_header_byte(name, flip));
            }
        }
    });
}

#[test]
fn progressive_input_is_an_error() {
    let output = scratch("progressive").join("out.mp4");
    let result = merge(&["progressive.mp4"], &output);
    assert!(
        matches!(result, Err(MediaError::Unsupported(_))),
        "{result:?}"
    );
    assert!(!output.exists());
}

#[test]
fn wrong_input_count_is_an_error() {
    let output = scratch("count").join("out.mp4");
    let audio = "audio-stereo.m4a";
    for inputs in [&[][..], &["video-h264.mp4", audio, audio][..]] {
        let result = merge(inputs, &output);
        assert!(
            matches!(result, Err(MediaError::Unsupported(_))),
            "{result:?}"
        );
    }
    assert!(!output.exists());
}

#[test]
fn inputs_in_the_wrong_order_are_an_error() {
    let output = scratch("order").join("out.mp4");
    let result = merge(&["audio-stereo.m4a", "video-h264.mp4"], &output);
    assert!(
        matches!(result, Err(MediaError::Unsupported(_))),
        "{result:?}"
    );
    assert!(!output.exists());
}

#[test]
fn cancelled_remux_returns_cancelled_and_leaves_no_file() {
    let output = scratch("cancel-remux").join("out.m4a");
    let result = remux(&[&sample("audio-stereo.m4a")], &output, &cancelled());
    assert!(matches!(result, Err(MediaError::Cancelled)), "{result:?}");
    assert!(!output.exists());
}

/// Returns (seconds, channels) by walking the MPEG-1 Layer III frame headers.
fn mp3_shape(data: &[u8]) -> (f64, u8) {
    let (mut at, mut frames, mut rate, mut channels) = (0, 0u32, 0, 0);
    while at + 4 <= data.len() {
        assert_eq!(data[at], 0xff, "lost frame sync at {at}");
        assert_eq!(data[at + 1] & 0xfe, 0xfa, "not MPEG-1 Layer III");
        assert_eq!(data[at + 2] >> 4, 11, "not 192 kbps");
        rate = [44_100, 48_000, 32_000][usize::from((data[at + 2] >> 2) & 3)];
        channels = if data[at + 3] >> 6 == 3 { 1 } else { 2 };
        at += 144 * 192_000 / rate + usize::from((data[at + 2] >> 1) & 1);
        frames += 1;
    }
    (f64::from(frames) * 1152.0 / rate as f64, channels)
}

/// Length of a fragmented AAC file: every `trun` sample is one 1024-sample frame.
fn source_seconds(path: &Path) -> f64 {
    let data = fs::read(path).unwrap();
    let after = |name: &[u8]| -> Vec<usize> {
        (0..data.len() - 4)
            .filter(|&i| &data[i..i + 4] == name)
            .map(|i| i + 4)
            .collect()
    };
    let mdhd = after(b"mdhd")[0];
    let rate_at = mdhd + if data[mdhd] == 1 { 20 } else { 12 };
    let frames: u64 = after(b"trun")
        .into_iter()
        .map(|trun| progressive_mp4::number(&data, trun + 4, 4))
        .sum();
    (frames * 1024) as f64 / progressive_mp4::number(&data, rate_at, 4) as f64
}

#[test]
fn mp3_keeps_duration_and_channel_count() {
    let dir = scratch("mp3");
    let remuxed = dir.join("remuxed.m4a");
    merge(&["audio-stereo.m4a"], &remuxed).unwrap();
    let stereo = sample("audio-stereo.m4a");
    let mono = sample("audio-mono.m4a");
    let cases = [
        (stereo.clone(), source_seconds(&stereo), 2),
        (mono.clone(), source_seconds(&mono), 1),
        (remuxed, source_seconds(&stereo), 2),
    ];
    for (input, expected, channels) in cases {
        let output = dir.join("out.mp3");
        encode_mp3(&input, &output, &CancellationToken::new()).unwrap();
        let mp3 = fs::read(&output).unwrap();
        assert!(mp3[..200].windows(4).any(|w| w == b"Info"), "no length tag");
        let (seconds, got) = mp3_shape(&mp3);
        assert_eq!(got, channels, "{input:?}");
        assert!((seconds - expected).abs() < 0.15, "{seconds} vs {expected}");
    }
}

#[test]
fn cancelled_mp3_leaves_no_file() {
    let output = scratch("cancel-mp3").join("out.mp3");
    let result = encode_mp3(&sample("audio-stereo.m4a"), &output, &cancelled());
    assert!(matches!(result, Err(MediaError::Cancelled)), "{result:?}");
    assert!(!output.exists());
}

#[test]
fn mp3_from_video_only_file_is_an_error() {
    let output = scratch("mp3-video").join("out.mp3");
    let result = encode_mp3(
        &sample("video-h264.mp4"),
        &output,
        &CancellationToken::new(),
    );
    assert!(
        matches!(result, Err(MediaError::Unsupported(_))),
        "{result:?}"
    );
    assert!(!output.exists());
}

#[test]
fn webp_cover_becomes_jpeg() {
    let dir = scratch("cover");
    // A misleading extension proves the format comes from the content.
    let renamed = dir.join("cover.png");
    fs::copy(sample("cover.webp"), &renamed).unwrap();
    for input in [sample("cover.webp"), renamed] {
        let jpeg = cover_jpeg(&input).unwrap();
        assert_eq!(&jpeg[..3], [0xff, 0xd8, 0xff]);
        let decoded = image::load_from_memory(&jpeg).unwrap();
        assert_eq!(decoded.color(), image::ColorType::Rgb8);
        let source = image::ImageReader::open(sample("cover.webp")).unwrap();
        assert_eq!(
            (decoded.width(), decoded.height()),
            source.into_dimensions().unwrap()
        );
    }
}

#[test]
fn broken_cover_is_an_error() {
    let dir = scratch("broken-cover");
    let webp = fs::read(sample("cover.webp")).unwrap();
    for bytes in [&b"not an image"[..], &webp[..webp.len() / 2], &[]] {
        let path = dir.join("cover.webp");
        fs::write(&path, bytes).unwrap();
        assert!(cover_jpeg(&path).is_err());
    }
}
