// No console window on Windows release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod analysis;
mod app;
mod covers;
mod fonts;
mod i18n;
mod library;
#[cfg(target_os = "macos")]
mod macos;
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
#[cfg(any(not(target_os = "macos"), test))]
fn icon() -> eframe::egui::IconData {
    draw_icon(64, 31.5)
}

/// Each pixel is sampled 4x4 times for smooth edges.
fn draw_icon(n: usize, radius: f32) -> eframe::egui::IconData {
    const SS: usize = 4;
    let c = n as f32 / 2.0;
    // Triangle pointing right, centroid at (0, 0).
    let k = radius / 31.5;
    let tri = [(-9.0 * k, -15.0 * k), (-9.0 * k, 15.0 * k), (18.0 * k, 0.0)];
    let inside_tri = |x: f32, y: f32| {
        let s = |(ax, ay): (f32, f32), (bx, by): (f32, f32)| {
            (bx - ax) * (y - ay) - (by - ay) * (x - ax)
        };
        let (a, b, d) = (s(tri[0], tri[1]), s(tri[1], tri[2]), s(tri[2], tri[0]));
        (a >= 0.0 && b >= 0.0 && d >= 0.0) || (a <= 0.0 && b <= 0.0 && d <= 0.0)
    };
    let disc = (0xf0u8, 0x54u8, 0x5cu8);
    let mark = (0x14u8, 0x14u8, 0x15u8);
    let mut rgba = vec![0u8; n * n * 4];
    for py in 0..n {
        for px in 0..n {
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
            let i = (py * n + px) * 4;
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
        width: n as u32,
        height: n as u32,
    }
}

/// The macOS app icon: the same disc on a dark rounded square with a margin,
/// the shape every Mac app icon has. Sizes are Apple's for a 1024-pixel icon.
/// `packaging/macos/Tetplayer.icns` is made from this; see the test below.
#[cfg(any(target_os = "macos", test))]
fn mac_icon(n: usize) -> eframe::egui::IconData {
    const SS: usize = 4;
    let k = n as f32 / 1024.0;
    let (half, corner) = (412.0 * k, 185.0 * k);
    let c = n as f32 / 2.0;
    let mut icon = draw_icon(n, 268.0 * k);
    let plate = [0x26u8, 0x26, 0x28];
    for py in 0..n {
        for px in 0..n {
            let mut covered = 0u32;
            for s in 0..SS * SS {
                let x = px as f32 + ((s % SS) as f32 + 0.5) / SS as f32 - c;
                let y = py as f32 + ((s / SS) as f32 + 0.5) / SS as f32 - c;
                let dx = (x.abs() - (half - corner)).max(0.0);
                let dy = (y.abs() - (half - corner)).max(0.0);
                covered += (dx * dx + dy * dy <= corner * corner) as u32;
            }
            // The disc lies wholly inside the plate, so draw it on top.
            let i = (py * n + px) * 4;
            let disc = icon.rgba[i + 3] as f32 / 255.0;
            for (j, p) in plate.iter().enumerate() {
                let v = icon.rgba[i + j] as f32;
                icon.rgba[i + j] = (*p as f32 + (v - *p as f32) * disc).round() as u8;
            }
            icon.rgba[i + 3] = (covered * 255 / (SS * SS) as u32) as u8;
        }
    }
    icon
}

/// The icon to set while running. An app bundle has its own icon in every
/// size, so there it stays as it is.
fn window_icon() -> eframe::egui::IconData {
    #[cfg(target_os = "macos")]
    {
        let exe = std::env::current_exe().unwrap_or_default();
        if paths::bundle_contents(&exe).is_some() {
            Default::default()
        } else {
            mac_icon(256)
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        icon()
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

    #[cfg(target_os = "macos")]
    macos::listen_for_files();

    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Tetplayer")
            .with_app_id("tetplayer")
            .with_inner_size([1200.0, 780.0])
            .with_min_inner_size([860.0, 560.0])
            .with_drag_and_drop(true)
            .with_icon(std::sync::Arc::new(window_icon())),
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
    /// Writes the macOS icon file when `TET_ICNS_OUT` names one. An .icns file
    /// is a list of PNG pictures, each after a type and its length.
    #[test]
    fn mac_icon_fits_its_square() {
        let small = super::mac_icon(64);
        let alpha = |x: usize, y: usize| small.rgba[(y * 64 + x) * 4 + 3];
        assert_eq!((alpha(0, 0), alpha(32, 2)), (0, 0));
        assert_eq!((alpha(32, 32), alpha(10, 32)), (255, 255));
        let Ok(path) = std::env::var("TET_ICNS_OUT") else {
            return;
        };
        let mut body = Vec::new();
        for (kind, size) in [
            (b"icp4", 16),
            (b"icp5", 32),
            (b"ic11", 32),
            (b"ic12", 64),
            (b"ic07", 128),
            (b"ic13", 256),
            (b"ic08", 256),
            (b"ic14", 512),
            (b"ic09", 512),
            (b"ic10", 1024),
        ] {
            let icon = super::mac_icon(size);
            let mut png = std::io::Cursor::new(Vec::new());
            image::RgbaImage::from_raw(icon.width, icon.height, icon.rgba)
                .unwrap()
                .write_to(&mut png, image::ImageFormat::Png)
                .unwrap();
            let png = png.into_inner();
            body.extend_from_slice(kind);
            body.extend_from_slice(&(png.len() as u32 + 8).to_be_bytes());
            body.extend_from_slice(&png);
        }
        let mut file = b"icns".to_vec();
        file.extend_from_slice(&(body.len() as u32 + 8).to_be_bytes());
        file.extend_from_slice(&body);
        std::fs::write(path, file).unwrap();
    }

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
