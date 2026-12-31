//! Opus decoding with `unsafe-libopus`, the reference decoder translated to
//! Rust. This is the only place that calls it.

use unsafe_libopus::{opus_decode_float, opus_decoder_create, opus_decoder_destroy, OpusDecoder};

/// Everything is decoded at this rate, whatever the file was made from.
pub const RATE: u32 = 48_000;
/// The longest packet, 120 ms, in frames.
pub const MAX_FRAMES: usize = 5760;

pub struct Decoder {
    state: *mut OpusDecoder,
    channels: usize,
}

// SAFETY: the state is plain memory owned by this value alone.
unsafe impl Send for Decoder {}

impl Decoder {
    /// For one or two channels.
    pub fn new(channels: usize) -> Result<Self, String> {
        let mut error = 0;
        // SAFETY: other rates and channel counts are refused with an error.
        let state = unsafe { opus_decoder_create(RATE as i32, channels as i32, &mut error) };
        if state.is_null() || error != 0 {
            return Err(format!("no Opus decoder (error {error})"));
        }
        Ok(Self { state, channels })
    }

    /// Forgets what came before, for after a jump within the song.
    pub fn reset(&mut self) {
        if let Ok(new) = Self::new(self.channels) {
            *self = new;
        }
    }

    /// Decodes a packet into `out` and returns how many frames it held.
    pub fn decode(&mut self, packet: &[u8], out: &mut [f32]) -> Result<usize, i32> {
        if packet.is_empty() {
            return Err(0); // To the decoder this means a lost packet.
        }
        let room = out.len() / self.channels;
        // SAFETY: the pointers are valid for the lengths that go with them.
        let n = unsafe {
            opus_decode_float(
                self.state,
                packet.as_ptr(),
                packet.len() as i32,
                out.as_mut_ptr(),
                room as i32,
                0,
            )
        };
        usize::try_from(n).map_err(|_| n)
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: created in `new` and not used again.
        unsafe { opus_decoder_destroy(self.state) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unsafe_libopus::{
        opus_encode_float, opus_encoder_create, opus_encoder_destroy, OPUS_APPLICATION_AUDIO,
    };

    #[test]
    fn decodes_what_was_encoded() {
        const FRAME: usize = 960;
        let tone = |i: usize| (i as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.5;
        let mut dec = Decoder::new(2).unwrap();
        let mut out = vec![0.0; MAX_FRAMES * 2];
        let mut heard = Vec::new();
        unsafe {
            let enc = opus_encoder_create(RATE as i32, 2, OPUS_APPLICATION_AUDIO, &mut 0);
            for f in 0..20 {
                let pcm: Vec<f32> = (0..FRAME * 2).map(|i| tone(f * FRAME + i / 2)).collect();
                let mut packet = [0u8; 4000];
                let n =
                    opus_encode_float(enc, pcm.as_ptr(), FRAME as i32, packet.as_mut_ptr(), 4000);
                assert_eq!(dec.decode(&packet[..n as usize], &mut out), Ok(FRAME));
                heard.extend_from_slice(&out[..FRAME * 2]);
            }
            opus_encoder_destroy(enc);
        }
        // The same loudness, once the first frames have settled.
        let late = &heard[FRAME * 10..];
        let rms = (late.iter().map(|s| s * s).sum::<f32>() / late.len() as f32).sqrt();
        assert!((rms - 0.5 / 2f32.sqrt()).abs() < 0.02, "{rms}");

        assert!(dec.decode(&[], &mut out).is_err());
        dec.reset();
        assert!(dec.decode(&[0xff, 0xff, 0x00], &mut out).is_err());
    }
}
