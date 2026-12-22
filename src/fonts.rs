//! Uses the operating system's own UI font so the app looks at home, and only
//! loads a large CJK font when the library actually contains CJK text.

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};
use std::path::PathBuf;
use std::sync::Arc;

struct Found {
    path: PathBuf,
    index: u32,
}

fn first_existing(candidates: &[(&str, u32)]) -> Option<Found> {
    candidates
        .iter()
        .map(|(p, i)| (PathBuf::from(p), *i))
        .find(|(p, _)| p.is_file())
        .map(|(path, index)| Found { path, index })
}

#[cfg(target_os = "linux")]
fn fc_match(pattern: &str) -> Option<Found> {
    let out = std::process::Command::new("fc-match")
        .args(["-f", "%{file}\n%{index}", pattern])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    let mut lines = s.lines();
    let path = PathBuf::from(lines.next()?.trim());
    let index = lines
        .next()
        .and_then(|l| l.trim().parse().ok())
        .unwrap_or(0);
    path.is_file().then_some(Found { path, index })
}

fn regular() -> Option<Found> {
    #[cfg(windows)]
    {
        first_existing(&[(r"C:\Windows\Fonts\segoeui.ttf", 0)])
    }
    #[cfg(target_os = "linux")]
    {
        fc_match("sans-serif:style=Regular").or_else(|| {
            first_existing(&[
                ("/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf", 0),
                ("/usr/share/fonts/noto/NotoSans-Regular.ttf", 0),
                ("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 0),
                ("/usr/share/fonts/TTF/DejaVuSans.ttf", 0),
            ])
        })
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        None
    }
}

fn strong() -> Option<Found> {
    #[cfg(windows)]
    {
        first_existing(&[
            (r"C:\Windows\Fonts\seguisb.ttf", 0),
            (r"C:\Windows\Fonts\segoeuib.ttf", 0),
        ])
    }
    #[cfg(target_os = "linux")]
    {
        fc_match("sans-serif:style=SemiBold")
            .filter(|f| {
                let n = f.path.to_string_lossy().to_lowercase();
                n.contains("semibold") || n.contains("bold") || n.contains("medium")
            })
            .or_else(|| fc_match("sans-serif:style=Bold"))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        None
    }
}

fn cjk() -> Option<Found> {
    #[cfg(windows)]
    {
        first_existing(&[
            (r"C:\Windows\Fonts\msyh.ttc", 0),
            (r"C:\Windows\Fonts\YuGothM.ttc", 0),
            (r"C:\Windows\Fonts\meiryo.ttc", 0),
            (r"C:\Windows\Fonts\malgun.ttf", 0),
            (r"C:\Windows\Fonts\simsun.ttc", 0),
        ])
    }
    #[cfg(target_os = "linux")]
    {
        fc_match("sans-serif:lang=zh-cn")
            .filter(|f| {
                let n = f.path.to_string_lossy().to_lowercase();
                n.contains("cjk")
                    || n.contains("wqy")
                    || n.contains("droid")
                    || n.contains("han")
                    || n.contains("source")
            })
            .or_else(|| {
                first_existing(&[
                    ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 2),
                    ("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 2),
                    ("/usr/share/fonts/truetype/wqy/wqy-microhei.ttc", 0),
                ])
            })
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        None
    }
}

/// Memory-maps the font file instead of reading it. Large fonts (a CJK
/// font is around 20 MB) then only use RAM for the parts actually drawn.
fn load(found: &Found) -> Option<FontData> {
    let file = std::fs::File::open(&found.path).ok()?;
    // SAFETY: system font files are not modified while the app runs. The map
    // is leaked on purpose so egui can hold a 'static slice; fonts are only
    // reloaded when the user changes the CJK setting.
    let map = unsafe { memmap2::Mmap::map(&file) }.ok()?;
    let bytes: &'static [u8] = &Box::leak(Box::new(map))[..];
    let mut fd = FontData::from_static(bytes);
    fd.index = found.index;
    Some(fd)
}

/// True if the text contains Chinese, Japanese or Korean characters.
pub fn has_cjk(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(c as u32,
            0x3040..=0x30FF |   // Hiragana, Katakana
            0x3400..=0x4DBF |   // CJK Ext A
            0x4E00..=0x9FFF |   // CJK Unified
            0xAC00..=0xD7AF |   // Hangul
            0xF900..=0xFAFF |   // Compatibility
            0xFF00..=0xFFEF) // Full-width forms
    })
}

pub fn install(ctx: &egui::Context, with_cjk: bool) {
    let mut fonts = FontDefinitions::default();

    if let Some(fd) = regular().as_ref().and_then(load) {
        fonts.font_data.insert("system".into(), Arc::new(fd));
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, "system".into());
    }

    let mut strong_stack: Vec<String> = Vec::new();
    if let Some(fd) = strong().as_ref().and_then(load) {
        fonts.font_data.insert("system-strong".into(), Arc::new(fd));
        strong_stack.push("system-strong".into());
    }
    // Fall back to the regular stack for glyphs the strong face lacks.
    strong_stack.extend(fonts.families[&FontFamily::Proportional].iter().cloned());

    if with_cjk {
        if let Some(fd) = cjk().as_ref().and_then(load) {
            fonts.font_data.insert("cjk".into(), Arc::new(fd));
            fonts
                .families
                .get_mut(&FontFamily::Proportional)
                .unwrap()
                .push("cjk".into());
            fonts
                .families
                .get_mut(&FontFamily::Monospace)
                .unwrap()
                .push("cjk".into());
            strong_stack.push("cjk".into());
        } else {
            log::info!("No CJK font found on this system");
        }
    }
    fonts
        .families
        .insert(FontFamily::Name("strong".into()), strong_stack);
    ctx.set_fonts(fonts);
}
