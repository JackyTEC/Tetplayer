//! "Download from a link": paste a video link, check the details yt-dlp
//! found, choose which ones go into the file, pick and frame the cover,
//! download.

use egui::{self, pos2, vec2, Color32, CornerRadius, Rect, RichText, Sense, Stroke};

use super::{muted, palette, primary_button, secondary_button, strong, Cmd};
use crate::app::Core;
use crate::i18n::{t, tf};
use crate::library::Track;
use crate::metadata::source;
use crate::ytdlp::{Format, Request, State, VideoInfo};

/// Size of the cover preview in the dialog.
const PREVIEW: f32 = 260.0;
/// Size of the picture in the adjust window.
const ADJUST: f32 = 460.0;
const FIELD_W: f32 = 330.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CoverMode {
    /// A square, framed by the user.
    Crop,
    Whole,
    None,
}

pub struct Picture {
    pub(crate) bytes: Vec<u8>,
    pub(crate) size: [u32; 2],
    pub(crate) tex: egui::TextureHandle,
}

#[derive(Clone, Copy)]
pub(crate) enum Drag {
    Move,
    /// Which corner is held: 0 top-left, 1 top-right, 2 bottom-left, 3 bottom-right.
    Corner(u8),
}

pub struct Choice {
    pub field: &'static str,
    pub value: String,
    pub on: bool,
    /// Where the suggestion came from, shown when hovering the field name.
    pub note: String,
}

pub struct DownloadForm {
    pub url: String,
    pub focus: bool,
    pub(crate) built_for: String,
    pub(crate) choices: Vec<Choice>,
    pub(crate) keep_source: bool,
    pub(crate) cover: CoverMode,
    pub(crate) picture: Option<Picture>,
    /// Crop square in image pixels: (x, y, side).
    pub(crate) crop: (f32, f32, f32),
    pub(crate) drag: Option<(Drag, (f32, f32, f32))>,
    /// Set while the adjust window is open: the crop to go back to on Cancel.
    pub(crate) adjusting: Option<(f32, f32, f32)>,
    pub(crate) format: Option<Format>,
    pub(crate) lookup_after: bool,
}

impl DownloadForm {
    pub fn new(url: String) -> Self {
        Self {
            url,
            focus: true,
            built_for: String::new(),
            choices: Vec::new(),
            keep_source: true,
            cover: CoverMode::Crop,
            picture: None,
            crop: (0.0, 0.0, 1.0),
            drag: None,
            adjusting: None,
            format: None,
            lookup_after: true,
        }
    }

    /// Uses `bytes` as the cover. Returns false if it is not a readable image.
    pub fn set_picture(&mut self, ctx: &egui::Context, bytes: Vec<u8>, from_video: bool) -> bool {
        let Ok(img) = image::load_from_memory(&bytes) else {
            return false;
        };
        let (w, h) = (img.width(), img.height());
        let preview = img
            .resize(640, 640, image::imageops::FilterType::Triangle)
            .to_rgba8();
        let ci = egui::ColorImage::from_rgba_unmultiplied(
            [preview.width() as usize, preview.height() as usize],
            preview.as_raw(),
        );
        let tex = ctx.load_texture("download-cover", ci, egui::TextureOptions::LINEAR);
        // Video thumbnails are often letterboxed; start on the picture itself.
        let (x, y, side) = if from_video {
            crate::covers::square_region(w, h)
        } else {
            let side = w.min(h);
            ((w - side) / 2, (h - side) / 2, side)
        };
        self.crop = (x as f32, y as f32, side as f32);
        self.picture = Some(Picture {
            bytes,
            size: [w, h],
            tex,
        });
        self.cover = CoverMode::Crop;
        // A picture of your own rarely has its subject in the middle.
        self.adjusting = (!from_video).then_some(self.crop);
        true
    }

    /// The largest square in the middle of the picture.
    pub(crate) fn reset_crop(&mut self) {
        if let Some(p) = &self.picture {
            let (w, h) = (p.size[0], p.size[1]);
            let side = w.min(h);
            self.crop = (
                ((w - side) / 2) as f32,
                ((h - side) / 2) as f32,
                side as f32,
            );
        }
    }

    /// Goes back to the square from before adjusting. False if the adjust
    /// window was not open.
    pub(crate) fn cancel_adjusting(&mut self) -> bool {
        let Some(before) = self.adjusting.take() else {
            return false;
        };
        self.crop = before;
        self.drag = None;
        true
    }

    /// True while the adjust window is open, so Escape closes only that.
    pub fn adjusting(&self) -> bool {
        self.adjusting.is_some()
    }

    /// Suggests values for every field from what yt-dlp returned.
    pub(crate) fn build(&mut self, ctx: &egui::Context, info: &VideoInfo) {
        self.built_for = info.url.clone();
        let channel = info
            .channel
            .trim_end_matches(" - Topic")
            .trim_end_matches("VEVO")
            .trim()
            .to_string();
        let (left, right) = source::split_artist_title(&info.title);

        // Artist: the music metadata if YouTube has it, otherwise the channel.
        let (artist, artist_note) = if !info.artist.is_empty() {
            (info.artist.clone(), t("download.note.music"))
        } else if !channel.is_empty() {
            (channel.clone(), t("download.note.channel"))
        } else if let Some(l) = &left {
            // No channel (a plain web page): fall back to "Artist - Title".
            (l.clone(), t("download.note.from_title"))
        } else {
            (String::new(), String::new())
        };
        // Title: drop a leading "Channel - " so it is not repeated.
        let (title, title_note) = if !info.track.is_empty() {
            (info.track.clone(), t("download.note.music"))
        } else {
            match left {
                Some(l)
                    if channel.is_empty()
                        || l.eq_ignore_ascii_case(&channel)
                        || l.eq_ignore_ascii_case(&artist) =>
                {
                    (right, t("download.note.from_title"))
                }
                _ => (
                    source::strip_video_noise(&info.title),
                    t("download.note.video_title"),
                ),
            }
        };
        let (album, album_note) = if !info.album.is_empty() {
            (info.album.clone(), t("download.note.music"))
        } else if !info.playlist_title.is_empty() {
            (info.playlist_title.clone(), t("download.note.playlist"))
        } else {
            (String::new(), String::new())
        };
        let (album_artist, aa_note) = if !info.album_artist.is_empty() {
            (info.album_artist.clone(), t("download.note.music"))
        } else if !info.playlist_channel.is_empty() {
            (
                info.playlist_channel.clone(),
                t("download.note.playlist_channel"),
            )
        } else {
            (String::new(), String::new())
        };
        let (track_no, track_note) = match (info.track_number, info.playlist_index) {
            (Some(n), _) => (n.to_string(), t("download.note.music")),
            (None, Some(n)) if !album.is_empty() => {
                (n.to_string(), t("download.note.playlist_position"))
            }
            _ => (String::new(), String::new()),
        };
        let (year, year_note, year_on) = match (info.release_year, info.upload_year) {
            (Some(y), _) => (y.to_string(), t("download.note.release"), true),
            // Upload year is often not the release year, so leave it off.
            (None, Some(y)) => (y.to_string(), t("download.note.upload"), false),
            _ => (String::new(), String::new(), false),
        };
        let desc: String = info.description.chars().take(4000).collect();
        self.choices = vec![
            Choice {
                field: "title",
                on: !title.is_empty(),
                value: title,
                note: title_note,
            },
            Choice {
                field: "artist",
                on: !artist.is_empty(),
                value: artist,
                note: artist_note,
            },
            Choice {
                field: "album",
                on: !album.is_empty(),
                value: album,
                note: album_note,
            },
            Choice {
                field: "album_artist",
                on: !album_artist.is_empty(),
                value: album_artist,
                note: aa_note,
            },
            Choice {
                field: "track_no",
                on: !track_no.is_empty(),
                value: track_no,
                note: track_note,
            },
            Choice {
                field: "year",
                on: year_on,
                value: year,
                note: year_note,
            },
            Choice {
                field: "genre",
                on: !info.genre.is_empty(),
                value: info.genre.clone(),
                note: String::new(),
            },
            Choice {
                field: "comment",
                on: false,
                value: desc,
                note: t("download.note.description"),
            },
        ];
        self.picture = None;
        self.cover = CoverMode::None;
        if let Some(b) = info.thumbnail.clone() {
            self.set_picture(ctx, b, true);
        }
    }

    /// The chosen format, or M4A if that one needs ffmpeg and there is none.
    pub(crate) fn usable_format(&self, core: &Core) -> Format {
        let preferred = self.format.unwrap_or(core.settings.download_format);
        if preferred.needs_ffmpeg() && core.tools.ffmpeg.is_none() {
            Format::M4a
        } else {
            preferred
        }
    }

    pub(crate) fn request(&self, core: &Core, info: &VideoInfo, format: Format) -> Request {
        let mut track = Track::default();
        for c in self.choices.iter().filter(|c| c.on) {
            track.set_field(c.field, &c.value);
        }
        if self.keep_source {
            track.source_url = info.url.clone();
            track.source_uploader = info.channel.clone();
        }
        let cover = match (&self.picture, self.cover) {
            (Some(p), CoverMode::Crop) => {
                let (x, y, s) = self.crop;
                crate::covers::prepare_embed_region(
                    &p.bytes,
                    Some((x.round() as u32, y.round() as u32, s.round() as u32)),
                    1200,
                )
            }
            (Some(p), CoverMode::Whole) => {
                crate::covers::prepare_embed_region(&p.bytes, None, 1200)
            }
            _ => None,
        };
        let stem = match (track.artist.is_empty(), track.title.is_empty()) {
            (false, false) => format!("{} - {}", track.artist, track.title),
            (true, false) => track.title.clone(),
            _ => info.title.clone(),
        };
        Request {
            url: info.url.clone(),
            lookup_after: self.lookup_after && core.settings.online_lookup,
            folder: core.settings.album_folder(&track.album),
            file_stem: stem,
            format,
            track,
            cover,
        }
    }
}

fn section(ui: &mut egui::Ui, text: &str) {
    ui.label(strong(text));
    ui.add_space(4.0);
}

/// A row of buttons where one is selected. Disabled options show `tip`.
fn segmented<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    value: &mut T,
    options: &[(T, String, bool, String)],
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (v, label, enabled, tip) in options {
            let r = ui.add_enabled(*enabled, egui::SelectableLabel::new(*value == *v, label));
            let r = if tip.is_empty() {
                r
            } else {
                r.on_hover_text(tip).on_disabled_hover_text(tip)
            };
            if r.clicked() {
                *value = *v;
            }
        }
    });
}

/// Shows the picture with a square you can move and resize.
/// `size` is the space it takes and `handle` the size of the corners.
pub(crate) fn crop_editor(ui: &mut egui::Ui, f: &mut DownloadForm, size: egui::Vec2, handle: f32) {
    let pal = palette(ui);
    let (area, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    ui.painter()
        .rect_filled(area, CornerRadius::same(pal.radius), pal.surface);
    let Some(p) = &f.picture else {
        ui.painter().text(
            area.center(),
            egui::Align2::CENTER_CENTER,
            t("download.no_cover"),
            egui::TextStyle::Body.resolve(ui.style()),
            pal.text_muted,
        );
        return;
    };
    let (w, h) = (p.size[0] as f32, p.size[1] as f32);
    let scale = (size.x / w).min(size.y / h);
    let img = Rect::from_center_size(area.center(), vec2(w * scale, h * scale));
    egui::Image::new((p.tex.id(), img.size())).paint_at(ui, img);

    let to_screen = |(x, y, s): (f32, f32, f32)| {
        Rect::from_min_size(
            img.min + vec2(x * scale, y * scale),
            vec2(s * scale, s * scale),
        )
    };
    let sq = to_screen(f.crop);
    let corners = [
        sq.left_top(),
        sq.right_top(),
        sq.left_bottom(),
        sq.right_bottom(),
    ];
    let hit_corner = |pos: egui::Pos2| {
        corners
            .iter()
            .position(|c| c.distance(pos) <= handle * 1.6)
            .map(|i| i as u8)
    };

    if resp.drag_started() {
        // Where the button went down, not where the drag was first noticed.
        if let Some(pos) = resp.ctx.input(|i| i.pointer.press_origin()) {
            f.drag = match hit_corner(pos) {
                Some(c) => Some((Drag::Corner(c), f.crop)),
                None if sq.contains(pos) => Some((Drag::Move, f.crop)),
                None => None,
            };
        }
    }
    if resp.dragged() {
        if let (Some((mode, start)), Some(origin), Some(now)) = (
            f.drag,
            resp.ctx.input(|i| i.pointer.press_origin()),
            resp.interact_pointer_pos(),
        ) {
            let d = (now - origin) / scale;
            let (sx, sy, ss) = start;
            let min_side = (w.min(h) * 0.1).max(16.0);
            f.crop = match mode {
                Drag::Move => (
                    (sx + d.x).clamp(0.0, w - ss),
                    (sy + d.y).clamp(0.0, h - ss),
                    ss,
                ),
                Drag::Corner(c) => {
                    // Keep the opposite corner fixed; the larger of the two
                    // pointer movements sets the new size.
                    let (ax, ay) = match c {
                        0 => (sx + ss, sy + ss),
                        1 => (sx, sy + ss),
                        2 => (sx + ss, sy),
                        _ => (sx, sy),
                    };
                    let px = match c {
                        0 | 2 => sx + d.x,
                        _ => sx + ss + d.x,
                    };
                    let py = match c {
                        0 | 1 => sy + d.y,
                        _ => sy + ss + d.y,
                    };
                    let max_side = match c {
                        0 => ax.min(ay),
                        1 => (w - ax).min(ay),
                        2 => ax.min(h - ay),
                        _ => (w - ax).min(h - ay),
                    };
                    let side = (px - ax)
                        .abs()
                        .max((py - ay).abs())
                        .clamp(min_side, max_side.max(min_side));
                    let x = if matches!(c, 0 | 2) { ax - side } else { ax };
                    let y = if matches!(c, 0 | 1) { ay - side } else { ay };
                    (x.clamp(0.0, w - side), y.clamp(0.0, h - side), side)
                }
            };
        }
    }
    if resp.drag_stopped() {
        f.drag = None;
    }

    // Cursor feedback
    if let Some(pos) = resp.hover_pos() {
        let icon = match (f.drag, hit_corner(pos)) {
            (Some((Drag::Move, _)), _) => egui::CursorIcon::Grabbing,
            (Some((Drag::Corner(c), _)), _) | (None, Some(c)) => {
                if c == 0 || c == 3 {
                    egui::CursorIcon::ResizeNwSe
                } else {
                    egui::CursorIcon::ResizeNeSw
                }
            }
            (None, None) if sq.contains(pos) => egui::CursorIcon::Grab,
            _ => egui::CursorIcon::Default,
        };
        ui.ctx().set_cursor_icon(icon);
    }

    // Dim everything outside the square, then outline it.
    let sq = to_screen(f.crop);
    let shade = Color32::from_black_alpha(150);
    let painter = ui.painter().with_clip_rect(img);
    painter.rect_filled(
        Rect::from_min_max(img.min, pos2(img.max.x, sq.min.y)),
        0.0,
        shade,
    );
    painter.rect_filled(
        Rect::from_min_max(pos2(img.min.x, sq.max.y), img.max),
        0.0,
        shade,
    );
    painter.rect_filled(
        Rect::from_min_max(pos2(img.min.x, sq.min.y), pos2(sq.min.x, sq.max.y)),
        0.0,
        shade,
    );
    painter.rect_filled(
        Rect::from_min_max(pos2(sq.max.x, sq.min.y), pos2(img.max.x, sq.max.y)),
        0.0,
        shade,
    );
    let painter = ui.painter().with_clip_rect(area.expand(handle));
    painter.rect_stroke(
        sq,
        0.0,
        Stroke::new(1.5_f32, Color32::WHITE),
        egui::StrokeKind::Inside,
    );
    for c in [
        sq.left_top(),
        sq.right_top(),
        sq.left_bottom(),
        sq.right_bottom(),
    ] {
        painter.rect_filled(
            Rect::from_center_size(c, vec2(handle, handle)),
            2.0,
            Color32::WHITE,
        );
    }
}

/// Shows the cover as it will be saved. Returns the response so a click can
/// open the adjust window.
pub(crate) fn cover_preview(ui: &mut egui::Ui, f: &DownloadForm, size: f32) -> egui::Response {
    let pal = palette(ui);
    let clickable = f.cover == CoverMode::Crop && f.picture.is_some();
    let sense = if clickable {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (area, resp) = ui.allocate_exact_size(vec2(size, size), sense);
    let radius = CornerRadius::same(pal.radius);
    ui.painter().rect_filled(area, radius, pal.surface);
    let empty = |ui: &mut egui::Ui| {
        ui.painter().text(
            area.center(),
            egui::Align2::CENTER_CENTER,
            t("download.no_cover"),
            egui::TextStyle::Body.resolve(ui.style()),
            pal.text_muted,
        );
    };
    let Some(p) = &f.picture else {
        empty(ui);
        return resp;
    };
    let (w, h) = (p.size[0] as f32, p.size[1] as f32);
    match f.cover {
        CoverMode::None => empty(ui),
        CoverMode::Whole => {
            let scale = (size / w).min(size / h);
            let img = Rect::from_center_size(area.center(), vec2(w * scale, h * scale));
            egui::Image::new((p.tex.id(), img.size())).paint_at(ui, img);
        }
        CoverMode::Crop => {
            let (x, y, s) = f.crop;
            let uv = Rect::from_min_max(pos2(x / w, y / h), pos2((x + s) / w, (y + s) / h));
            egui::Image::new((p.tex.id(), area.size()))
                .uv(uv)
                .corner_radius(radius)
                .paint_at(ui, area);
            if resp.hovered() {
                ui.painter()
                    .rect_filled(area, radius, Color32::from_black_alpha(90));
                ui.painter().text(
                    area.center(),
                    egui::Align2::CENTER_CENTER,
                    t("download.adjust"),
                    egui::TextStyle::Button.resolve(ui.style()),
                    Color32::WHITE,
                );
            }
        }
    }
    if clickable {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Window in the middle of the screen for moving and resizing the square.
fn adjust_window(ctx: &egui::Context, f: &mut DownloadForm) {
    let Some(before) = f.adjusting else {
        return;
    };
    let id = egui::Id::new("dl-adjust");
    // A button left focused under the modal makes egui move focus, which
    // scrolls the dialog behind it.
    ctx.memory_mut(|m| {
        if let Some(focused) = m.focused() {
            m.surrender_focus(focused);
        }
    });
    // Keep it above the download window, which shares its layer order.
    ctx.move_to_top(egui::LayerId::new(egui::Order::Foreground, id));
    let mut done = None;
    egui::Modal::new(id)
        .frame(egui::Frame::window(&ctx.style()).inner_margin(egui::Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(ADJUST);
            ui.label(strong(t("download.adjust_title")));
            ui.add_space(2.0);
            ui.label(muted(ui, t("download.crop_hint")).text_style(egui::TextStyle::Small));
            ui.add_space(12.0);
            crop_editor(ui, f, vec2(ADJUST, ADJUST), 11.0);
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                if secondary_button(ui, None, &t("download.adjust_reset")).clicked() {
                    f.reset_crop();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if accent_button(ui, &t("download.adjust_done")).clicked() {
                        done = Some(true);
                    }
                    if secondary_button(ui, None, &t("common.cancel")).clicked() {
                        done = Some(false);
                    }
                });
            });
        });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        done = Some(false);
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
        done = Some(true);
    }
    match done {
        Some(true) => f.adjusting = None,
        Some(false) => {
            f.crop = before;
            f.adjusting = None;
        }
        None => {}
    }
    if done.is_some() {
        f.drag = None;
    }
}

/// Text-only version of the main action button.
fn accent_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let pal = palette(ui);
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, pal.accent_text);
    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 36.0, 34.0), Sense::click());
    let fill = if resp.hovered() {
        pal.accent.gamma_multiply(0.9)
    } else {
        pal.accent
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(pal.radius), fill);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, pal.accent_text);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Copies yt-dlp's full output from the failed run, for a bug report.
pub(crate) fn log_button(ui: &mut egui::Ui) {
    let Ok(log) = std::fs::read_to_string(crate::ytdlp::log_path()) else {
        return;
    };
    let copied_id = egui::Id::new("dl-log-copied");
    let copied: bool = ui.data(|d| d.get_temp(copied_id)).unwrap_or(false);
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if ui.button(t("download.copy_log")).clicked() {
            ui.ctx().copy_text(log);
            ui.data_mut(|d| d.insert_temp(copied_id, true));
        }
        if copied {
            ui.label(muted(ui, t("download.log_copied")));
        }
    });
}

/// Button that downloads Deno, with a spinner while it runs. `small` for
/// use inside a line of text.
pub(crate) fn deno_button(ui: &mut egui::Ui, core: &Core, out: &mut Vec<Cmd>, small: bool) {
    let busy = core.tool_busy.is_some();
    let label = if busy {
        t("download.installing_deno")
    } else {
        t("download.install_deno")
    };
    ui.horizontal(|ui| {
        let clicked = if small {
            ui.add_enabled(!busy, egui::Button::new(label).small())
                .clicked()
        } else {
            ui.add_enabled_ui(!busy, |ui| {
                primary_button(ui, super::icons::Icon::Plus, &label)
            })
            .inner
            .clicked()
        };
        if clicked {
            out.push(Cmd::InstallDeno);
        }
        if busy {
            ui.spinner();
        }
    });
}

/// Returns false when the dialog should close.
pub fn show(ui: &mut egui::Ui, core: &Core, f: &mut DownloadForm, out: &mut Vec<Cmd>) -> bool {
    let pal = palette(ui);
    let mut keep = true;
    let state = &core.download;
    if !matches!(state, State::Failed(_)) {
        ui.data_mut(|d| d.remove::<bool>(egui::Id::new("dl-log-copied")));
    }

    // yt-dlp is set up on its own with the first link; ask only if that failed.
    if core.tools.ytdlp.is_none() && core.setup_failed && !state.busy() {
        ui.label(strong(t("download.need_ytdlp")));
        ui.add_space(4.0);
        ui.add(egui::Label::new(muted(ui, t("download.need_ytdlp_body"))).wrap());
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            let busy = core.tool_busy.is_some();
            let label = if busy {
                t("download.installing")
            } else {
                t("download.install_ytdlp")
            };
            if ui
                .add_enabled_ui(!busy, |ui| {
                    primary_button(ui, super::icons::Icon::Plus, &label)
                })
                .inner
                .clicked()
            {
                out.push(Cmd::InstallYtDlp);
            }
            if secondary_button(ui, None, &t("download.choose_ytdlp")).clicked() {
                out.push(Cmd::PickYtDlp);
            }
            if busy {
                ui.spinner();
            }
        });
        footer(ui, |_| {}, &mut keep);
        return keep;
    }

    // Link row
    let busy = state.busy();
    ui.horizontal(|ui| {
        let button_w = 120.0;
        let r = ui.add_enabled(
            !busy,
            egui::TextEdit::singleline(&mut f.url)
                .margin(super::FIELD_MARGIN)
                .hint_text(super::placeholder(ui, t("download.url_hint")))
                .desired_width(ui.available_width() - button_w - 8.0),
        );
        if f.focus {
            r.request_focus();
            f.focus = false;
        }
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let go = ui.add_enabled(
            !busy && !f.url.trim().is_empty(),
            egui::Button::new(t("download.get_details")).min_size(vec2(button_w, 30.0)),
        );
        if (go.clicked() || enter) && !busy && !f.url.trim().is_empty() {
            f.built_for.clear();
            out.push(Cmd::FetchVideo(f.url.trim().to_string()));
        }
    });
    ui.add_space(14.0);

    match state {
        State::Idle => {
            ui.add(egui::Label::new(muted(ui, t("download.intro"))).wrap());
            footer(ui, |_| {}, &mut keep);
        }
        State::SettingUp => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(t("download.setting_up"));
            });
            ui.add_space(4.0);
            ui.add(egui::Label::new(muted(ui, t("download.setting_up_hint"))).wrap());
            footer(ui, |_| {}, &mut keep);
        }
        State::Fetching => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(t("download.fetching"));
            });
            footer(ui, |_| {}, &mut keep);
        }
        State::Failed(e) if e == "playlist" => {
            ui.add(
                egui::Label::new(RichText::new(t("download.playlist")).color(pal.danger)).wrap(),
            );
            footer(ui, |_| {}, &mut keep);
        }
        State::Failed(e) => {
            let forbidden = crate::ytdlp::is_forbidden(e);
            if forbidden {
                ui.label(strong(t("download.forbidden")));
                ui.add_space(4.0);
            }
            // Selectable, so the error can be copied into a search or a report.
            ui.add(
                egui::Label::new(
                    RichText::new(tf("download.failed", &[("error", e)])).color(pal.danger),
                )
                .wrap()
                .selectable(true),
            );
            ui.add_space(8.0);
            if forbidden && core.tools.js.is_none() {
                ui.add(egui::Label::new(muted(ui, t("download.forbidden_no_js"))).wrap());
                ui.add_space(10.0);
                deno_button(ui, core, out, false);
            } else if forbidden {
                ui.add(egui::Label::new(muted(ui, t("download.forbidden_hint"))).wrap());
            } else {
                ui.add(egui::Label::new(muted(ui, t("download.failed_hint"))).wrap());
            }
            log_button(ui);
            footer(ui, |_| {}, &mut keep);
        }
        State::Downloading {
            title,
            progress,
            converting,
            retrying,
        } => {
            ui.label(strong(title));
            ui.add_space(8.0);
            if *retrying {
                ui.add(egui::Label::new(muted(ui, t("download.retrying"))).wrap());
                ui.add_space(6.0);
            }
            let text = if *converting {
                t("download.converting")
            } else {
                format!("{:.0}%", progress * 100.0)
            };
            ui.add(egui::ProgressBar::new(if *converting { 1.0 } else { *progress }).text(text));
            ui.add_space(6.0);
            ui.label(muted(ui, t("download.hide_hint")).text_style(egui::TextStyle::Small));
            footer(
                ui,
                |ui| {
                    if ui.button(t("download.cancel")).clicked() {
                        out.push(Cmd::CancelDownload);
                    }
                },
                &mut keep,
            );
        }
        State::Done { path, warning } => {
            ui.label(strong(t("download.done")));
            ui.add(egui::Label::new(muted(ui, path.display().to_string())).wrap());
            if let Some(w) = warning {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(tf("download.tag_warning", &[("error", w)]))
                            .color(pal.danger),
                    )
                    .wrap()
                    .selectable(true),
                );
            }
            let mut another = false;
            footer(
                ui,
                |ui| {
                    if ui.button(t("download.another")).clicked() {
                        another = true;
                    }
                },
                &mut keep,
            );
            if another {
                f.url.clear();
                f.focus = true;
                out.push(Cmd::ClearDownload);
            } else if !keep {
                out.push(Cmd::ClearDownload);
            }
        }
        State::Ready(info) => {
            if f.built_for != info.url {
                f.build(ui.ctx(), info);
            }
            review(ui, core, f, info, out, &mut keep);
        }
    }
    keep
}

/// Bottom row: the main action on the far right, Close to its left.
fn footer(ui: &mut egui::Ui, main: impl FnOnce(&mut egui::Ui), keep: &mut bool) {
    ui.add_space(16.0);
    // A fixed-height row; a bare layout would stretch to the window's height.
    let row = vec2(ui.available_width(), 34.0);
    ui.allocate_ui_with_layout(
        row,
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            main(ui);
            if secondary_button(ui, None, &t("common.close")).clicked() {
                *keep = false;
            }
        },
    );
}

/// Channel, length and playlist of what was found.
pub(crate) fn about_video(info: &VideoInfo) -> Vec<String> {
    let mut meta = Vec::new();
    if !info.channel.is_empty() {
        meta.push(info.channel.clone());
    }
    if info.duration_s > 0.0 {
        meta.push(super::fmt_time((info.duration_s * 1000.0) as u64));
    }
    if !info.playlist_title.is_empty() {
        meta.push(tf(
            "download.from_playlist",
            &[("name", &info.playlist_title)],
        ));
    }
    meta
}

fn review(
    ui: &mut egui::Ui,
    core: &Core,
    f: &mut DownloadForm,
    info: &VideoInfo,
    out: &mut Vec<Cmd>,
    keep: &mut bool,
) {
    let has_ffmpeg = core.tools.ffmpeg.is_some();

    // What was found
    ui.add(egui::Label::new(strong(&info.title)).wrap());
    let meta = about_video(info);
    if !meta.is_empty() {
        ui.label(muted(ui, meta.join("  ·  ")));
    }
    ui.add_space(14.0);

    ui.horizontal_top(|ui| {
        // Cover
        ui.vertical(|ui| {
            ui.set_width(PREVIEW);
            section(ui, &t("download.cover"));
            if cover_preview(ui, f, PREVIEW).clicked() {
                f.adjusting = Some(f.crop);
            }
            ui.add_space(8.0);
            let has_pic = f.picture.is_some();
            let mut mode = f.cover;
            segmented(
                ui,
                &mut mode,
                &[
                    (
                        CoverMode::Crop,
                        t("download.cover_square"),
                        has_pic,
                        String::new(),
                    ),
                    (
                        CoverMode::Whole,
                        t("download.cover_full"),
                        has_pic,
                        String::new(),
                    ),
                    (
                        CoverMode::None,
                        t("download.cover_none"),
                        true,
                        String::new(),
                    ),
                ],
            );
            f.cover = mode;
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        f.cover == CoverMode::Crop && has_pic,
                        egui::Button::new(t("download.adjust")),
                    )
                    .clicked()
                {
                    f.adjusting = Some(f.crop);
                }
                if ui.button(t("download.other_picture")).clicked() {
                    out.push(Cmd::PickDownloadCover);
                }
            });
        });
        ui.add_space(24.0);

        // Details
        ui.vertical(|ui| {
            section(ui, &t("download.details"));
            ui.add(
                egui::Label::new(
                    muted(ui, t("download.choose")).text_style(egui::TextStyle::Small),
                )
                .wrap(),
            );
            ui.add_space(6.0);
            egui::Grid::new("dl-fields")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .min_col_width(110.0)
                .show(ui, |ui| {
                    for c in f.choices.iter_mut() {
                        let r = ui.checkbox(&mut c.on, t(&format!("field.{}", c.field)));
                        if !c.note.is_empty() {
                            r.on_hover_text(&c.note);
                        }
                        ui.add_enabled_ui(c.on, |ui| {
                            ui.set_width(FIELD_W);
                            if c.field == "comment" {
                                let area = egui::ScrollArea::vertical()
                                    .id_salt("dl-comment")
                                    .min_scrolled_height(160.0)
                                    .max_height(220.0)
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::TextEdit::multiline(&mut c.value)
                                                .margin(super::FIELD_MARGIN)
                                                .desired_width(FIELD_W - 12.0)
                                                .desired_rows(8),
                                        );
                                    });
                                super::hold_scroll(ui, &area);
                            } else {
                                ui.add(
                                    egui::TextEdit::singleline(&mut c.value)
                                        .margin(super::FIELD_MARGIN)
                                        .desired_width(FIELD_W),
                                );
                            }
                        });
                        ui.end_row();
                    }
                    let r = ui.checkbox(&mut f.keep_source, t("download.keep_source"));
                    r.on_hover_text(t("download.note.source"));
                    ui.scope(|ui| {
                        ui.set_width(FIELD_W);
                        let link = if info.channel.is_empty() {
                            info.url.clone()
                        } else {
                            format!("{}  ·  {}", info.channel, info.url)
                        };
                        ui.add(egui::Label::new(muted(ui, link)).truncate());
                    });
                    ui.end_row();
                });
        });
    });

    // File
    ui.add_space(18.0);
    section(ui, &t("download.file"));
    if core.tools.js.is_none() && crate::ytdlp::is_youtube(&info.url) {
        let pal = palette(ui);
        egui::Frame::new()
            .fill(pal.surface)
            .corner_radius(CornerRadius::same(pal.radius))
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(egui::Label::new(t("download.no_js")).wrap());
                ui.add_space(8.0);
                deno_button(ui, core, out, true);
            });
        ui.add_space(10.0);
    }
    let preferred = f.format.unwrap_or(core.settings.download_format);
    let mut format = f.usable_format(core);
    let need = t("download.needs_ffmpeg");
    egui::Grid::new("dl-options")
        .num_columns(2)
        .spacing([12.0, 10.0])
        .min_col_width(110.0)
        .show(ui, |ui| {
            ui.label(t("download.format"));
            ui.vertical(|ui| {
                segmented(
                    ui,
                    &mut format,
                    &[
                        (
                            Format::Opus,
                            t("download.format_opus"),
                            has_ffmpeg,
                            if has_ffmpeg {
                                t("download.format_opus_tip")
                            } else {
                                need.clone()
                            },
                        ),
                        (
                            Format::M4a,
                            t("download.format_m4a"),
                            true,
                            t("download.format_m4a_tip"),
                        ),
                        (
                            Format::Mp3,
                            t("download.format_mp3"),
                            has_ffmpeg,
                            if has_ffmpeg {
                                t("download.format_mp3_tip")
                            } else {
                                need.clone()
                            },
                        ),
                    ],
                );
                if !has_ffmpeg {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            muted(ui, t("download.no_ffmpeg")).text_style(egui::TextStyle::Small),
                        );
                        if cfg!(windows) {
                            let busy = core.tool_busy.is_some();
                            if ui
                                .add_enabled(
                                    !busy,
                                    egui::Button::new(t("download.install_ffmpeg")).small(),
                                )
                                .clicked()
                            {
                                out.push(Cmd::InstallFfmpeg);
                            }
                            if busy {
                                ui.spinner();
                            }
                        }
                    });
                }
            });
            ui.end_row();
            ui.label(t("download.save_to"));
            ui.horizontal(|ui| {
                if ui.button(t("download.change")).clicked() {
                    out.push(Cmd::PickDownloadFolder);
                }
                ui.add(
                    egui::Label::new(muted(
                        ui,
                        core.settings.download_folder().display().to_string(),
                    ))
                    .truncate(),
                );
            });
            ui.end_row();
        });
    if format != preferred {
        f.format = Some(format);
    }
    if core.settings.online_lookup {
        ui.add_space(6.0);
        ui.checkbox(&mut f.lookup_after, t("download.lookup_after"));
    }

    let mut go = false;
    footer(
        ui,
        |ui| {
            go = primary_button(ui, super::icons::Icon::Plus, &t("download.download")).clicked();
        },
        keep,
    );
    if go {
        out.push(Cmd::StartDownload(Box::new(f.request(core, info, format))));
    }
    adjust_window(ui.ctx(), f);
}
