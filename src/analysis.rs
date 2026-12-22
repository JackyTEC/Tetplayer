//! "Check audio": decodes a whole file once and measures what is actually in
//! it, as opposed to what its format claims.
//!
//! - **Frequency cutoff**: lossy encoders throw away high frequencies at
//!   well known points (about 16 kHz for 128 kbps MP3, 19.5-20 kHz for
//!   320 kbps). A FLAC with a 16 kHz wall was made from an MP3.
//! - **Peak / RMS / crest factor**: loudness and how squashed the master is.
//! - **Clipping**: samples stuck at full scale.
//! - **Padded bit depth**: a "24-bit" file whose samples all fit 16 bits.
//! - **Fake stereo**: both channels identical.

use rustfft::{num_complex::Complex32, FftPlanner};
use std::path::Path;

use crate::library::Analysis;
use crate::player::source::TrackSource;

const FFT_LEN: usize = 4096;
const MAX_FFTS: usize = 700;

pub fn analyse(path: &Path) -> Result<Analysis, String> {
    let mut src = TrackSource::open(path, 0.0).map_err(|e| e.0)?;
    let ch = src.channels().max(1) as usize;
    let sr = src.sample_rate().max(1) as f32;
    let total_frames = src
        .total()
        .map(|d| (d.as_secs_f64() * sr as f64) as usize)
        .unwrap_or(sr as usize * 300);
    let blocks = (total_frames / FFT_LEN).max(1);
    let stride = (blocks / MAX_FFTS).max(1);

    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(FFT_LEN);
    let window: Vec<f32> = (0..FFT_LEN)
        .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (FFT_LEN as f32 - 1.0)).cos())
        .collect();
    let mut power = vec![0f64; FFT_LEN / 2];
    let mut ffts = 0usize;

    let mut buf = vec![0f32; FFT_LEN * ch];
    let mut scratch = vec![Complex32::new(0.0, 0.0); FFT_LEN];
    let mut peak = 0f32;
    let mut sum_sq = 0f64;
    let mut count = 0u64;
    let mut clipped = 0u64;
    let mut padded = true;
    let mut identical = ch == 2;
    let mut block_index = 0usize;

    loop {
        let n = src.read_block(&mut buf);
        if n == 0 {
            break;
        }
        let frames = n / ch;
        for s in &buf[..n] {
            let a = s.abs();
            peak = peak.max(a);
            sum_sq += (*s as f64) * (*s as f64);
            if a >= 0.9999 {
                clipped += 1;
            }
            if padded {
                let v = *s * 32768.0;
                if (v - v.round()).abs() > 1e-3 {
                    padded = false;
                }
            }
        }
        count += n as u64;
        if identical {
            for f in 0..frames {
                if (buf[f * 2] - buf[f * 2 + 1]).abs() > 1e-5 {
                    identical = false;
                    break;
                }
            }
        }
        if frames == FFT_LEN && block_index.is_multiple_of(stride) {
            for f in 0..FFT_LEN {
                let mut m = 0f32;
                for c in 0..ch {
                    m += buf[f * ch + c];
                }
                scratch[f] = Complex32::new(m / ch as f32 * window[f], 0.0);
            }
            fft.process(&mut scratch);
            for (p, c) in power.iter_mut().zip(scratch.iter()) {
                *p += c.norm_sqr() as f64;
            }
            ffts += 1;
        }
        block_index += 1;
    }

    if count == 0 {
        return Err("no audio decoded".into());
    }

    let cutoff_hz = if ffts > 0 {
        find_cutoff(&power, ffts, sr)
    } else {
        0.0
    };
    let peak_dbfs = 20.0 * peak.max(1e-9).log10();
    let rms = (sum_sq / count as f64).sqrt() as f32;
    let rms_dbfs = 20.0 * rms.max(1e-9).log10();

    Ok(Analysis {
        cutoff_hz,
        peak_dbfs,
        rms_dbfs,
        crest_db: peak_dbfs - rms_dbfs,
        clipped,
        padded_16bit: padded,
        fake_stereo: identical,
        analysed_at: crate::library::now(),
    })
}

fn find_cutoff(power: &[f64], ffts: usize, sr: f32) -> f32 {
    let bin_hz = sr / FFT_LEN as f32;
    let db: Vec<f32> = power
        .iter()
        .map(|p| 10.0 * ((p / ffts as f64).max(1e-20)).log10() as f32)
        .collect();
    // Smooth over ~100 Hz to steady the curve.
    let half = ((100.0 / bin_hz) as usize).max(1);
    let smooth: Vec<f32> = (0..db.len())
        .map(|i| {
            let a = i.saturating_sub(half);
            let b = (i + half).min(db.len() - 1);
            db[a..=b].iter().sum::<f32>() / (b - a + 1) as f32
        })
        .collect();
    let bin = |hz: f32| ((hz / bin_hz) as usize).min(smooth.len() - 1);
    let mean = |a: usize, b: usize| {
        smooth[a..b.max(a + 1)].iter().sum::<f32>() / (b.max(a + 1) - a) as f32
    };

    // Look for a cliff: a drop of more than 20 dB within half a kilohertz.
    let lo = bin(11_000.0);
    let hi = bin(sr / 2.0 - 700.0);
    let w_before = bin(300.0).max(1);
    let w_after = bin(500.0).max(1);
    let gap = bin(200.0).max(1);
    let mut best = (0f32, 0usize);
    let mut i = lo.max(w_before);
    while i + gap + w_after < hi {
        let drop = mean(i - w_before, i) - mean(i + gap, i + gap + w_after);
        if drop > best.0 {
            best = (drop, i);
        }
        i += 1;
    }
    if best.0 > 20.0 {
        return best.1 as f32 * bin_hz;
    }
    // No cliff: report the highest frequency still well above the floor.
    let reference = mean(bin(2_000.0), bin(8_000.0));
    for i in (bin(1_000.0)..smooth.len()).rev() {
        if smooth[i] > reference - 65.0 {
            return i as f32 * bin_hz;
        }
    }
    sr / 2.0
}
