//! Library pages: the overview, song lists, albums, artists, playlists,
//! search and song details.

use egui::{pos2, vec2, Align, CornerRadius, Id, Rect, Sense, Ui};

use super::sheets::Sheet;
use super::widgets::{
    self, app_bar, icon_button, Hit, Lead, SongRow, Tile, PAD, SONG_H, TAP, TILE_H,
};
use super::Cx;
use crate::i18n::{t, tn};
use crate::library::Track;
use crate::ui::icons::{self, Icon};
use crate::ui::{
    albums as shared_albums, fmt_ago, fmt_total, format_label, muted, palette, songs, strong,
    title, Cmd, Dialog, SortBy, View,
};

// --- lists of songs ---------------------------------------------------------

#[derive(Default)]
struct List<'a> {
    /// Name of the list, shown in the queue as where the songs come from.
    name: &'a str,
    playlist: Option<i64>,
    /// Album page: numbers instead of covers. Holds the album's artist, and
    /// whether to show the disc too.
    album: Option<(&'a str, bool)>,
    /// What to show under the length.
    by: Option<SortBy>,
}

/// Songs under each other. A tap plays from that song on; holding one starts
/// selecting.
fn song_list(ui: &mut Ui, cx: &mut Cx, ids: &[i64], list: List) {
    let selecting = !cx.st.selected.is_empty();
    let salt = ui.id().with("songs");
    let mut hit = (0, Hit::None);
    widgets::rows(ui, ids.len(), SONG_H, |ui, i, rect| {
        let core = cx.core;
        let Some(tr) = core.lib.get(ids[i]) else {
            return;
        };
        let row = SongRow {
            number: list.album.map(|(_, discs)| {
                let n = tr.track_no.map(|n| n.to_string()).unwrap_or_default();
                if discs {
                    format!("{}.{n}", tr.disc_no.unwrap_or(1))
                } else {
                    n
                }
            }),
            sub: match list.album {
                Some((owner, _)) if tr.artist.eq_ignore_ascii_case(owner) => String::new(),
                Some(_) => tr.artist.clone(),
                None if tr.album.is_empty() => tr.display_artist(),
                None => format!("{}  ·  {}", tr.display_artist(), tr.album),
            },
            side: match list.by {
                _ if list.album.is_some() => String::new(),
                Some(SortBy::Plays) if tr.play_count > 0 => {
                    tn("phone.count.plays", tr.play_count as u64)
                }
                Some(SortBy::Plays) => String::new(),
                Some(SortBy::Added) => fmt_ago(tr.added_at),
                _ => format_label(tr),
            },
            selecting,
            selected: cx.st.selected.contains(&tr.id),
            remove: false,
        };
        let h = widgets::song_row(ui, cx, rect, salt.with(i), ids[i], row);
        if h != Hit::None {
            hit = (i, h);
        }
    });
    let (i, h) = hit;
    match h {
        Hit::None => {}
        Hit::Tap if !selecting => cx.out.push(Cmd::PlayIds {
            ids: ids.to_vec(),
            start: i,
            name: list.name.to_string(),
        }),
        Hit::Tap | Hit::Hold => {
            if !cx.st.selected.remove(&ids[i]) {
                cx.st.selected.insert(ids[i]);
            }
        }
        Hit::More => {
            cx.p.sheet = Some(Sheet::Songs {
                ids: vec![ids[i]],
                playlist: list.playlist.map(|p| (p, vec![i])),
            })
        }
    }
}

/// The top bar of a page with songs. While selecting, it shows how many are
/// selected and what can be done with them instead.
fn songs_bar(
    ui: &mut Ui,
    cx: &mut Cx,
    heading: &str,
    ids: &[i64],
    playlist: Option<i64>,
    actions: impl FnOnce(&mut Ui, &mut Vec<Sheet>),
) {
    let mut sheets = Vec::new();
    if cx.st.selected.is_empty() {
        if app_bar(ui, cx, Lead::Back, heading, |ui| actions(ui, &mut sheets)) {
            cx.out.push(Cmd::Back);
        }
    } else {
        // Leave out songs that are gone from this list by now.
        let picked: Vec<i64> = ids
            .iter()
            .copied()
            .filter(|i| cx.st.selected.contains(i))
            .collect();
        let n = tn("phone.count.selected", cx.st.selected.len() as u64);
        let (mut all, mut more, mut next) = (false, false, false);
        let done = app_bar(ui, cx, Lead::Close, &n, |ui| {
            more = icon_button(ui, Icon::More, false, &t("action.more")).clicked();
            next = icon_button(ui, Icon::Queue, false, &t("menu.add_to_queue")).clicked();
            all = icon_button(ui, Icon::Check, false, &t("phone.text.select_all")).clicked();
        });
        if done || picked.is_empty() {
            cx.st.selected.clear();
        }
        if all {
            cx.st.selected.extend(ids.iter().copied());
        }
        if next {
            cx.out.push(Cmd::AddToQueue(picked.clone()));
            cx.st.selected.clear();
        }
        if more {
            let positions = ids
                .iter()
                .enumerate()
                .filter(|(_, id)| cx.st.selected.contains(id))
                .map(|(i, _)| i)
                .collect();
            sheets.push(Sheet::Songs {
                ids: picked,
                playlist: playlist.map(|p| (p, positions)),
            });
        }
    }
    if let Some(s) = sheets.pop() {
        cx.p.sheet = Some(s);
    }
}

pub fn songs(ui: &mut Ui, cx: &mut Cx, view: &View) {
    let (heading, sortable) = songs::list_kind(view);
    let ids = songs::list_ids(cx.core, cx.st, view);
    songs_bar(ui, cx, &heading, &ids, None, |ui, sheets| {
        if sortable && icon_button(ui, Icon::Sort, false, &t("sort.label")).clicked() {
            sheets.push(Sheet::SortSongs);
        }
    });
    if cx.core.lib.tracks.is_empty() {
        return empty_library(ui, cx);
    }
    widgets::scroll(ui, "list", |ui| {
        widgets::pad(ui, |ui| {
            ui.add_space(8.0);
            ui.label(muted(ui, songs::count_and_length(cx.core, &ids)));
            ui.add_space(2.0);
            widgets::play_buttons(ui, cx, &ids, &heading);
            ui.add_space(4.0);
        });
        if ids.is_empty() {
            let text = match view {
                View::Liked => t("empty.liked"),
                View::MostPlayed => t("empty.most_played"),
                _ => String::new(),
            };
            return widgets::empty(ui, &text);
        }
        let by = match view {
            View::Recent => SortBy::Added,
            View::MostPlayed => SortBy::Plays,
            _ => cx.st.sort.0,
        };
        let list = List {
            name: &heading,
            by: Some(by),
            ..Default::default()
        };
        song_list(ui, cx, &ids, list);
        ui.add_space(12.0);
    });
}

pub fn playlist(ui: &mut Ui, cx: &mut Cx, id: i64) {
    let core = cx.core;
    let Some(p) = core.lib.playlist(id) else {
        if app_bar(ui, cx, Lead::Back, "", |_| {}) {
            cx.out.push(Cmd::Back);
        }
        return widgets::empty(ui, &t("playlist.gone"));
    };
    songs_bar(ui, cx, &p.name, &p.tracks, Some(id), |ui, sheets| {
        if icon_button(ui, Icon::More, false, &t("action.more")).clicked() {
            sheets.push(Sheet::Playlist(id));
        }
    });
    widgets::scroll(ui, "list", |ui| {
        widgets::pad(ui, |ui| {
            ui.add_space(8.0);
            ui.label(muted(ui, songs::count_and_length(core, &p.tracks)));
            ui.add_space(2.0);
            widgets::play_buttons(ui, cx, &p.tracks, &p.name);
            ui.add_space(4.0);
        });
        if p.tracks.is_empty() {
            return widgets::empty(ui, &t("playlist.empty"));
        }
        let list = List {
            name: &p.name,
            playlist: Some(id),
            ..Default::default()
        };
        song_list(ui, cx, &p.tracks, list);
        ui.add_space(12.0);
    });
}

// --- overview ---------------------------------------------------------------

/// Asks for access to the phone's music, when it is missing.
pub fn access_card(ui: &mut Ui) {
    if crate::platform::has_storage_access() {
        return;
    }
    ui.add_space(8.0);
    widgets::card(ui, |ui| {
        ui.label(strong(t("phone.access.title")));
        ui.add(egui::Label::new(muted(ui, t("phone.access.body"))).wrap());
        ui.add_space(6.0);
        if widgets::button(ui, None, &t("phone.access.allow"), true) {
            crate::platform::request_storage_access();
        }
    });
}

fn empty_library(ui: &mut Ui, cx: &mut Cx) {
    widgets::scroll(ui, "empty", |ui| {
        widgets::pad(ui, |ui| {
            access_card(ui);
            ui.add_space(36.0);
            ui.vertical_centered(|ui| {
                ui.label(strong(t("empty.library_title")).size(palette(ui).heading_size));
                ui.add_space(4.0);
                ui.set_max_width(340.0);
                ui.add(egui::Label::new(muted(ui, crate::ui::library_body(cx.core))).wrap());
            });
            ui.add_space(18.0);
            if widgets::button(ui, Some(Icon::Folder), &t("import.folder"), true) {
                cx.out.push(Cmd::ImportFolder);
            }
            if widgets::button(ui, Some(Icon::Song), &t("import.files"), false) {
                cx.out.push(Cmd::ImportFiles);
            }
            if widgets::button(ui, Some(Icon::Download), &t("download.menu"), false) {
                cx.out.push(Cmd::OpenDownload(String::new()));
            }
            ui.add_space(8.0);
            ui.vertical_centered(|ui| widgets::hint(ui, &t("import.drop_hint")));
        });
    });
}

pub fn hub(ui: &mut Ui, cx: &mut Cx) {
    let mut add = false;
    app_bar(ui, cx, Lead::None, "Tetplayer", |ui| {
        add = icon_button(ui, Icon::Plus, false, &t("sidebar.import")).clicked();
    });
    if add {
        cx.p.sheet = Some(Sheet::Import);
    }
    let core = cx.core;
    if core.lib.tracks.is_empty() && core.plugin_commands.is_empty() {
        return empty_library(ui, cx);
    }
    widgets::scroll(ui, "hub", |ui| {
        widgets::pad(ui, access_card);
        ui.add_space(4.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        let lib = &core.lib;
        let liked = lib.tracks.iter().filter(|t| t.liked).count();
        let n = |n: usize| if n == 0 { String::new() } else { n.to_string() };
        let items = [
            (View::Recent, Icon::Recent, "sidebar.recent", String::new()),
            (
                View::Artists,
                Icon::Artist,
                "sidebar.artists",
                n(lib.artists.len()),
            ),
            (
                View::Albums,
                Icon::Album,
                "sidebar.albums",
                n(lib.albums.len()),
            ),
            (
                View::Songs,
                Icon::Song,
                "sidebar.songs",
                n(lib.tracks.len()),
            ),
            (View::Liked, Icon::HeartFilled, "sidebar.liked", n(liked)),
            (
                View::MostPlayed,
                Icon::Chart,
                "sidebar.most_played",
                String::new(),
            ),
        ];
        for (view, icon, key, side) in items {
            if widgets::nav_row(ui, Some(icon), &t(key), &side, true).clicked() {
                cx.go(view);
            }
        }
        if lib.tracks.is_empty() {
            widgets::pad(ui, |ui| {
                widgets::section(ui, &t("empty.library_title"));
                ui.add(egui::Label::new(muted(ui, crate::ui::library_body(core))).wrap());
                ui.add_space(12.0);
                if widgets::button(ui, Some(Icon::Folder), &t("import.folder"), true) {
                    cx.out.push(Cmd::ImportFolder);
                }
            });
        }
        let new = shared_albums::sorted_keys(core, crate::ui::AlbumSort::Added);
        if !new.is_empty() {
            widgets::pad(ui, |ui| widgets::section(ui, &t("phone.hub.new_albums")));
            ui.add_space(4.0);
            strip(ui, cx, &new[..new.len().min(12)], "new-albums");
        }
        if !core.plugin_commands.is_empty() {
            widgets::pad(ui, |ui| widgets::section(ui, &t("sidebar.plugins")));
            for (i, _, label) in &core.plugin_commands {
                if widgets::nav_row(ui, Some(Icon::More), label, "", false).clicked() {
                    cx.out.push(Cmd::RunPluginCommand(*i));
                }
            }
        }
        ui.add_space(16.0);
    });
}

// --- albums -----------------------------------------------------------------

const LABEL_H: f32 = 46.0;

/// One album: cover, title, artist. Tap opens it, holding opens its menu.
fn album_tile(ui: &mut Ui, cx: &mut Cx, rect: Rect, key: &str, id: Id) {
    let core = cx.core;
    let Some(album) = core.lib.album(key) else {
        return;
    };
    let pal = palette(ui);
    let resp = ui.interact(rect, id, Sense::click());
    let img = Rect::from_min_size(rect.min, vec2(rect.width(), rect.width()));
    crate::ui::paint_cover(
        ui,
        &mut cx.st.covers,
        img,
        album.cover.as_deref(),
        &album.title,
    );
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(
            img,
            CornerRadius::same(pal.cover_radius),
            egui::Color32::from_black_alpha(60),
        );
    }
    for (text, y, size, color) in [
        (&album.title, 5.0, pal.body_size - 1.0, pal.text),
        (&album.artist, 24.0, pal.small_size, pal.text_muted),
    ] {
        let mut job = egui::text::LayoutJob::simple_singleline(
            text.clone(),
            egui::FontId::proportional(size),
            color,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width());
        let g = ui.painter().layout_job(job);
        ui.painter()
            .galley(pos2(rect.left(), img.bottom() + y), g, color);
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &album.title));
    if resp.secondary_clicked() {
        crate::platform::haptic();
        cx.p.sheet = Some(Sheet::Album(key.to_string()));
    } else if resp.clicked() {
        cx.go(View::Album(key.to_string()));
    }
}

/// Albums side by side, as many per row as the chosen cover size allows.
fn album_grid(ui: &mut Ui, cx: &mut Cx, keys: &[String]) {
    let gap = 14.0;
    let w = ui.available_width() - 2.0 * PAD;
    // The setting is in desktop pixels; its default gives two columns.
    let cols = (w / 328.0 * 336.0 / cx.core.settings.album_tile)
        .round()
        .clamp(1.0, 6.0) as usize;
    let tile = (w - gap * (cols - 1) as f32) / cols as f32;
    let salt = ui.id().with("albums");
    widgets::rows(
        ui,
        keys.len().div_ceil(cols),
        tile + LABEL_H + gap,
        |ui, row, rect| {
            for (c, key) in keys.iter().skip(row * cols).take(cols).enumerate() {
                let at = rect.min + vec2(PAD + c as f32 * (tile + gap), 0.0);
                let r = Rect::from_min_size(at, vec2(tile, tile + LABEL_H));
                album_tile(ui, cx, r, key, salt.with(row * cols + c));
            }
        },
    );
}

/// Albums in one row that scrolls sideways.
fn strip(ui: &mut Ui, cx: &mut Cx, keys: &[String], salt: &str) {
    let (tile, gap) = (132.0, 12.0);
    egui::ScrollArea::horizontal()
        .id_salt(salt)
        .auto_shrink([false, true])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            let w = 2.0 * PAD + keys.len() as f32 * (tile + gap) - gap;
            let (all, _) = ui.allocate_exact_size(vec2(w, tile + LABEL_H), Sense::hover());
            for (i, key) in keys.iter().enumerate() {
                let at = all.min + vec2(PAD + i as f32 * (tile + gap), 0.0);
                let r = Rect::from_min_size(at, vec2(tile, tile + LABEL_H));
                album_tile(ui, cx, r, key, Id::new((salt, i)));
            }
        });
}

pub fn albums(ui: &mut Ui, cx: &mut Cx) {
    let core = cx.core;
    let mut sort = false;
    if app_bar(ui, cx, Lead::Back, &t("sidebar.albums"), |ui| {
        sort = icon_button(ui, Icon::Sort, false, &t("sort.label")).clicked();
    }) {
        cx.out.push(Cmd::Back);
    }
    if sort {
        cx.p.sheet = Some(Sheet::SortAlbums);
    }
    if core.lib.tracks.is_empty() {
        return empty_library(ui, cx);
    }
    let keys = shared_albums::sorted_keys(core, cx.st.album_sort);
    widgets::scroll(ui, "albums", |ui| {
        ui.add_space(8.0);
        widgets::pad(ui, |ui| {
            ui.label(muted(ui, tn("count.albums", core.lib.albums.len() as u64)));
        });
        let loose = core.lib.loose.len();
        if loose > 0 {
            let text = tn("albums.loose", loose as u64);
            if widgets::nav_row(ui, Some(Icon::Song), &text, "", true).clicked() {
                cx.go(View::NoAlbum);
            }
        }
        ui.add_space(6.0);
        album_grid(ui, cx, &keys);
    });
}

pub fn album(ui: &mut Ui, cx: &mut Cx, key: &str) {
    let core = cx.core;
    let Some(album) = core.lib.album(key) else {
        if app_bar(ui, cx, Lead::Back, "", |_| {}) {
            cx.out.push(Cmd::Back);
        }
        return widgets::empty(ui, &t("album.gone"));
    };
    songs_bar(ui, cx, "", &album.tracks, None, |ui, sheets| {
        if icon_button(ui, Icon::More, false, &t("action.more")).clicked() {
            sheets.push(Sheet::Album(key.to_string()));
        }
    });
    let pal = palette(ui);
    widgets::scroll(ui, "album", |ui| {
        widgets::pad(ui, |ui| {
            ui.add_space(12.0);
            ui.vertical_centered(|ui| {
                let size = (ui.available_width() * 0.62).min(260.0);
                crate::ui::cover(
                    ui,
                    &mut cx.st.covers,
                    album.cover.as_deref(),
                    &album.title,
                    size,
                    Sense::hover(),
                );
                ui.add_space(10.0);
                ui.add(egui::Label::new(title(&album.title)).wrap());
                if widgets::link(ui, &album.artist, pal.heading_size - 1.0) {
                    cx.go(View::Artist(album.artist.clone()));
                }
                let mut about = Vec::new();
                if !album.genre.is_empty() {
                    about.push(album.genre.clone());
                }
                about.extend(album.year.map(|y| y.to_string()));
                if !about.is_empty() {
                    ui.label(muted(ui, about.join("  ·  ")));
                }
            });
            ui.add_space(10.0);
            widgets::play_buttons(ui, cx, &album.tracks, &album.title);
            ui.add_space(6.0);
        });
        let list = List {
            name: &album.title,
            album: Some((&album.artist, shared_albums::has_discs(core, album))),
            ..Default::default()
        };
        song_list(ui, cx, &album.tracks, list);
        widgets::pad(ui, |ui| {
            ui.add_space(10.0);
            ui.label(muted(
                ui,
                format!(
                    "{}, {}",
                    tn("count.songs", album.tracks.len() as u64),
                    fmt_total(album.duration_ms)
                ),
            ));
            ui.add_space(20.0);
        });
    });
}

// --- artists ----------------------------------------------------------------

fn artist_row(ui: &mut Ui, cx: &mut Cx, rect: Rect, id: Id, name: &str) {
    let core = cx.core;
    let Some(a) = core.lib.artist(name) else {
        return;
    };
    artist_tile(ui, cx, rect, id, a);
}

fn artist_tile(ui: &mut Ui, cx: &mut Cx, rect: Rect, id: Id, a: &crate::library::Artist) {
    let songs = tn("count.songs", a.tracks.len() as u64);
    let sub = if a.albums.is_empty() {
        songs
    } else {
        format!("{}, {songs}", tn("count.albums", a.albums.len() as u64))
    };
    let tile = Tile {
        title: &a.name,
        sub: &sub,
        cover: Some(a.cover.as_deref()),
        icon: Icon::Artist,
        round: true,
        more: false,
    };
    match widgets::tile(ui, cx, rect, id, tile) {
        Hit::Tap => cx.go(View::Artist(a.name.clone())),
        Hit::Hold => cx.p.sheet = Some(Sheet::Artist(a.name.clone())),
        _ => {}
    }
}

pub fn artists(ui: &mut Ui, cx: &mut Cx) {
    let core = cx.core;
    if app_bar(ui, cx, Lead::Back, &t("sidebar.artists"), |_| {}) {
        cx.out.push(Cmd::Back);
    }
    if core.lib.tracks.is_empty() {
        return empty_library(ui, cx);
    }
    let all = &core.lib.artists;
    widgets::scroll(ui, "artists", |ui| {
        ui.add_space(8.0);
        widgets::pad(ui, |ui| {
            ui.label(muted(ui, tn("count.artists", all.len() as u64)))
        });
        widgets::rows(ui, all.len(), TILE_H, |ui, i, rect| {
            artist_tile(ui, cx, rect, Id::new(("artist", i)), &all[i]);
        });
        ui.add_space(12.0);
    });
}

pub fn artist(ui: &mut Ui, cx: &mut Cx, name: &str) {
    let core = cx.core;
    let Some(artist) = core.lib.artist(name) else {
        if app_bar(ui, cx, Lead::Back, "", |_| {}) {
            cx.out.push(Cmd::Back);
        }
        return widgets::empty(ui, &t("artist.gone"));
    };
    let loose = shared_albums::songs_without_album(core, &artist.tracks);
    songs_bar(ui, cx, &artist.name, &loose, None, |ui, sheets| {
        if icon_button(ui, Icon::More, false, &t("action.more")).clicked() {
            sheets.push(Sheet::Artist(name.to_string()));
        }
    });
    widgets::scroll(ui, "artist", |ui| {
        widgets::pad(ui, |ui| {
            ui.add_space(8.0);
            ui.label(muted(
                ui,
                format!(
                    "{}, {}",
                    tn("count.albums", artist.albums.len() as u64),
                    tn("count.songs", artist.tracks.len() as u64)
                ),
            ));
            ui.add_space(2.0);
            widgets::play_buttons(ui, cx, &artist.tracks, &artist.name);
        });
        if !artist.albums.is_empty() {
            widgets::pad(ui, |ui| widgets::section(ui, &t("artist.albums")));
            ui.add_space(4.0);
            album_grid(ui, cx, &artist.albums);
        }
        if !loose.is_empty() {
            widgets::pad(ui, |ui| widgets::section(ui, &t("artist.other_songs")));
            let list = List {
                name: &artist.name,
                ..Default::default()
            };
            song_list(ui, cx, &loose, list);
        }
        ui.add_space(12.0);
    });
}

// --- playlists --------------------------------------------------------------

pub fn playlists(ui: &mut Ui, cx: &mut Cx) {
    let core = cx.core;
    let mut add = false;
    app_bar(ui, cx, Lead::None, &t("sidebar.playlists"), |ui| {
        add = icon_button(ui, Icon::Plus, false, &t("sidebar.new_playlist")).clicked();
    });
    let all = &core.lib.playlists;
    widgets::scroll(ui, "playlists", |ui| {
        if all.is_empty() {
            widgets::empty(ui, &t("sidebar.no_playlists"));
            ui.add_space(14.0);
            widgets::pad(ui, |ui| {
                add |= widgets::button(ui, Some(Icon::Plus), &t("sidebar.new_playlist"), true);
            });
            return;
        }
        ui.add_space(4.0);
        widgets::rows(ui, all.len(), TILE_H, |ui, i, rect| {
            let p = &all[i];
            let sub = songs::count_and_length(core, &p.tracks);
            let tile = Tile {
                title: &p.name,
                sub: &sub,
                cover: None,
                icon: Icon::Playlist,
                round: false,
                more: true,
            };
            match widgets::tile(ui, cx, rect, Id::new(("playlist", p.id)), tile) {
                Hit::Tap => cx.go(View::Playlist(p.id)),
                Hit::Hold | Hit::More => cx.p.sheet = Some(Sheet::Playlist(p.id)),
                Hit::None => {}
            }
        });
    });
    if add {
        cx.st.dialog = Some(Dialog::Name(crate::ui::dialogs::NameDialog::new_playlist(
            Vec::new(),
        )));
    }
}

// --- search -----------------------------------------------------------------

pub fn search(ui: &mut Ui, cx: &mut Cx) {
    let core = cx.core;
    let q = cx.st.search.trim().to_string();
    let tracks = if q.is_empty() {
        Vec::new()
    } else {
        core.lib.search_tracks(&q)
    };
    if cx.st.selected.is_empty() {
        search_bar(ui, cx);
    } else {
        songs_bar(ui, cx, "", &tracks, None, |_, _| {});
    }
    if q.is_empty() {
        return widgets::empty(ui, &t("phone.search.hint"));
    }
    let artists = core.lib.search_artists(&q);
    let albums = core.lib.search_albums(&q);
    if artists.is_empty() && albums.is_empty() && tracks.is_empty() {
        return widgets::empty(ui, &t("search.nothing"));
    }
    widgets::scroll(ui, ("search", &q), |ui| {
        let artists = &artists[..artists.len().min(20)];
        if !artists.is_empty() {
            widgets::pad(ui, |ui| widgets::section(ui, &t("sidebar.artists")));
            widgets::rows(ui, artists.len(), TILE_H, |ui, i, rect| {
                artist_row(ui, cx, rect, Id::new(("found-artist", i)), &artists[i]);
            });
        }
        if !albums.is_empty() {
            widgets::pad(ui, |ui| widgets::section(ui, &t("sidebar.albums")));
            ui.add_space(4.0);
            strip(ui, cx, &albums[..albums.len().min(40)], "found-albums");
        }
        if !tracks.is_empty() {
            widgets::pad(ui, |ui| widgets::section(ui, &t("sidebar.songs")));
            let name = t("search.title");
            let list = List {
                name: &name,
                ..Default::default()
            };
            song_list(ui, cx, &tracks, list);
        }
        ui.add_space(12.0);
    });
}

fn search_bar(ui: &mut Ui, cx: &mut Cx) {
    let mut text = std::mem::take(&mut cx.st.search);
    let mut focus = std::mem::take(&mut cx.st.focus_search);
    let mut clear = false;
    widgets::bar(ui, cx, Lead::None, |ui, left| {
        ui.add_space(left);
        let pal = palette(ui);
        let w = ui.available_width() - 8.0;
        egui::Frame::new()
            .fill(pal.surface)
            .corner_radius(CornerRadius::same(pal.radius + 4))
            .show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    vec2(w, 42.0),
                    egui::Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.set_min_width(w);
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let (r, _) = ui.allocate_exact_size(vec2(40.0, 42.0), Sense::hover());
                        let r = Rect::from_center_size(r.center(), vec2(19.0, 19.0));
                        icons::paint(ui.painter(), r, Icon::Search, pal.text_muted);
                        let room = ui.available_width() - TAP;
                        let edit = egui::TextEdit::singleline(&mut text)
                            .id(Id::new("search"))
                            .hint_text(crate::ui::placeholder(ui, t("sidebar.search")))
                            .frame(false)
                            .vertical_align(Align::Center)
                            .desired_width(room);
                        let resp = ui.add_sized(vec2(room, 42.0), edit);
                        if !text.is_empty() {
                            let label = t("phone.search.clear");
                            clear = widgets::icon_button_sized(
                                ui,
                                Icon::Close,
                                42.0,
                                18.0,
                                false,
                                &label,
                            )
                            .clicked();
                        }
                        if clear {
                            text.clear();
                            focus = true;
                        }
                        if focus {
                            resp.request_focus();
                        }
                    },
                );
            });
    });
    cx.st.search = text;
}

// --- song details -----------------------------------------------------------

pub fn details(ui: &mut Ui, cx: &mut Cx, id: i64) {
    let core = cx.core;
    let track = core.lib.get(id);
    let mut more = false;
    if app_bar(ui, cx, Lead::Back, &t("menu.info"), |ui| {
        if track.is_some() {
            more = icon_button(ui, Icon::More, false, &t("action.more")).clicked();
        }
    }) {
        cx.out.push(Cmd::Back);
    }
    let Some(tr) = track else {
        return widgets::empty(ui, &t("info.gone"));
    };
    if more {
        cx.p.sheet = Some(Sheet::Songs {
            ids: vec![id],
            playlist: None,
        });
    }
    widgets::scroll(ui, "details", |ui| {
        widgets::pad(ui, |ui| {
            details_top(ui, cx, tr);
            crate::ui::info::facts(ui, core, cx.out, tr);
            ui.add_space(24.0);
        });
    });
}

fn details_top(ui: &mut Ui, cx: &mut Cx, tr: &Track) {
    let core = cx.core;
    let pal = palette(ui);
    ui.add_space(12.0);
    ui.horizontal_top(|ui| {
        crate::ui::cover(
            ui,
            &mut cx.st.covers,
            tr.cover.as_deref(),
            &tr.display_album(),
            112.0,
            Sense::hover(),
        );
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.add(
                egui::Label::new(strong(tr.display_title()).size(pal.heading_size + 1.0)).wrap(),
            );
            if widgets::link(ui, &tr.display_artist(), pal.body_size) {
                cx.go(View::Artist(if tr.album_owner().is_empty() {
                    t("common.unknown_artist")
                } else {
                    tr.album_owner().to_string()
                }));
            }
            if let Some(key) = core.lib.album_key_of(tr) {
                let r = ui.add(
                    egui::Label::new(muted(ui, &tr.album))
                        .wrap()
                        .sense(Sense::click()),
                );
                if r.clicked() {
                    cx.go(View::Album(key));
                }
            }
        });
    });
    ui.add_space(10.0);
    if widgets::button(ui, Some(Icon::Play), &t("action.play"), true) {
        cx.out.push(Cmd::PlayIds {
            ids: vec![tr.id],
            start: 0,
            name: tr.display_title(),
        });
    }
    let checking = core.analysing.contains(&tr.id);
    let check = if checking {
        t("info.checking")
    } else if tr.analysis.is_some() {
        t("info.check_again")
    } else {
        t("info.check")
    };
    let looking = core.lookups_running.contains(&tr.id);
    let mut buttons = vec![(t("menu.edit"), true, Cmd::OpenEdit(vec![tr.id]))];
    if core.settings.online_lookup {
        let label = if looking {
            t("info.looking_up")
        } else {
            t("phone.info.lookup")
        };
        buttons.push((label, !looking, Cmd::Lookup(vec![tr.id])));
    }
    buttons.push((check, !checking, Cmd::Analyse(tr.id)));
    buttons.push((t("phone.info.show_file"), true, Cmd::ShowInFolder(tr.id)));
    // Two per row.
    for pair in buttons.chunks(2) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let n = pair.len() as f32;
            let w = (ui.available_width() - 8.0 * (n - 1.0)) / n;
            for (label, on, cmd) in pair {
                ui.add_enabled_ui(*on, |ui| {
                    if widgets::wide_button(ui, w, None, label, false).clicked() {
                        cx.out.push(cmd.clone());
                    }
                });
            }
        });
    }
    widgets::hint(ui, &t("info.check_about"));
}
