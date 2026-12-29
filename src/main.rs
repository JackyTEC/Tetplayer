// No console window on Windows release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod analysis;
mod app;
mod covers;
mod fonts;
mod i18n;
mod library;
mod media;
mod metadata;
mod paths;
mod player;
mod plugins;
mod settings;
mod theme;
mod ui;
mod ytdlp;

pub const APP_URL: &str = "https://github.com/JackyTEC/Tetplayer";

/// Window icon, drawn in code so there is no image file to ship: a disc
/// with a play triangle whose centroid sits exactly on the disc's centre.
/// Each pixel is sampled 4x4 times for smooth edges.
fn icon() -> eframe::egui::IconData {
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
    eframe::egui::IconData {
        rgba,
        width: N as u32,
        height: N as u32,
    }
}

/// `tetplayer --inspect FILE...` prints what the app reads from each file,
/// plus the audio check, without opening a window. Handy when working on
/// metadata or analysis code.
fn inspect(files: &[String]) {
    for f in files {
        let path = std::path::Path::new(f);
        let r = metadata::read(path);
        let t = &r.track;
        println!("== {}", path.display());
        for field in library::track::EDITABLE_FIELDS {
            let v = t.get_field(field);
            if !v.is_empty() {
                println!(
                    "  {field:16} {v}   [{}]",
                    t.origins.get(*field).map(String::as_str).unwrap_or("-")
                );
            }
        }
        println!(
            "  {:16} {} / {} lossless={} {:?} kbps {:?} Hz {:?}-bit {:?} ch",
            "format",
            t.container,
            t.codec,
            t.lossless,
            t.bitrate_kbps,
            t.sample_rate,
            t.bit_depth,
            t.channels
        );
        println!(
            "  {:16} {} ms, tags: {}",
            "length", t.duration_ms, t.tag_formats
        );
        println!("  {:16} {} {}", "source", t.source_kind, t.source_url);
        println!(
            "  {:16} {}",
            "cover",
            r.cover
                .as_ref()
                .map(|c| format!("{} bytes ({})", c.0.len(), c.2))
                .unwrap_or_else(|| "none".into())
        );
        println!("  {:16} {:?}", "tier", metadata::quality::tier(t));
        match analysis::analyse(path) {
            Ok(a) => {
                let mut t2 = t.clone();
                println!("  {:16} cutoff {:.0} Hz, peak {:.1}, rms {:.1}, crest {:.1}, clipped {}, padded16 {}, mono {}", "check", a.cutoff_hz, a.peak_dbfs, a.rms_dbfs, a.crest_db, a.clipped, a.padded_16bit, a.fake_stereo);
                t2.analysis = Some(a);
                println!("  {:16} {:?}", "flags", metadata::quality::flags(&t2));
            }
            Err(e) => println!("  check failed: {e}"),
        }
    }
}

fn main() -> eframe::Result<()> {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("tetplayer=info,warn"),
    )
    .init();

    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--inspect") {
        i18n::init("en");
        inspect(&args[2..]);
        return Ok(());
    }

    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Tetplayer")
            .with_app_id("tetplayer")
            .with_inner_size([1200.0, 780.0])
            .with_min_inner_size([860.0, 560.0])
            .with_drag_and_drop(true)
            .with_icon(std::sync::Arc::new(icon())),
        // Keep GPU memory small: no multisampling, no depth or stencil buffers.
        multisampling: 0,
        depth_buffer: 0,
        stencil_buffer: 0,
        vsync: true,
        ..Default::default()
    };
    eframe::run_native(
        "Tetplayer",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}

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
