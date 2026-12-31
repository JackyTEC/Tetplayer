//! "Download from a link", laid out for a phone. What is suggested, chosen
//! and downloaded is worked out in `ui/download.rs`, shared with the desktop.

use egui::{vec2, RichText, Ui};

use super::sheets::Sheet;
use super::widgets::{self, Lead};
use super::Cx;
use crate::i18n::{t, tf};
use crate::ui::download::{self, CoverMode, DownloadForm};
use crate::ui::icons::Icon;
use crate::ui::{muted, palette, strong, Cmd, Dialog};
use crate::ytdlp::{Format, State, VideoInfo};

pub fn page(ui: &mut Ui, cx: &mut Cx, mut f: Box<DownloadForm>) {
    if f.adjusting() {
        adjust(ui, cx, &mut f);
        cx.st.dialog = Some(Dialog::Download(f));
        return;
    }
    let close = widgets::app_bar(ui, cx, Lead::Close, &t("download.title"), |_| {});
    let mut keep = !close;
    widgets::scroll(ui, "download", |ui| {
        widgets::pad(ui, |ui| {
            ui.add_space(10.0);
            body(ui, cx, &mut f, &mut keep);
            ui.add_space(30.0);
        });
    });
    if keep {
        cx.st.dialog = Some(Dialog::Download(f));
    } else if matches!(cx.core.download, State::Done { .. }) {
        cx.out.push(Cmd::ClearDownload);
    }
}

fn wrapped(ui: &mut Ui, text: impl Into<egui::WidgetText>) {
    ui.add(egui::Label::new(text).wrap());
}

fn waiting(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(text);
    });
}

fn body(ui: &mut Ui, cx: &mut Cx, f: &mut DownloadForm, keep: &mut bool) {
    let core = cx.core;
    let state = &core.download;
    let busy = state.busy();
    if !matches!(state, State::Failed(_)) {
        ui.data_mut(|d| d.remove::<bool>(egui::Id::new("dl-log-copied")));
    }

    // yt-dlp is set up on its own with the first link; ask only if that failed.
    if core.tools.ytdlp.is_none() && core.setup_failed && !busy {
        ui.label(strong(t("download.need_ytdlp")));
        wrapped(ui, muted(ui, t("download.need_ytdlp_body")));
        ui.add_space(10.0);
        let setting_up = core.tool_busy.is_some();
        ui.add_enabled_ui(!setting_up, |ui| {
            let label = if setting_up {
                t("download.installing")
            } else {
                t("download.install_ytdlp")
            };
            if widgets::button(ui, Some(Icon::Download), &label, true) {
                cx.out.push(Cmd::InstallYtDlp);
            }
        });
        if widgets::button(ui, None, &t("download.choose_ytdlp"), false) {
            cx.out.push(Cmd::PickYtDlp);
        }
        if setting_up {
            ui.spinner();
        }
        return;
    }

    // Link
    let mut enter = false;
    ui.add_enabled_ui(!busy, |ui| {
        let r = widgets::text_box(ui, &mut f.url, &t("download.url_hint"), false);
        enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let w = (ui.available_width() - 10.0) / 2.0;
            if widgets::wide_button(ui, w, None, &t("phone.download.paste"), false).clicked() {
                f.url.clear();
                r.request_focus();
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            }
            let has = !f.url.trim().is_empty();
            let main = !matches!(state, State::Ready(_));
            ui.add_enabled_ui(has, |ui| {
                let label = t("download.get_details");
                enter |= widgets::wide_button(ui, w, None, &label, main).clicked();
            });
        });
    });
    if enter && !busy && !f.url.trim().is_empty() {
        f.built_for.clear();
        ui.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        cx.out.push(Cmd::FetchVideo(f.url.trim().to_string()));
    }
    ui.add_space(12.0);

    match state {
        State::Idle => wrapped(ui, muted(ui, t("download.intro"))),
        State::SettingUp => {
            waiting(ui, &t("download.setting_up"));
            wrapped(ui, muted(ui, t("download.setting_up_hint")));
        }
        State::Fetching => waiting(ui, &t("download.fetching")),
        State::Failed(e) => failed(ui, cx, e),
        State::Downloading {
            title,
            progress,
            converting,
            retrying,
        } => {
            wrapped(ui, strong(title));
            ui.add_space(6.0);
            if *retrying {
                wrapped(ui, muted(ui, t("download.retrying")));
            }
            let text = if *converting {
                t("download.converting")
            } else {
                format!("{:.0}%", progress * 100.0)
            };
            ui.scope(|ui| {
                // The bar's track is the page's colour otherwise.
                ui.visuals_mut().extreme_bg_color = palette(ui).surface;
                let done = if *converting { 1.0 } else { *progress };
                ui.add(egui::ProgressBar::new(done).text(text).desired_height(36.0));
            });
            widgets::hint(ui, &t("download.hide_hint"));
            ui.add_space(10.0);
            if widgets::button(ui, None, &t("download.cancel"), false) {
                cx.out.push(Cmd::CancelDownload);
            }
        }
        State::Done { path, warning } => {
            wrapped(ui, strong(t("download.done")));
            wrapped(ui, muted(ui, path.display().to_string()));
            if let Some(w) = warning {
                let text = tf("download.tag_warning", &[("error", w)]);
                let c = palette(ui).danger;
                ui.add(
                    egui::Label::new(RichText::new(text).color(c))
                        .wrap()
                        .selectable(true),
                );
            }
            ui.add_space(12.0);
            if widgets::button(ui, None, &t("download.another"), true) {
                f.url.clear();
                cx.out.push(Cmd::ClearDownload);
            }
            if widgets::button(ui, None, &t("common.close"), false) {
                *keep = false;
            }
        }
        State::Ready(info) => {
            if f.built_for != info.url {
                f.build(ui.ctx(), info);
            }
            review(ui, cx, f, info);
        }
    }
}

fn failed(ui: &mut Ui, cx: &mut Cx, error: &str) {
    let core = cx.core;
    let red = palette(ui).danger;
    if error == "playlist" {
        return wrapped(ui, RichText::new(t("download.playlist")).color(red));
    }
    let forbidden = crate::ytdlp::is_forbidden(error);
    if forbidden {
        wrapped(ui, strong(t("download.forbidden")));
    }
    ui.add(
        egui::Label::new(RichText::new(tf("download.failed", &[("error", &error)])).color(red))
            .wrap()
            .selectable(true),
    );
    ui.add_space(6.0);
    if forbidden && core.tools.js.is_none() {
        wrapped(ui, muted(ui, t("download.forbidden_no_js")));
    } else if forbidden {
        wrapped(ui, muted(ui, t("download.forbidden_hint")));
    } else {
        wrapped(ui, muted(ui, t("download.failed_hint")));
        if core.tool_busy.is_some() {
            waiting(ui, &t("settings.ytdlp_updating"));
        } else if core.tools.ytdlp.is_some()
            && widgets::button(ui, None, &t("settings.ytdlp_update"), false)
        {
            cx.out.push(Cmd::UpdateYtDlp);
        }
    }
    download::log_button(ui);
}

/// Buttons next to each other of which one is selected.
fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, String, bool)]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let n = options.len() as f32;
        let w = (ui.available_width() - 6.0 * (n - 1.0)) / n;
        for (v, label, enabled) in options {
            ui.add_enabled_ui(*enabled, |ui| {
                if widgets::wide_button(ui, w, None, label, *value == *v).clicked() {
                    *value = *v;
                }
            });
        }
    });
}

fn review(ui: &mut Ui, cx: &mut Cx, f: &mut DownloadForm, info: &VideoInfo) {
    let core = cx.core;
    let has_ffmpeg = core.tools.ffmpeg.is_some();
    wrapped(ui, strong(&info.title));
    let about = download::about_video(info);
    if !about.is_empty() {
        wrapped(ui, muted(ui, about.join("  ·  ")));
    }

    widgets::section(ui, &t("download.cover"));
    let size = (ui.available_width() * 0.7).min(280.0);
    ui.vertical_centered(|ui| {
        if download::cover_preview(ui, f, size).clicked() {
            f.adjusting = Some(f.crop);
        }
    });
    ui.add_space(4.0);
    let has_pic = f.picture.is_some();
    let mut mode = f.cover;
    segmented(
        ui,
        &mut mode,
        &[
            (CoverMode::Crop, t("download.cover_square"), has_pic),
            (CoverMode::Whole, t("download.cover_full"), has_pic),
            (CoverMode::None, t("download.cover_none"), true),
        ],
    );
    f.cover = mode;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let w = (ui.available_width() - 6.0) / 2.0;
        ui.add_enabled_ui(f.cover == CoverMode::Crop && has_pic, |ui| {
            if widgets::wide_button(ui, w, None, &t("download.adjust"), false).clicked() {
                f.adjusting = Some(f.crop);
            }
        });
        if widgets::wide_button(ui, w, None, &t("download.other_picture"), false).clicked() {
            cx.out.push(Cmd::PickDownloadCover);
        }
    });

    widgets::section(ui, &t("download.details"));
    widgets::hint(ui, &t("download.choose"));
    for c in f.choices.iter_mut() {
        widgets::switch(ui, &mut c.on, &t(&format!("field.{}", c.field)));
        if !c.on {
            continue;
        }
        if c.field == "comment" {
            // Descriptions can be very long; keep the box a fixed size.
            egui::ScrollArea::vertical()
                .id_salt("dl-comment")
                .max_height(180.0)
                .show(ui, |ui| widgets::text_box(ui, &mut c.value, "", true));
        } else {
            widgets::text_box(ui, &mut c.value, "", false);
        }
        if !c.note.is_empty() {
            widgets::hint(ui, &c.note);
        }
        ui.add_space(4.0);
    }
    widgets::switch(ui, &mut f.keep_source, &t("download.keep_source"));
    let link = if info.channel.is_empty() {
        info.url.clone()
    } else {
        format!("{}  ·  {}", info.channel, info.url)
    };
    ui.add(egui::Label::new(muted(ui, link)).truncate());
    widgets::hint(ui, &t("download.note.source"));

    widgets::section(ui, &t("download.file"));
    if core.tools.js.is_none() && crate::ytdlp::is_youtube(&info.url) {
        widgets::card(ui, |ui| wrapped(ui, t("download.no_js")));
        ui.add_space(6.0);
    }
    let preferred = f.format.unwrap_or(core.settings.download_format);
    let mut format = f.usable_format(core);
    ui.label(muted(ui, t("download.format")).text_style(egui::TextStyle::Small));
    segmented(
        ui,
        &mut format,
        &[
            (Format::Opus, t("download.format_opus"), has_ffmpeg),
            (Format::M4a, t("download.format_m4a"), true),
            (Format::Mp3, t("download.format_mp3"), has_ffmpeg),
        ],
    );
    if format != preferred {
        f.format = Some(format);
    }
    let tip = match format {
        Format::Opus => t("download.format_opus_tip"),
        Format::M4a => t("download.format_m4a_tip"),
        Format::Mp3 => t("download.format_mp3_tip"),
    };
    widgets::hint(ui, &tip);
    if !has_ffmpeg {
        widgets::hint(ui, &t("download.no_ffmpeg"));
    }
    let folder = core.settings.download_folder().display().to_string();
    if widgets::value_row(ui, &t("download.save_to"), &folder) {
        cx.out.push(Cmd::PickDownloadFolder);
    }
    if core.settings.online_lookup {
        widgets::switch(ui, &mut f.lookup_after, &t("download.lookup_after"));
    }
    ui.add_space(12.0);
    if widgets::button(ui, Some(Icon::Download), &t("download.download"), true) {
        let req = f.request(core, info, format);
        cx.out.push(Cmd::StartDownload(Box::new(req)));
    }
}

/// Moving and resizing the square that becomes the cover.
fn adjust(ui: &mut Ui, cx: &mut Cx, f: &mut DownloadForm) {
    let mut done = false;
    let title = t("download.adjust_title");
    if widgets::app_bar(ui, cx, Lead::Close, &title, |ui| {
        done = super::forms::bar_action(ui, &t("download.adjust_done"));
    }) {
        f.cancel_adjusting();
        return;
    }
    if done {
        f.adjusting = None;
        f.drag = None;
        return;
    }
    widgets::pad(ui, |ui| {
        ui.add_space(8.0);
        widgets::hint(ui, &t("download.crop_hint"));
        ui.add_space(12.0);
        let w = ui.available_width() - 24.0;
        let h = (ui.available_height() - 80.0).clamp(120.0, w * 1.2);
        ui.vertical_centered(|ui| download::crop_editor(ui, f, vec2(w, h), 20.0));
        ui.add_space(16.0);
        if widgets::button(ui, None, &t("download.adjust_reset"), false) {
            f.reset_crop();
        }
    });
}

/// Shown in Settings too, for the format new downloads start with.
pub fn format_choices(cx: &Cx) -> Sheet {
    let settings = &cx.core.settings;
    let all = [
        (Format::Opus, t("download.format_opus")),
        (Format::M4a, t("download.format_m4a")),
        (Format::Mp3, t("download.format_mp3")),
    ];
    let current = all.iter().position(|(f, _)| *f == settings.download_format);
    let options = all
        .into_iter()
        .map(|(f, label)| {
            let mut s = settings.clone();
            s.download_format = f;
            (label, Cmd::ApplySettings(Box::new(s)))
        })
        .collect();
    Sheet::Choice {
        title: t("download.format"),
        options,
        current,
    }
}
