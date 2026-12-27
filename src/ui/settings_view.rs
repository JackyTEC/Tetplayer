use eframe::egui::{self, RichText, Ui};

use super::{muted, palette, secondary_button, strong, title, Cmd, Dialog, UiState};
use crate::app::Core;
use crate::i18n::{t, tf, tn};
use crate::settings::CjkFont;

fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(26.0);
    ui.label(strong(text).size(palette(ui).heading_size - 2.0));
    ui.add_space(8.0);
}

fn hint(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(muted(ui, text).text_style(egui::TextStyle::Small)).wrap());
    ui.add_space(4.0);
}

pub fn show(ui: &mut Ui, core: &Core, st: &mut UiState, out: &mut Vec<Cmd>) {
    let mut draft = st
        .settings_draft
        .take()
        .unwrap_or_else(|| core.settings.clone());
    let before = format!("{:?}", draft);

    ui.label(title(t("settings.title")));
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(720.0);

            heading(ui, &t("settings.appearance"));
            egui::Grid::new("appearance")
                .num_columns(2)
                .spacing([24.0, 10.0])
                .show(ui, |ui| {
                    ui.label(t("settings.language"));
                    let langs = crate::i18n::available();
                    let current = langs
                        .iter()
                        .find(|(c, _)| *c == draft.language)
                        .map(|x| x.1.clone())
                        .unwrap_or(draft.language.clone());
                    egui::ComboBox::from_id_salt("lang")
                        .selected_text(current)
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            for (code, name) in &langs {
                                ui.selectable_value(&mut draft.language, code.clone(), name);
                            }
                        });
                    ui.end_row();
                    ui.label(t("settings.theme"));
                    let themes = crate::theme::available();
                    let current = themes
                        .iter()
                        .find(|(c, _)| *c == draft.theme)
                        .map(|x| x.1.clone())
                        .unwrap_or(draft.theme.clone());
                    egui::ComboBox::from_id_salt("theme")
                        .selected_text(current)
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            for (stem, name) in &themes {
                                ui.selectable_value(&mut draft.theme, stem.clone(), name);
                            }
                        });
                    ui.end_row();
                    ui.label(t("settings.accent"));
                    ui.horizontal_wrapped(|ui| {
                        let pal = palette(ui);
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for hex in crate::theme::ACCENT_PRESETS {
                            let Some(c) = crate::theme::parse_color(hex) else {
                                continue;
                            };
                            let (r, resp) = ui
                                .allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::click());
                            ui.painter().circle_filled(r.center(), 10.0, c);
                            if draft.accent.eq_ignore_ascii_case(hex)
                                || (draft.accent.is_empty() && pal.accent == c)
                            {
                                ui.painter().circle_stroke(
                                    r.center(),
                                    10.5,
                                    egui::Stroke::new(2.0_f32, pal.text),
                                );
                            }
                            if resp
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(*hex)
                                .clicked()
                            {
                                draft.accent = hex.to_string();
                            }
                        }
                        ui.add_space(6.0);
                        let mut rgb = [pal.accent.r(), pal.accent.g(), pal.accent.b()];
                        if egui::color_picker::color_edit_button_srgb(ui, &mut rgb)
                            .on_hover_text(t("settings.accent_custom"))
                            .changed()
                        {
                            draft.accent = crate::theme::to_hex(egui::Color32::from_rgb(
                                rgb[0], rgb[1], rgb[2],
                            ));
                        }
                        if !draft.accent.is_empty()
                            && ui.small_button(t("settings.accent_reset")).clicked()
                        {
                            draft.accent.clear();
                        }
                    });
                    ui.end_row();
                    ui.label(t("settings.pattern"));
                    ui.horizontal(|ui| {
                        let accent = palette(ui).accent;
                        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                        for name in std::iter::once("").chain(super::pattern::PATTERNS) {
                            let label = if name.is_empty() {
                                t("settings.pattern_none")
                            } else {
                                t(&format!("settings.pattern_{name}"))
                            };
                            if super::pattern::preview(ui, name, accent, draft.pattern == name)
                                .on_hover_text(label)
                                .clicked()
                            {
                                draft.pattern = name.to_string();
                            }
                        }
                    });
                    ui.end_row();
                    ui.label(t("settings.font"));
                    let fonts = crate::fonts::available();
                    egui::ComboBox::from_id_salt("font")
                        .selected_text(if draft.font.is_empty() {
                            t("settings.font_default")
                        } else {
                            draft.font.clone()
                        })
                        .width(220.0)
                        .height(360.0)
                        .show_ui(ui, |ui| {
                            super::menu_style(ui);
                            ui.selectable_value(
                                &mut draft.font,
                                String::new(),
                                t("settings.font_default"),
                            );
                            for f in fonts {
                                ui.selectable_value(&mut draft.font, f.clone(), f);
                            }
                        });
                    ui.end_row();
                    ui.label(t("settings.album_size"));
                    ui.add(
                        egui::Slider::new(&mut draft.album_tile, 120.0..=240.0).show_value(false),
                    );
                    ui.end_row();
                    ui.label(t("settings.cjk"));
                    egui::ComboBox::from_id_salt("cjk")
                        .selected_text(match draft.cjk_font {
                            CjkFont::Auto => t("settings.cjk_auto"),
                            CjkFont::Always => t("settings.cjk_always"),
                            CjkFont::Never => t("settings.cjk_never"),
                        })
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut draft.cjk_font,
                                CjkFont::Auto,
                                t("settings.cjk_auto"),
                            );
                            ui.selectable_value(
                                &mut draft.cjk_font,
                                CjkFont::Always,
                                t("settings.cjk_always"),
                            );
                            ui.selectable_value(
                                &mut draft.cjk_font,
                                CjkFont::Never,
                                t("settings.cjk_never"),
                            );
                        });
                    ui.end_row();
                });
            hint(ui, &t("settings.locale_hint"));

            heading(ui, &t("settings.playback"));
            ui.checkbox(&mut draft.normalize, t("settings.normalize"));
            hint(ui, &t("settings.normalize_hint"));
            ui.horizontal(|ui| {
                ui.label(t("settings.count_play"));
                ui.add(
                    egui::Slider::new(&mut draft.count_play_after, 0.1..=1.0)
                        .custom_formatter(|v, _| format!("{:.0}%", v * 100.0)),
                );
            });
            hint(ui, &t("settings.count_play_hint"));

            heading(ui, &t("settings.online"));
            ui.checkbox(&mut draft.online_lookup, t("settings.online_lookup"));
            hint(ui, &t("settings.online_hint"));
            ui.add_enabled_ui(draft.online_lookup, |ui| {
                ui.checkbox(&mut draft.lookup_on_import, t("settings.lookup_on_import"));
                ui.checkbox(&mut draft.fetch_covers, t("settings.fetch_covers"));
                ui.add_space(6.0);
                if secondary_button(ui, None, &t("settings.lookup_all")).clicked() {
                    out.push(Cmd::LookupAllMissing);
                }
            });

            heading(ui, &t("settings.library"));
            ui.label(tn("count.songs", core.lib.tracks.len() as u64));
            ui.add_space(6.0);
            ui.checkbox(&mut draft.save_to_files, t("settings.save_to_files"));
            hint(ui, &t("settings.save_to_files_hint"));
            ui.add_space(12.0);
            ui.label(t("settings.import_mode"));
            ui.add_space(2.0);
            {
                use crate::settings::ImportMode;
                ui.radio_value(
                    &mut draft.import_mode,
                    ImportMode::Leave,
                    t("settings.import_leave"),
                );
                ui.radio_value(
                    &mut draft.import_mode,
                    ImportMode::Copy,
                    t("settings.import_copy"),
                );
                ui.radio_value(
                    &mut draft.import_mode,
                    ImportMode::Move,
                    t("settings.import_move"),
                );
            }
            if draft.import_mode != crate::settings::ImportMode::Leave {
                hint(
                    ui,
                    &tf(
                        "settings.import_where",
                        &[("folder", &draft.download_folder().display().to_string())],
                    ),
                );
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if secondary_button(ui, None, &t("settings.rescan")).clicked() {
                    out.push(Cmd::Rescan);
                }
                if secondary_button(ui, None, &t("settings.remove_missing")).clicked() {
                    st.dialog = Some(Dialog::Confirm {
                        text: t("confirm.remove_missing"),
                        ok_label: t("confirm.remove_ok"),
                        cmd: Cmd::RemoveMissing,
                    });
                }
                if secondary_button(ui, None, &t("settings.open_data")).clicked() {
                    out.push(Cmd::OpenDataFolder);
                }
            });
            hint(ui, &t("settings.files_untouched"));
            ui.label(muted(ui, crate::paths::data_dir().display().to_string()).monospace());

            heading(ui, &t("settings.downloads"));
            egui::Grid::new("downloads")
                .num_columns(2)
                .spacing([24.0, 10.0])
                .show(ui, |ui| {
                    ui.label("yt-dlp");
                    ui.horizontal_wrapped(|ui| match (&core.tools.ytdlp, &core.ytdlp_version) {
                        (Some(p), v) => {
                            let v = v.clone().unwrap_or_default();
                            ui.label(muted(ui, format!("{v}  {}", p.display())));
                        }
                        (None, _) => {
                            ui.label(
                                RichText::new(t("settings.ytdlp_missing"))
                                    .color(palette(ui).danger),
                            );
                        }
                    });
                    ui.end_row();
                    ui.label("");
                    ui.horizontal_wrapped(|ui| {
                        let busy = core.tool_busy.is_some();
                        if let Some(b) = &core.tool_busy {
                            ui.spinner();
                            ui.label(muted(ui, b));
                        } else if core.tools.ytdlp.is_some() {
                            if secondary_button(ui, None, &t("settings.ytdlp_update")).clicked() {
                                out.push(Cmd::UpdateYtDlp);
                            }
                        } else if ui
                            .add_enabled_ui(!busy, |ui| {
                                secondary_button(ui, None, &t("download.install_ytdlp"))
                            })
                            .inner
                            .clicked()
                        {
                            out.push(Cmd::InstallYtDlp);
                        }
                        if secondary_button(ui, None, &t("download.choose_ytdlp")).clicked() {
                            out.push(Cmd::PickYtDlp);
                        }
                    });
                    ui.end_row();
                    ui.label(t("settings.js_runtime"));
                    ui.horizontal_wrapped(|ui| match &core.tools.js {
                        Some(js) => {
                            ui.label(muted(ui, format!("{}  {}", js.name(), js.path.display())));
                        }
                        None => {
                            ui.add(egui::Label::new(muted(ui, t("settings.js_missing"))).wrap());
                            let busy = core.tool_busy.is_some();
                            if ui
                                .add_enabled_ui(!busy, |ui| {
                                    secondary_button(ui, None, &t("download.install_deno"))
                                })
                                .inner
                                .clicked()
                            {
                                out.push(Cmd::InstallDeno);
                            }
                        }
                    });
                    ui.end_row();
                    ui.label("ffmpeg");
                    ui.horizontal_wrapped(|ui| match &core.tools.ffmpeg {
                        Some(p) => {
                            ui.label(muted(ui, p.display().to_string()));
                        }
                        None if cfg!(windows) => {
                            ui.label(muted(ui, t("settings.ytdlp_missing")));
                            let busy = core.tool_busy.is_some();
                            if ui
                                .add_enabled_ui(!busy, |ui| {
                                    secondary_button(ui, None, &t("download.install_ffmpeg"))
                                })
                                .inner
                                .clicked()
                            {
                                out.push(Cmd::InstallFfmpeg);
                            }
                        }
                        None => {
                            ui.add(
                                egui::Label::new(muted(ui, t("settings.ffmpeg_missing"))).wrap(),
                            );
                        }
                    });
                    ui.end_row();
                    ui.label(t("download.save_to"));
                    ui.horizontal(|ui| {
                        ui.label(muted(ui, draft.download_folder().display().to_string()));
                        if ui.small_button(t("download.change")).clicked() {
                            out.push(Cmd::PickDownloadFolder);
                        }
                    });
                    ui.end_row();
                    ui.label(t("settings.album_folders"));
                    ui.vertical(|ui| {
                        ui.checkbox(&mut draft.album_folders, t("settings.album_folders_on"));
                        if draft.album_folders && ui.button(t("settings.sort_folders")).clicked() {
                            out.push(Cmd::SortIntoAlbumFolders);
                        }
                    });
                    ui.end_row();
                    ui.label(t("download.format"));
                    let label = |f: crate::ytdlp::Format| match f {
                        crate::ytdlp::Format::Opus => t("download.format_opus"),
                        crate::ytdlp::Format::M4a => t("download.format_m4a"),
                        crate::ytdlp::Format::Mp3 => t("download.format_mp3"),
                    };
                    egui::ComboBox::from_id_salt("dl-default-format")
                        .selected_text(label(draft.download_format))
                        .width(260.0)
                        .show_ui(ui, |ui| {
                            for f in [
                                crate::ytdlp::Format::Opus,
                                crate::ytdlp::Format::M4a,
                                crate::ytdlp::Format::Mp3,
                            ] {
                                ui.selectable_value(&mut draft.download_format, f, label(f));
                            }
                        });
                    ui.end_row();
                    ui.label(t("settings.proxy"));
                    ui.add(
                        egui::TextEdit::singleline(&mut draft.proxy)
                            .margin(super::FIELD_MARGIN)
                            .hint_text(super::placeholder(ui, t("settings.proxy_placeholder")))
                            .desired_width(260.0),
                    );
                    ui.end_row();
                });
            hint(ui, &t("settings.proxy_hint"));
            hint(ui, &t("settings.downloads_hint"));

            heading(ui, &t("settings.media_keys"));
            ui.label(if core.media_available {
                t("settings.media_on")
            } else {
                t("settings.media_off")
            });

            heading(ui, &t("settings.plugins"));
            if core.plugins.is_empty() {
                hint(ui, &t("settings.no_plugins"));
            }
            for p in &core.plugins {
                ui.horizontal(|ui| {
                    let mut on = !draft.disabled_plugins.contains(&p.0);
                    if ui.checkbox(&mut on, RichText::new(&p.1).strong()).changed() {
                        if on {
                            draft.disabled_plugins.retain(|x| x != &p.0);
                        } else {
                            draft.disabled_plugins.push(p.0.clone());
                        }
                    }
                    ui.label(muted(ui, &p.2));
                });
                if !p.3.is_empty() {
                    ui.add(egui::Label::new(muted(ui, &p.3)).wrap());
                }
                if let Some(e) = &p.4 {
                    ui.add(
                        egui::Label::new(RichText::new(e).color(palette(ui).danger))
                            .wrap()
                            .selectable(true),
                    );
                }
                ui.add_space(6.0);
            }
            hint(ui, &t("settings.plugins_hint"));
            ui.checkbox(&mut st.show_plugin_log, t("settings.plugin_log"));
            if st.show_plugin_log {
                egui::Frame::new()
                    .fill(palette(ui).surface)
                    .inner_margin(egui::Margin::same(10))
                    .corner_radius(egui::CornerRadius::same(palette(ui).radius))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        let area = egui::ScrollArea::vertical()
                            .max_height(220.0)
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                if core.plugin_log.is_empty() {
                                    ui.label(muted(ui, t("settings.plugin_log_empty")));
                                }
                                for line in &core.plugin_log {
                                    ui.label(RichText::new(line).monospace());
                                }
                            });
                        super::hold_scroll(ui, &area);
                    });
            }

            heading(ui, &t("settings.about"));
            ui.label(format!("Tetplayer {}", env!("CARGO_PKG_VERSION")));
            if ui.link(crate::APP_URL).clicked() {
                out.push(Cmd::OpenUrl(crate::APP_URL.to_string()));
            }
            hint(ui, &t("settings.about_body"));
            ui.add_space(30.0);
        });

    if format!("{:?}", draft) != before {
        out.push(Cmd::ApplySettings(Box::new(draft)));
    } else {
        st.settings_draft = None;
    }
}
