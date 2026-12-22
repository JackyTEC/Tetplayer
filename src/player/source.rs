//! Turns a file into a stream of interleaved `f32` samples.
//!
//! Symphonia handles demuxing for every container and decoding for most
//! codecs. Opus is decoded with the pure-Rust `opus-decoder` crate because
//! symphonia 0.5 has no Opus decoder, and YouTube downloads are usually Opus.

use std::fs::File;
use std::path::Path;
use std::time::Duration;

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{
    Decoder as SymDecoder, DecoderOptions, CODEC_TYPE_NULL, CODEC_TYPE_OPUS,
};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

enum Decoder {
    Symphonia(Box<dyn SymDecoder>),
    Opus {
        dec: Box<opus_decoder::OpusDecoder>,
        pre_skip: usize,
        out: Vec<f32>,
    },
}

pub struct TrackSource {
    format: Box<dyn FormatReader>,
    decoder: Decoder,
    track_id: u32,
    sample_buf: Option<SampleBuffer<f32>>,
    buf: Vec<f32>,
    pos: usize,
    channels: u16,
    sample_rate: u32,
    total: Option<Duration>,
    gain: f32,
    /// Samples (all channels) to drop after a seek or at the start.
    skip: usize,
}

#[derive(Debug)]
pub struct OpenError(pub String);

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl TrackSource {
    pub fn open(path: &Path, gain_db: f32) -> Result<Self, OpenError> {
        let file = File::open(path).map_err(|e| OpenError(e.to_string()))?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions {
                    enable_gapless: true,
                    ..Default::default()
                },
                &MetadataOptions::default(),
            )
            .map_err(|e| OpenError(format!("unsupported file: {e}")))?;
        let format = probed.format;
        let track = format
            .tracks()
            .iter()
            .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
            .ok_or_else(|| OpenError("no audio track".into()))?;
        let params = track.codec_params.clone();
        let track_id = track.id;

        let (decoder, channels, sample_rate, skip) = if params.codec == CODEC_TYPE_OPUS {
            let head = params.extra_data.as_deref().unwrap_or(&[]);
            let channels = head
                .get(9)
                .copied()
                .map(|c| c as usize)
                .or_else(|| params.channels.map(|c| c.count()))
                .unwrap_or(2);
            if channels == 0 || channels > 2 {
                return Err(OpenError("surround Opus is not supported yet".into()));
            }
            let pre_skip = if head.len() >= 12 {
                u16::from_le_bytes([head[10], head[11]]) as usize
            } else {
                0
            };
            let dec = opus_decoder::OpusDecoder::new(48_000, channels)
                .map_err(|e| OpenError(format!("{e:?}")))?;
            (
                Decoder::Opus {
                    dec: Box::new(dec),
                    pre_skip,
                    out: vec![0.0; 5760 * channels],
                },
                channels as u16,
                48_000,
                pre_skip * channels,
            )
        } else {
            let dec = symphonia::default::get_codecs()
                .make(&params, &DecoderOptions::default())
                .map_err(|e| OpenError(format!("unsupported codec: {e}")))?;
            let channels = params.channels.map(|c| c.count() as u16).unwrap_or(2);
            let sample_rate = params.sample_rate.unwrap_or(44_100);
            (Decoder::Symphonia(dec), channels, sample_rate, 0)
        };

        let total = match (params.n_frames, params.time_base) {
            (Some(n), Some(tb)) => {
                let t = tb.calc_time(n);
                Some(Duration::from_secs_f64(t.seconds as f64 + t.frac))
            }
            (Some(n), None) => Some(Duration::from_secs_f64(n as f64 / sample_rate as f64)),
            _ => None,
        };

        let mut src = Self {
            format,
            decoder,
            track_id,
            sample_buf: None,
            buf: Vec::new(),
            pos: 0,
            channels,
            sample_rate,
            total,
            gain: 10f32.powf(gain_db / 20.0),
            skip,
        };
        // Decode the first packet now so channels, sample rate and frame
        // length are known before rodio asks for them.
        src.refill();
        Ok(src)
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn total(&self) -> Option<Duration> {
        self.total
    }

    /// Decodes the next packet into `buf`. Returns false at end of stream.
    fn refill(&mut self) -> bool {
        loop {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(SymError::IoError(_)) | Err(SymError::ResetRequired) => return false,
                Err(e) => {
                    log::debug!("packet error: {e}");
                    return false;
                }
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            self.buf.clear();
            self.pos = 0;
            match &mut self.decoder {
                Decoder::Symphonia(dec) => match dec.decode(&packet) {
                    Ok(decoded) => {
                        let spec = *decoded.spec();
                        let frames = decoded.capacity() as u64;
                        let sb = match &mut self.sample_buf {
                            Some(sb)
                                if sb.capacity() >= frames as usize * spec.channels.count() =>
                            {
                                sb
                            }
                            _ => {
                                self.sample_buf = Some(SampleBuffer::new(frames, spec));
                                self.sample_buf.as_mut().unwrap()
                            }
                        };
                        sb.copy_interleaved_ref(decoded);
                        self.buf.extend_from_slice(sb.samples());
                        let ch = spec.channels.count() as u16;
                        if ch != self.channels && ch > 0 {
                            self.channels = ch;
                        }
                        if spec.rate != self.sample_rate && spec.rate > 0 {
                            self.sample_rate = spec.rate;
                        }
                    }
                    Err(SymError::DecodeError(e)) => {
                        log::debug!("decode error (skipping packet): {e}");
                        continue;
                    }
                    Err(_) => return false,
                },
                Decoder::Opus { dec, out, .. } => {
                    match dec.decode_float(&packet.data, out, false) {
                        Ok(n) => {
                            let len = n * self.channels as usize;
                            self.buf.extend_from_slice(&out[..len.min(out.len())]);
                        }
                        Err(e) => {
                            log::debug!("opus decode error (skipping packet): {e:?}");
                            continue;
                        }
                    }
                }
            }
            if self.skip > 0 {
                let drop = self.skip.min(self.buf.len());
                self.pos = drop;
                self.skip -= drop;
            }
            if self.pos < self.buf.len() {
                return true;
            }
        }
    }

    pub fn seek(&mut self, to: Duration) -> Result<(), String> {
        let seeked = self
            .format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time: Time::from(to.as_secs_f64()),
                    track_id: Some(self.track_id),
                },
            )
            .map_err(|e| e.to_string())?;
        match &mut self.decoder {
            Decoder::Symphonia(d) => d.reset(),
            Decoder::Opus { dec, pre_skip, .. } => {
                dec.reset();
                // Opus timestamps include the pre-skip.
                let _ = pre_skip;
            }
        }
        self.buf.clear();
        self.pos = 0;
        // Drop the samples between where the demuxer landed and where we asked.
        let extra_frames = seeked.required_ts.saturating_sub(seeked.actual_ts);
        self.skip = (extra_frames as usize).saturating_mul(self.channels as usize);
        self.refill();
        Ok(())
    }

    /// Next interleaved sample without gain.
    ///
    /// The buffer is refilled as soon as it runs out, never lazily: rodio's
    /// resampler asks `current_frame_len` between samples, and an empty
    /// buffer there would read as the end of the song.
    pub fn next_raw(&mut self) -> Option<f32> {
        if self.pos >= self.buf.len() && !self.refill() {
            return None;
        }
        let s = self.buf[self.pos];
        self.pos += 1;
        if self.pos >= self.buf.len() {
            self.refill();
        }
        Some(s)
    }

    /// Fills `out` with up to `out.len()` samples; returns how many.
    pub fn read_block(&mut self, out: &mut [f32]) -> usize {
        let mut n = 0;
        while n < out.len() {
            if self.pos >= self.buf.len() && !self.refill() {
                break;
            }
            let take = (self.buf.len() - self.pos).min(out.len() - n);
            out[n..n + take].copy_from_slice(&self.buf[self.pos..self.pos + take]);
            self.pos += take;
            n += take;
        }
        n
    }
}

impl Iterator for TrackSource {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<f32> {
        self.next_raw().map(|s| s * self.gain)
    }
}

impl rodio::Source for TrackSource {
    fn current_frame_len(&self) -> Option<usize> {
        // rodio re-reads channels and sample rate after this many samples.
        // Always a whole number of frames; zero only at the very end.
        Some(self.buf.len().saturating_sub(self.pos))
    }

    fn channels(&self) -> u16 {
        self.channels
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.total
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        self.seek(pos)
            .map_err(|e| rodio::source::SeekError::Other(Box::new(std::io::Error::other(e))))
    }
}

/// Header-only probe used during import.
pub struct ProbeInfo {
    pub codec: String,
    pub lossless: bool,
    pub sample_rate: Option<u32>,
    pub channels: Option<u8>,
    pub bit_depth: Option<u8>,
    pub duration_ms: Option<u64>,
}

pub fn probe(path: &Path) -> Option<ProbeInfo> {
    let file = File::open(path).ok()?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions {
                limit_visual_bytes: symphonia::core::meta::Limit::Maximum(0),
                ..Default::default()
            },
        )
        .ok()?;
    let track = probed
        .format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)?;
    let p = &track.codec_params;
    let short = if p.codec == CODEC_TYPE_OPUS {
        "opus".to_string()
    } else {
        symphonia::default::get_codecs()
            .get_codec(p.codec)
            .map(|d| d.short_name.to_string())
            .unwrap_or_default()
    };
    let (codec, lossless) = codec_display(&short);
    let sample_rate = if p.codec == CODEC_TYPE_OPUS {
        Some(48_000)
    } else {
        p.sample_rate
    };
    let duration_ms = match (p.n_frames, p.time_base) {
        (Some(n), Some(tb)) => {
            let t = tb.calc_time(n);
            Some(((t.seconds as f64 + t.frac) * 1000.0) as u64)
        }
        (Some(n), None) => sample_rate.map(|sr| n * 1000 / sr as u64),
        _ => None,
    };
    let channels = if p.codec == CODEC_TYPE_OPUS {
        p.extra_data
            .as_deref()
            .and_then(|h| h.get(9).copied())
            .or(p.channels.map(|c| c.count() as u8))
    } else {
        p.channels.map(|c| c.count() as u8)
    };
    Some(ProbeInfo {
        codec,
        lossless,
        sample_rate,
        channels,
        bit_depth: if lossless {
            p.bits_per_sample.map(|b| b as u8)
        } else {
            None
        },
        duration_ms,
    })
}

/// Maps symphonia's short codec names to display names.
pub fn codec_display(short: &str) -> (String, bool) {
    let s = short.to_lowercase();
    match s.as_str() {
        "mp3" => ("MP3".into(), false),
        "mp2" => ("MP2".into(), false),
        "mp1" => ("MP1".into(), false),
        "aac" => ("AAC".into(), false),
        "vorbis" => ("Vorbis".into(), false),
        "opus" => ("Opus".into(), false),
        "flac" => ("FLAC".into(), true),
        "alac" => ("ALAC".into(), true),
        "wavpack" => ("WavPack".into(), true),
        "ape" => ("Monkey's Audio".into(), true),
        _ if s.starts_with("pcm") => ("PCM".into(), true),
        _ if s.starts_with("adpcm") => ("ADPCM".into(), false),
        "" => (String::new(), false),
        _ => (short.to_uppercase(), false),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn resampled_length() {
        let Ok(path) = std::env::var("SLOP_TEST_AUDIO") else {
            return;
        };
        let src = super::TrackSource::open(std::path::Path::new(&path), 0.0).unwrap();
        let (ch, sr) = (src.channels(), src.sample_rate());
        let total = src.total();
        let n = rodio::source::UniformSourceIterator::<_, f32>::new(src, 2, 48_000).count();
        eprintln!(
            "{path}: {ch} ch {sr} Hz, total {total:?}, resampled frames {} = {:.2}s",
            n / 2,
            n as f64 / 2.0 / 48_000.0
        );
    }
}
