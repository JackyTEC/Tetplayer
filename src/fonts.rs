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
    ("Courier New", "cour.ttf", "courbd.ttf"),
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
    "Courier Prime",
    "DejaVu Sans",
    "DejaVu Sans Mono",
    "DejaVu Serif",
    "Fira Sans",
    "IBM Plex Sans",
    "Liberation Sans",
    "Liberation Mono",
    "Liberation Serif",
    "Nimbus Mono PS",
    "Noto Sans",
    "Noto Serif",
    "Open Sans",
    "Roboto",
    "Source Sans 3",
    "Ubuntu",
];

/// On macOS most fonts are collections, so each face is found by its
/// PostScript name: (family, files, regular face, bold face).
#[cfg(target_os = "macos")]
type MacFont = (
    &'static str,
    &'static [&'static str],
    &'static str,
    &'static str,
);

/// The interface font. San Francisco ships as one variable font, and the font
/// library only draws its regular weight, which would lose the bold headings.
/// Helvetica Neue was the system font before it and has every weight.
#[cfg(target_os = "macos")]
const SYSTEM: MacFont = (
    "Helvetica Neue",
    &["HelveticaNeue.ttc"],
    "HelveticaNeue",
    "HelveticaNeue-Bold",
);

#[cfg(target_os = "macos")]
#[rustfmt::skip]
const CHOICES: &[MacFont] = &[
    ("American Typewriter", &["AmericanTypewriter.ttc"], "AmericanTypewriter", "AmericanTypewriter-Bold"),
    ("Arial", &["Arial.ttf", "Arial Bold.ttf"], "ArialMT", "Arial-BoldMT"),
    ("Avenir", &["Avenir.ttc"], "Avenir-Book", "Avenir-Heavy"),
    ("Avenir Next", &["Avenir Next.ttc"], "AvenirNext-Regular", "AvenirNext-DemiBold"),
    ("Baskerville", &["Baskerville.ttc"], "Baskerville", "Baskerville-SemiBold"),
    ("Charter", &["Charter.ttc"], "Charter-Roman", "Charter-Bold"),
    ("Courier New", &["Courier New.ttf", "Courier New Bold.ttf"], "CourierNewPSMT", "CourierNewPS-BoldMT"),
    ("Futura", &["Futura.ttc"], "Futura-Medium", "Futura-Bold"),
    ("Georgia", &["Georgia.ttf", "Georgia Bold.ttf"], "Georgia", "Georgia-Bold"),
    ("Gill Sans", &["GillSans.ttc"], "GillSans", "GillSans-SemiBold"),
    ("Helvetica", &["Helvetica.ttc"], "Helvetica", "Helvetica-Bold"),
    SYSTEM,
    ("Menlo", &["Menlo.ttc"], "Menlo-Regular", "Menlo-Bold"),
    ("Optima", &["Optima.ttc"], "Optima-Regular", "Optima-Bold"),
    ("Palatino", &["Palatino.ttc"], "Palatino-Roman", "Palatino-Bold"),
    ("SF Pro", &["SF-Pro-Text-Regular.otf", "SF-Pro-Text-Semibold.otf"], "SFProText-Regular", "SFProText-Semibold"),
    ("Tahoma", &["Tahoma.ttf", "Tahoma Bold.ttf"], "Tahoma", "Tahoma-Bold"),
    ("Times New Roman", &["Times New Roman.ttf", "Times New Roman Bold.ttf"], "TimesNewRomanPSMT", "TimesNewRomanPS-BoldMT"),
    ("Trebuchet MS", &["Trebuchet MS.ttf", "Trebuchet MS Bold.ttf"], "TrebuchetMS", "TrebuchetMS-Bold"),
    ("Verdana", &["Verdana.ttf", "Verdana Bold.ttf"], "Verdana", "Verdana-Bold"),
];

/// Which face of a font file or collection has this PostScript name.
#[cfg(any(target_os = "macos", test))]
fn face_named(bytes: &[u8], postscript: &str) -> Option<u32> {
    let count = ttf_parser::fonts_in_collection(bytes).unwrap_or(1);
    (0..count).find(|&i| {
        let Ok(face) = ttf_parser::Face::parse(bytes, i) else {
            return false;
        };
        face.names()
            .into_iter()
            .filter(|n| n.name_id == ttf_parser::name_id::POST_SCRIPT_NAME)
            // Old Mac names are not Unicode, but PostScript names are ASCII.
            .any(|n| match n.to_string() {
                Some(s) => s == postscript,
                None => n.name == postscript.as_bytes(),
            })
    })
}

#[cfg(target_os = "macos")]
fn mac_face(files: &[&str], postscript: &str) -> Option<Found> {
    let mut dirs = vec![
        PathBuf::from("/System/Library/Fonts"),
        PathBuf::from("/System/Library/Fonts/Supplemental"),
        PathBuf::from("/Library/Fonts"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join("Library/Fonts"));
    }
    for path in dirs
        .iter()
        .flat_map(|d| files.iter().map(move |f| d.join(f)))
    {
        let Ok(file) = std::fs::File::open(&path) else {
            continue;
        };
        // SAFETY: as in `load`; the map is dropped before returning.
        let Ok(map) = (unsafe { memmap2::Mmap::map(&file) }) else {
            continue;
        };
        if let Some(index) = face_named(&map, postscript) {
            return Some(Found { path, index });
        }
    }
    None
}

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
        #[cfg(target_os = "macos")]
        {
            CHOICES
                .iter()
                .filter(|(_, files, regular, _)| mac_face(files, regular).is_some())
                .map(|(name, _, _, _)| name.to_string())
                .collect()
        }
        #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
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
    #[cfg(target_os = "macos")]
    {
        let (_, files, regular, bold) = CHOICES.iter().find(|(n, _, _, _)| *n == family)?;
        Some((mac_face(files, regular)?, mac_face(files, bold)))
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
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
    #[cfg(target_os = "macos")]
    {
        // Every Mac has Helvetica Neue; the others are for a system where
        // Apple moved it.
        mac_face(SYSTEM.1, SYSTEM.2)
            .or_else(|| mac_face(&["Helvetica.ttc"], "Helvetica"))
            .or_else(|| first_existing(&[("/System/Library/Fonts/SFNS.ttf", 0)]))
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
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
    #[cfg(target_os = "macos")]
    {
        mac_face(SYSTEM.1, SYSTEM.3).or_else(|| mac_face(&["Helvetica.ttc"], "Helvetica-Bold"))
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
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
    #[cfg(target_os = "macos")]
    {
        first_existing(&[
            ("/System/Library/Fonts/Hiragino Sans GB.ttc", 0),
            ("/System/Library/Fonts/PingFang.ttc", 0),
            ("/System/Library/Fonts/STHeiti Medium.ttc", 0),
            ("/System/Library/Fonts/Supplemental/Arial Unicode.ttf", 0),
        ])
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        None
    }
}

/// Korean on macOS, where the fonts for Chinese and Japanese have no Hangul.
fn hangul() -> Option<Found> {
    #[cfg(target_os = "macos")]
    {
        first_existing(&[
            ("/System/Library/Fonts/AppleSDGothicNeo.ttc", 0),
            ("/System/Library/Fonts/Supplemental/AppleGothic.ttf", 0),
        ])
    }
    #[cfg(not(target_os = "macos"))]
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

/// Where a font puts its letters, as fractions of the ascent-to-descent
/// height that egui sizes fonts by.
#[derive(Clone, Copy, Debug)]
struct Shape {
    /// Ascent (above the baseline).
    ascent: f32,
    /// Descent (below the baseline, negative).
    descent: f32,
    /// Height of a capital H.
    cap: f32,
}

fn shape_of(bytes: &[u8], index: u32) -> Option<Shape> {
    use ab_glyph::Font;
    let f = ab_glyph::FontRef::try_from_slice_and_index(bytes, index).ok()?;
    let (asc, desc) = (f.ascent_unscaled(), f.descent_unscaled());
    let span = asc - desc;
    let outline = f.outline(f.glyph_id('H'))?;
    let cap = (outline.bounds.max.y - outline.bounds.min.y).abs();
    (span > 0.0 && cap > 0.0).then_some(Shape {
        ascent: asc / span,
        descent: desc / span,
        cap: cap / span,
    })
}

/// Reads a font file's shape without keeping it in memory.
fn measure(found: &Found) -> Option<Shape> {
    let file = std::fs::File::open(&found.path).ok()?;
    // SAFETY: as in `load`; the map is dropped before returning.
    let map = unsafe { memmap2::Mmap::map(&file) }.ok()?;
    shape_of(&map, found.index)
}

/// The system font's shape, which chosen fonts are matched to.
fn reference() -> Option<Shape> {
    static REF: std::sync::OnceLock<Option<Shape>> = std::sync::OnceLock::new();
    *REF.get_or_init(|| regular().as_ref().and_then(measure))
}

/// Scales and shifts a font's letters so capitals are as tall, and sit as
/// high, as in the system font. Fonts differ a lot here (Courier's letters
/// are small and low), and without this the text jumps around and changes
/// size when the font is changed. egui applies this to the drawing only, so
/// line heights and the layout stay the same.
fn matching_tweak(font: Shape, reference: Shape) -> egui::FontTweak {
    let scale = (reference.cap / font.cap).clamp(0.8, 1.25);
    // Where the middle of a capital ends up, measured from the top of the
    // row in font sizes: the baseline sits at the ascent; egui moves scaled
    // glyphs by (1 - scale) / 2 of (ascent + descent) to keep them centred.
    let natural =
        font.ascent - (1.0 - scale) * 0.5 * (font.ascent + font.descent) - scale * font.cap / 2.0;
    let wanted = reference.ascent - reference.cap / 2.0;
    egui::FontTweak {
        scale,
        y_offset_factor: wanted - natural,
        ..Default::default()
    }
}

/// `load`, with the letters matched to the system font's.
fn load_matched(found: &Found, reference: Option<Shape>) -> Option<FontData> {
    let mut fd = load(found)?;
    if let (Some(font), Some(r)) = (shape_of(&fd.font, fd.index), reference) {
        fd.tweak = matching_tweak(font, r);
    }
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
    let picked = (!family.is_empty()).then(|| chosen(family)).flatten();
    // The system font needs no matching; a chosen one is matched to it.
    let reference = picked.as_ref().and_then(|_| reference());
    let (regular, strong) = match picked {
        Some((r, b)) => (Some(r), b),
        None => (regular(), strong()),
    };

    if let Some(fd) = regular.as_ref().and_then(|f| load_matched(f, reference)) {
        fonts.font_data.insert("system".into(), Arc::new(fd));
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, "system".into());
    }

    let mut strong_stack: Vec<String> = Vec::new();
    if let Some(fd) = strong.as_ref().and_then(|f| load_matched(f, reference)) {
        fonts.font_data.insert("system-strong".into(), Arc::new(fd));
        strong_stack.push("system-strong".into());
    }
    // Fall back to the regular stack for glyphs the strong face lacks.
    strong_stack.extend(fonts.families[&FontFamily::Proportional].iter().cloned());

    if with_cjk {
        let mut found = false;
        for (name, font) in [("cjk", cjk()), ("hangul", hangul())] {
            let Some(fd) = font.as_ref().and_then(load) else {
                continue;
            };
            found = true;
            fonts.font_data.insert(name.into(), Arc::new(fd));
            fonts
                .families
                .get_mut(&FontFamily::Proportional)
                .unwrap()
                .push(name.into());
            fonts
                .families
                .get_mut(&FontFamily::Monospace)
                .unwrap()
                .push(name.into());
            strong_stack.push(name.into());
        }
        if !found {
            log::info!("No CJK font found on this system");
        }
    }
    fonts
        .families
        .insert(FontFamily::Name("strong".into()), strong_stack);
    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Faces are found by name. egui's own Ubuntu Light stands in for the
    /// macOS fonts, which are not on every machine.
    #[test]
    fn finds_faces_by_name() {
        let fonts = FontDefinitions::default();
        let bytes = &fonts.font_data["Ubuntu-Light"].font;
        assert_eq!(face_named(bytes, "Ubuntu-Light"), Some(0));
        assert_eq!(face_named(bytes, "Ubuntu-Bold"), None);
        // A real collection, given by hand: TET_TTC=file:PostScriptName:index
        if let Ok(v) = std::env::var("TET_TTC") {
            let mut p = v.split(':');
            let bytes = std::fs::read(p.next().unwrap()).unwrap();
            let index = face_named(&bytes, p.next().unwrap());
            assert_eq!(index, p.next().and_then(|i| i.parse().ok()));
        }
    }

    /// Every macOS font that ships with the system must be found there, since
    /// names and files cannot be checked anywhere else.
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_fonts_are_found() {
        assert!(mac_face(SYSTEM.1, SYSTEM.2).is_some(), "interface font");
        assert!(mac_face(SYSTEM.1, SYSTEM.3).is_some(), "bold font");
        assert!(cjk().is_some(), "CJK font");
        assert!(hangul().is_some(), "Korean font");
        for name in available() {
            let (_, bold) = chosen(name).unwrap();
            assert!(bold.is_some(), "{name} has no bold face");
        }
        for name in ["Arial", "Courier New", "Georgia", "Menlo", "Verdana"] {
            assert!(available().iter().any(|n| n == name), "{name} is missing");
        }
        println!("{:?}", available());
    }

    /// A matched font's capitals end up the reference's height and centred
    /// where the reference's are.
    #[test]
    fn matching_lines_up_capitals() {
        let reference = Shape {
            ascent: 0.81,
            descent: -0.19,
            cap: 0.52,
        };
        // Courier-like: small capitals, sitting low.
        let font = Shape {
            ascent: 0.73,
            descent: -0.27,
            cap: 0.42,
        };
        let t = matching_tweak(font, reference);
        let cap = t.scale * font.cap;
        assert!((cap - reference.cap).abs() < 1e-4 || t.scale == 1.25);
        let centre = font.ascent
            - (1.0 - t.scale) * 0.5 * (font.ascent + font.descent)
            - t.scale * font.cap / 2.0
            + t.y_offset_factor;
        assert!((centre - (reference.ascent - reference.cap / 2.0)).abs() < 1e-4);
        // The same font needs nothing.
        let same = matching_tweak(reference, reference);
        assert!((same.scale - 1.0).abs() < 1e-6 && same.y_offset_factor.abs() < 1e-6);
    }
}
