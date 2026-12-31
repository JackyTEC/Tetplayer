//! Tetplayer. `main.rs` starts the desktop app; on Android this crate is
//! built as a library that the Java shell in `android/` loads.

mod analysis;
#[cfg(target_os = "android")]
mod android;
mod app;
mod covers;
#[cfg(not(target_os = "android"))]
mod desktop;
mod fonts;
mod i18n;
mod library;
mod media;
mod metadata;
mod mobile;
mod paths;
mod platform;
mod player;
mod plugins;
mod session;
mod settings;
mod theme;
mod ui;
mod ytdlp;

pub const APP_URL: &str = "https://github.com/JackyTEC/Tetplayer";

/// App icon, drawn in code so there is no image file to ship: a disc
/// with a play triangle whose centroid sits exactly on the disc's centre.
/// Each pixel is sampled 4x4 times for smooth edges.
#[cfg_attr(target_os = "android", allow(dead_code))]
fn icon() -> egui::IconData {
    const N: usize = 64;
    const SS: usize = 4;
    let c = N as f32 / 2.0;
    let radius = c - 0.5;
    // Triangle pointing right, centroid at (0, 0).
    let tri = [(-9.0f32, -15.0f32), (-9.0, 15.0), (18.0, 0.0)];
    let inside_tri = |x: f32, y: f32| {
        let s = |(ax, ay): (f32, f32), (bx, by): (f32, f32)| {
            (bx - ax) * (y - ay) - (by - ay) * (x - ax)
        };
        let (a, b, d) = (s(tri[0], tri[1]), s(tri[1], tri[2]), s(tri[2], tri[0]));
        (a >= 0.0 && b >= 0.0 && d >= 0.0) || (a <= 0.0 && b <= 0.0 && d <= 0.0)
    };
    let disc = (0xf0u8, 0x54u8, 0x5cu8);
    let mark = (0x14u8, 0x14u8, 0x15u8);
    let mut rgba = vec![0u8; N * N * 4];
    for py in 0..N {
        for px in 0..N {
            let (mut in_disc, mut in_mark) = (0u32, 0u32);
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = px as f32 + (sx as f32 + 0.5) / SS as f32 - c;
                    let y = py as f32 + (sy as f32 + 0.5) / SS as f32 - c;
                    if x * x + y * y <= radius * radius {
                        in_disc += 1;
                        if inside_tri(x, y) {
                            in_mark += 1;
                        }
                    }
                }
            }
            let i = (py * N + px) * 4;
            if in_disc == 0 {
                continue;
            }
            let t = in_mark as f32 / in_disc as f32;
            let blend = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
            rgba[i] = blend(disc.0, mark.0);
            rgba[i + 1] = blend(disc.1, mark.1);
            rgba[i + 2] = blend(disc.2, mark.2);
            rgba[i + 3] = (in_disc * 255 / (SS * SS) as u32) as u8;
        }
    }
    egui::IconData {
        rgba,
        width: N as u32,
        height: N as u32,
    }
}

#[cfg(not(target_os = "android"))]
pub use desktop::run;

#[cfg(test)]
mod tests {
    /// The play mark's centre of mass sits on the icon's centre.
    #[test]
    fn icon_mark_is_centred() {
        let icon = super::icon();
        let n = icon.width as usize;
        let (mut sx, mut sy, mut total) = (0f64, 0f64, 0f64);
        for y in 0..n {
            for x in 0..n {
                let i = (y * n + x) * 4;
                // Darkness of the pixel = how much of the triangle covers it.
                let w = (0xf0 as f64 - icon.rgba[i] as f64).max(0.0) * icon.rgba[i + 3] as f64;
                sx += (x as f64 + 0.5) * w;
                sy += (y as f64 + 0.5) * w;
                total += w;
            }
        }
        let c = n as f64 / 2.0;
        assert!((sx / total - c).abs() < 0.3, "x centroid {}", sx / total);
        assert!((sy / total - c).abs() < 0.3, "y centroid {}", sy / total);
        if let Ok(path) = std::env::var("TET_ICON_OUT") {
            image::RgbaImage::from_raw(icon.width, icon.height, icon.rgba)
                .unwrap()
                .save(path)
                .unwrap();
        }
    }
}
