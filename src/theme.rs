//! Colours and sizes, loaded from `themes/<name>.toml`.
//!
//! A theme file only needs the keys it wants to change; anything left out
//! comes from the built-in dark theme.

use egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle};
use serde::Deserialize;

const EMBEDDED_DARK: &str = include_str!("../themes/dark.toml");

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub name: String,
    pub dark: bool,
    pub background: String,
    pub sidebar: String,
    pub header: String,
    pub surface: String,
    pub surface_hover: String,
    pub selection: String,
    pub border: String,
    pub text: String,
    pub text_muted: String,
    pub accent: String,
    pub accent_text: String,
    pub danger: String,
    pub radius: u8,
    pub cover_radius: u8,
    pub body_size: f32,
    pub small_size: f32,
    pub heading_size: f32,
    pub title_size: f32,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            name: "Dark".into(),
            dark: true,
            background: "#141415".into(),
            sidebar: "#1a1a1b".into(),
            header: "#1a1a1b".into(),
            surface: "#232325".into(),
            surface_hover: "#2b2b2e".into(),
            selection: "#3a2426".into(),
            border: "#2e2e31".into(),
            text: "#ececed".into(),
            text_muted: "#a3a3a8".into(),
            accent: "#f0545c".into(),
            accent_text: "#1b0b0c".into(),
            danger: "#ff6b6b".into(),
            radius: 6,
            cover_radius: 6,
            body_size: 14.0,
            small_size: 12.5,
            heading_size: 20.0,
            title_size: 28.0,
        }
    }
}

/// Parsed colours, ready for painting.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub background: Color32,
    pub sidebar: Color32,
    pub header: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    pub selection: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub danger: Color32,
    pub radius: u8,
    pub cover_radius: u8,
    pub body_size: f32,
    pub small_size: f32,
    pub heading_size: f32,
    pub title_size: f32,
}

impl Default for Palette {
    fn default() -> Self {
        Theme::default().palette()
    }
}

impl Palette {
    /// Text on a phone is read from closer by but touched, not clicked, and
    /// the largest title would fill the screen.
    pub fn for_phone(mut self) -> Self {
        self.body_size += 2.0;
        self.small_size += 1.0;
        self.heading_size = (self.heading_size - 1.0).max(18.0);
        self.title_size = (self.title_size - 4.0).max(22.0);
        self
    }
}

/// Room for fingers, on top of what [`apply`] sets.
pub fn touch_sizes(ctx: &egui::Context) {
    ctx.style_mut(|s| {
        s.spacing.interact_size.y = 44.0;
        s.spacing.button_padding = egui::vec2(14.0, 10.0);
        s.spacing.icon_width = 22.0;
        s.spacing.icon_width_inner = 14.0;
        s.spacing.icon_spacing = 10.0;
        s.spacing.slider_width = 200.0;
        s.spacing.scroll = egui::style::ScrollStyle::floating();
        s.spacing.scroll.floating_allocated_width = 0.0;
        s.interaction.interact_radius = 8.0;
    });
    ctx.options_mut(|o| {
        o.input_options.max_click_dist = 10.0;
        // Holding longer than this selects a song or opens its menu.
        o.input_options.max_click_duration = 0.45;
    });
}

pub fn parse_color(s: &str) -> Option<Color32> {
    let h = s.trim().trim_start_matches('#');
    let v = u32::from_str_radix(h, 16).ok()?;
    match h.len() {
        6 => Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)),
        8 => Some(Color32::from_rgba_unmultiplied(
            (v >> 24) as u8,
            (v >> 16) as u8,
            (v >> 8) as u8,
            v as u8,
        )),
        _ => None,
    }
}

impl Theme {
    pub fn palette(&self) -> Palette {
        let d = Theme::default();
        let c = |s: &str, fallback: &str| {
            parse_color(s).unwrap_or_else(|| parse_color(fallback).unwrap())
        };
        Palette {
            dark: self.dark,
            background: c(&self.background, &d.background),
            sidebar: c(&self.sidebar, &d.sidebar),
            header: c(&self.header, &d.header),
            surface: c(&self.surface, &d.surface),
            surface_hover: c(&self.surface_hover, &d.surface_hover),
            selection: c(&self.selection, &d.selection),
            border: c(&self.border, &d.border),
            text: c(&self.text, &d.text),
            text_muted: c(&self.text_muted, &d.text_muted),
            accent: c(&self.accent, &d.accent),
            accent_text: c(&self.accent_text, &d.accent_text),
            danger: c(&self.danger, &d.danger),
            radius: self.radius,
            cover_radius: self.cover_radius,
            // Keep text readable even if a theme asks for something tiny.
            body_size: self.body_size.max(13.0),
            small_size: self.small_size.max(12.0),
            heading_size: self.heading_size.max(16.0),
            title_size: self.title_size.max(20.0),
        }
    }
}

fn luminance(c: Color32) -> f32 {
    let lin = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// The theme's colours with the highlight colour from Settings, if any.
/// Text on the highlight switches between near-black and white for contrast,
/// and the selection tint is mixed from the highlight.
pub fn palette_for(stem: &str, accent: &str) -> Palette {
    let mut p = load(stem).palette();
    if let Some(c) = parse_color(accent) {
        p.accent = c;
        p.accent_text = if luminance(c) > 0.36 {
            Color32::from_rgb(0x14, 0x14, 0x15)
        } else {
            Color32::WHITE
        };
        p.selection = mix(p.background, c, if p.dark { 0.22 } else { 0.16 });
    }
    p
}

pub fn to_hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

/// Highlight colours offered in Settings, besides the colour picker.
pub const ACCENT_PRESETS: &[&str] = &[
    "#f0545c", "#f0803c", "#e3b341", "#3fb67a", "#2fb0a6", "#4c8df6", "#8f6cf0", "#e35d9f",
];

/// Theme files found in the `themes` folders: (file stem, display name).
pub fn available() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for dir in crate::paths::resource_dirs("themes") {
        let Ok(rd) = std::fs::read_dir(dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("toml") {
                continue;
            }
            let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if out.iter().any(|(s, _)| s == stem) {
                continue;
            }
            if let Some(t) = std::fs::read_to_string(&p)
                .ok()
                .and_then(|s| toml::from_str::<Theme>(&s).ok())
            {
                out.push((stem.to_string(), t.name));
            }
        }
    }
    if out.is_empty() {
        out.push(("dark".into(), "Dark".into()));
    }
    out.sort();
    out
}

pub fn load(stem: &str) -> Theme {
    for dir in crate::paths::resource_dirs("themes") {
        let p = dir.join(format!("{stem}.toml"));
        if let Ok(src) = std::fs::read_to_string(&p) {
            match toml::from_str::<Theme>(&src) {
                Ok(t) => return t,
                Err(e) => log::warn!("Theme {} is invalid: {e}", p.display()),
            }
        }
    }
    toml::from_str(EMBEDDED_DARK).unwrap_or_default()
}

pub fn apply(ctx: &egui::Context, p: &Palette) {
    let mut style = (*ctx.style()).clone();
    let mut v = if p.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    let r = CornerRadius::same(p.radius);
    // Small widgets (checkboxes) would turn into circles at the full radius.
    let small = CornerRadius::same(p.radius.min(4));
    v.panel_fill = p.background;
    // Darker than buttons and fields, so they stand out inside dialogs.
    v.window_fill = p.sidebar;
    // Text fields: page colour, so they stand out inside dialogs.
    v.extreme_bg_color = p.background;
    v.faint_bg_color = p.surface;
    v.code_bg_color = p.surface;
    v.override_text_color = Some(p.text);
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.accent.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0_f32, p.accent);
    v.window_stroke = Stroke::new(1.0_f32, p.border);
    // One flat, short shadow on floating windows only. No glow, no blur halos.
    v.window_shadow = egui::epaint::Shadow {
        offset: [0, 4],
        blur: 12,
        spread: 0,
        color: Color32::from_black_alpha(if p.dark { 90 } else { 40 }),
    };
    v.popup_shadow = egui::epaint::Shadow {
        offset: [0, 3],
        blur: 8,
        spread: 0,
        color: Color32::from_black_alpha(if p.dark { 80 } else { 30 }),
    };
    v.window_corner_radius = CornerRadius::same(p.radius.saturating_add(2));
    v.menu_corner_radius = r;
    v.striped = false;
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.background;
    w.noninteractive.weak_bg_fill = p.background;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.noninteractive.corner_radius = r;

    // bg_fill draws checkboxes and slider rails, weak_bg_fill draws buttons.
    // Checkboxes need to stand out from the page, buttons can stay quiet.
    w.inactive.bg_fill = p.border;
    w.inactive.weak_bg_fill = p.surface;
    w.inactive.bg_stroke = Stroke::NONE;
    w.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.inactive.corner_radius = small;

    w.hovered.bg_fill = p.surface_hover;
    w.hovered.weak_bg_fill = p.surface_hover;
    w.hovered.bg_stroke = Stroke::NONE;
    w.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.hovered.corner_radius = small;
    w.hovered.expansion = 0.0;

    w.active.bg_fill = p.selection;
    w.active.weak_bg_fill = p.selection;
    w.active.bg_stroke = Stroke::NONE;
    w.active.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.active.corner_radius = small;
    w.active.expansion = 0.0;

    w.open.bg_fill = p.surface_hover;
    w.open.weak_bg_fill = p.surface_hover;
    w.open.corner_radius = small;

    style.visuals = v;
    style.text_styles = [
        (
            TextStyle::Small,
            FontId::new(p.small_size, FontFamily::Proportional),
        ),
        (
            TextStyle::Body,
            FontId::new(p.body_size, FontFamily::Proportional),
        ),
        (
            TextStyle::Button,
            FontId::new(p.body_size, FontFamily::Proportional),
        ),
        (
            TextStyle::Heading,
            FontId::new(p.heading_size, FontFamily::Name("strong".into())),
        ),
        (
            TextStyle::Monospace,
            FontId::new(p.body_size - 1.0, FontFamily::Monospace),
        ),
        (
            TextStyle::Name("title".into()),
            FontId::new(p.title_size, FontFamily::Name("strong".into())),
        ),
        (
            TextStyle::Name("strong".into()),
            FontId::new(p.body_size, FontFamily::Name("strong".into())),
        ),
    ]
    .into();
    // Comfortable, not cramped.
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.interact_size.y = 30.0;
    style.spacing.menu_margin = egui::Margin::same(6);
    style.spacing.window_margin = egui::Margin::same(16);
    style.spacing.scroll = egui::style::ScrollStyle::thin();
    style.interaction.selectable_labels = false;
    style.animation_time = 0.12;
    ctx.set_style(style);
}
