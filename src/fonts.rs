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

/// Common fonts offered in Settings: (family, regular file, bold file).
/// Only the ones installed on this computer are listed.
#[cfg(windows)]
const CHOICES: &[(&str, &str, &str)] = &[
    ("Segoe UI", "segoeui.ttf", "seguisb.ttf"),
    ("Arial", "arial.ttf", "arialbd.ttf"),
    ("Bahnschrift", "bahnschrift.ttf", "bahnschrift.ttf"),
    ("Calibri", "calibri.ttf", "calibrib.ttf"),
    ("Cambria", "cambria.ttc", "cambriab.ttf"),
    ("Candara", "candara.ttf", "candarab.ttf"),
    ("Consolas", "consola.ttf", "consolab.ttf"),
    ("Corbel", "corbel.ttf", "corbelb.ttf"),
    ("Georgia", "georgia.ttf", "georgiab.ttf"),
    ("Tahoma", "tahoma.ttf", "tahomabd.ttf"),
    ("Times New Roman", "times.ttf", "timesbd.ttf"),
    ("Trebuchet MS", "trebuc.ttf", "trebucbd.ttf"),
    ("Verdana", "verdana.ttf", "verdanab.ttf"),
];

#[cfg(target_os = "linux")]
const CHOICES: &[&str] = &[
    "Cantarell",
    "DejaVu Sans",
    "DejaVu Serif",
    "Fira Sans",
    "IBM Plex Sans",
    "Liberation Sans",
    "Liberation Serif",
    "Noto Sans",
    "Noto Serif",
    "Open Sans",
    "Roboto",
    "Source Sans 3",
    "Ubuntu",
];

/// Windows keeps fonts in the system folder, and fonts installed for one
/// user in their own folder.
#[cfg(windows)]
fn windows_font(file: &str) -> Option<Found> {
    let mut dirs = vec![PathBuf::from(r"C:\Windows\Fonts")];
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(PathBuf::from(local).join(r"Microsoft\Windows\Fonts"));
    }
    dirs.into_iter()
        .map(|d| d.join(file))
        .find(|p| p.is_file())
        .map(|path| Found { path, index: 0 })
}

/// `fc-match` always answers, falling back to another font, so check that
/// what it found is the family asked for.
#[cfg(target_os = "linux")]
fn fc_family(family: &str, style: &str) -> Option<Found> {
    let out = std::process::Command::new("fc-match")
        .args([
            "-f",
            "%{family}\n%{style}\n%{file}\n%{index}",
            &format!("{family}:style={style}"),
        ])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    let mut lines = s.lines();
    let found_family = lines.next()?;
    if !found_family
        .split(',')
        .any(|f| f.trim().eq_ignore_ascii_case(family))
    {
        return None;
    }
    // Likewise for the style: asking for SemiBold can return Regular.
    let found_style = lines.next()?.to_lowercase();
    let weight_ok = match style {
        "Regular" => true,
        "SemiBold" => ["semibold", "semi bold", "demibold", "medium"]
            .iter()
            .any(|w| found_style.contains(w)),
        _ => found_style.contains(&style.to_lowercase()),
    };
    if !weight_ok {
        return None;
    }
    let path = PathBuf::from(lines.next()?.trim());
    let index = lines
        .next()
        .and_then(|l| l.trim().parse().ok())
        .unwrap_or(0);
    path.is_file().then_some(Found { path, index })
}

/// The fonts from the list above that are installed, worked out once.
pub fn available() -> &'static [String] {
    static LIST: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    LIST.get_or_init(|| {
        #[cfg(windows)]
        {
            CHOICES
                .iter()
                .filter(|(_, regular, _)| windows_font(regular).is_some())
                .map(|(name, _, _)| name.to_string())
                .collect()
        }
        #[cfg(target_os = "linux")]
        {
            CHOICES
                .iter()
                .filter(|name| fc_family(name, "Regular").is_some())
                .map(|name| name.to_string())
                .collect()
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            Vec::new()
        }
    })
}

/// The regular and bold files of a chosen family.
fn chosen(family: &str) -> Option<(Found, Option<Found>)> {
    #[cfg(windows)]
    {
        let (_, regular, bold) = CHOICES.iter().find(|(n, _, _)| *n == family)?;
        Some((windows_font(regular)?, windows_font(bold)))
    }
    #[cfg(target_os = "linux")]
    {
        let regular = fc_family(family, "Regular")?;
        let bold = fc_family(family, "SemiBold").or_else(|| fc_family(family, "Bold"));
        Some((regular, bold))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = family;
        None
    }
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
    // reloaded when the user changes the font or the CJK setting.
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

/// Loads the interface font: `family` from Settings, or the system's own
/// when it is empty or not installed.
pub fn install(ctx: &egui::Context, with_cjk: bool, family: &str) {
    let mut fonts = FontDefinitions::default();
    let (regular, strong) = match (!family.is_empty()).then(|| chosen(family)).flatten() {
        Some((r, b)) => (Some(r), b),
        None => (regular(), strong()),
    };

    if let Some(fd) = regular.as_ref().and_then(load) {
        fonts.font_data.insert("system".into(), Arc::new(fd));
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, "system".into());
    }

    let mut strong_stack: Vec<String> = Vec::new();
    if let Some(fd) = strong.as_ref().and_then(load) {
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
