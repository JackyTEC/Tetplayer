//! Editing details, on a page of its own, and the small dialogs that ask for
//! a name or a yes.

use egui::{vec2, Align2, CornerRadius, Id, Sense, Ui};

use super::widgets::{self, insets, Lead};
use super::Cx;
use crate::i18n::{t, tn};
use crate::ui::dialogs::{first_artist, EditDialog, NameDialog, NameKind};
use crate::ui::{muted, palette, palette_ctx, strong, Dialog};

/// The text button at the right of a form's top bar.
pub fn bar_action(ui: &mut Ui, label: &str) -> bool {
    let pal = palette(ui);
    ui.add_space(4.0);
    ui.add(
        egui::Button::new(egui::RichText::new(label).color(pal.accent_text))
            .fill(pal.accent)
            .min_size(vec2(64.0, 38.0)),
    )
    .clicked()
}

pub fn edit(ui: &mut Ui, cx: &mut Cx, mut d: EditDialog) {
    let mut save = false;
    let close = widgets::app_bar(ui, cx, Lead::Close, &d.heading(), |ui| {
        save = bar_action(ui, &t("common.save"));
    });
    widgets::scroll(ui, "edit", |ui| {
        widgets::pad(ui, |ui| {
            ui.add_space(8.0);
            for (field, original, text) in d.fields.iter_mut() {
                let hint = if original.is_none() {
                    t("edit.mixed")
                } else {
                    String::new()
                };
                widgets::field(ui, &t(&format!("field.{field}")), text, &hint);
                ui.add_space(4.0);
            }
            widgets::switch(ui, &mut d.write_file, &t("edit.write_file"));
            widgets::hint(ui, &t("edit.write_file_hint"));
            ui.add_space(30.0);
        });
    });
    if save {
        cx.out.push(d.save());
    } else if !close {
        cx.st.dialog = Some(Dialog::Edit(d));
    }
}

/// Asks for a name, or whether to go ahead. Sits above the keyboard.
pub fn small_dialogs(ctx: &egui::Context, cx: &mut Cx) {
    let dialog = match cx.st.dialog.take() {
        Some(d @ (Dialog::Name(_) | Dialog::Confirm { .. })) => d,
        other => {
            cx.st.dialog = other;
            return;
        }
    };
    let pal = palette_ctx(ctx);
    let screen = ctx.screen_rect();
    let ins = insets(ctx);
    let outside = egui::Area::new(Id::new("dialog-dim"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let resp = ui.allocate_rect(screen, Sense::click_and_drag());
            let dark = if pal.dark { 150 } else { 90 };
            ui.painter()
                .rect_filled(screen, 0.0, egui::Color32::from_black_alpha(dark));
            resp.clicked()
        })
        .inner;
    let up = (ins.keyboard.max(ins.bottom) - ins.top) / 2.0;
    let mut left = None;
    egui::Area::new(Id::new("dialog"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, -up))
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(pal.sidebar)
                .corner_radius(CornerRadius::same(14))
                .inner_margin(egui::Margin::same(18))
                .show(ui, |ui| {
                    ui.set_width((screen.width() - 40.0 - 36.0).min(420.0));
                    left = match dialog {
                        Dialog::Name(d) => name(ui, cx, d),
                        other => confirm(ui, cx, other),
                    };
                });
        });
    // A stray tap should not throw away what was typed.
    let typed = matches!(&left, Some(Dialog::Name(d)) if !d.text.trim().is_empty());
    if !outside || typed {
        // Unless a button opened something else.
        if cx.st.dialog.is_none() {
            cx.st.dialog = left;
        }
    }
}

/// Cancel and the main button, side by side. Returns which was tapped.
fn buttons(ui: &mut Ui, ok: &str, on: bool, danger: bool) -> Option<bool> {
    let mut hit = None;
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let w = (ui.available_width() - 10.0) / 2.0;
        if widgets::wide_button(ui, w, None, &t("common.cancel"), false).clicked() {
            hit = Some(false);
        }
        ui.add_enabled_ui(on, |ui| {
            if danger {
                let mut p = palette(ui);
                p.accent = p.danger;
                let before = palette(ui);
                crate::ui::set_palette(ui.ctx(), p);
                if widgets::wide_button(ui, w, None, ok, true).clicked() {
                    hit = Some(true);
                }
                crate::ui::set_palette(ui.ctx(), before);
            } else if widgets::wide_button(ui, w, None, ok, true).clicked() {
                hit = Some(true);
            }
        });
    });
    hit
}

/// Returns the dialog if it should stay open.
fn name(ui: &mut Ui, cx: &mut Cx, mut d: NameDialog) -> Option<Dialog> {
    let (heading, label, ok) = d.texts();
    ui.label(strong(heading).size(palette(ui).heading_size - 1.0));
    ui.add_space(6.0);
    if matches!(d.kind, NameKind::PluginAsk { .. }) {
        // A plugin's question can be long.
        if !label.is_empty() {
            ui.add(egui::Label::new(label).wrap());
        }
    } else {
        ui.label(muted(ui, label).text_style(egui::TextStyle::Small));
    }
    let r = widgets::text_box(ui, &mut d.text, "", false);
    if d.focus {
        r.request_focus();
        // The first frame only measures the dialog, and cannot take focus.
        d.focus = ui.is_sizing_pass();
    }
    if let NameKind::NewAlbum(ids) = &d.kind {
        if d.text2.is_empty() {
            d.text2 = first_artist(cx.core, ids);
        }
        let n = ids.len() as u64;
        widgets::field(ui, &t("field.album_artist"), &mut d.text2, "");
        widgets::hint(ui, &tn("album.new_hint", n));
    }
    let valid = !d.text.trim().is_empty();
    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
    match buttons(ui, &ok, valid, false) {
        Some(true) => {}
        Some(false) => return None,
        None if enter && valid => {}
        None => return Some(Dialog::Name(d)),
    }
    cx.out.push(d.submit());
    None
}

fn confirm(ui: &mut Ui, cx: &mut Cx, dialog: Dialog) -> Option<Dialog> {
    let Dialog::Confirm {
        text,
        ok_label,
        cmd,
    } = &dialog
    else {
        return None;
    };
    ui.label(strong(t("confirm.title")).size(palette(ui).heading_size - 1.0));
    ui.add_space(6.0);
    ui.add(egui::Label::new(text).wrap());
    match buttons(ui, ok_label, true, true) {
        Some(true) => {
            cx.out.push(cmd.clone());
            None
        }
        Some(false) => None,
        None => Some(dialog),
    }
}
