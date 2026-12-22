//! "Download from a link": paste a video link, check the details yt-dlp
//! found, choose which ones go into the file, download.

use eframe::egui::{self, vec2, RichText};

use super::{muted, palette, primary_button, secondary_button, strong, Cmd};
use crate::app::Core;
use crate::i18n::{t, tf};
use crate::library::Track;
use crate::metadata::source;
use crate::ytdlp::{Format, Request, State, VideoInfo};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CoverMode {
    Square,
    Full,
    None,
}

pub struct Choice {
    pub field: &'static str,
    pub value: String,
    pub on: bool,
    /// Where the suggestion came from, shown next to the field.
    pub note: String,
}

pub struct DownloadForm {
    pub url: String,
    pub focus: bool,
    built_for: String,
    choices: Vec<Choice>,
    keep_source: bool,
    cover: CoverMode,
    thumb: Option<(egui::TextureHandle, [u32; 2])>,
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
            cover: CoverMode::Square,
            thumb: None,
            format: None,
            lookup_after: true,
        }
    }

    /// Suggests values for every field from what yt-dlp returned.
    fn build(&mut self, ctx: &egui::Context, info: &VideoInfo) {
        self.built_for = info.url.clone();
        let topic = info.channel.strip_suffix(" - Topic");
        let (split_artist, split_title) = source::split_artist_title(&info.title);

        let (title, title_note) = if !info.track.is_empty() {
            (info.track.clone(), t("download.note.music"))
        } else if topic.is_some() {
            (info.title.clone(), t("download.note.video_title"))
        } else {
            (split_title, t("download.note.from_title"))
        };
        let (artist, artist_note) = if !info.artist.is_empty() {
            (info.artist.clone(), t("download.note.music"))
        } else if let Some(a) = topic {
            (a.to_string(), t("download.note.channel"))
        } else if let Some(a) = split_artist {
            (a, t("download.note.from_title"))
        } else {
            (
                info.channel.trim_end_matches("VEVO").to_string(),
                t("download.note.channel"),
            )
        };
        let (year, year_note, year_on) = match (info.release_year, info.upload_year) {
            (Some(y), _) => (y.to_string(), t("download.note.release"), true),
            // Upload year is often not the release year, so leave it off.
            (None, Some(y)) => (y.to_string(), t("download.note.upload"), false),
            _ => (String::new(), String::new(), false),
        };
        let music = t("download.note.music");
        let mut c = vec![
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
                on: !info.album.is_empty(),
                value: info.album.clone(),
                note: if info.album.is_empty() {
                    String::new()
                } else {
                    music.clone()
                },
            },
            Choice {
                field: "album_artist",
                on: !info.album_artist.is_empty(),
                value: info.album_artist.clone(),
                note: if info.album_artist.is_empty() {
                    String::new()
                } else {
                    music.clone()
                },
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
                field: "track_no",
                on: info.track_number.is_some(),
                value: info.track_number.map(|n| n.to_string()).unwrap_or_default(),
                note: if info.track_number.is_some() {
                    music
                } else {
                    String::new()
                },
            },
        ];
        let desc: String = info.description.chars().take(2000).collect();
        c.push(Choice {
            field: "comment",
            on: false,
            value: desc,
            note: t("download.note.description"),
        });
        self.choices = c;

        self.thumb = info
            .thumbnail
            .as_ref()
            .and_then(|b| image::load_from_memory(b).ok())
            .map(|img| {
                let size = [img.width(), img.height()];
                let img = img
                    .resize(480, 480, image::imageops::FilterType::Triangle)
                    .to_rgba8();
                let ci = egui::ColorImage::from_rgba_unmultiplied(
                    [img.width() as usize, img.height() as usize],
                    img.as_raw(),
                );
                (
                    ctx.load_texture("download-thumb", ci, egui::TextureOptions::LINEAR),
                    size,
                )
            });
        if self.thumb.is_none() {
            self.cover = CoverMode::None;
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
        let cover = match self.cover {
            CoverMode::None => None,
            mode => info
                .thumbnail
                .as_deref()
                .and_then(|b| crate::covers::prepare_embed(b, mode == CoverMode::Square, 1200)),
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

/// Returns false when the dialog should close.
pub fn show(ui: &mut egui::Ui, core: &Core, f: &mut DownloadForm, out: &mut Vec<Cmd>) -> bool {
    let pal = palette(ui);
    let mut keep = true;
    let state = &core.download;

    // yt-dlp missing: explain and offer to fetch it.
    if core.tools.ytdlp.is_none() {
        ui.set_max_width(520.0);
        ui.label(strong(t("download.need_ytdlp")));
        ui.add(egui::Label::new(muted(ui, t("download.need_ytdlp_body"))).wrap());
        ui.add_space(10.0);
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
        });
        ui.add_space(10.0);
        if ui.button(t("common.close")).clicked() {
            keep = false;
        }
        return keep;
    }

    // Link field
    ui.horizontal(|ui| {
        let busy = state.busy();
        let r = ui.add_enabled(
            !busy,
            egui::TextEdit::singleline(&mut f.url)
                .hint_text(super::placeholder(ui, t("download.url_hint")))
                .desired_width(560.0),
        );
        if f.focus {
            r.request_focus();
            f.focus = false;
        }
        let go = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if ui
            .add_enabled(
                !busy && !f.url.trim().is_empty(),
                egui::Button::new(t("download.get_details")),
            )
            .clicked()
            || (go && !busy)
        {
            f.built_for.clear();
            out.push(Cmd::FetchVideo(f.url.trim().to_string()));
        }
    });
    ui.add_space(10.0);

    match state {
        State::Idle => {
            ui.label(muted(ui, t("download.intro")));
        }
        State::Fetching => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(t("download.fetching"));
            });
        }
        State::Failed(e) => {
            let text = if e == "playlist" {
                t("download.playlist")
            } else {
                tf("download.failed", &[("error", e)])
            };
            ui.add(egui::Label::new(RichText::new(text).color(pal.danger)).wrap());
            ui.add(egui::Label::new(muted(ui, t("download.failed_hint"))).wrap());
        }
        State::Downloading {
            title,
            progress,
            converting,
        } => {
            ui.label(strong(title));
            ui.add_space(6.0);
            let text = if *converting {
                t("download.converting")
            } else {
                format!("{:.0}%", progress * 100.0)
            };
            ui.add(
                egui::ProgressBar::new(if *converting { 1.0 } else { *progress })
                    .text(text)
                    .desired_width(520.0),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(t("download.cancel")).clicked() {
                    out.push(Cmd::CancelDownload);
                }
                if ui.button(t("download.hide")).clicked() {
                    keep = false;
                }
            });
            ui.label(muted(ui, t("download.hide_hint")).text_style(egui::TextStyle::Small));
        }
        State::Done { path, warning } => {
            ui.label(strong(t("download.done")));
            ui.add(egui::Label::new(muted(ui, path.display().to_string())).wrap());
            if let Some(w) = warning {
                ui.add(
                    egui::Label::new(
                        RichText::new(tf("download.tag_warning", &[("error", w)]))
                            .color(pal.danger),
                    )
                    .wrap(),
                );
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(t("download.another")).clicked() {
                    f.url.clear();
                    f.focus = true;
                    out.push(Cmd::ClearDownload);
                }
                if ui.button(t("common.close")).clicked() {
                    out.push(Cmd::ClearDownload);
                    keep = false;
                }
            });
        }
        State::Ready(info) => {
            if f.built_for != info.url {
                f.build(ui.ctx(), info);
            }
            review(ui, core, f, info, out);
        }
    }

    if !matches!(state, State::Downloading { .. } | State::Done { .. }) {
        ui.add_space(8.0);
        if ui.button(t("common.close")).clicked() {
            keep = false;
        }
    }
    keep
}

fn review(
    ui: &mut egui::Ui,
    core: &Core,
    f: &mut DownloadForm,
    info: &VideoInfo,
    out: &mut Vec<Cmd>,
) {
    let pal = palette(ui);
    let has_ffmpeg = core.tools.ffmpeg.is_some();

    ui.label(strong(&info.title));
    let mut meta = Vec::new();
    if !info.channel.is_empty() {
        meta.push(info.channel.clone());
    }
    if info.duration_s > 0.0 {
        meta.push(super::fmt_time((info.duration_s * 1000.0) as u64));
    }
    if !meta.is_empty() {
        ui.label(muted(ui, meta.join("  ·  ")));
    }
    ui.add_space(10.0);
    ui.horizontal_top(|ui| {
        // Cover preview
        ui.vertical(|ui| {
            ui.set_width(200.0);
            let rect_size = vec2(200.0, 200.0);
            match (&f.thumb, f.cover) {
                (Some((tex, [w, h])), CoverMode::Square) => {
                    let (x, y, side) = crate::covers::square_region(*w, *h);
                    let uv = egui::Rect::from_min_max(
                        egui::pos2(x as f32 / *w as f32, y as f32 / *h as f32),
                        egui::pos2((x + side) as f32 / *w as f32, (y + side) as f32 / *h as f32),
                    );
                    ui.add(
                        egui::Image::new((tex.id(), rect_size))
                            .uv(uv)
                            .corner_radius(egui::CornerRadius::same(pal.cover_radius)),
                    );
                }
                (Some((tex, [w, h])), CoverMode::Full) => {
                    let s = vec2(200.0, 200.0 * *h as f32 / *w as f32);
                    ui.add(
                        egui::Image::new((tex.id(), s))
                            .corner_radius(egui::CornerRadius::same(pal.cover_radius)),
                    );
                }
                _ => {
                    let (r, _) = ui.allocate_exact_size(rect_size, egui::Sense::hover());
                    ui.painter().rect_filled(
                        r,
                        egui::CornerRadius::same(pal.cover_radius),
                        pal.surface,
                    );
                    ui.painter().text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        t("download.no_cover"),
                        egui::TextStyle::Body.resolve(ui.style()),
                        pal.text_muted,
                    );
                }
            }
            ui.add_space(6.0);
            ui.add_enabled_ui(f.thumb.is_some(), |ui| {
                ui.radio_value(&mut f.cover, CoverMode::Square, t("download.cover_square"));
                ui.radio_value(&mut f.cover, CoverMode::Full, t("download.cover_full"));
            });
            ui.radio_value(&mut f.cover, CoverMode::None, t("download.cover_none"));
        });
        ui.add_space(16.0);

        // Fields
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            ui.label(muted(ui, t("download.choose")));
            ui.add_space(4.0);
            egui::Grid::new("dl-fields")
                .num_columns(3)
                .spacing([10.0, 6.0])
                .show(ui, |ui| {
                    for c in f.choices.iter_mut() {
                        ui.checkbox(&mut c.on, t(&format!("field.{}", c.field)));
                        // add_sized: grid cells otherwise start at the previous frame's width.
                        ui.add_enabled_ui(c.on, |ui| {
                            if c.field == "comment" {
                                ui.add_sized(
                                    [250.0, 52.0],
                                    egui::TextEdit::multiline(&mut c.value),
                                );
                            } else {
                                ui.add_sized(
                                    [250.0, 24.0],
                                    egui::TextEdit::singleline(&mut c.value),
                                );
                            }
                        });
                        ui.label(muted(ui, &c.note).text_style(egui::TextStyle::Small));
                        ui.end_row();
                    }
                    ui.checkbox(&mut f.keep_source, t("download.keep_source"));
                    ui.label(muted(ui, &info.channel));
                    ui.label(
                        muted(ui, t("download.note.source")).text_style(egui::TextStyle::Small),
                    );
                    ui.end_row();
                });
        });
    });

    ui.add_space(12.0);
    let format = f.format.unwrap_or(core.settings.download_format);
    let effective = if format.needs_ffmpeg() && !has_ffmpeg {
        Format::M4a
    } else {
        format
    };
    egui::Grid::new("dl-options")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            ui.label(t("download.format"));
            let label = |fm: Format| match fm {
                Format::Opus => t("download.format_opus"),
                Format::M4a => t("download.format_m4a"),
                Format::Mp3 => t("download.format_mp3"),
            };
            let mut chosen = effective;
            egui::ComboBox::from_id_salt("dl-format")
                .selected_text(label(chosen))
                .width(260.0)
                .show_ui(ui, |ui| {
                    for fm in [Format::Opus, Format::M4a, Format::Mp3] {
                        ui.add_enabled_ui(!fm.needs_ffmpeg() || has_ffmpeg, |ui| {
                            ui.selectable_value(&mut chosen, fm, label(fm));
                        });
                    }
                });
            if chosen != effective {
                f.format = Some(chosen);
            }
            ui.end_row();
            if !has_ffmpeg {
                ui.label("");
                ui.add(
                    egui::Label::new(
                        muted(ui, t("download.no_ffmpeg")).text_style(egui::TextStyle::Small),
                    )
                    .wrap(),
                );
                ui.end_row();
            }
            ui.label(t("download.save_to"));
            ui.horizontal(|ui| {
                ui.label(muted(
                    ui,
                    core.settings.download_folder().display().to_string(),
                ));
                if ui.small_button(t("download.change")).clicked() {
                    out.push(Cmd::PickDownloadFolder);
                }
            });
            ui.end_row();
        });
    if core.settings.online_lookup {
        ui.checkbox(&mut f.lookup_after, t("download.lookup_after"));
    }
    ui.add_space(10.0);
    if primary_button(ui, super::icons::Icon::Plus, &t("download.download")).clicked() {
        out.push(Cmd::StartDownload(Box::new(
            f.request(core, info, effective),
        )));
    }
}
