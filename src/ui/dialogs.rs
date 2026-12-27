//! Modal dialogs: edit details, name a playlist or album, confirm.

use eframe::egui::{self, vec2, RichText};

use super::{muted, Cmd, Dialog, UiState};
use crate::app::Core;
use crate::i18n::{t, tn};
use crate::library::track::EDITABLE_FIELDS;

pub struct EditDialog {
    pub ids: Vec<i64>,
    /// (field, original value or None when the selection differs, current text)
    pub fields: Vec<(String, Option<String>, String)>,
    pub write_file: bool,
}

impl EditDialog {
    pub fn new(core: &Core, ids: Vec<i64>) -> Self {
        let tracks: Vec<_> = ids.iter().filter_map(|i| core.lib.get(*i)).collect();
        let many = tracks.len() > 1;
        let fields = EDITABLE_FIELDS
            .iter()
            // Per-song fields make no sense when editing many songs at once.
            .filter(|f| {
                !many
                    || !matches!(
                        **f,
                        "title" | "track_no" | "source_url" | "source_uploader" | "comment"
                    )
            })
            .map(|f| {
                let first = tracks.first().map(|t| t.get_field(f)).unwrap_or_default();
                let same = tracks.iter().all(|t| t.get_field(f) == first);
                if same {
                    (f.to_string(), Some(first.clone()), first)
                } else {
                    (f.to_string(), None, String::new())
                }
            })
            .collect();
        Self {
            ids,
            fields,
            write_file: core.settings.save_to_files,
        }
    }
}

pub enum NameKind {
    NewPlaylist(Vec<i64>),
    RenamePlaylist(i64),
    NewAlbum(Vec<i64>),
    /// A text box a plugin asked for with `tet.ask`.
    PluginAsk {
        id: u64,
        title: String,
        label: String,
    },
}

pub struct NameDialog {
    pub kind: NameKind,
    pub text: String,
    pub text2: String,
    pub focus: bool,
}

impl NameDialog {
    pub fn new_playlist(tracks: Vec<i64>) -> Self {
        Self {
            kind: NameKind::NewPlaylist(tracks),
            text: String::new(),
            text2: String::new(),
            focus: true,
        }
    }
    pub fn rename_playlist(id: i64, name: &str) -> Self {
        Self {
            kind: NameKind::RenamePlaylist(id),
            text: name.to_string(),
            text2: String::new(),
            focus: true,
        }
    }
    pub fn plugin_ask(id: u64, title: String, label: String) -> Self {
        Self {
            kind: NameKind::PluginAsk { id, title, label },
            text: String::new(),
            text2: String::new(),
            focus: true,
        }
    }
    pub fn new_album(tracks: Vec<i64>) -> Self {
        Self {
            kind: NameKind::NewAlbum(tracks),
            text: String::new(),
            text2: String::new(),
            focus: true,
        }
    }
}

fn window(title: &str) -> egui::Window<'static> {
    egui::Window::new(title.to_string())
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, -40.0))
        .min_width(380.0)
}

pub fn show(ctx: &egui::Context, core: &Core, st: &mut UiState, out: &mut Vec<Cmd>) {
    let Some(dialog) = st.dialog.take() else {
        return;
    };
    // Menus that opened the dialog should not float above it.
    ctx.memory_mut(|m| m.close_popup());
    let pal = super::palette_ctx(ctx);
    // Dim the app behind the dialog.
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("modal-dim"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let resp = ui.allocate_rect(screen, egui::Sense::click());
            ui.painter().rect_filled(
                screen,
                0.0,
                egui::Color32::from_black_alpha(if pal.dark { 110 } else { 60 }),
            );
            let _ = resp;
        });

    let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
    let mut keep = !escape;

    match dialog {
        Dialog::Edit(mut d) => {
            let heading = if d.ids.len() == 1 {
                t("edit.title")
            } else {
                tn("edit.title_many", d.ids.len() as u64)
            };
            window(&heading)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Grid::new("edit-grid")
                        .num_columns(2)
                        .spacing([16.0, 8.0])
                        .show(ui, |ui| {
                            for (field, original, text) in d.fields.iter_mut() {
                                ui.label(t(&format!("field.{field}")));
                                let hint = if original.is_none() {
                                    t("edit.mixed")
                                } else {
                                    String::new()
                                };
                                ui.add(
                                    egui::TextEdit::singleline(text)
                                        .margin(super::FIELD_MARGIN)
                                        .hint_text(super::placeholder(ui, hint))
                                        .desired_width(300.0),
                                );
                                ui.end_row();
                            }
                        });
                    ui.add_space(8.0);
                    ui.checkbox(&mut d.write_file, t("edit.write_file"));
                    ui.label(
                        muted(ui, t("edit.write_file_hint")).text_style(egui::TextStyle::Small),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(t("common.save")).color(pal.accent_text),
                                )
                                .fill(pal.accent),
                            )
                            .clicked()
                            || (enter && !ui.ctx().wants_keyboard_input())
                        {
                            let changes: Vec<(String, String)> = d
                                .fields
                                .iter()
                                .filter(|(_, orig, text)| match orig {
                                    Some(o) => o != text,
                                    None => !text.trim().is_empty(),
                                })
                                .map(|(f, _, text)| (f.clone(), text.clone()))
                                .collect();
                            out.push(Cmd::SaveEdit {
                                ids: d.ids.clone(),
                                changes,
                                write_file: d.write_file,
                            });
                            keep = false;
                        }
                        if ui.button(t("common.cancel")).clicked() {
                            keep = false;
                        }
                    });
                });
            if keep {
                st.dialog = Some(Dialog::Edit(d));
            }
        }
        Dialog::Name(mut d) => {
            let (heading, label, ok) = match &d.kind {
                NameKind::NewPlaylist(_) => (
                    t("playlist.new_title"),
                    t("playlist.name"),
                    t("common.create"),
                ),
                NameKind::RenamePlaylist(_) => {
                    (t("playlist.rename"), t("playlist.name"), t("common.save"))
                }
                NameKind::NewAlbum(_) => {
                    (t("album.new_title"), t("field.album"), t("common.create"))
                }
                NameKind::PluginAsk { title, label, .. } => {
                    (title.clone(), label.clone(), t("common.ok"))
                }
            };
            window(&heading)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    if !label.is_empty() {
                        ui.label(label);
                    }
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut d.text)
                            .margin(super::FIELD_MARGIN)
                            .desired_width(340.0),
                    );
                    if d.focus {
                        r.request_focus();
                        d.focus = false;
                    }
                    if let NameKind::NewAlbum(ids) = &d.kind {
                        ui.add_space(6.0);
                        ui.label(t("field.album_artist"));
                        if d.text2.is_empty() {
                            if let Some(a) = ids
                                .first()
                                .and_then(|i| core.lib.get(*i))
                                .map(|t| t.artist.clone())
                            {
                                d.text2 = a;
                            }
                        }
                        ui.add(
                            egui::TextEdit::singleline(&mut d.text2)
                                .margin(super::FIELD_MARGIN)
                                .desired_width(340.0),
                        );
                        ui.label(
                            muted(ui, tn("album.new_hint", ids.len() as u64))
                                .text_style(egui::TextStyle::Small),
                        );
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let valid = !d.text.trim().is_empty();
                        let ok_btn = ui.add_enabled(
                            valid,
                            egui::Button::new(RichText::new(&ok).color(pal.accent_text))
                                .fill(pal.accent),
                        );
                        if valid && (ok_btn.clicked() || enter) {
                            let name = d.text.trim().to_string();
                            match &d.kind {
                                NameKind::NewPlaylist(tracks) => out.push(Cmd::NewPlaylist {
                                    name,
                                    tracks: tracks.clone(),
                                }),
                                NameKind::RenamePlaylist(id) => {
                                    out.push(Cmd::RenamePlaylist(*id, name))
                                }
                                NameKind::NewAlbum(ids) => out.push(Cmd::SetAlbum {
                                    ids: ids.clone(),
                                    album: name,
                                    artist: d.text2.trim().to_string(),
                                }),
                                NameKind::PluginAsk { id, .. } => {
                                    out.push(Cmd::PluginAnswer(*id, name))
                                }
                            }
                            keep = false;
                        }
                        if ui.button(t("common.cancel")).clicked() {
                            keep = false;
                        }
                    });
                });
            if keep {
                st.dialog = Some(Dialog::Name(d));
            }
        }
        Dialog::Download(mut f) => {
            // Escape closes the adjust window first, not the whole dialog.
            if f.adjusting() {
                keep = true;
            }
            let max_h = (ctx.screen_rect().height() - 120.0).max(240.0);
            // Small while asking for a link; full width once there is
            // something to review.
            let wide = matches!(core.download, crate::ytdlp::State::Ready(_));
            let width = if wide { 800.0 } else { 560.0 };
            window(&t("download.title"))
                .id(egui::Id::new(("download-window", wide)))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .auto_sized()
                .min_width(width)
                .max_width(width)
                .show(ctx, |ui| {
                    // A bar with its own lane, so it never sits over buttons.
                    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                    ui.spacing_mut().scroll.bar_outer_margin = 4.0;
                    let lane = {
                        let s = &ui.spacing().scroll;
                        s.bar_inner_margin + s.bar_width + s.bar_outer_margin
                    };
                    egui::ScrollArea::vertical()
                        .max_height(max_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.set_width(width - 20.0 - lane);
                            if !super::download::show(ui, core, &mut f, out) {
                                keep = false;
                            }
                        });
                });
            if keep {
                st.dialog = Some(Dialog::Download(f));
            }
        }
        Dialog::Confirm {
            text,
            ok_label,
            cmd,
        } => {
            let mut confirmed = false;
            window(&t("confirm.title"))
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    ui.add(egui::Label::new(&text).wrap());
                    ui.add_space(16.0);
                    // Same order as the other dialogs: main action on the right.
                    let row = vec2(ui.available_width(), 32.0);
                    ui.allocate_ui_with_layout(
                        row,
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(&ok_label).color(pal.accent_text),
                                    )
                                    .fill(pal.danger),
                                )
                                .clicked()
                            {
                                confirmed = true;
                            }
                            if ui.button(t("common.cancel")).clicked() {
                                keep = false;
                            }
                        },
                    );
                });
            if confirmed {
                out.push(cmd);
            } else if keep {
                st.dialog = Some(Dialog::Confirm {
                    text,
                    ok_label,
                    cmd,
                });
            }
        }
    }
}
