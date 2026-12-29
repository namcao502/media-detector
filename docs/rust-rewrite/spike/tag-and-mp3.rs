use std::error::Error;
type R<T> = Result<T, Box<dyn Error>>;
fn tag(path: &str, thumb: &str) -> R<()> {
    use lofty::{config::WriteOptions, picture::{MimeType, Picture, PictureType}, prelude::*, probe::Probe, tag::Tag};
    let mut jpg = vec![];
    image::open(thumb)?.to_rgb8().write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 90))?;
    let mut f = Probe::open(path)?.guess_file_type()?.read()?;
    let kind = f.primary_tag_type();
    if f.primary_tag().is_none() { f.insert_tag(Tag::new(kind)); }
    let t = f.primary_tag_mut().ok_or("no tag")?;
    t.set_title("Bài hát thử".into()); t.set_artist("Nghệ sĩ".into());
    println!("  existing: {:?}", t.pictures().iter().map(|p| p.pic_type()).collect::<Vec<_>>());
    while !t.pictures().is_empty() { t.remove_picture(0); }
    t.push_picture(Picture::unchecked(jpg).pic_type(PictureType::CoverFront).mime_type(MimeType::Jpeg).build());
    f.save_to_path(path, WriteOptions::default())?;
    Ok(())
}
fn mp3(src: &str, dst: &str) -> R<()> {
    use mp3lame_encoder::{Bitrate, Builder, FlushNoGap, InterleavedPcm, MonoPcm, Quality};
    use symphonia::core::{codecs::audio::AudioDecoderOptions, formats::{probe::Hint, FormatOptions, TrackType}, io::MediaSourceStream, meta::MetadataOptions};
    let mss = MediaSourceStream::new(Box::new(std::fs::File::open(src)?), Default::default());
    let mut f = symphonia::default::get_probe().probe(&Hint::new(), mss, FormatOptions::default(), MetadataOptions::default())?;
    let track = f.default_track(TrackType::Audio).ok_or("no audio")?; let id = track.id;
    let mut d = symphonia::default::get_codecs().make_audio_decoder(track.codec_params.as_ref().ok_or("params")?.audio().ok_or("audio")?, &AudioDecoderOptions::default())?;
    let (mut enc, mut out, mut pcm, mut ch) = (None, Vec::new(), Vec::<i16>::new(), 2);
    while let Some(p) = f.next_packet()? {
        if p.track_id != id { continue; }
        let b = d.decode(&p)?;
        if enc.is_none() {
            ch = b.spec().channels().count();
            let mut n = Builder::new().ok_or("lame")?;
            n.set_num_channels(ch as u8).map_err(|e| format!("{e:?}"))?; n.set_sample_rate(b.spec().rate()).map_err(|e| format!("{e:?}"))?;
            n.set_brate(Bitrate::Kbps192).map_err(|e| format!("{e:?}"))?; n.set_quality(Quality::Good).map_err(|e| format!("{e:?}"))?;
            enc = Some(n.build().map_err(|e| format!("{e:?}"))?);
        }
        b.copy_to_vec_interleaved(&mut pcm);
        out.reserve(mp3lame_encoder::max_required_buffer_size(pcm.len()));
        let e = enc.as_mut().unwrap();
        if ch == 1 { e.encode_to_vec(MonoPcm(&pcm[..]), &mut out) } else { e.encode_to_vec(InterleavedPcm(&pcm[..]), &mut out) }.map_err(|e| format!("{e:?}"))?;
    }
    out.reserve(7200); enc.ok_or("empty")?.flush_to_vec::<FlushNoGap>(&mut out).map_err(|e| format!("{e:?}"))?;
    std::fs::write(dst, out)?; Ok(())
}
fn main() -> R<()> {
    let a: Vec<String> = std::env::args().collect(); let t = std::time::Instant::now();
    if a[1] == "mp3" { mp3(&a[2], &a[3])? } else { tag(&a[2], &a[3])? }
    println!("{} {} ok {:?}", a[1], a[2], t.elapsed()); Ok(())
}
