//! Sound quality tiers.
//!
//! Tiers are worked out from the file's declared format. The optional audio
//! check (`analysis.rs`) can then flag files whose content does not match
//! their label, such as a FLAC made from an MP3.
//!
//! | Tier               | Rule |
//! |--------------------|------|
//! | Hi-Res Lossless    | lossless and more than 16-bit or above 48 kHz |
//! | Lossless           | lossless, 16-bit, 44.1 or 48 kHz |
//! | High               | lossy at or above ~256 kbps MP3 equivalent |
//! | Standard           | lossy, ~160 to 255 kbps MP3 equivalent |
//! | Low                | lossy below ~160 kbps MP3 equivalent |
//! | Unknown            | not enough information |
//!
//! "MP3 equivalent" scales bitrates for newer codecs: Opus at 160 kbps and
//! AAC at 192 kbps are generally held to be as good as MP3 at 256 kbps.

use crate::library::Track;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    Unknown,
    Low,
    Standard,
    High,
    Lossless,
    HiRes,
}

impl Tier {
    /// Locale key suffix: `quality.tier.<id>` and `quality.tier_about.<id>`.
    pub fn id(self) -> &'static str {
        match self {
            Tier::HiRes => "hires",
            Tier::Lossless => "lossless",
            Tier::High => "high",
            Tier::Standard => "standard",
            Tier::Low => "low",
            Tier::Unknown => "unknown",
        }
    }

    pub fn label(self) -> String {
        crate::i18n::t(&format!("quality.tier.{}", self.id()))
    }

    pub fn about(self) -> String {
        crate::i18n::t(&format!("quality.tier_about.{}", self.id()))
    }
}

/// How much better than MP3 a codec is at the same bitrate (rough, widely
/// quoted listening-test figures).
fn efficiency(codec: &str) -> f32 {
    match codec.to_lowercase().as_str() {
        "opus" => 1.6,
        "aac" | "vorbis" => 1.33,
        _ => 1.0,
    }
}

pub fn mp3_equivalent_kbps(t: &Track) -> Option<f32> {
    t.bitrate_kbps.map(|b| b as f32 * efficiency(&t.codec))
}

pub fn tier(t: &Track) -> Tier {
    if t.lossless {
        let deep = t.bit_depth.map(|b| b > 16).unwrap_or(false);
        let fast = t.sample_rate.map(|r| r > 48_000).unwrap_or(false);
        return if deep || fast {
            Tier::HiRes
        } else {
            Tier::Lossless
        };
    }
    match mp3_equivalent_kbps(t) {
        Some(k) if k >= 250.0 => Tier::High,
        Some(k) if k >= 155.0 => Tier::Standard,
        Some(_) => Tier::Low,
        None => Tier::Unknown,
    }
}

/// Rough bitrate a lossy file with this frequency cutoff was made at.
/// Encoders low-pass at well known points, so the cutoff gives the source
/// away even after re-encoding.
pub fn cutoff_meaning(cutoff_hz: f32) -> &'static str {
    match cutoff_hz {
        c if c >= 20_500.0 => "full",
        c if c >= 19_500.0 => "320",
        c if c >= 18_500.0 => "256",
        c if c >= 17_500.0 => "192",
        c if c >= 15_500.0 => "128",
        _ => "low",
    }
}

/// Warnings worth showing on the stats page. Each is a locale key under
/// `quality.flag.`.
pub fn flags(t: &Track) -> Vec<&'static str> {
    let mut out = Vec::new();
    let Some(a) = &t.analysis else { return out };
    let nyquist = t.sample_rate.unwrap_or(44_100) as f32 / 2.0;
    let full_band = a.cutoff_hz >= 19_500.0 || a.cutoff_hz >= nyquist * 0.92;
    if t.lossless && !full_band {
        out.push("lossy_source");
    }
    if !t.lossless {
        if let Some(k) = t.bitrate_kbps {
            // A 320 kbps MP3 should reach ~19.5 kHz or more; 16 kHz means it
            // was made from something worse.
            if k >= 256 && a.cutoff_hz < 17_000.0 && efficiency(&t.codec) <= 1.0 {
                out.push("upconverted");
            }
        }
    }
    if a.padded_16bit && t.bit_depth.map(|b| b > 16).unwrap_or(false) {
        out.push("padded");
    }
    if a.fake_stereo {
        out.push("mono");
    }
    if a.clipped > 100 {
        out.push("clipping");
    }
    if a.crest_db > 0.0 && a.crest_db < 8.0 {
        out.push("loud");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(
        lossless: bool,
        codec: &str,
        kbps: Option<u32>,
        depth: Option<u8>,
        rate: Option<u32>,
    ) -> Track {
        Track {
            lossless,
            codec: codec.into(),
            bitrate_kbps: kbps,
            bit_depth: depth,
            sample_rate: rate,
            ..Default::default()
        }
    }

    #[test]
    fn tiers() {
        assert_eq!(
            tier(&track(true, "FLAC", Some(900), Some(16), Some(44_100))),
            Tier::Lossless
        );
        assert_eq!(
            tier(&track(true, "FLAC", Some(2500), Some(24), Some(96_000))),
            Tier::HiRes
        );
        assert_eq!(
            tier(&track(false, "MP3", Some(320), None, Some(44_100))),
            Tier::High
        );
        assert_eq!(
            tier(&track(false, "Opus", Some(160), None, Some(48_000))),
            Tier::High
        );
        assert_eq!(
            tier(&track(false, "Opus", Some(128), None, Some(48_000))),
            Tier::Standard
        );
        assert_eq!(
            tier(&track(false, "AAC", Some(128), None, Some(44_100))),
            Tier::Standard
        );
        assert_eq!(
            tier(&track(false, "MP3", Some(128), None, Some(44_100))),
            Tier::Low
        );
        assert_eq!(tier(&track(false, "MP3", None, None, None)), Tier::Unknown);
    }
}
