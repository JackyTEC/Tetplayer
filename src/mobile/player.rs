//! The small player above the tabs, the full-screen player, the queue, and
//! the strip that shows what is going on in the background.

use egui::{pos2, vec2, Align, Align2, CornerRadius, FontId, Id, Rect, Sense, Ui};
use std::time::Duration;

use super::sheets::Sheet;
use super::widgets::{self, icon_button, icon_button_sized, Hit, Lead, SongRow, PAD, TAP};
use super::Cx;
use crate::i18n::{t, tf, tn};
use crate::player::State;
use crate::settings::Repeat;
use crate::ui::icons::{self, Icon};
use crate::ui::{fmt_time, muted, palette, strong, Cmd, View};

pub const MINI_H: f32 = 64.0;

/// Position and length of the current song in milliseconds.
fn times(cx: &Cx) -> (u64, u64) {
    let pos = cx.core.status.position.as_millis() as u64;
    let track = cx.core.current.and_then(|id| cx.core.lib.get(id));
    let len = cx
        .core
        .status
        .duration
        .map(|d| d.as_millis() as u64)
        .filter(|d| *d > 0)
        .or(track.map(|t| t.duration_ms))
        .unwrap_or(0);
    (pos, len)
}

fn play_icon(cx: &Cx) -> (Icon, String) {
    if cx.core.status.state == State::Playing {
        (Icon::Pause, t("player.pause"))
    } else {
        (Icon::Play, t("player.play"))
    }
}

pub fn mini(ui: &mut Ui, cx: &mut Cx) {
    let core = cx.core;
    let Some(track) = core.current.and_then(|id| core.lib.get(id)) else {
        return;
    };
    let pal = palette(ui);
    let all = ui.max_rect();
    let resp = ui.interact(all, Id::new("mini"), Sense::click_and_drag());
    let (pos, len) = times(cx);
    let done = if len > 0 {
        (pos as f32 / len as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let line = Rect::from_min_size(all.min, vec2(all.width(), 2.0));
    ui.painter().rect_filled(line, 0.0, pal.border);
    let line = Rect::from_min_size(all.min, vec2(all.width() * done, 2.0));
    ui.painter().rect_filled(line, 0.0, pal.accent);

    let img = Rect::from_min_size(all.min + vec2(10.0, 10.0), vec2(46.0, 46.0));
    crate::ui::paint_cover(
        ui,
        &mut cx.st.covers,
        img,
        track.cover.as_deref(),
        &track.display_album(),
    );
    let buttons = Rect::from_min_max(pos2(all.right() - 2.0 * TAP - 6.0, all.top()), all.max);
    let x = img.right() + 12.0;
    let w = buttons.left() - x - 4.0;
    for (text, dy, font, color) in [
        (
            track.display_title(),
            -10.0,
            FontId::new(pal.body_size, egui::FontFamily::Name("strong".into())),
            pal.text,
        ),
        (
            track.display_artist(),
            11.0,
            FontId::proportional(pal.small_size),
            pal.text_muted,
        ),
    ] {
        let mut job = egui::text::LayoutJob::simple_singleline(text, font, color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(w);
        let g = ui.painter().layout_job(job);
        let y = all.center().y + 1.0 + dy - g.size().y / 2.0;
        ui.painter().galley(pos2(x, y), g, color);
    }
    let up = resp.drag_stopped() && {
        let start = ui.input(|i| i.pointer.press_origin().or(i.pointer.interact_pos()));
        let end = resp.interact_pointer_pos();
        matches!((start, end), (Some(a), Some(b)) if a.y - b.y > 24.0)
    };
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t("phone.player.open"))
    });
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(buttons)
            .layout(egui::Layout::left_to_right(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let (icon, label) = play_icon(cx);
            if icon_button(ui, icon, false, &label).clicked() {
                cx.out.push(Cmd::Toggle);
            }
            if icon_button(ui, Icon::Next, false, &t("player.next")).clicked() {
                cx.out.push(Cmd::Next);
            }
        },
    );
    if resp.clicked() || up {
        cx.p.player = true;
    }
}

pub fn full(ui: &mut Ui, cx: &mut Cx) {
    let core = cx.core;
    let Some(track) = core.current.and_then(|id| core.lib.get(id)) else {
        cx.p.player = false;
        return;
    };
    let pal = palette(ui);
    let name = core.queue.context_name.clone();
    let mut queue = false;
    let mut more = false;
    if widgets::app_bar(ui, cx, Lead::Down, &name, |ui| {
        more = icon_button(ui, Icon::More, false, &t("action.more")).clicked();
        queue = icon_button(ui, Icon::Queue, false, &t("player.queue")).clicked();
    }) {
        cx.p.player = false;
    }
    if queue {
        cx.p.queue = true;
    }
    if more {
        cx.p.sheet = Some(Sheet::Songs {
            ids: vec![track.id],
            playlist: None,
        });
    }

    // Everything under the cover has a fixed height; the cover takes what
    // is left.
    let space = ui.available_rect_before_wrap();
    let below = 330.0;
    let side = (space.width() - 48.0)
        .min(space.height() - below - 16.0)
        .clamp(96.0, 460.0);
    let spare = (space.height() - below - side).max(0.0);
    let img = Rect::from_center_size(
        pos2(space.center().x, space.top() + spare * 0.5 + side / 2.0),
        vec2(side, side),
    );
    let resp = ui.interact(img, Id::new("np-cover"), Sense::click_and_drag());
    if resp.drag_started() {
        cx.p.swipe = vec2(0.0, 0.0);
    }
    if resp.dragged() {
        cx.p.swipe += resp.drag_delta();
    }
    // Follow the finger sideways, so it is clear that a swipe does something.
    let shift = if resp.dragged() && cx.p.swipe.x.abs() > cx.p.swipe.y.abs() {
        cx.p.swipe.x * 0.5
    } else {
        0.0
    };
    crate::ui::paint_cover(
        ui,
        &mut cx.st.covers,
        img.translate(vec2(shift, 0.0)),
        track.cover.as_deref(),
        &track.display_album(),
    );
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t("player.show_info"))
    });
    if resp.drag_stopped() {
        let d = std::mem::take(&mut cx.p.swipe);
        if d.x.abs() > 60.0 && d.x.abs() > d.y.abs() {
            cx.out
                .push(if d.x < 0.0 { Cmd::Next } else { Cmd::Previous });
        } else if d.y > 80.0 {
            cx.p.player = false;
        }
    }
    if resp.clicked() {
        cx.go(View::Info(track.id));
    }

    let area = Rect::from_min_max(
        pos2(space.left() + 24.0, img.bottom() + spare * 0.25 + 14.0),
        pos2(space.right() - 24.0, space.bottom()),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
        // Title, artist and album, with the heart next to them.
        ui.horizontal(|ui| {
            let w = ui.available_width() - TAP;
            ui.allocate_ui_with_layout(vec2(w, 86.0), egui::Layout::top_down(Align::Min), |ui| {
                ui.set_width(w);
                let title = strong(track.display_title()).size(pal.heading_size + 1.0);
                ui.add(egui::Label::new(title).truncate());
                let artist = ui.add(
                    egui::Label::new(egui::RichText::new(track.display_artist()).color(pal.accent))
                        .truncate()
                        .sense(Sense::click()),
                );
                if artist.clicked() {
                    cx.go(View::Artist(if track.album_owner().is_empty() {
                        t("common.unknown_artist")
                    } else {
                        track.album_owner().to_string()
                    }));
                }
                if let Some(key) = core.lib.album_key_of(track) {
                    let album = ui.add(
                        egui::Label::new(muted(ui, &track.album))
                            .truncate()
                            .sense(Sense::click()),
                    );
                    if album.clicked() {
                        cx.go(View::Album(key));
                    }
                }
            });
            let (icon, label) = if track.liked {
                (Icon::HeartFilled, t("menu.unlike"))
            } else {
                (Icon::Heart, t("menu.like"))
            };
            if icon_button_sized(ui, icon, TAP, 26.0, track.liked, &label).clicked() {
                cx.out.push(Cmd::SetLiked(vec![track.id], !track.liked));
            }
        });

        // Position
        let (pos, len) = times(cx);
        let now = if len > 0 {
            pos as f32 / len as f32
        } else {
            0.0
        };
        let shown = cx.st.seek_drag.unwrap_or(now);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
        let label = t("phone.player.position");
        let (changed, finished) = widgets::slider(
            ui,
            r.expand2(vec2(7.0, 0.0)),
            shown,
            Id::new("seek"),
            &label,
        );
        if let Some(v) = changed {
            cx.st.seek_drag = Some(v);
        }
        if finished {
            if let Some(v) = cx.st.seek_drag.take() {
                cx.out
                    .push(Cmd::Seek(Duration::from_millis((v * len as f32) as u64)));
            }
        }
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
        let small = FontId::proportional(pal.small_size);
        let at = if cx.st.seek_drag.is_some() {
            (shown * len as f32) as u64
        } else {
            pos
        };
        for (p, align, ms) in [
            (r.left_center(), Align2::LEFT_CENTER, at),
            (r.right_center(), Align2::RIGHT_CENTER, len),
        ] {
            ui.painter()
                .text(p, align, fmt_time(ms), small.clone(), pal.text_muted);
        }
        ui.add_space(6.0);

        // Transport, spread over the width.
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 76.0), Sense::hover());
        let (repeat, repeat_label, repeating) = match core.queue.repeat {
            Repeat::Off => (Icon::Repeat, t("player.repeat_off"), false),
            Repeat::All => (Icon::Repeat, t("player.repeat_all"), true),
            Repeat::One => (Icon::RepeatOne, t("player.repeat_one"), true),
        };
        let shuffle = core.queue.shuffle;
        let buttons = [
            (
                Icon::Shuffle,
                t("player.shuffle"),
                24.0,
                shuffle,
                Cmd::SetShuffle(!shuffle),
            ),
            (
                Icon::Previous,
                t("player.previous"),
                34.0,
                false,
                Cmd::Previous,
            ),
            (Icon::Next, t("player.next"), 34.0, false, Cmd::Next),
            (repeat, repeat_label, 24.0, repeating, Cmd::CycleRepeat),
        ];
        let half = r.width() / 2.0;
        let spots = [
            r.left() + 20.0,
            r.left() + 20.0 + (half - 20.0) * 0.47,
            r.right() - 20.0 - (half - 20.0) * 0.47,
            r.right() - 20.0,
        ];
        for ((icon, label, size, on, cmd), x) in buttons.into_iter().zip(spots) {
            let cell = Rect::from_center_size(pos2(x, r.center().y), vec2(56.0, 56.0));
            let hit = ui
                .scope_builder(egui::UiBuilder::new().max_rect(cell), |ui| {
                    icon_button_sized(ui, icon, 56.0, size, on, &label).clicked()
                })
                .inner;
            if hit {
                if matches!(cmd, Cmd::CycleRepeat) {
                    // The icon alone does not say what changed.
                    let next = match core.queue.repeat {
                        Repeat::Off => t("player.repeat_all"),
                        Repeat::All => t("player.repeat_one"),
                        Repeat::One => t("player.repeat_off"),
                    };
                    cx.st.toasts.clear();
                    cx.st.toast(next);
                }
                cx.out.push(cmd);
            }
        }
        let (icon, label) = play_icon(cx);
        let big = Rect::from_center_size(r.center(), vec2(70.0, 70.0));
        let resp = ui.interact(big, Id::new("np-play"), Sense::click());
        let fill = if resp.is_pointer_button_down_on() {
            pal.accent.gamma_multiply(0.85)
        } else {
            pal.accent
        };
        ui.painter().circle_filled(big.center(), 35.0, fill);
        icons::paint(ui.painter(), big.shrink(22.0), icon, pal.accent_text);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
        if resp.clicked() {
            cx.out.push(Cmd::Toggle);
        }
        ui.add_space(6.0);

        // Volume
        ui.horizontal(|ui| {
            let s = &core.settings;
            let vol = if s.muted { 0.0 } else { s.volume };
            let icon = if s.muted || s.volume == 0.0 {
                Icon::VolumeMuted
            } else if s.volume < 0.5 {
                Icon::Speaker
            } else {
                Icon::Volume
            };
            let label = if s.muted {
                t("player.unmute")
            } else {
                t("player.mute")
            };
            if icon_button(ui, icon, false, &label).clicked() {
                cx.out.push(Cmd::ToggleMute);
            }
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), TAP), Sense::hover());
            let (changed, _) = widgets::slider(ui, r, vol, Id::new("volume"), &t("player.volume"));
            if let Some(v) = changed {
                cx.out.push(Cmd::SetVolume(v));
            }
        });
    });
}

fn queue_row(ui: &mut Ui, cx: &mut Cx, rect: Rect, id: Id, song: i64, remove: bool) -> Hit {
    let sub = cx
        .core
        .lib
        .get(song)
        .map(|t| t.display_artist())
        .unwrap_or_default();
    let row = SongRow {
        sub,
        remove,
        ..Default::default()
    };
    widgets::song_row(ui, cx, rect, id, song, row)
}

/// What a tap or a long press on a song in the queue does, besides playing.
fn queue_menu(cx: &mut Cx, hit: Hit, song: i64) {
    if matches!(hit, Hit::Hold | Hit::More) {
        cx.p.sheet = Some(Sheet::Songs {
            ids: vec![song],
            playlist: None,
        });
    }
}

pub fn queue(ui: &mut Ui, cx: &mut Cx) {
    if widgets::app_bar(ui, cx, Lead::Back, &t("queue.title"), |_| {}) {
        cx.p.queue = false;
    }
    let core = cx.core;
    let heading = |ui: &mut Ui, text: String| {
        ui.add_space(14.0);
        widgets::pad(ui, |ui| ui.label(strong(text)));
    };
    widgets::scroll(ui, "queue", |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        heading(ui, t("queue.now_playing"));
        ui.add_space(4.0);
        match core.current {
            Some(song) => widgets::rows(ui, 1, widgets::SONG_H, |ui, _, r| {
                let id = Id::new("queue-now");
                match queue_row(ui, cx, r, id, song, false) {
                    Hit::Tap => cx.go(View::Info(song)),
                    hit => queue_menu(cx, hit, song),
                }
            }),
            None => {
                widgets::pad(ui, |ui| ui.label(muted(ui, t("player.nothing_playing"))));
            }
        }

        if !core.queue.manual.is_empty() {
            ui.add_space(10.0);
            widgets::pad(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(strong(t("queue.next_up")));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(t("queue.clear")).clicked() {
                            cx.out.push(Cmd::ClearQueue);
                        }
                    });
                });
            });
            let n = core.queue.manual.len();
            widgets::rows(ui, n, widgets::SONG_H, |ui, i, r| {
                let song = core.queue.manual[i];
                let id = Id::new(("queue-manual", i));
                match queue_row(ui, cx, r, id, song, true) {
                    Hit::More => cx.out.push(Cmd::RemoveFromQueue(i)),
                    Hit::Tap => cx.go(View::Info(song)),
                    hit => queue_menu(cx, hit, song),
                }
            });
        }

        let upcoming = core.queue.upcoming(200);
        if !upcoming.is_empty() {
            heading(
                ui,
                tf("queue.next_from", &[("name", &core.queue.context_name)]),
            );
            widgets::pad(ui, |ui| widgets::hint(ui, &t("queue.double_click")));
            ui.add_space(4.0);
            widgets::rows(ui, upcoming.len(), widgets::SONG_H, |ui, i, r| {
                let id = Id::new(("queue-next", i));
                match queue_row(ui, cx, r, id, upcoming[i], false) {
                    Hit::Tap => cx.out.push(Cmd::SkipToUpcoming(i)),
                    hit => queue_menu(cx, hit, upcoming[i]),
                }
            });
        }
        ui.add_space(20.0);
    });
}

/// Imports, downloads, lookups and plugins at work, above the small player.
pub fn activity(ctx: &egui::Context, cx: &mut Cx) {
    struct Line {
        text: String,
        progress: Option<f32>,
        cancel: Option<Cmd>,
        open: Option<Cmd>,
    }
    let core = cx.core;
    let mut lines: Vec<Line> = Vec::new();
    if let Some((done, total)) = core.import_progress {
        lines.push(Line {
            text: if total == 0 {
                t("import.scanning")
            } else {
                format!("{} {done} / {total}", t("import.importing"))
            },
            progress: (total > 0).then(|| done as f32 / total as f32),
            cancel: Some(Cmd::CancelImport),
            open: None,
        });
    }
    if let crate::ytdlp::State::Downloading {
        progress,
        converting,
        retrying,
        ..
    } = &core.download
    {
        lines.push(Line {
            text: if *retrying && *progress == 0.0 {
                t("download.retrying_short")
            } else if *converting {
                t("download.converting")
            } else {
                format!("{} {:.0}%", t("download.downloading"), progress * 100.0)
            },
            progress: Some(*progress),
            cancel: Some(Cmd::CancelDownload),
            open: Some(Cmd::OpenDownload(String::new())),
        });
    }
    for s in &core.plugin_status {
        lines.push(Line {
            text: s.clone(),
            progress: None,
            cancel: None,
            open: None,
        });
    }
    if core.lookups_pending > 0 {
        lines.push(Line {
            text: tn("lookup.pending", core.lookups_pending as u64),
            progress: None,
            cancel: None,
            open: None,
        });
    }
    if lines.is_empty() {
        return;
    }
    let pal = crate::ui::palette_ctx(ctx);
    let h = 40.0;
    egui::TopBottomPanel::bottom("activity")
        .exact_height(h * lines.len() as f32)
        .show_separator_line(false)
        .frame(egui::Frame::new().fill(pal.surface))
        .show(ctx, |ui| {
            let all = ui.max_rect();
            for (i, line) in lines.into_iter().enumerate() {
                let r =
                    Rect::from_min_size(all.min + vec2(0.0, i as f32 * h), vec2(all.width(), h));
                if line.open.is_some() {
                    let resp = ui.interact(r, Id::new(("activity", i)), Sense::click());
                    if resp.clicked() {
                        cx.out.extend(line.open);
                    }
                }
                let mut right = r.right() - PAD;
                if let Some(cmd) = line.cancel {
                    let x = Rect::from_min_max(pos2(r.right() - TAP, r.top()), r.max);
                    let resp = ui.interact(x, Id::new(("activity-x", i)), Sense::click());
                    let c = Rect::from_center_size(x.center(), vec2(18.0, 18.0));
                    icons::paint(ui.painter(), c, Icon::Close, pal.text_muted);
                    if resp.clicked() {
                        cx.out.push(cmd);
                    }
                    right = x.left();
                }
                let mut job = egui::text::LayoutJob::simple_singleline(
                    line.text,
                    FontId::proportional(pal.small_size),
                    pal.text,
                );
                job.wrap =
                    egui::text::TextWrapping::truncate_at_width(right - r.left() - PAD - 4.0);
                let g = ui.painter().layout_job(job);
                let at = pos2(r.left() + PAD, r.center().y - g.size().y / 2.0);
                ui.painter().galley(at, g, pal.text);
                if let Some(f) = line.progress {
                    let track = Rect::from_min_max(pos2(r.left(), r.bottom() - 3.0), r.max);
                    ui.painter().rect_filled(track, 0.0, pal.border);
                    let done = Rect::from_min_size(
                        track.min,
                        vec2(track.width() * f.clamp(0.0, 1.0), 3.0),
                    );
                    ui.painter()
                        .rect_filled(done, CornerRadius::ZERO, pal.accent);
                }
            }
        });
}
