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

pub const APP_URL: &str = "https://github.com/JackyTEC/Slopplayer";

/// Window icon, drawn in code so there is no image file to ship.
fn icon() -> eframe::egui::IconData {
    const N: usize = 64;
    let mut rgba = vec![0u8; N * N * 4];
    let c = (N as f32 - 1.0) / 2.0;
    for y in 0..N {
        for x in 0..N {
            let (fx, fy) = (x as f32 - c, y as f32 - c);
            let d = (fx * fx + fy * fy).sqrt();
            let i = (y * N + x) * 4;
            // Disc with a soft edge.
            let a = (31.5 - d).clamp(0.0, 1.0);
            // Play triangle.
            let tx = fx + 3.0;
            let in_tri = tx > -9.0 && tx < 13.0 && fy.abs() < (13.0 - tx) * 0.62;
            let (r, g, b) = if in_tri {
                (0x14, 0x14, 0x15)
            } else {
                (0xf0, 0x54, 0x5c)
            };
            rgba[i] = r;
            rgba[i + 1] = g;
            rgba[i + 2] = b;
            rgba[i + 3] = (a * 255.0) as u8;
        }
    }
    eframe::egui::IconData {
        rgba,
        width: N as u32,
        height: N as u32,
    }
}

/// `slopplayer --inspect FILE...` prints what the app reads from each file,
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
        env_logger::Env::default().default_filter_or("slopplayer=info,warn"),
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
            .with_title("Slopplayer")
            .with_app_id("slopplayer")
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
        "Slopplayer",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
