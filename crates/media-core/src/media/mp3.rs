//! AAC in an MP4 container to a constant bitrate MP3.

use std::{
    fmt::Debug,
    fs::File,
    io::{self, BufWriter, Seek, SeekFrom, Write},
    path::Path,
};

use mp3lame_encoder::{Bitrate, Builder, Encoder, FlushNoGap, InterleavedPcm, MonoPcm, Quality};
use symphonia::core::{
    audio::GenericAudioBufferRef,
    codecs::audio::{AudioDecoder, AudioDecoderOptions},
    errors::Error,
    formats::{FormatOptions, FormatReader, TrackType, probe::Hint},
    io::MediaSourceStream,
    meta::MetadataOptions,
};
use tokio_util::sync::CancellationToken;

use super::{MediaError, check_cancel, unsupported, write_output};

/// The most LAME can emit when flushing.
const FLUSH_SIZE: usize = 7200;

struct Input {
    reader: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
}

/// The encoder is created from the first decoded buffer, which is what knows the real layout.
struct Mp3Writer<W> {
    out: W,
    encoder: Option<Encoder>,
    pcm: Vec<i16>,
    encoded: Vec<u8>,
}

/// Encodes the audio track of `audio_path` at 192 kbps, keeping mono or stereo.
pub fn encode_mp3(
    audio_path: &Path,
    output: &Path,
    cancel: &CancellationToken,
) -> Result<(), MediaError> {
    check_cancel(cancel)?;
    let input = open(audio_path)?;
    write_output(output, |file| {
        transcode(input, BufWriter::new(file), cancel)
    })
}

fn media_error(error: Error) -> MediaError {
    match error {
        Error::IoError(error) => error.into(),
        other => unsupported(other.to_string()),
    }
}

fn lame_error(error: impl Debug) -> MediaError {
    MediaError::Io(io::Error::other(format!("MP3 encoder: {error:?}")))
}

fn open(path: &Path) -> Result<Input, MediaError> {
    let stream = MediaSourceStream::new(Box::new(File::open(path)?), Default::default());
    let reader = symphonia::default::get_probe()
        .probe(
            &Hint::new(),
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(media_error)?;
    let track = reader
        .default_track(TrackType::Audio)
        .ok_or_else(|| unsupported("no audio track"))?;
    let parameters = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| unsupported("no audio codec parameters"))?;
    let decoder = symphonia::default::get_codecs()
        .make_audio_decoder(parameters, &AudioDecoderOptions::default())
        .map_err(media_error)?;
    let track_id = track.id;
    Ok(Input {
        reader,
        decoder,
        track_id,
    })
}

fn transcode(
    mut input: Input,
    out: impl Write + Seek,
    cancel: &CancellationToken,
) -> Result<(), MediaError> {
    let mut writer = Mp3Writer {
        out,
        encoder: None,
        pcm: Vec::new(),
        encoded: Vec::new(),
    };
    while let Some(packet) = input.reader.next_packet().map_err(media_error)? {
        check_cancel(cancel)?;
        if packet.track_id != input.track_id {
            continue;
        }
        match input.decoder.decode(&packet) {
            Ok(buffer) => writer.write(&buffer)?,
            Err(Error::DecodeError(_)) => continue,
            Err(error) => return Err(media_error(error)),
        }
    }
    writer.finish()
}

fn build_encoder(channels: u8, sample_rate: u32) -> Result<Encoder, MediaError> {
    let mut builder = Builder::new().ok_or_else(|| lame_error("initialisation failed"))?;
    builder.set_num_channels(channels).map_err(lame_error)?;
    builder.set_sample_rate(sample_rate).map_err(lame_error)?;
    builder.set_brate(Bitrate::Kbps192).map_err(lame_error)?;
    builder.set_quality(Quality::Good).map_err(lame_error)?;
    builder.build().map_err(lame_error)
}

impl<W: Write + Seek> Mp3Writer<W> {
    fn write(&mut self, buffer: &GenericAudioBufferRef<'_>) -> Result<(), MediaError> {
        let channels = buffer.spec().channels().count();
        let rate = buffer.spec().rate();
        if !(1..=2).contains(&channels) {
            return Err(unsupported("only mono and stereo audio can become MP3"));
        }
        let channels = channels as u8;
        let encoder = match &mut self.encoder {
            Some(encoder) => encoder,
            empty => empty.insert(build_encoder(channels, rate)?),
        };
        if encoder.num_channels() != channels || encoder.sample_rate() != rate {
            return Err(unsupported("audio layout changes mid-stream"));
        }
        buffer.copy_to_vec_interleaved(&mut self.pcm);
        self.encoded.clear();
        let needed = mp3lame_encoder::max_required_buffer_size(self.pcm.len());
        self.encoded.reserve(needed);
        let pcm = self.pcm.as_slice();
        let result = if channels == 1 {
            encoder.encode_to_vec(MonoPcm(pcm), &mut self.encoded)
        } else {
            encoder.encode_to_vec(InterleavedPcm(pcm), &mut self.encoded)
        };
        result.map_err(lame_error)?;
        self.out.write_all(&self.encoded)?;
        Ok(())
    }

    fn finish(mut self) -> Result<(), MediaError> {
        let mut encoder = self
            .encoder
            .ok_or_else(|| unsupported("no audio could be decoded"))?;
        self.encoded.clear();
        self.encoded.reserve(FLUSH_SIZE);
        encoder
            .flush_to_vec::<FlushNoGap>(&mut self.encoded)
            .map_err(lame_error)?;
        self.out.write_all(&self.encoded)?;

        // LAME reserves an empty first frame for this tag, which tells players the exact length.
        self.encoded.clear();
        self.encoded.reserve(encoder.lame_tag_size());
        if encoder.lame_tag_encode_to_vec(&mut self.encoded).is_some() {
            self.out.seek(SeekFrom::Start(0))?;
            self.out.write_all(&self.encoded)?;
        }
        self.out.flush()?;
        Ok(())
    }
}
