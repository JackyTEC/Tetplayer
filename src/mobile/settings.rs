//! Settings: a list of subjects, each on its own page.

use egui::{vec2, CornerRadius, RichText, Sense, Ui};

use super::sheets::Sheet;
use super::widgets::{self, app_bar, Lead};
use super::{Cx, Page};
use crate::i18n::{t, tf, tn};
use crate::settings::{CjkFont, ImportMode, Settings};
use crate::ui::icons::Icon;
use crate::ui::{muted, palette, pattern, strong, Cmd, Dialog, View};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Appearance,
    Playback,
    Online,
    Library,
    Downloads,
    MediaKeys,
    Plugins,
    About,
}

const SECTIONS: [(Section, Icon, &str); 8] = [
    (Section::Appearance, Icon::Album, "settings.appearance"),
    (Section::Playback, Icon::Volume, "settings.playback"),
    (Section::Online, Icon::Search, "settings.online"),
    (Section::Library, Icon::Song, "settings.library"),
    (Section::Downloads, Icon::Download, "settings.downloads"),
    (Section::MediaKeys, Icon::Play, "settings.media_keys"),
    (Section::Plugins, Icon::Plus, "settings.plugins"),
    (Section::About, Icon::More, "settings.about"),
];

pub fn list(ui: &mut Ui, cx: &mut Cx) {
    app_bar(ui, cx, Lead::None, &t("settings.title"), |_| {});
    widgets::scroll(ui, "settings", |ui| {
        ui.add_space(4.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        for (section, icon, key) in SECTIONS {
            if widgets::nav_row(ui, Some(icon), &t(key), "", true).clicked() {
                cx.go(View::Phone(Page::Settings(section)));
            }
        }
    });
}

pub fn section(ui: &mut Ui, cx: &mut Cx, which: Section) {
    let title = SECTIONS
        .iter()
        .find(|s| s.0 == which)
        .map(|s| t(s.2))
        .unwrap_or_default();
    if app_bar(ui, cx, Lead::Back, &title, |_| {}) {
        cx.out.push(Cmd::Back);
    }
    let mut draft = cx.core.settings.clone();
    let before = format!("{draft:?}");
    widgets::scroll(ui, "section", |ui| {
        widgets::pad(ui, |ui| {
            ui.add_space(8.0);
            match which {
                Section::Appearance => appearance(ui, cx, &mut draft),
                Section::Playback => {
                    widgets::switch(ui, &mut draft.normalize, &t("settings.normalize"));
                    widgets::hint(ui, &t("settings.normalize_hint"));
                }
                Section::Online => online(ui, cx, &mut draft),
                Section::Library => library(ui, cx, &mut draft),
                Section::Downloads => downloads(ui, cx, &mut draft),
                Section::MediaKeys => {
                    let text = if cx.core.media_available {
                        t("settings.media_on")
                    } else {
                        t("settings.media_off")
                    };
                    ui.add(egui::Label::new(text).wrap());
                }
                Section::Plugins => plugins(ui, cx, &mut draft),
                Section::About => {
                    ui.label(strong(format!("Tetplayer {}", env!("CARGO_PKG_VERSION"))));
                    if widgets::link(ui, crate::APP_URL, palette(ui).body_size) {
                        cx.out.push(Cmd::OpenUrl(crate::APP_URL.to_string()));
                    }
                    widgets::hint(ui, &t("settings.about_body"));
                }
            }
            ui.add_space(30.0);
        });
    });
    if format!("{draft:?}") != before {
        cx.out.push(Cmd::ApplySettings(Box::new(draft)));
    }
}

/// A sheet to pick one value of a setting. `set` changes it.
fn choice<T: PartialEq + Clone>(
    title: String,
    settings: &Settings,
    options: Vec<(T, String)>,
    now: &T,
    set: impl Fn(&mut Settings, T),
) -> Sheet {
    let current = options.iter().position(|(v, _)| v == now);
    let options = options
        .into_iter()
        .map(|(v, label)| {
            let mut s = settings.clone();
            set(&mut s, v);
            (label, Cmd::ApplySettings(Box::new(s)))
        })
        .collect();
    Sheet::Choice {
        title,
        options,
        current,
    }
}

/// A row that shows the value in use and offers the others.
fn choice_row<T: PartialEq + Clone>(
    ui: &mut Ui,
    cx: &mut Cx,
    label: String,
    options: Vec<(T, String)>,
    now: &T,
    shown_as: String,
    set: impl Fn(&mut Settings, T),
) {
    let value = options
        .iter()
        .find(|(v, _)| v == now)
        .map(|(_, l)| l.clone())
        .unwrap_or(shown_as);
    if widgets::value_row(ui, &label, &value) {
        cx.p.sheet = Some(choice(label, &cx.core.settings, options, now, set));
    }
}

fn appearance(ui: &mut Ui, cx: &mut Cx, s: &mut Settings) {
    let langs = crate::i18n::available();
    let now = s.language.clone();
    let label = t("settings.language");
    choice_row(ui, cx, label, langs, &now, now.clone(), |s, v| {
        s.language = v
    });
    let themes = crate::theme::available();
    let now = s.theme.clone();
    let label = t("settings.theme");
    choice_row(ui, cx, label, themes, &now, now.clone(), |s, v| s.theme = v);
    let mut fonts = vec![(String::new(), t("settings.font_default"))];
    fonts.extend(
        crate::fonts::available()
            .iter()
            .map(|f| (f.clone(), f.clone())),
    );
    let now = s.font.clone();
    let label = t("settings.font");
    choice_row(ui, cx, label, fonts, &now, now.clone(), |s, v| s.font = v);
    let cjk = vec![
        (CjkFont::Auto, t("settings.cjk_auto")),
        (CjkFont::Always, t("settings.cjk_always")),
        (CjkFont::Never, t("settings.cjk_never")),
    ];
    let now = s.cjk_font;
    let label = t("settings.cjk");
    choice_row(ui, cx, label, cjk, &now, String::new(), |s, v| {
        s.cjk_font = v
    });

    widgets::section(ui, &t("settings.accent"));
    let pal = palette(ui);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for hex in crate::theme::ACCENT_PRESETS {
            let Some(c) = crate::theme::parse_color(hex) else {
                continue;
            };
            let (r, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
            ui.painter().circle_filled(r.center(), 15.0, c);
            if s.accent.eq_ignore_ascii_case(hex) || (s.accent.is_empty() && pal.accent == c) {
                let ring = egui::Stroke::new(2.5_f32, pal.text);
                ui.painter().circle_stroke(r.center(), 18.0, ring);
            }
            if resp.clicked() {
                s.accent = hex.to_string();
            }
        }
    });
    ui.horizontal(|ui| {
        let mut rgb = [pal.accent.r(), pal.accent.g(), pal.accent.b()];
        ui.label(t("settings.accent_custom"));
        if egui::color_picker::color_edit_button_srgb(ui, &mut rgb).changed() {
            s.accent = crate::theme::to_hex(egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
        }
    });
    if !s.accent.is_empty() && widgets::button(ui, None, &t("settings.accent_reset"), false) {
        s.accent.clear();
    }

    let name_of = |name: &str| {
        if name.is_empty() {
            t("settings.pattern_none")
        } else {
            t(&format!("settings.pattern_{name}"))
        }
    };
    widgets::section(ui, &t("settings.pattern"));
    ui.label(muted(ui, name_of(&s.pattern)));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for name in std::iter::once("").chain(pattern::PATTERNS) {
            if pattern::preview(ui, name, pal.accent, s.pattern == name).clicked() {
                s.pattern = name.to_string();
            }
        }
    });

    widgets::section(ui, &t("settings.album_size"));
    ui.scope(|ui| {
        ui.spacing_mut().slider_width = ui.available_width() - 8.0;
        // Small covers on the left, as on the desktop.
        ui.add(egui::Slider::new(&mut s.album_tile, 120.0..=240.0).show_value(false));
    });
    ui.add_space(12.0);
    let folder = crate::paths::user_dir()
        .unwrap_or_else(|| crate::paths::data_dir().to_path_buf())
        .display()
        .to_string();
    widgets::hint(ui, &tf("settings.locale_hint", &[("folder", &folder)]));
}

fn online(ui: &mut Ui, cx: &mut Cx, s: &mut Settings) {
    widgets::switch(ui, &mut s.online_lookup, &t("settings.online_lookup"));
    widgets::hint(ui, &t("settings.online_hint"));
    ui.add_enabled_ui(s.online_lookup, |ui| {
        widgets::switch(ui, &mut s.lookup_on_import, &t("settings.lookup_on_import"));
        widgets::switch(ui, &mut s.fetch_covers, &t("settings.fetch_covers"));
        ui.add_space(6.0);
        if widgets::button(ui, None, &t("settings.lookup_all"), false) {
            cx.out.push(Cmd::LookupAllMissing);
        }
    });
}

fn library(ui: &mut Ui, cx: &mut Cx, s: &mut Settings) {
    let core = cx.core;
    ui.label(muted(ui, tn("count.songs", core.lib.tracks.len() as u64)));
    super::library::access_card(ui);
    widgets::switch(ui, &mut s.save_to_files, &t("settings.save_to_files"));
    widgets::hint(ui, &t("settings.save_to_files_hint"));
    ui.add_space(6.0);
    let modes = vec![
        (ImportMode::Leave, t("settings.import_leave")),
        (ImportMode::Copy, t("settings.import_copy")),
        (ImportMode::Move, t("settings.import_move")),
    ];
    let now = s.import_mode;
    let label = t("settings.import_mode");
    choice_row(ui, cx, label, modes, &now, String::new(), |s, v| {
        s.import_mode = v
    });
    if s.import_mode != ImportMode::Leave {
        let folder = s.download_folder().display().to_string();
        widgets::hint(ui, &tf("settings.import_where", &[("folder", &folder)]));
    }
    ui.add_space(10.0);
    if widgets::button(ui, None, &t("settings.rescan"), false) {
        cx.out.push(Cmd::Rescan);
    }
    if widgets::button(ui, None, &t("settings.remove_missing"), false) {
        cx.st.dialog = Some(Dialog::Confirm {
            text: t("confirm.remove_missing"),
            ok_label: t("confirm.remove_ok"),
            cmd: Cmd::RemoveMissing,
        });
    }
    if widgets::button(ui, None, &t("settings.open_data"), false) {
        cx.out.push(Cmd::OpenDataFolder);
    }
    ui.add_space(4.0);
    widgets::hint(ui, &t("settings.files_untouched"));
    widgets::hint(ui, &crate::paths::data_dir().display().to_string());
}

/// A program Tetplayer uses, and where it is.
fn tool(ui: &mut Ui, name: &str, about: &str, missing: bool) {
    ui.label(name);
    let text = if missing {
        RichText::new(about)
            .color(palette(ui).danger)
            .text_style(egui::TextStyle::Small)
    } else {
        muted(ui, about).text_style(egui::TextStyle::Small)
    };
    ui.add(egui::Label::new(text).wrap());
    ui.add_space(6.0);
}

fn downloads(ui: &mut Ui, cx: &mut Cx, s: &mut Settings) {
    let core = cx.core;
    match (&core.tools.ytdlp, &core.ytdlp_version) {
        (Some(p), v) => {
            let v = v.clone().unwrap_or_default();
            tool(ui, "yt-dlp", &format!("{v}  {}", p.display()), false);
        }
        (None, _) => tool(ui, "yt-dlp", &t("settings.ytdlp_missing"), true),
    }
    if let Some(b) = &core.tool_busy {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(muted(ui, b));
        });
    } else if core.tools.ytdlp.is_some() {
        if widgets::button(ui, None, &t("settings.ytdlp_update"), false) {
            cx.out.push(Cmd::UpdateYtDlp);
        }
    } else if widgets::button(ui, None, &t("download.install_ytdlp"), false) {
        cx.out.push(Cmd::InstallYtDlp);
    }
    if widgets::button(ui, None, &t("download.choose_ytdlp"), false) {
        cx.out.push(Cmd::PickYtDlp);
    }
    if !s.ytdlp_path.is_empty() && widgets::button(ui, None, &t("phone.settings.own_ytdlp"), false)
    {
        s.ytdlp_path.clear();
    }
    ui.add_space(8.0);
    match &core.tools.js {
        Some(js) => {
            let about = format!("{}  {}", js.name(), js.path.display());
            tool(ui, &t("settings.js_runtime"), &about, false);
        }
        None => tool(
            ui,
            &t("settings.js_runtime"),
            &t("settings.js_missing"),
            true,
        ),
    }
    match &core.tools.ffmpeg {
        Some(p) => tool(ui, "ffmpeg", &p.display().to_string(), false),
        None => tool(ui, "ffmpeg", &t("settings.ffmpeg_missing"), true),
    }

    let folder = s.download_folder().display().to_string();
    if widgets::value_row(ui, &t("download.save_to"), &folder) {
        cx.out.push(Cmd::PickDownloadFolder);
    }
    let format = match s.download_format {
        crate::ytdlp::Format::Opus => t("download.format_opus"),
        crate::ytdlp::Format::M4a => t("download.format_m4a"),
        crate::ytdlp::Format::Mp3 => t("download.format_mp3"),
    };
    if widgets::value_row(ui, &t("download.format"), &format) {
        cx.p.sheet = Some(super::download::format_choices(cx));
    }
    widgets::switch(ui, &mut s.album_folders, &t("settings.album_folders_on"));
    if s.album_folders && widgets::button(ui, None, &t("settings.sort_folders"), false) {
        cx.out.push(Cmd::SortIntoAlbumFolders);
    }
    ui.add_space(8.0);
    let hint = t("settings.proxy_placeholder");
    widgets::field(ui, &t("settings.proxy"), &mut s.proxy, &hint);
    widgets::hint(ui, &t("settings.proxy_hint"));
    ui.add_space(8.0);
    widgets::hint(ui, &t("settings.downloads_hint"));
}

fn plugins(ui: &mut Ui, cx: &mut Cx, s: &mut Settings) {
    let core = cx.core;
    let changed = cx.p.plugins_then.as_ref().is_some_and(|(off, on)| {
        let same =
            |a: &[String], b: &[String]| a.len() == b.len() && a.iter().all(|x| b.contains(x));
        !same(off, &s.disabled_plugins) || !same(on, &s.enabled_plugins)
    });
    if changed {
        widgets::card(ui, |ui| {
            ui.add(egui::Label::new(t("settings.restart_plugins")).wrap());
            ui.add_space(4.0);
            if widgets::button(ui, None, &t("phone.settings.restart"), true) {
                cx.out.push(Cmd::Restart);
            }
        });
        ui.add_space(8.0);
    }
    if core.plugins.is_empty() {
        widgets::hint(ui, &t("settings.no_plugins"));
    }
    for (id, name, by, about, error, default_on) in &core.plugins {
        // Plugins that start off are tracked in their own list.
        let list = if *default_on {
            &mut s.disabled_plugins
        } else {
            &mut s.enabled_plugins
        };
        let mut on = list.contains(id) != *default_on;
        if widgets::switch(ui, &mut on, name) {
            if list.contains(id) {
                list.retain(|x| x != id);
            } else {
                list.push(id.clone());
            }
        }
        widgets::hint(ui, by);
        if !about.is_empty() {
            ui.add(egui::Label::new(muted(ui, about)).wrap());
        }
        if let Some(e) = error {
            let text = RichText::new(e).color(palette(ui).danger);
            ui.add(egui::Label::new(text).wrap().selectable(true));
        }
        ui.add_space(8.0);
    }
    widgets::hint(ui, &t("settings.plugins_hint"));
    if let Some(dir) = crate::paths::user_dir() {
        let folder = dir.join("plugins").display().to_string();
        widgets::hint(
            ui,
            &tf("phone.settings.plugin_folder", &[("folder", &folder)]),
        );
    }
    widgets::switch(ui, &mut cx.st.show_plugin_log, &t("settings.plugin_log"));
    if cx.st.show_plugin_log {
        let pal = palette(ui);
        egui::Frame::new()
            .fill(pal.surface)
            .inner_margin(egui::Margin::same(10))
            .corner_radius(CornerRadius::same(pal.radius))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if core.plugin_log.is_empty() {
                    ui.label(muted(ui, t("settings.plugin_log_empty")));
                }
                for line in &core.plugin_log {
                    let text = RichText::new(line).monospace().size(pal.small_size);
                    ui.add(egui::Label::new(text).wrap().selectable(true));
                }
            });
    }
}
