//! The desktop program: command line, window options, and running [`App`]
//! inside eframe.

use crate::app::{repainter, App};
use crate::media::Media;
use crate::{analysis, i18n, library, metadata};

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

/// `--phone=360x800` picks another size than the usual one.
fn phone_size(args: &[String]) -> [f32; 2] {
    args.iter()
        .find_map(|a| a.strip_prefix("--phone="))
        .and_then(|s| s.split_once('x'))
        .and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]))
        .unwrap_or([412.0, 892.0])
}

fn start(cc: &eframe::CreationContext, phone: bool) -> App {
    #[cfg(windows)]
    let hwnd = {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        cc.window_handle().ok().and_then(|h| match h.as_raw() {
            RawWindowHandle::Win32(w) => Some(w.hwnd.get() as *mut std::ffi::c_void),
            _ => None,
        })
    };
    #[cfg(not(windows))]
    let hwnd = None;
    let ctx = cc.egui_ctx.clone();
    if phone {
        // What Android's bars and keyboard would cover, to see how pages
        // cope: TETPLAYER_INSETS=top,bottom,keyboard
        let mut v = std::env::var("TETPLAYER_INSETS")
            .unwrap_or_default()
            .split(',')
            .filter_map(|x| x.trim().parse().ok())
            .collect::<Vec<f32>>()
            .into_iter();
        let mut next = || v.next().unwrap_or(0.0);
        let insets = crate::mobile::Insets {
            top: next(),
            bottom: next(),
            keyboard: next(),
            ..Default::default()
        };
        crate::mobile::set_insets(&ctx, insets);
    }
    let media = Media::new(hwnd, repainter(&ctx));
    App::new(ctx, media, phone)
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.logic();
        self.draw(ctx);
        // Redraw only as often as needed: a few times a second while playing
        // so the clock moves, rarely when minimised, never when idle.
        let minimised = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if let Some(d) = self.next_run(minimised, focused) {
            ctx.request_repaint_after(d);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.shutdown();
    }
}

/// Starts the desktop app.
pub fn run() -> eframe::Result<()> {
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

    // The Android layout in a phone-sized window, for working on it here.
    let phone = args.iter().any(|a| a.starts_with("--phone"));
    let size = if phone {
        phone_size(&args)
    } else {
        [1200.0, 780.0]
    };
    let min_size = if phone {
        [320.0, 480.0]
    } else {
        [860.0, 560.0]
    };

    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: egui::ViewportBuilder::default()
            .with_title("Tetplayer")
            .with_app_id("tetplayer")
            .with_inner_size(size)
            .with_min_inner_size(min_size)
            .with_drag_and_drop(true)
            .with_icon(std::sync::Arc::new(crate::icon())),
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
        Box::new(move |cc| Ok(Box::new(start(cc, phone)))),
    )
}
