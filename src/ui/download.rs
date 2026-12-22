//! "Download from a link": paste a video link, check the details yt-dlp
//! found, choose which ones go into the file, pick and frame the cover,
//! download.

use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, Rect, RichText, Sense, Stroke};

use super::{muted, palette, primary_button, secondary_button, strong, Cmd};
use crate::app::Core;
use crate::i18n::{t, tf};
use crate::library::Track;
use crate::metadata::source;
use crate::ytdlp::{Format, Request, State, VideoInfo};

const EDITOR: f32 = 260.0;
const FIELD_W: f32 = 330.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CoverMode {
    /// A square, framed by the user.
    Crop,
    Whole,
    None,
}

pub struct Picture {
    bytes: Vec<u8>,
    size: [u32; 2],
    tex: egui::TextureHandle,
}

#[derive(Clone, Copy)]
enum Drag {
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
    built_for: String,
    choices: Vec<Choice>,
    keep_source: bool,
    cover: CoverMode,
    picture: Option<Picture>,
    /// Crop square in image pixels: (x, y, side).
    crop: (f32, f32, f32),
    drag: Option<(Drag, (f32, f32, f32))>,
    format: Option<Format>,
    lookup_after: bool,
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
        true
    }

    /// Suggests values for every field from what yt-dlp returned.
    fn build(&mut self, ctx: &egui::Context, info: &VideoInfo) {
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

    fn request(&self, core: &Core, info: &VideoInfo, format: Format) -> Request {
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
            folder: core.settings.download_folder(),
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
fn crop_editor(ui: &mut egui::Ui, f: &mut DownloadForm) {
    let pal = palette(ui);
    let (area, resp) = ui.allocate_exact_size(vec2(EDITOR, EDITOR), Sense::click_and_drag());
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
    let scale = (EDITOR / w).min(EDITOR / h);
    let img = Rect::from_center_size(area.center(), vec2(w * scale, h * scale));
    if f.cover == CoverMode::None {
        egui::Image::new((p.tex.id(), img.size()))
            .tint(Color32::from_white_alpha(70))
            .paint_at(ui, img);
        return;
    }
    egui::Image::new((p.tex.id(), img.size())).paint_at(ui, img);
    if f.cover != CoverMode::Crop {
        return;
    }

    let to_screen = |(x, y, s): (f32, f32, f32)| {
        Rect::from_min_size(
            img.min + vec2(x * scale, y * scale),
            vec2(s * scale, s * scale),
        )
    };
    let sq = to_screen(f.crop);
    let handle = 9.0;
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

/// Returns false when the dialog should close.
pub fn show(ui: &mut egui::Ui, core: &Core, f: &mut DownloadForm, out: &mut Vec<Cmd>) -> bool {
    let pal = palette(ui);
    let mut keep = true;
    let state = &core.download;

    if core.tools.ytdlp.is_none() {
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
        State::Fetching => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(t("download.fetching"));
            });
            footer(ui, |_| {}, &mut keep);
        }
        State::Failed(e) => {
            let text = if e == "playlist" {
                t("download.playlist")
            } else {
                tf("download.failed", &[("error", e)])
            };
            ui.add(egui::Label::new(RichText::new(text).color(pal.danger)).wrap());
            ui.add_space(4.0);
            ui.add(egui::Label::new(muted(ui, t("download.failed_hint"))).wrap());
            footer(ui, |_| {}, &mut keep);
        }
        State::Downloading {
            title,
            progress,
            converting,
        } => {
            ui.label(strong(title));
            ui.add_space(8.0);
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
                    .wrap(),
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
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        main(ui);
        if secondary_button(ui, None, &t("common.close")).clicked() {
            *keep = false;
        }
    });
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
    if !meta.is_empty() {
        ui.label(muted(ui, meta.join("  ·  ")));
    }
    ui.add_space(14.0);

    ui.horizontal_top(|ui| {
        // Cover
        ui.vertical(|ui| {
            ui.set_width(EDITOR);
            section(ui, &t("download.cover"));
            crop_editor(ui, f);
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
            ui.add_space(4.0);
            if ui.button(t("download.other_picture")).clicked() {
                out.push(Cmd::PickDownloadCover);
            }
            if f.cover == CoverMode::Crop && has_pic {
                ui.add(
                    egui::Label::new(
                        muted(ui, t("download.crop_hint")).text_style(egui::TextStyle::Small),
                    )
                    .wrap(),
                );
            }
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
                                egui::ScrollArea::vertical()
                                    .id_salt("dl-comment")
                                    .max_height(84.0)
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::TextEdit::multiline(&mut c.value)
                                                .margin(super::FIELD_MARGIN)
                                                .desired_width(FIELD_W - 12.0)
                                                .desired_rows(3),
                                        );
                                    });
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
    let preferred = f.format.unwrap_or(core.settings.download_format);
    let mut format = if preferred.needs_ffmpeg() && !has_ffmpeg {
        Format::M4a
    } else {
        preferred
    };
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
}
