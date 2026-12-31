//! Pieces the phone pages are built from: bars, rows, lists, switches.

use egui::{pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Id, Rect, Sense, Ui};
use std::hash::Hash;

use super::Cx;
use crate::i18n::t;
use crate::ui::icons::{self, Icon};
use crate::ui::{muted, palette, strong, Cmd};

/// Space between the screen's edge and text.
pub const PAD: f32 = 16.0;
pub const BAR_H: f32 = 56.0;
/// Smallest comfortable size of something to tap.
pub const TAP: f32 = 48.0;

/// Parts of the screen the system draws over, in points: the status bar,
/// the navigation bar or gesture area, a camera cut-out, the keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
    pub keyboard: f32,
}

pub fn set_insets(ctx: &egui::Context, insets: Insets) {
    ctx.data_mut(|d| d.insert_temp(Id::NULL.with("insets"), insets));
}

pub fn insets(ctx: &egui::Context) -> Insets {
    ctx.data(|d| d.get_temp(Id::NULL.with("insets")))
        .unwrap_or_default()
}

fn strong_font(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("strong".into()))
}

/// Paints one line of text, cut off with an ellipsis at `width`. Returns the
/// width it took.
fn line_at(
    ui: &Ui,
    pos: egui::Pos2,
    align: Align2,
    width: f32,
    text: &str,
    font: FontId,
    color: Color32,
) -> f32 {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
    let galley = ui.painter().layout_job(job);
    let rect = align.anchor_size(pos, galley.size());
    ui.painter().galley(rect.min, galley, color);
    rect.width()
}

/// A round-cornered highlight while something is held down.
fn pressed_fill(ui: &Ui, rect: Rect, resp: &egui::Response) {
    if resp.is_pointer_button_down_on() {
        ui.painter()
            .rect_filled(rect, 0.0, palette(ui).surface_hover);
    }
}

/// An icon to tap, with a full-size touch target around it.
pub fn icon_button(ui: &mut Ui, icon: Icon, active: bool, label: &str) -> egui::Response {
    icon_button_sized(ui, icon, TAP, 22.0, active, label)
}

pub fn icon_button_sized(
    ui: &mut Ui,
    icon: Icon,
    target: f32,
    size: f32,
    active: bool,
    label: &str,
) -> egui::Response {
    let pal = palette(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(target, target), Sense::click());
    if resp.is_pointer_button_down_on() {
        ui.painter()
            .circle_filled(rect.center(), target / 2.0, pal.surface_hover);
    }
    let color = if active { pal.accent } else { pal.text };
    let r = Rect::from_center_size(rect.center(), vec2(size, size));
    icons::paint(ui.painter(), r, icon, color);
    // Read out by screen readers and shown on a long press.
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    resp
}

/// What the button at the left of the top bar does.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lead {
    None,
    Back,
    Close,
    Down,
}

/// The bar at the top of a page: a way back, the title, and the page's
/// actions, added from the right. Returns true if the way back was tapped.
pub fn app_bar(
    ui: &mut Ui,
    cx: &Cx,
    lead: Lead,
    title: &str,
    actions: impl FnOnce(&mut Ui),
) -> bool {
    bar(ui, cx, lead, |ui, left| {
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            actions(ui);
            let rest = ui.available_rect_before_wrap();
            let pal = palette(ui);
            line_at(
                ui,
                pos2(rest.left() + left, rest.center().y),
                Align2::LEFT_CENTER,
                rest.width() - left,
                title,
                strong_font(pal.heading_size),
                pal.text,
            );
        });
    })
}

/// The top bar with free content after the back button. `add` gets how far
/// text should be from the left.
pub fn bar(ui: &mut Ui, cx: &Cx, lead: Lead, add: impl FnOnce(&mut Ui, f32)) -> bool {
    let pal = palette(ui);
    let top = insets(ui.ctx()).top;
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), top + BAR_H), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, pal.header);
    let pattern = &cx.core.settings.pattern;
    if !pattern.is_empty() {
        crate::ui::pattern::paint(ui.painter(), rect, pattern, pal.accent, 0.22);
    }
    let inner = Rect::from_min_max(pos2(rect.left(), rect.top() + top), rect.max);
    let mut went = false;
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(inner.shrink2(vec2(4.0, 0.0)))
            .layout(egui::Layout::left_to_right(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let (icon, label) = match lead {
                Lead::None => {
                    add(ui, PAD - 4.0);
                    return;
                }
                Lead::Back => (Icon::Back, t("nav.back")),
                Lead::Close => (Icon::Close, t("common.close")),
                Lead::Down => (Icon::Down, t("common.close")),
            };
            went = icon_button(ui, icon, false, &label).clicked();
            add(ui, 4.0);
        },
    );
    went
}

/// Content with a margin on both sides.
pub fn pad<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(PAD as i8, 0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// How many frames after the keyboard opened to keep the text box in view.
fn settle_id() -> Id {
    Id::NULL.with("keyboard-settles")
}

pub fn keep_focus_visible(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(settle_id(), 3_u8));
    ctx.request_repaint();
}

/// The scrolling part of a page. The position is remembered per `salt`.
/// Long lists get a handle at the right edge to move quickly.
pub fn scroll<R>(ui: &mut Ui, salt: impl Hash, add: impl FnOnce(&mut Ui) -> R) -> R {
    let mut out = egui::ScrollArea::vertical()
        .id_salt(salt)
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let r = add(ui);
            // The keyboard may have covered the box being typed in.
            let left: u8 = ui.data(|d| d.get_temp(settle_id())).unwrap_or(0);
            if left > 0 {
                ui.data_mut(|d| d.insert_temp(settle_id(), left - 1));
                ui.ctx().request_repaint();
                if let Some(f) = ui
                    .memory(|m| m.focused())
                    .and_then(|id| ui.ctx().read_response(id))
                {
                    ui.scroll_to_rect(f.rect.expand(28.0), None);
                }
            }
            r
        });

    let view = out.inner_rect;
    let extra = out.content_size.y - view.height();
    if extra > view.height() * 4.0 {
        let pal = palette(ui);
        let h = 56.0;
        let travel = view.height() - h - 8.0;
        let y = view.top() + 4.0 + travel * (out.state.offset.y / extra).clamp(0.0, 1.0);
        let grab = Rect::from_min_size(pos2(view.right() - 28.0, y), vec2(28.0, h));
        let resp = ui.interact(grab, out.id.with("handle"), Sense::drag());
        let held = resp.dragged();
        if held {
            let to = out.state.offset.y + resp.drag_delta().y / travel * extra;
            out.state.offset.y = to.clamp(0.0, extra);
            out.state.store(ui.ctx(), out.id);
            ui.ctx().request_repaint();
        }
        let line = Rect::from_center_size(
            pos2(view.right() - 5.0, grab.center().y),
            vec2(if held { 6.0 } else { 4.0 }, h - 8.0),
        );
        ui.painter().rect_filled(
            line,
            CornerRadius::same(3),
            if held { pal.accent } else { pal.border },
        );
    }
    out.inner
}

/// `n` rows of the same height, drawing only those in view. Works inside any
/// scrolling page, after other content.
pub fn rows(ui: &mut Ui, n: usize, h: f32, mut draw: impl FnMut(&mut Ui, usize, Rect)) {
    let (all, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), n as f32 * h), Sense::hover());
    let clip = ui.clip_rect();
    let first = ((clip.top() - all.top()) / h).floor().max(0.0) as usize;
    let last = (((clip.bottom() - all.top()) / h).ceil().max(0.0) as usize).min(n);
    for i in first..last {
        let r = Rect::from_min_size(
            pos2(all.left(), all.top() + i as f32 * h),
            vec2(all.width(), h),
        );
        draw(ui, i, r);
    }
}

/// Heading of a part of a page.
pub fn section(ui: &mut Ui, text: &str) {
    ui.add_space(18.0);
    ui.label(strong(text).size(palette(ui).heading_size - 1.0));
    ui.add_space(4.0);
}

pub fn hint(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(muted(ui, text).text_style(egui::TextStyle::Small)).wrap());
}

/// A full-width row with an icon, a label, and something muted at the right.
pub fn nav_row(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    side: &str,
    arrow: bool,
) -> egui::Response {
    let pal = palette(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
    pressed_fill(ui, rect, &resp);
    let mut x = rect.left() + PAD;
    if let Some(icon) = icon {
        let r = Rect::from_center_size(pos2(x + 11.0, rect.center().y), vec2(22.0, 22.0));
        icons::paint(ui.painter(), r, icon, pal.accent);
        x += 38.0;
    }
    let mut right = rect.right() - PAD;
    if arrow {
        let r = Rect::from_center_size(pos2(right - 6.0, rect.center().y), vec2(16.0, 16.0));
        icons::paint(ui.painter(), r, Icon::Forward, pal.text_muted);
        right -= 22.0;
    }
    if !side.is_empty() {
        let w = line_at(
            ui,
            pos2(right, rect.center().y),
            Align2::RIGHT_CENTER,
            (right - x) * 0.55,
            side,
            FontId::proportional(pal.body_size),
            pal.text_muted,
        );
        right -= w + 12.0;
    }
    line_at(
        ui,
        pos2(x, rect.center().y),
        Align2::LEFT_CENTER,
        right - x,
        label,
        FontId::proportional(pal.body_size),
        pal.text,
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    resp
}

/// Two lines next to a picture or icon, as in lists of artists and files.
pub struct Tile<'a> {
    pub title: &'a str,
    pub sub: &'a str,
    /// Cover to show, or an icon when there is none.
    pub cover: Option<Option<&'a str>>,
    pub icon: Icon,
    pub round: bool,
    pub more: bool,
}

/// What was done to a row.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    None,
    Tap,
    Hold,
    More,
}

fn hits(ui: &mut Ui, rect: Rect, id: Id, more: bool) -> (Hit, egui::Response) {
    let mut body = rect;
    let mut hit = Hit::None;
    if more {
        let r = Rect::from_min_max(pos2(rect.right() - TAP, rect.top()), rect.max);
        body.max.x = r.left();
        let m = ui.interact(r, id.with("more"), Sense::click());
        if m.is_pointer_button_down_on() {
            ui.painter()
                .circle_filled(r.center(), 20.0, palette(ui).surface_hover);
        }
        m.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t("action.more"))
        });
        let dots = Rect::from_center_size(r.center(), vec2(22.0, 22.0));
        icons::paint(ui.painter(), dots, Icon::More, palette(ui).text_muted);
        if m.clicked() {
            hit = Hit::More;
        }
    }
    let resp = ui.interact(body, id, Sense::click());
    if resp.secondary_clicked() {
        crate::platform::haptic();
        hit = Hit::Hold;
    } else if resp.clicked() {
        hit = Hit::Tap;
    }
    (hit, resp)
}

pub const TILE_H: f32 = 64.0;

pub fn tile(ui: &mut Ui, cx: &mut Cx, rect: Rect, id: Id, tile: Tile) -> Hit {
    let pal = palette(ui);
    let (hit, resp) = hits(ui, rect, id, tile.more);
    pressed_fill(ui, resp.rect, &resp);
    let img = Rect::from_min_size(
        rect.min + vec2(PAD, (rect.height() - 48.0) / 2.0),
        vec2(48.0, 48.0),
    );
    let px = 48.0 * ui.ctx().pixels_per_point();
    match tile.cover {
        Some(key) if tile.round => {
            let tex = key.and_then(|k| cx.st.covers.get(k, px));
            if let Some(tex) = tex {
                egui::Image::new((tex, img.size()))
                    .corner_radius(CornerRadius::same(24))
                    .paint_at(ui, img);
            } else {
                ui.painter()
                    .circle_filled(img.center(), 24.0, pal.surface_hover);
                icons::paint(ui.painter(), img.shrink(13.0), tile.icon, pal.text_muted);
            }
        }
        Some(key) => crate::ui::paint_cover(ui, &mut cx.st.covers, img, key, tile.title),
        None => {
            ui.painter()
                .rect_filled(img, CornerRadius::same(pal.radius), pal.surface);
            icons::paint(ui.painter(), img.shrink(13.0), tile.icon, pal.accent);
        }
    }
    let x = img.right() + 12.0;
    let w = resp.rect.right() - x - if tile.more { 0.0 } else { PAD };
    let two = !tile.sub.is_empty();
    line_at(
        ui,
        pos2(x, rect.center().y - if two { 10.0 } else { 0.0 }),
        Align2::LEFT_CENTER,
        w,
        tile.title,
        FontId::proportional(pal.body_size),
        pal.text,
    );
    if two {
        line_at(
            ui,
            pos2(x, rect.center().y + 11.0),
            Align2::LEFT_CENTER,
            w,
            tile.sub,
            FontId::proportional(pal.small_size),
            pal.text_muted,
        );
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tile.title));
    hit
}

pub const SONG_H: f32 = 64.0;

/// How a song is shown in a list.
#[derive(Default)]
pub struct SongRow {
    /// Shown in place of the cover, as on an album's page.
    pub number: Option<String>,
    /// Second line; none leaves the title alone.
    pub sub: String,
    /// Small text under the length: the format, plays or date.
    pub side: String,
    pub selecting: bool,
    pub selected: bool,
    /// An X in place of the menu.
    pub remove: bool,
}

pub fn song_row(ui: &mut Ui, cx: &mut Cx, rect: Rect, id: Id, song: i64, row: SongRow) -> Hit {
    let core = cx.core;
    let Some(tr) = core.lib.get(song) else {
        return Hit::None;
    };
    let pal = palette(ui);
    let current = core.current == Some(song);
    if row.selected {
        ui.painter().rect_filled(rect, 0.0, pal.selection);
    }
    let (hit, resp) = hits(ui, rect, id, !row.selecting && !row.remove);
    let mut hit = hit;
    let mut right = resp.rect.right();
    if row.remove {
        let r = Rect::from_min_max(pos2(rect.right() - TAP, rect.top()), rect.max);
        let m = ui.interact(r, id.with("remove"), Sense::click());
        let x = Rect::from_center_size(r.center(), vec2(20.0, 20.0));
        icons::paint(ui.painter(), x, Icon::Close, pal.text_muted);
        m.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t("queue.remove"))
        });
        if m.clicked() {
            hit = Hit::More;
        }
        right = r.left();
    } else if row.selecting {
        right -= PAD;
    }
    if !row.selected {
        pressed_fill(ui, resp.rect, &resp);
    }

    let slot = Rect::from_min_size(
        rect.min + vec2(PAD, (rect.height() - 48.0) / 2.0),
        vec2(48.0, 48.0),
    );
    let mut x = slot.right() + 12.0;
    if row.selecting {
        let c = slot.center();
        if row.selected {
            ui.painter().circle_filled(c, 13.0, pal.accent);
            let r = Rect::from_center_size(c, vec2(16.0, 16.0));
            icons::paint(ui.painter(), r, Icon::Check, pal.accent_text);
        } else {
            ui.painter()
                .circle_stroke(c, 12.0, egui::Stroke::new(1.5_f32, pal.text_muted));
        }
    } else if let Some(n) = &row.number {
        let slot = Rect::from_min_size(rect.min + vec2(PAD - 4.0, 0.0), vec2(36.0, rect.height()));
        if current {
            let r = Rect::from_center_size(slot.center(), vec2(18.0, 18.0));
            icons::paint(ui.painter(), r, Icon::Speaker, pal.accent);
        } else {
            line_at(
                ui,
                slot.center(),
                Align2::CENTER_CENTER,
                slot.width(),
                n,
                FontId::proportional(pal.body_size),
                pal.text_muted,
            );
        }
        x = slot.right() + 8.0;
    } else {
        crate::ui::paint_cover(
            ui,
            &mut cx.st.covers,
            slot,
            tr.cover.as_deref(),
            &tr.display_album(),
        );
        if current {
            ui.painter().rect_filled(
                slot,
                CornerRadius::same((pal.cover_radius / 2).max(2)),
                Color32::from_black_alpha(120),
            );
            icons::paint(ui.painter(), slot.shrink(13.0), Icon::Speaker, Color32::WHITE);
        }
    }

    // Length and format at the right, one above the other.
    let small = FontId::proportional(pal.small_size);
    let top = rect.center().y - 10.0;
    let bottom = rect.center().y + 11.0;
    let time_y = if row.side.is_empty() {
        rect.center().y
    } else {
        top
    };
    let time_w = line_at(
        ui,
        pos2(right, time_y),
        Align2::RIGHT_CENTER,
        90.0,
        &crate::ui::fmt_time(tr.duration_ms),
        small.clone(),
        pal.text_muted,
    );
    let side_w = line_at(
        ui,
        pos2(right, bottom),
        Align2::RIGHT_CENTER,
        120.0,
        &row.side,
        small.clone(),
        pal.text_muted,
    );
    let mut title_right = right - time_w - 10.0;
    if tr.liked {
        let r = Rect::from_center_size(pos2(title_right - 5.0, time_y), vec2(14.0, 14.0));
        icons::paint(ui.painter(), r, Icon::HeartFilled, pal.accent);
        title_right -= 20.0;
    }
    let two = !row.sub.is_empty();
    line_at(
        ui,
        pos2(x, if two { top } else { rect.center().y }),
        Align2::LEFT_CENTER,
        title_right - x,
        &tr.display_title(),
        FontId::proportional(pal.body_size),
        if current { pal.accent } else { pal.text },
    );
    if two {
        line_at(
            ui,
            pos2(x, bottom),
            Align2::LEFT_CENTER,
            right - side_w - 10.0 - x,
            &row.sub,
            small,
            pal.text_muted,
        );
    }
    resp.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            true,
            row.selected,
            tr.display_title(),
        )
    });
    hit
}

/// A button as wide as `width`. The main one is filled with the accent.
pub fn wide_button(
    ui: &mut Ui,
    width: f32,
    icon: Option<Icon>,
    label: &str,
    main: bool,
) -> egui::Response {
    let pal = palette(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, TAP), Sense::click());
    let (mut fill, text) = if main {
        (pal.accent, pal.accent_text)
    } else {
        (pal.surface, pal.text)
    };
    if resp.is_pointer_button_down_on() {
        fill = if main {
            pal.accent.gamma_multiply(0.85)
        } else {
            pal.surface_hover
        };
    }
    let alpha = if ui.is_enabled() { 1.0 } else { 0.45 };
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(pal.radius + 2),
        fill.gamma_multiply(alpha),
    );
    let lead = if icon.is_some() { 26.0 } else { 0.0 };
    let mut job = egui::text::LayoutJob::simple_singleline(
        label.to_string(),
        FontId::proportional(pal.body_size),
        text,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(width - lead - 16.0);
    let galley = ui.painter().layout_job(job);
    let x = rect.center().x - (galley.size().x + lead) / 2.0;
    if let Some(icon) = icon {
        let r = Rect::from_center_size(pos2(x + 8.0, rect.center().y), vec2(17.0, 17.0));
        icons::paint(ui.painter(), r, icon, text);
    }
    ui.painter().galley(
        pos2(x + lead, rect.center().y - galley.size().y / 2.0),
        galley,
        text,
    );
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    resp
}

/// Full-width button on its own line.
pub fn button(ui: &mut Ui, icon: Option<Icon>, label: &str, main: bool) -> bool {
    let w = ui.available_width();
    wide_button(ui, w, icon, label, main).clicked()
}

/// Play and Shuffle side by side, above a list of songs.
pub fn play_buttons(ui: &mut Ui, cx: &mut Cx, ids: &[i64], name: &str) {
    if ids.is_empty() {
        return;
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let w = (ui.available_width() - 10.0) / 2.0;
        if wide_button(ui, w, Some(Icon::Play), &t("action.play"), true).clicked() {
            cx.out.push(Cmd::PlayIds {
                ids: ids.to_vec(),
                start: 0,
                name: name.to_string(),
            });
        }
        if wide_button(ui, w, Some(Icon::Shuffle), &t("action.shuffle"), false).clicked() {
            cx.out.push(Cmd::ShuffleIds {
                ids: ids.to_vec(),
                name: name.to_string(),
            });
        }
    });
}

/// A setting that is on or off. The whole row can be tapped.
pub fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> bool {
    let pal = palette(ui);
    let w = ui.available_width();
    let galley = ui.painter().layout(
        label.to_string(),
        FontId::proportional(pal.body_size),
        pal.text,
        w - 66.0,
    );
    let h = (galley.size().y + 20.0).max(TAP);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    if resp.clicked() {
        *on = !*on;
    }
    let alpha = if ui.is_enabled() { 1.0 } else { 0.45 };
    ui.painter().galley(
        pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
        galley,
        pal.text,
    );
    let track = Rect::from_center_size(
        pos2(rect.right() - 23.0, rect.center().y),
        vec2(46.0, 26.0),
    );
    let k = ui.ctx().animate_bool(resp.id, *on);
    let fill = if *on { pal.accent } else { pal.border };
    ui.painter().rect_filled(
        track,
        CornerRadius::same(13),
        fill.gamma_multiply(alpha),
    );
    ui.painter().circle_filled(
        pos2(
            egui::lerp(track.left() + 13.0..=track.right() - 13.0, k),
            track.center().y,
        ),
        9.5,
        if *on { pal.accent_text } else { pal.text }.gamma_multiply(alpha),
    );
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, label)
    });
    resp.clicked()
}

/// A setting with a value; tapping it offers the choices.
pub fn value_row(ui: &mut Ui, label: &str, value: &str) -> bool {
    let pal = palette(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::click());
    pressed_fill(ui, rect.expand2(vec2(PAD, 0.0)), &resp);
    let w = rect.width() - 28.0;
    line_at(
        ui,
        rect.left_center() - vec2(0.0, 11.0),
        Align2::LEFT_CENTER,
        w,
        label,
        FontId::proportional(pal.body_size),
        pal.text,
    );
    line_at(
        ui,
        rect.left_center() + vec2(0.0, 11.0),
        Align2::LEFT_CENTER,
        w,
        value,
        FontId::proportional(pal.small_size),
        pal.text_muted,
    );
    let r = Rect::from_center_size(rect.right_center() - vec2(8.0, 0.0), vec2(16.0, 16.0));
    icons::paint(ui.painter(), r, Icon::Forward, pal.text_muted);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    resp.clicked()
}

/// A bar to drag or tap, for the position in a song and the volume. Returns
/// the value under the finger, and whether it was let go.
pub fn slider(ui: &mut Ui, rect: Rect, value: f32, id: Id, label: &str) -> (Option<f32>, bool) {
    let pal = palette(ui);
    let resp = ui.interact(rect, id, Sense::click_and_drag());
    let held = resp.is_pointer_button_down_on() || resp.dragged();
    let r = 7.0;
    let track = Rect::from_center_size(rect.center(), vec2(rect.width() - 2.0 * r, 4.0));
    let mut v = value.clamp(0.0, 1.0);
    let mut changed = None;
    if resp.dragged() || resp.clicked() || resp.drag_started() {
        if let Some(pos) = resp.interact_pointer_pos() {
            v = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);
            changed = Some(v);
        }
    }
    let x = track.left() + track.width() * v;
    let cr = CornerRadius::same(2);
    ui.painter().rect_filled(track, cr, pal.border);
    ui.painter().rect_filled(
        Rect::from_min_max(track.min, pos2(x, track.bottom())),
        cr,
        pal.accent,
    );
    ui.painter().circle_filled(
        pos2(x, track.center().y),
        if held { r + 3.0 } else { r },
        pal.accent,
    );
    resp.widget_info(|| egui::WidgetInfo::slider(true, v as f64, label));
    (changed, resp.drag_stopped() || resp.clicked())
}

/// A text box over the full width, with its label above it.
pub fn field(ui: &mut Ui, label: &str, text: &mut String, hint: &str) -> egui::Response {
    if !label.is_empty() {
        ui.label(muted(ui, label).text_style(egui::TextStyle::Small));
    }
    text_box(ui, text, hint, false)
}

pub fn text_box(ui: &mut Ui, text: &mut String, hint: &str, many: bool) -> egui::Response {
    let pal = palette(ui);
    let edit = if many {
        egui::TextEdit::multiline(text).desired_rows(5)
    } else {
        egui::TextEdit::singleline(text)
    };
    let hint = crate::ui::placeholder(ui, hint);
    ui.scope(|ui| {
        // Fields are the page's colour; on a page they need an edge.
        ui.visuals_mut().extreme_bg_color = pal.surface;
        ui.add(
            edit.margin(egui::Margin::symmetric(12, 12))
                .hint_text(hint)
                .desired_width(f32::INFINITY),
        )
    })
    .inner
}

/// A framed note with a button, for things that need attention.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let pal = palette(ui);
    egui::Frame::new()
        .fill(pal.surface)
        .corner_radius(CornerRadius::same(pal.radius + 4))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Text in place of an empty list.
pub fn empty(ui: &mut Ui, text: &str) {
    ui.add_space(28.0);
    ui.vertical_centered(|ui| {
        ui.set_max_width(300.0);
        ui.add(egui::Label::new(muted(ui, text)).wrap());
    });
}

/// A link in the accent colour. Returns true when tapped.
pub fn link(ui: &mut Ui, text: &str, size: f32) -> bool {
    let c = palette(ui).accent;
    ui.add(
        egui::Label::new(egui::RichText::new(text).color(c).size(size))
            .wrap()
            .sense(Sense::click()),
    )
    .clicked()
}
