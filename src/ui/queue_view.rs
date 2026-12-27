use eframe::egui::{self, vec2, CornerRadius, Sense, Ui};

use super::icons::{self, Icon};
use super::{fmt_time, muted, palette, secondary_button, strong, title, Cmd, UiState, View};
use crate::app::Core;
use crate::i18n::{t, tf};

fn row(
    ui: &mut Ui,
    core: &Core,
    st: &mut UiState,
    id: i64,
    current: bool,
) -> (egui::Response, Option<egui::Response>) {
    let pal = palette(ui);
    let Some(tr) = core.lib.get(id) else {
        let (_, r) = ui.allocate_exact_size(vec2(0.0, 0.0), Sense::hover());
        return (r, None);
    };
    let (rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width() - 8.0, 48.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(pal.radius), pal.surface);
    }
    let img = egui::Rect::from_min_size(rect.min + vec2(6.0, 6.0), vec2(36.0, 36.0));
    super::paint_cover(
        ui,
        &mut st.covers,
        img,
        tr.cover.as_deref(),
        &tr.display_album(),
    );
    let x = img.right() + 12.0;
    let color = if current { pal.accent } else { pal.text };
    let w = rect.width() - 160.0;
    let mut job = egui::text::LayoutJob::simple_singleline(
        tr.display_title(),
        egui::TextStyle::Body.resolve(ui.style()),
        color,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(w);
    ui.painter().galley(
        egui::pos2(x, rect.top() + 6.0),
        ui.painter().layout_job(job),
        color,
    );
    let mut job = egui::text::LayoutJob::simple_singleline(
        tr.display_artist(),
        egui::TextStyle::Small.resolve(ui.style()),
        pal.text_muted,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(w);
    ui.painter().galley(
        egui::pos2(x, rect.top() + 27.0),
        ui.painter().layout_job(job),
        pal.text_muted,
    );
    ui.painter().text(
        rect.right_center() - vec2(48.0, 0.0),
        egui::Align2::RIGHT_CENTER,
        fmt_time(tr.duration_ms),
        egui::TextStyle::Body.resolve(ui.style()),
        pal.text_muted,
    );
    let mut remove = None;
    if resp.hovered() && !current {
        let r =
            egui::Rect::from_center_size(rect.right_center() - vec2(20.0, 0.0), vec2(28.0, 28.0));
        // A child Ui so the button doesn't move the layout cursor; ui.put
        // would pull the following rows up while the row is hovered.
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(
            egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
        ));
        remove = Some(icons::button(
            &mut child,
            Icon::Close,
            28.0,
            false,
            &t("queue.remove"),
        ));
    }
    (resp, remove)
}

pub fn show(ui: &mut Ui, core: &Core, st: &mut UiState, out: &mut Vec<Cmd>) {
    ui.label(title(t("queue.title")));
    ui.add_space(14.0);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.label(strong(t("queue.now_playing")));
            ui.add_space(4.0);
            match core.current {
                Some(id) => {
                    let (r, _) = row(ui, core, st, id, true);
                    if r.clicked() {
                        out.push(Cmd::Navigate(View::Info(id)));
                    }
                }
                None => {
                    ui.label(muted(ui, t("player.nothing_playing")));
                }
            }

            if !core.queue.manual.is_empty() {
                ui.add_space(22.0);
                ui.horizontal(|ui| {
                    ui.label(strong(t("queue.next_up")));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if secondary_button(ui, None, &t("queue.clear")).clicked() {
                            out.push(Cmd::ClearQueue);
                        }
                    });
                });
                ui.add_space(4.0);
                let manual: Vec<i64> = core.queue.manual.iter().copied().collect();
                for (i, id) in manual.into_iter().enumerate() {
                    let (r, remove) = row(ui, core, st, id, false);
                    if remove.map(|b| b.clicked()).unwrap_or(false) {
                        out.push(Cmd::RemoveFromQueue(i));
                    } else if r.double_clicked() {
                        out.push(Cmd::Navigate(View::Info(id)));
                    }
                }
            }

            let upcoming = core.queue.upcoming(200);
            if !upcoming.is_empty() {
                ui.add_space(22.0);
                ui.label(strong(tf(
                    "queue.next_from",
                    &[("name", &core.queue.context_name)],
                )));
                ui.add_space(4.0);
                for (i, id) in upcoming.into_iter().enumerate() {
                    let (r, _) = row(ui, core, st, id, false);
                    if r.double_clicked() {
                        out.push(Cmd::SkipToUpcoming(i));
                    }
                    r.on_hover_text(t("queue.double_click"));
                }
            }
        });
}
