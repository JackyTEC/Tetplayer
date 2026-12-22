//! The player strip across the top: transport buttons, now-playing panel with
//! seek bar, volume.

use eframe::egui::{self, pos2, vec2, CornerRadius, Rect, Sense, Ui, UiBuilder};
use std::time::Duration;

use super::icons::{self, Icon};
use super::{fmt_time, palette, Cmd, UiState, View};
use crate::app::Core;
use crate::i18n::t;
use crate::player::State;
use crate::settings::Repeat;

/// Thin horizontal bar you can click or drag. Returns the new value while
/// dragging and whether the drag finished this frame.
fn bar(ui: &mut Ui, rect: Rect, value: f32, id: egui::Id) -> (Option<f32>, bool, egui::Response) {
    let pal = palette(ui);
    let resp = ui.interact(rect, id, Sense::click_and_drag());
    let track_h = if resp.hovered() || resp.dragged() {
        5.0
    } else {
        3.0
    };
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), track_h));
    let cr = CornerRadius::same(2);
    ui.painter().rect_filled(track, cr, pal.border);
    let mut v = value.clamp(0.0, 1.0);
    let mut changed = None;
    if let Some(pos) = resp.interact_pointer_pos() {
        if resp.dragged() || resp.clicked() || resp.drag_started() {
            v = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
            changed = Some(v);
        }
    }
    let fill = Rect::from_min_max(
        track.min,
        pos2(track.left() + track.width() * v, track.bottom()),
    );
    ui.painter().rect_filled(
        fill,
        cr,
        if resp.hovered() || resp.dragged() {
            pal.accent
        } else {
            pal.text_muted
        },
    );
    if resp.hovered() || resp.dragged() {
        ui.painter()
            .circle_filled(pos2(fill.right(), track.center().y), 6.0, pal.text);
    }
    let finished = resp.drag_stopped() || resp.clicked();
    (
        changed,
        finished,
        resp.on_hover_cursor(egui::CursorIcon::PointingHand),
    )
}

pub fn show(ui: &mut Ui, core: &Core, st: &mut UiState, out: &mut Vec<Cmd>) {
    let pal = palette(ui);
    let full = ui.available_rect_before_wrap();
    let h = full.height();

    // Transport, left.
    let left = Rect::from_min_size(full.min, vec2(230.0, h));
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(left)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if icons::button(
                ui,
                Icon::Shuffle,
                34.0,
                core.queue.shuffle,
                &t("player.shuffle"),
            )
            .clicked()
            {
                out.push(Cmd::SetShuffle(!core.queue.shuffle));
            }
            if icons::button(ui, Icon::Previous, 38.0, false, &t("player.previous")).clicked() {
                out.push(Cmd::Previous);
            }
            let playing = core.status.state == State::Playing;
            let (icon, tip) = if playing {
                (Icon::Pause, t("player.pause"))
            } else {
                (Icon::Play, t("player.play"))
            };
            if icons::round_button(ui, icon, 42.0, &tip).clicked() {
                out.push(Cmd::Toggle);
            }
            if icons::button(ui, Icon::Next, 38.0, false, &t("player.next")).clicked() {
                out.push(Cmd::Next);
            }
            let (ricon, rtip, ractive) = match core.queue.repeat {
                Repeat::Off => (Icon::Repeat, t("player.repeat_off"), false),
                Repeat::All => (Icon::Repeat, t("player.repeat_all"), true),
                Repeat::One => (Icon::RepeatOne, t("player.repeat_one"), true),
            };
            if icons::button(ui, ricon, 34.0, ractive, &rtip).clicked() {
                out.push(Cmd::CycleRepeat);
            }
        },
    );

    // Volume and queue, right.
    let right_w = 230.0;
    let right = Rect::from_min_size(pos2(full.right() - right_w, full.top()), vec2(right_w, h));
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(right)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let queue_open = st.view == View::Queue;
            if icons::button(ui, Icon::Queue, 34.0, queue_open, &t("player.queue")).clicked() {
                out.push(if queue_open {
                    Cmd::Back
                } else {
                    Cmd::Navigate(View::Queue)
                });
            }
            ui.add_space(6.0);
            let (r, _) = ui.allocate_exact_size(vec2(110.0, 24.0), Sense::hover());
            let vol = if core.settings.muted {
                0.0
            } else {
                core.settings.volume
            };
            let (changed, _, resp) = bar(ui, r, vol, egui::Id::new("volume"));
            if let Some(v) = changed {
                out.push(Cmd::SetVolume(v));
            }
            resp.on_hover_text(format!("{} {}%", t("player.volume"), (vol * 100.0).round()));
            let vicon = if core.settings.muted || core.settings.volume == 0.0 {
                Icon::VolumeMuted
            } else if core.settings.volume < 0.5 {
                Icon::Speaker
            } else {
                Icon::Volume
            };
            let tip = if core.settings.muted {
                t("player.unmute")
            } else {
                t("player.mute")
            };
            if icons::button(ui, vicon, 32.0, false, &tip).clicked() {
                out.push(Cmd::ToggleMute);
            }
        },
    );

    // Now-playing panel, centre.
    let gap = 24.0;
    let cw = (full.width() - left.width() - right_w - gap * 2.0).clamp(200.0, 680.0);
    let cx = (left.right() + right.left()) / 2.0;
    let panel = Rect::from_center_size(pos2(cx, full.center().y), vec2(cw, h.min(58.0)));
    ui.painter()
        .rect_filled(panel, CornerRadius::same(pal.radius), pal.surface);

    let Some(track) = core.current.and_then(|id| core.lib.get(id)) else {
        ui.painter().text(
            panel.center(),
            egui::Align2::CENTER_CENTER,
            t("player.nothing_playing"),
            egui::TextStyle::Body.resolve(ui.style()),
            pal.text_muted,
        );
        return;
    };

    let cover_rect = Rect::from_min_size(panel.min, vec2(panel.height(), panel.height()));
    let cover_resp = ui.interact(cover_rect, egui::Id::new("np-cover"), Sense::click());
    super::paint_cover(
        ui,
        &mut st.covers,
        cover_rect,
        track.cover.as_deref(),
        &track.display_album(),
    );
    if cover_resp
        .on_hover_text(t("player.show_info"))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        out.push(Cmd::Navigate(View::Info(track.id)));
    }

    let text_left = cover_rect.right() + 12.0;
    let text_right = panel.right() - 12.0;
    let text_w = (text_right - text_left).max(40.0);

    let pos_ms = core.status.position.as_millis() as u64;
    let dur_ms = core
        .status
        .duration
        .map(|d| d.as_millis() as u64)
        .filter(|d| *d > 0)
        .unwrap_or(track.duration_ms);
    let times = format!("{} / {}", fmt_time(pos_ms), fmt_time(dur_ms));
    let mono = egui::TextStyle::Monospace.resolve(ui.style());
    let time_galley = ui
        .painter()
        .layout_no_wrap(times, mono.clone(), pal.text_muted);

    let title_w = text_w - time_galley.size().x - 12.0;
    let mut job = egui::text::LayoutJob::simple_singleline(
        track.display_title(),
        egui::FontId::new(pal.body_size, egui::FontFamily::Name("strong".into())),
        pal.text,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(title_w.max(20.0));
    let title_galley = ui.painter().layout_job(job);
    ui.painter().galley(
        pos2(text_left, panel.top() + 7.0),
        title_galley.clone(),
        pal.text,
    );
    ui.painter().galley(
        pos2(text_right - time_galley.size().x, panel.top() + 8.0),
        time_galley,
        pal.text_muted,
    );

    let sub = if track.album.is_empty() {
        track.display_artist()
    } else {
        format!("{}  ·  {}", track.display_artist(), track.album)
    };
    let mut sub_job = egui::text::LayoutJob::simple_singleline(
        sub,
        egui::TextStyle::Body.resolve(ui.style()),
        pal.text_muted,
    );
    sub_job.wrap = egui::text::TextWrapping::truncate_at_width(text_w);
    let sub_galley = ui.painter().layout_job(sub_job);
    let sub_pos = pos2(text_left, panel.top() + 7.0 + title_galley.size().y + 1.0);
    let sub_rect = Rect::from_min_size(sub_pos, sub_galley.size());
    ui.painter().galley(sub_pos, sub_galley, pal.text_muted);
    let sub_resp = ui.interact(sub_rect, egui::Id::new("np-sub"), Sense::click());
    if sub_resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        if let Some(key) = core.lib.album_key_of(track) {
            out.push(Cmd::Navigate(View::Album(key)));
        }
    }

    let bar_rect = Rect::from_min_max(
        pos2(text_left, panel.bottom() - 12.0),
        pos2(text_right, panel.bottom() - 2.0),
    );
    let frac = if dur_ms > 0 {
        pos_ms as f32 / dur_ms as f32
    } else {
        0.0
    };
    let shown = st.seek_drag.unwrap_or(frac);
    let (changed, finished, resp) = bar(ui, bar_rect, shown, egui::Id::new("seek"));
    if let Some(v) = changed {
        st.seek_drag = Some(v);
    }
    if finished {
        if let Some(v) = st.seek_drag.take() {
            out.push(Cmd::Seek(Duration::from_millis((v * dur_ms as f32) as u64)));
        }
    }
    if let Some(p) = resp.hover_pos() {
        let f = ((p.x - bar_rect.left()) / bar_rect.width()).clamp(0.0, 1.0);
        resp.on_hover_text_at_pointer(fmt_time((f * dur_ms as f32) as u64));
    }
}
