//! Interface. Views read the app state (`Core`) and emit [`Cmd`]s, which the
//! app carries out after drawing. That keeps drawing code free of side
//! effects and makes it easy to add new views.

pub mod albums;
pub mod dialogs;
pub mod download;
pub mod header;
pub mod icons;
pub mod info;
pub mod pattern;
pub mod queue_view;
pub mod settings_view;
pub mod sidebar;
pub mod songs;

use egui::{self, vec2, Align, Color32, CornerRadius, Id, Layout, RichText, Sense, Ui};
use std::collections::HashSet;
use std::time::Duration;

use crate::app::Core;
use crate::covers::CoverCache;
use crate::i18n::{t, tf, tn};
use crate::library::Track;
use crate::theme::Palette;

pub const SIDEBAR_MIN: f32 = 180.0;
pub const SIDEBAR_MAX: f32 = 420.0;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum View {
    Albums,
    Album(String),
    Artists,
    Artist(String),
    Songs,
    NoAlbum,
    Recent,
    MostPlayed,
    Liked,
    Playlist(i64),
    Queue,
    Info(i64),
    Search,
    Settings,
    /// A page only the phone layout has.
    Phone(crate::mobile::Page),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SortBy {
    Title,
    Artist,
    Album,
    Format,
    Duration,
    Plays,
    Added,
}

#[derive(Clone, Debug)]
pub enum Cmd {
    PlayIds {
        ids: Vec<i64>,
        start: usize,
        name: String,
    },
    ShuffleIds {
        ids: Vec<i64>,
        name: String,
    },
    PlayNext(Vec<i64>),
    AddToQueue(Vec<i64>),
    Toggle,
    Next,
    Previous,
    Seek(Duration),
    SetVolume(f32),
    ToggleMute,
    SetShuffle(bool),
    CycleRepeat,
    SetLiked(Vec<i64>, bool),
    Navigate(View),
    Back,
    ImportFiles,
    ImportFolder,
    CancelImport,
    OpenEdit(Vec<i64>),
    SaveEdit {
        ids: Vec<i64>,
        changes: Vec<(String, String)>,
        write_file: bool,
    },
    Lookup(Vec<i64>),
    LookupAllMissing,
    Analyse(i64),
    ShowInFolder(i64),
    OpenUrl(String),
    Remove(Vec<i64>),
    RemoveMissing,
    Rescan,
    NewPlaylist {
        name: String,
        tracks: Vec<i64>,
    },
    RenamePlaylist(i64, String),
    /// Text typed into a plugin's `tet.ask` box.
    PluginAnswer(u64, String),
    DeletePlaylist(i64),
    AddToPlaylist {
        playlist: i64,
        ids: Vec<i64>,
    },
    RemoveFromPlaylist {
        playlist: i64,
        positions: Vec<usize>,
    },
    MoveInPlaylist {
        playlist: i64,
        from: usize,
        to: usize,
    },
    SetAlbum {
        ids: Vec<i64>,
        album: String,
        artist: String,
    },
    PickCover(Vec<i64>),
    SkipToUpcoming(usize),
    RemoveFromQueue(usize),
    ClearQueue,
    RunPluginCommand(usize),
    ApplySettings(Box<crate::settings::Settings>),
    SetSidebarWidth(f32),
    OpenDownload(String),
    FetchVideo(String),
    StartDownload(Box<crate::ytdlp::Request>),
    CancelDownload,
    InstallYtDlp,
    UpdateYtDlp,
    PickYtDlp,
    PickDownloadFolder,
    PickDownloadCover,
    InstallFfmpeg,
    InstallDeno,
    ClearDownload,
    OpenDataFolder,
    /// Move songs in the download folder into one folder per album.
    SortIntoAlbumFolders,
    /// Files or a folder chosen in the phone layout's own file browser.
    /// `kind` is the same as for `platform::pick`.
    Picked(&'static str, Vec<std::path::PathBuf>),
    /// Start again, so changes to plugins take effect (Android).
    Restart,
}

pub type SortedCache = (u64, View, (SortBy, bool), String, Vec<i64>);

pub enum Dialog {
    Edit(dialogs::EditDialog),
    Download(Box<download::DownloadForm>),
    Name(dialogs::NameDialog),
    Confirm {
        text: String,
        ok_label: String,
        cmd: Cmd,
    },
}

pub struct UiState {
    pub view: View,
    pub history: Vec<View>,
    pub search: String,
    pub focus_search: bool,
    pub selected: HashSet<i64>,
    pub anchor: Option<usize>,
    pub hovered_row: Option<(Id, usize)>,
    pub sort: (SortBy, bool),
    /// (library revision, view, sort, filter) -> sorted ids, so big lists are
    /// not re-sorted every frame.
    pub sorted_cache: Option<SortedCache>,
    pub covers: CoverCache,
    pub dialog: Option<Dialog>,
    pub toasts: Vec<(String, std::time::Instant)>,
    pub settings_draft: Option<crate::settings::Settings>,
    pub seek_drag: Option<f32>,
    pub show_plugin_log: bool,
    pub album_sort: AlbumSort,
    /// Set when the phone layout in `mobile/` is used.
    pub phone: Option<Box<crate::mobile::PhoneState>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlbumSort {
    Title,
    Artist,
    Added,
    Year,
}

impl UiState {
    pub fn new(ctx: &egui::Context, phone: bool) -> Self {
        set_phone(ctx, phone);
        Self {
            view: if phone {
                View::Phone(crate::mobile::Page::Library)
            } else {
                View::Albums
            },
            history: Vec::new(),
            search: String::new(),
            focus_search: false,
            selected: HashSet::new(),
            anchor: None,
            hovered_row: None,
            sort: (SortBy::Artist, true),
            sorted_cache: None,
            covers: CoverCache::new(ctx.clone()),
            dialog: None,
            toasts: Vec::new(),
            settings_draft: None,
            seek_drag: None,
            show_plugin_log: false,
            album_sort: AlbumSort::Artist,
            phone: phone.then(Default::default),
        }
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.toasts.push((text.into(), std::time::Instant::now()));
    }
}

// --- helpers ---------------------------------------------------------------

pub fn set_palette(ctx: &egui::Context, p: Palette) {
    ctx.data_mut(|d| d.insert_temp(Id::NULL.with("palette"), p));
}

fn set_phone(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(Id::NULL.with("phone"), on));
}

/// Whether the phone layout is used, for parts both layouts share.
pub fn is_phone(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(Id::NULL.with("phone")))
        .unwrap_or(false)
}

pub fn palette(ui: &Ui) -> Palette {
    palette_ctx(ui.ctx())
}

pub fn palette_ctx(ctx: &egui::Context) -> Palette {
    ctx.data(|d| d.get_temp::<Palette>(Id::NULL.with("palette")))
        .unwrap_or_default()
}

/// Inner padding for text boxes; egui's default is cramped.
pub const FIELD_MARGIN: egui::Margin = egui::Margin {
    left: 9,
    right: 9,
    top: 6,
    bottom: 6,
};

/// Placeholder text for empty text boxes. Dimmed explicitly, because the
/// theme's text colour would otherwise make it look like a real value.
pub fn placeholder(ui: &Ui, text: impl Into<String>) -> RichText {
    RichText::new(text).color(palette(ui).text_muted.gamma_multiply(0.75))
}

pub fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).text_style(egui::TextStyle::Name("strong".into()))
}

pub fn title(text: impl Into<String>) -> RichText {
    RichText::new(text).text_style(egui::TextStyle::Name("title".into()))
}

pub fn muted(ui: &Ui, text: impl Into<String>) -> RichText {
    RichText::new(text).color(palette(ui).text_muted)
}

pub fn fmt_time(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// "48 minutes", "2 hours 5 minutes".
pub fn fmt_total(ms: u64) -> String {
    let mins = (ms + 30_000) / 60_000;
    if mins < 60 {
        tn("time.minutes", mins)
    } else {
        let h = mins / 60;
        let m = mins % 60;
        if m == 0 {
            tn("time.hours", h)
        } else {
            format!("{} {}", tn("time.hours", h), tn("time.minutes", m))
        }
    }
}

pub fn fmt_size(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.2} GB", b / 1024.0 / 1024.0 / 1024.0)
    } else if b >= 1024.0 * 1024.0 {
        format!("{:.1} MB", b / 1024.0 / 1024.0)
    } else {
        format!("{:.0} KB", b / 1024.0)
    }
}

/// Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn fmt_date(ts: i64) -> String {
    let (y, m, d) = civil(ts.div_euclid(86_400));
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn fmt_ago(ts: i64) -> String {
    let diff = (crate::library::now() - ts).max(0) as u64;
    match diff {
        0..=59 => t("time.just_now"),
        60..=3599 => tn("time.minutes_ago", diff / 60),
        3600..=86_399 => tn("time.hours_ago", diff / 3600),
        86_400..=172_799 => t("time.yesterday"),
        _ if diff < 30 * 86_400 => tn("time.days_ago", diff / 86_400),
        _ => fmt_date(ts),
    }
}

/// Short format label for lists: "FLAC 24/96", "MP3 320", "Opus 160".
pub fn format_label(t: &Track) -> String {
    let codec = if t.codec.is_empty() {
        t.extension().to_uppercase()
    } else {
        t.codec.clone()
    };
    if t.lossless {
        match (t.bit_depth, t.sample_rate) {
            (Some(b), Some(r)) => {
                let khz = r as f32 / 1000.0;
                let khz = if (khz - khz.round()).abs() < 0.05 {
                    format!("{}", khz.round() as u32)
                } else {
                    format!("{khz:.1}")
                };
                format!("{codec} {b}/{khz}")
            }
            _ => codec,
        }
    } else {
        match t.bitrate_kbps {
            Some(k) => format!("{codec} {k}"),
            None => codec,
        }
    }
}

/// A plain colour derived from text, for albums without artwork.
fn tint_for(seed: &str, pal: &Palette) -> Color32 {
    let mut h: u32 = 2166136261;
    for b in seed.bytes() {
        h = (h ^ b as u32).wrapping_mul(16777619);
    }
    let hue = (h % 360) as f32 / 360.0;
    let (s, v) = if pal.dark { (0.22, 0.30) } else { (0.18, 0.86) };
    let c = egui::ecolor::Hsva::new(hue, s, v, 1.0);
    c.into()
}

/// Draws cover art, or a flat tile with the first letter if there is none.
pub fn cover(
    ui: &mut Ui,
    covers: &mut CoverCache,
    key: Option<&str>,
    seed: &str,
    size: f32,
    sense: Sense,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), sense);
    paint_cover(ui, covers, rect, key, seed);
    resp
}

pub fn paint_cover(
    ui: &Ui,
    covers: &mut CoverCache,
    rect: egui::Rect,
    key: Option<&str>,
    seed: &str,
) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let pal = palette(ui);
    let radius = if rect.width() < 60.0 {
        (pal.cover_radius / 2).max(2)
    } else {
        pal.cover_radius
    };
    let cr = CornerRadius::same(radius);
    let px = rect.width() * ui.ctx().pixels_per_point();
    if let Some(tex) = key.and_then(|k| covers.get(k, px)) {
        egui::Image::new((tex, rect.size()))
            .corner_radius(cr)
            .paint_at(ui, rect);
        return;
    }
    let tint = tint_for(seed, &pal);
    ui.painter().rect_filled(rect, cr, tint);
    let letter: String = seed
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default();
    if !letter.is_empty() && rect.width() >= 28.0 {
        let fg = if pal.dark {
            Color32::from_white_alpha(150)
        } else {
            Color32::from_black_alpha(120)
        };
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            letter,
            egui::FontId::new(rect.width() * 0.38, egui::FontFamily::Name("strong".into())),
            fg,
        );
    }
}

/// Stops a scroll area inside another one from passing the wheel on to the
/// outer one once it reaches its top or bottom.
pub fn hold_scroll<R>(ui: &Ui, area: &egui::scroll_area::ScrollAreaOutput<R>) {
    let scrolls = area.content_size.y > area.inner_rect.height() + 1.0;
    if scrolls && ui.rect_contains_pointer(area.inner_rect) {
        ui.ctx().input_mut(|i| i.smooth_scroll_delta.y = 0.0);
    }
}

/// Filled accent button used for the main action on a page.
pub fn primary_button(ui: &mut Ui, icon: icons::Icon, label: &str) -> egui::Response {
    let pal = palette(ui);
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, pal.accent_text);
    let size = vec2(galley.size().x + 52.0, 34.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let fill = if resp.hovered() {
        pal.accent.gamma_multiply(0.9)
    } else {
        pal.accent
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(pal.radius), fill);
    let icon_rect =
        egui::Rect::from_center_size(rect.left_center() + vec2(22.0, 0.0), vec2(14.0, 14.0));
    icons::paint(ui.painter(), icon_rect, icon, pal.accent_text);
    ui.painter().galley(
        rect.left_center() + vec2(36.0, -galley.size().y / 2.0),
        galley,
        pal.accent_text,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn secondary_button(ui: &mut Ui, icon: Option<icons::Icon>, label: &str) -> egui::Response {
    let pal = palette(ui);
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, pal.text);
    let lead = if icon.is_some() { 36.0 } else { 16.0 };
    let size = vec2(galley.size().x + lead + 16.0, 34.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let fill = if resp.hovered() {
        pal.surface_hover
    } else {
        pal.surface
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(pal.radius), fill);
    if let Some(icon) = icon {
        let icon_rect =
            egui::Rect::from_center_size(rect.left_center() + vec2(22.0, 0.0), vec2(14.0, 14.0));
        icons::paint(ui.painter(), icon_rect, icon, pal.text);
    }
    ui.painter().galley(
        rect.left_center() + vec2(lead, -galley.size().y / 2.0),
        galley,
        pal.text,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Large page heading with comfortable space above and below.
pub fn page_heading(ui: &mut Ui, text: &str, sub: Option<&str>) {
    ui.add_space(4.0);
    ui.label(title(text));
    if let Some(s) = sub {
        ui.label(muted(ui, s));
    }
    ui.add_space(14.0);
}

/// A row of widgets centred in `ui`. egui lays out left to right, so this
/// uses the row's width from the last frame and redraws once when it changes.
pub fn centered_row(ui: &mut Ui, id: impl std::hash::Hash, add: impl FnOnce(&mut Ui)) {
    let id = ui.id().with(id);
    let centre = ui.max_rect().center().x;
    let last: Option<f32> = ui.data(|d| d.get_temp(id));
    let width = ui
        .horizontal(|ui| {
            if let Some(w) = last {
                ui.add_space((centre - w / 2.0 - ui.cursor().min.x).max(0.0));
            }
            let start = ui.cursor().min.x;
            add(ui);
            ui.min_rect().max.x - start
        })
        .inner;
    if last.is_none_or(|w| (w - width).abs() > 0.5) {
        ui.data_mut(|d| d.insert_temp(id, width));
        ui.ctx().request_discard("centring a row");
    }
}

/// The empty library's explanation, which depends on the import setting.
pub fn library_body(core: &Core) -> String {
    match core.settings.import_mode {
        crate::settings::ImportMode::Leave => t("empty.library_body"),
        crate::settings::ImportMode::Copy => t("empty.library_body_copy"),
        crate::settings::ImportMode::Move => t("empty.library_body_move"),
    }
}

pub fn empty_state(ui: &mut Ui, heading: &str, body: &str, out: &mut Vec<Cmd>, show_import: bool) {
    ui.add_space(ui.available_height() * 0.22);
    ui.vertical_centered(|ui| {
        ui.set_max_width(420.0);
        ui.label(strong(heading).size(palette(ui).heading_size));
        ui.add_space(6.0);
        ui.label(muted(ui, body));
        if show_import {
            ui.add_space(18.0);
            centered_row(ui, "empty-import", |ui| {
                if primary_button(ui, icons::Icon::Plus, &t("import.files")).clicked() {
                    out.push(Cmd::ImportFiles);
                }
                if secondary_button(ui, None, &t("import.folder")).clicked() {
                    out.push(Cmd::ImportFolder);
                }
            });
            ui.add_space(10.0);
            ui.label(muted(ui, t("import.drop_hint")));
        }
    });
}

// --- context menu for songs -------------------------------------------------

/// egui shrinks button padding to 2 px inside menus, which puts item text
/// against its hover highlight. Call at the start of every menu and submenu.
pub fn menu_style(ui: &mut Ui) {
    // Items show a background only on hover, also in popups that are not
    // egui menus (like the album page's ⋯). A frameless button would also
    // lose its padding, so hide the frame's colour instead.
    let w = &mut ui.visuals_mut().widgets.inactive;
    w.weak_bg_fill = egui::Color32::TRANSPARENT;
    w.bg_fill = egui::Color32::TRANSPARENT;
    w.bg_stroke = egui::Stroke::NONE;
    ui.spacing_mut().button_padding = egui::vec2(10.0, 6.0);
    ui.spacing_mut().item_spacing.y = 2.0;
}

/// A menu item with a muted second part, such as an album and its artist.
fn two_part_item(ui: &mut Ui, main: &str, extra: &str) -> egui::Response {
    let mut job = egui::text::LayoutJob::default();
    let font = egui::TextStyle::Button.resolve(ui.style());
    let pal = palette(ui);
    job.append(main, 0.0, egui::TextFormat::simple(font.clone(), pal.text));
    if !extra.is_empty() {
        job.append(extra, 10.0, egui::TextFormat::simple(font, pal.text_muted));
    }
    ui.button(job)
}

pub struct MenuCtx<'a> {
    pub playlist: Option<(i64, &'a [usize])>,
}

pub fn track_menu(
    ui: &mut Ui,
    core: &Core,
    st: &mut UiState,
    ids: &[i64],
    ctx: MenuCtx,
    out: &mut Vec<Cmd>,
) {
    let ids = ids.to_vec();
    let n = ids.len() as u64;
    menu_style(ui);
    ui.set_min_width(220.0);
    if ui.button(t("menu.play")).clicked() {
        out.push(Cmd::PlayIds {
            ids: ids.clone(),
            start: 0,
            name: t("queue.selection"),
        });
        ui.close_menu();
    }
    if ui.button(t("menu.play_next")).clicked() {
        out.push(Cmd::PlayNext(ids.clone()));
        ui.close_menu();
    }
    if ui.button(t("menu.add_to_queue")).clicked() {
        out.push(Cmd::AddToQueue(ids.clone()));
        ui.close_menu();
    }
    ui.separator();
    ui.menu_button(t("menu.add_to_playlist"), |ui| {
        menu_style(ui);
        ui.set_min_width(220.0);
        if ui.button(t("menu.new_playlist")).clicked() {
            st.dialog = Some(Dialog::Name(dialogs::NameDialog::new_playlist(ids.clone())));
            ui.close_menu();
        }
        if !core.lib.playlists.is_empty() {
            ui.separator();
        }
        egui::ScrollArea::vertical()
            .max_height(320.0)
            .show(ui, |ui| {
                for p in &core.lib.playlists {
                    if ui.button(&p.name).clicked() {
                        out.push(Cmd::AddToPlaylist {
                            playlist: p.id,
                            ids: ids.clone(),
                        });
                        ui.close_menu();
                    }
                }
            });
    });
    ui.menu_button(t("menu.add_to_album"), |ui| {
        menu_style(ui);
        ui.set_min_width(240.0);
        if ui.button(t("menu.new_album")).clicked() {
            st.dialog = Some(Dialog::Name(dialogs::NameDialog::new_album(ids.clone())));
            ui.close_menu();
        }
        ui.separator();
        let mut recent: Vec<&crate::library::Album> = core.lib.albums.iter().collect();
        recent.sort_by_key(|a| std::cmp::Reverse(a.added_at));
        egui::ScrollArea::vertical()
            .max_height(320.0)
            .show(ui, |ui| {
                for a in recent.into_iter().take(60) {
                    if two_part_item(ui, &a.title, &a.artist).clicked() {
                        out.push(Cmd::SetAlbum {
                            ids: ids.clone(),
                            album: a.title.clone(),
                            artist: a.artist.clone(),
                        });
                        ui.close_menu();
                    }
                }
            });
    });
    if let Some((pl, positions)) = ctx.playlist {
        if ui.button(t("menu.remove_from_playlist")).clicked() {
            out.push(Cmd::RemoveFromPlaylist {
                playlist: pl,
                positions: positions.to_vec(),
            });
            ui.close_menu();
        }
        if positions.len() == 1 {
            let p = positions[0];
            if p > 0 && ui.button(t("menu.move_up")).clicked() {
                out.push(Cmd::MoveInPlaylist {
                    playlist: pl,
                    from: p,
                    to: p - 1,
                });
                ui.close_menu();
            }
            let len = core.lib.playlist(pl).map(|x| x.tracks.len()).unwrap_or(0);
            if p + 1 < len && ui.button(t("menu.move_down")).clicked() {
                out.push(Cmd::MoveInPlaylist {
                    playlist: pl,
                    from: p,
                    to: p + 1,
                });
                ui.close_menu();
            }
        }
    }
    ui.separator();
    let all_liked = ids
        .iter()
        .all(|i| core.lib.get(*i).map(|t| t.liked).unwrap_or(false));
    if ui
        .button(if all_liked {
            t("menu.unlike")
        } else {
            t("menu.like")
        })
        .clicked()
    {
        out.push(Cmd::SetLiked(ids.clone(), !all_liked));
        ui.close_menu();
    }
    if n == 1 && ui.button(t("menu.info")).clicked() {
        out.push(Cmd::Navigate(View::Info(ids[0])));
        ui.close_menu();
    }
    let edit_label = if n == 1 {
        t("menu.edit")
    } else {
        tf("menu.edit_many", &[("count", &n)])
    };
    if ui.button(edit_label).clicked() {
        out.push(Cmd::OpenEdit(ids.clone()));
        ui.close_menu();
    }
    if core.settings.online_lookup && ui.button(t("menu.lookup")).clicked() {
        out.push(Cmd::Lookup(ids.clone()));
        ui.close_menu();
    }
    if ui.button(t("menu.set_cover")).clicked() {
        out.push(Cmd::PickCover(ids.clone()));
        ui.close_menu();
    }
    if n == 1 {
        if ui.button(t("menu.show_file")).clicked() {
            out.push(Cmd::ShowInFolder(ids[0]));
            ui.close_menu();
        }
        if let Some(tr) = core.lib.get(ids[0]) {
            if !tr.source_url.is_empty() && ui.button(t("menu.open_source")).clicked() {
                out.push(Cmd::OpenUrl(tr.source_url.clone()));
                ui.close_menu();
            }
        }
    }
    ui.separator();
    if ui
        .button(RichText::new(tn("menu.remove", n)).color(palette(ui).danger))
        .clicked()
    {
        st.dialog = Some(Dialog::Confirm {
            text: tn("confirm.remove", n),
            ok_label: t("confirm.remove_ok"),
            cmd: Cmd::Remove(ids.clone()),
        });
        ui.close_menu();
    }
}

/// Top-level layout.
pub fn draw(ctx: &egui::Context, core: &Core, st: &mut UiState, out: &mut Vec<Cmd>) {
    st.covers.begin_frame(ctx);
    if st.phone.is_some() {
        crate::mobile::draw(ctx, core, st, out);
        return;
    }
    let pal = palette_ctx(ctx);

    egui::TopBottomPanel::top("header")
        .exact_height(76.0)
        .frame(
            egui::Frame::new()
                .fill(pal.header)
                .inner_margin(egui::Margin::symmetric(16, 10))
                .stroke(egui::Stroke::NONE),
        )
        .show(ctx, |ui| {
            if !core.settings.pattern.is_empty() {
                // Behind everything in the bar, edge to edge.
                let rect = ui.max_rect().expand2(egui::vec2(16.0, 10.0));
                pattern::paint(ui.painter(), rect, &core.settings.pattern, pal.accent, 0.22);
            }
            header::show(ui, core, st, out)
        });

    // Drag the sidebar's right edge to resize it; the width is remembered.
    let side = egui::SidePanel::left("sidebar")
        .default_width(core.settings.sidebar_width)
        .width_range(SIDEBAR_MIN..=SIDEBAR_MAX)
        .resizable(true)
        .show_separator_line(false)
        .frame(
            egui::Frame::new()
                .fill(pal.sidebar)
                .inner_margin(egui::Margin {
                    left: 12,
                    right: 12,
                    top: 14,
                    bottom: 12,
                }),
        )
        .show(ctx, |ui| sidebar::show(ui, core, st, out));
    let width = side.response.rect.width();
    let dragging = ctx.input(|i| i.pointer.any_down());
    if !dragging && (width - core.settings.sidebar_width).abs() > 1.0 {
        out.push(Cmd::SetSidebarWidth(width));
    }

    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(pal.background)
                .inner_margin(egui::Margin {
                    left: 28,
                    right: 20,
                    top: 20,
                    bottom: 8,
                }),
        )
        .show(ctx, |ui| {
            let view = st.view.clone();
            match view {
                View::Albums => albums::grid_page(ui, core, st, out),
                View::Album(key) => albums::album_page(ui, core, st, out, &key),
                View::Artists => albums::artists_page(ui, core, st, out),
                View::Artist(name) => albums::artist_page(ui, core, st, out, &name),
                View::Songs | View::NoAlbum | View::Recent | View::MostPlayed | View::Liked => {
                    songs::list_page(ui, core, st, out, &view)
                }
                View::Playlist(id) => songs::playlist_page(ui, core, st, out, id),
                View::Search => songs::search_page(ui, core, st, out),
                View::Queue => queue_view::show(ui, core, st, out),
                View::Info(id) => info::show(ui, core, st, out, id),
                View::Settings => settings_view::show(ui, core, st, out),
                View::Phone(_) => {}
            }
        });

    dialogs::show(ctx, core, st, out);
    show_toasts(ctx, st);
}

fn show_toasts(ctx: &egui::Context, st: &mut UiState) {
    st.toasts
        .retain(|(_, at)| at.elapsed() < Duration::from_secs(5));
    if st.toasts.is_empty() {
        return;
    }
    let pal = palette_ctx(ctx);
    let area = egui::Area::new(Id::new("toasts"))
        .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-20.0, -20.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            // Top to bottom, newest last so it sits nearest the corner. The
            // area is anchored by its bottom edge, so it grows upwards.
            ui.with_layout(Layout::top_down(Align::Max), |ui| {
                let skip = st.toasts.len().saturating_sub(4);
                for (i, (text, _)) in st.toasts.iter().skip(skip).enumerate() {
                    if i > 0 {
                        ui.add_space(6.0);
                    }
                    egui::Frame::new()
                        .fill(pal.surface)
                        .stroke(egui::Stroke::new(1.0_f32, pal.border))
                        .corner_radius(CornerRadius::same(pal.radius))
                        .inner_margin(egui::Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            ui.set_max_width(360.0);
                            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                // Selectable, so an error can be copied.
                                ui.add(egui::Label::new(text).wrap().selectable(true));
                            });
                        });
                }
            });
        });
    // Keep them while the pointer is over them, so there is time to copy.
    if ctx.rect_contains_pointer(area.response.layer_id, area.response.rect) {
        let fresh = std::time::Instant::now() - Duration::from_secs(1);
        for (_, at) in &mut st.toasts {
            *at = (*at).max(fresh);
        }
    }
    ctx.request_repaint_after(Duration::from_millis(500));
}
