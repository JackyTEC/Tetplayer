//! Song tables and the pages built from them.

use egui::{self, vec2, Align, Layout, Sense, Ui};
use egui_extras::{Column, TableBuilder};

use super::icons::{self, Icon};
use super::{
    fmt_time, format_label, muted, palette, primary_button, secondary_button, strong, title, Cmd,
    MenuCtx, SortBy, UiState, View,
};
use crate::app::Core;
use crate::i18n::{t, tf, tn};
use crate::library::Track;

#[derive(Clone, Debug, Default)]
pub struct Columns {
    pub number: bool,
    pub disc: bool,
    pub artist: bool,
    /// Show the track artist under the title only when it differs from this.
    pub artist_if_differs: Option<String>,
    pub album: bool,
    pub format: bool,
    pub plays: bool,
    pub added: bool,
    pub sortable: bool,
    /// Virtualised scrolling for long lists. Turn off when the table sits
    /// inside another scroll area.
    pub scroll: bool,
}

/// Space between a row's edge and its first item.
const ROW_INSET: f32 = 10.0;

impl Columns {
    pub fn list() -> Self {
        Self {
            artist: true,
            album: true,
            format: true,
            plays: true,
            sortable: true,
            scroll: true,
            ..Default::default()
        }
    }
    pub fn album() -> Self {
        Self {
            number: true,
            format: false,
            scroll: false,
            ..Default::default()
        }
    }
}

fn sort_ids(core: &Core, ids: &mut [i64], by: SortBy, asc: bool) {
    let get = |id: &i64| core.lib.get(*id);
    let key_str = |t: &Track, by: SortBy| -> String {
        match by {
            SortBy::Title => t.display_title().to_lowercase(),
            SortBy::Artist => format!(
                "{}\u{1}{}\u{1}{:03}{:04}",
                t.album_owner().to_lowercase(),
                t.album.to_lowercase(),
                t.disc_no.unwrap_or(1),
                t.track_no.unwrap_or(9999)
            ),
            SortBy::Album => format!(
                "{}\u{1}{:03}{:04}",
                t.album.to_lowercase(),
                t.disc_no.unwrap_or(1),
                t.track_no.unwrap_or(9999)
            ),
            SortBy::Format => format!("{}", u8::MAX - crate::metadata::quality::tier(t) as u8),
            _ => String::new(),
        }
    };
    ids.sort_by(|a, b| {
        let (Some(ta), Some(tb)) = (get(a), get(b)) else {
            return std::cmp::Ordering::Equal;
        };
        let o = match by {
            SortBy::Duration => ta.duration_ms.cmp(&tb.duration_ms),
            SortBy::Plays => ta.play_count.cmp(&tb.play_count),
            SortBy::Added => ta.added_at.cmp(&tb.added_at),
            _ => key_str(ta, by).cmp(&key_str(tb, by)),
        };
        if asc {
            o
        } else {
            o.reverse()
        }
    });
}

/// Draws a table of songs. `ids` is in display order.
#[allow(clippy::too_many_arguments)]
pub fn table(
    ui: &mut Ui,
    core: &Core,
    st: &mut UiState,
    out: &mut Vec<Cmd>,
    ids: &[i64],
    cols: Columns,
    context_name: &str,
    playlist: Option<i64>,
    id_salt: &str,
    footer: Option<&str>,
) {
    ui.scope(|ui| {
        table_inner(
            ui,
            core,
            st,
            out,
            ids,
            cols,
            context_name,
            playlist,
            id_salt,
            footer,
        )
    });
}

#[allow(clippy::too_many_arguments)]
fn table_inner(
    ui: &mut Ui,
    core: &Core,
    st: &mut UiState,
    out: &mut Vec<Cmd>,
    ids: &[i64],
    cols: Columns,
    context_name: &str,
    playlist: Option<i64>,
    id_salt: &str,
    footer: Option<&str>,
) {
    let pal = palette(ui);
    let table_id = egui::Id::new(id_salt);
    let hovered_prev = st
        .hovered_row
        .filter(|(id, _)| *id == table_id)
        .map(|(_, i)| i);
    let mut hovered_now = None;
    let differs = |tr: &Track| match &cols.artist_if_differs {
        Some(owner) => !tr.artist.is_empty() && !tr.artist.eq_ignore_ascii_case(owner),
        None => false,
    };
    let any_differs = ids.iter().filter_map(|id| core.lib.get(*id)).any(&differs);
    let row_h = if any_differs { 44.0 } else { 36.0 };

    // Rows use the quiet selection colour.
    ui.visuals_mut().widgets.noninteractive.bg_stroke = egui::Stroke::NONE;
    ui.visuals_mut().selection.bg_fill = pal.selection;
    ui.visuals_mut().widgets.hovered.bg_fill = pal.surface;
    let mut builder = TableBuilder::new(ui)
        .id_salt(id_salt)
        .striped(false)
        // Columns size themselves to the window; dragged widths would be
        // remembered and leave the table too wide or too narrow later.
        .resizable(false)
        .sense(Sense::click())
        .vscroll(cols.scroll)
        .auto_shrink([false, !cols.scroll])
        .cell_layout(Layout::left_to_right(Align::Center));
    let mut headers: Vec<(String, Option<SortBy>)> = Vec::new();
    // The first column holds the cover, number or playing icon, inset from
    // the row's edge so the selection colour has room around it.
    builder = builder.column(Column::exact(if cols.number { 50.0 } else { 42.0 }));
    headers.push((
        if cols.number {
            "#".into()
        } else {
            String::new()
        },
        None,
    ));
    // Title, artist and album share whatever width is left, so the table
    // never runs past the window's edge.
    builder = builder.column(Column::remainder().at_least(120.0).clip(true));
    headers.push((t("column.title"), Some(SortBy::Title)));
    if cols.artist {
        builder = builder.column(Column::remainder().at_least(80.0).clip(true));
        headers.push((t("column.artist"), Some(SortBy::Artist)));
    }
    if cols.album {
        builder = builder.column(Column::remainder().at_least(80.0).clip(true));
        headers.push((t("column.album"), Some(SortBy::Album)));
    }
    if cols.format {
        builder = builder.column(Column::initial(110.0).at_least(70.0).clip(true));
        headers.push((t("column.format"), Some(SortBy::Format)));
    }
    if cols.plays {
        builder = builder.column(Column::exact(56.0));
        headers.push((t("column.plays"), Some(SortBy::Plays)));
    }
    if cols.added {
        builder = builder.column(Column::exact(110.0));
        headers.push((t("column.added"), Some(SortBy::Added)));
    }
    builder = builder.column(Column::exact(34.0));
    headers.push((String::new(), None));
    builder = builder.column(Column::exact(64.0));
    headers.push((t("column.time"), Some(SortBy::Duration)));

    let current = core.current;
    let mut clicked: Option<(usize, egui::Modifiers)> = None;
    let mut double: Option<usize> = None;
    let mut context_row: Option<usize> = None;

    let builder = if cols.sortable {
        let sort = st.sort;
        builder.header(30.0, |mut h| {
            for (label, by) in &headers {
                h.col(|ui| {
                    let mut text = egui::RichText::new(label)
                        .color(pal.text_muted)
                        .text_style(egui::TextStyle::Small);
                    if let Some(b) = by {
                        if sort.0 == *b {
                            text = egui::RichText::new(format!(
                                "{label} {}",
                                if sort.1 { "↑" } else { "↓" }
                            ))
                            .color(pal.text)
                            .text_style(egui::TextStyle::Small);
                        }
                        let r = ui.add(egui::Label::new(text).sense(Sense::click()));
                        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            if sort.0 == *b {
                                st.sort.1 = !sort.1;
                            } else {
                                st.sort = (*b, !matches!(b, SortBy::Plays | SortBy::Added));
                            }
                        }
                    } else {
                        ui.label(text);
                    }
                });
            }
        })
    } else {
        builder.header(0.0, |_| {})
    };

    builder.body(|body| {
        body.rows(row_h, ids.len(), |mut row| {
            let i = row.index();
            let Some(tr) = core.lib.get(ids[i]) else {
                return;
            };
            let is_current = current == Some(tr.id);
            row.set_selected(st.selected.contains(&tr.id));
            row.set_hovered(hovered_prev == Some(i));
            let text_color = if is_current { pal.accent } else { pal.text };

            row.col(|ui| {
                ui.add_space(ROW_INSET);
                if is_current {
                    // Centred in the space a cover takes, so it lines up with them.
                    let (slot, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                    let r = egui::Rect::from_center_size(slot.center(), vec2(16.0, 16.0));
                    icons::paint(ui.painter(), r, Icon::Speaker, pal.accent);
                } else if cols.number {
                    let n = tr.track_no.map(|n| n.to_string()).unwrap_or_default();
                    let n = if cols.disc {
                        format!("{}.{n}", tr.disc_no.unwrap_or(1))
                    } else {
                        n
                    };
                    ui.label(muted(ui, n));
                } else if let Some(key) = tr.cover.as_deref() {
                    let (r, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                    super::paint_cover(ui, &mut st.covers, r, Some(key), &tr.display_album());
                }
            });
            row.col(|ui| {
                let title =
                    egui::Label::new(egui::RichText::new(tr.display_title()).color(text_color))
                        .truncate()
                        .selectable(false);
                if differs(tr) {
                    // Exactly as tall as the two lines, so the cell centres the
                    // pair; ui.vertical would take the full height from the top.
                    let h = ui.text_style_height(&egui::TextStyle::Body)
                        + 1.0
                        + ui.text_style_height(&egui::TextStyle::Small);
                    let size = vec2(ui.available_width(), h);
                    ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.add(title);
                        ui.add(
                            egui::Label::new(
                                muted(ui, &tr.artist).text_style(egui::TextStyle::Small),
                            )
                            .truncate()
                            .selectable(false),
                        );
                    });
                } else {
                    ui.add(title);
                }
            });
            if cols.artist {
                row.col(|ui| {
                    ui.add(
                        egui::Label::new(muted(ui, tr.display_artist()))
                            .truncate()
                            .selectable(false),
                    );
                });
            }
            if cols.album {
                row.col(|ui| {
                    ui.add(
                        egui::Label::new(muted(ui, &tr.album))
                            .truncate()
                            .selectable(false),
                    );
                });
            }
            if cols.format {
                row.col(|ui| {
                    ui.add(
                        egui::Label::new(muted(ui, format_label(tr)))
                            .truncate()
                            .selectable(false),
                    )
                    .on_hover_text(crate::metadata::quality::tier(tr).label());
                });
            }
            if cols.plays {
                row.col(|ui| {
                    if tr.play_count > 0 {
                        ui.label(muted(ui, tr.play_count.to_string()));
                    }
                });
            }
            if cols.added {
                row.col(|ui| {
                    ui.label(muted(ui, super::fmt_ago(tr.added_at)));
                });
            }
            row.col(|ui| {
                let show = tr.liked || hovered_prev == Some(i);
                if show {
                    let tip = if tr.liked {
                        t("menu.unlike")
                    } else {
                        t("menu.like")
                    };
                    if icons::button(
                        ui,
                        if tr.liked {
                            Icon::HeartFilled
                        } else {
                            Icon::Heart
                        },
                        26.0,
                        tr.liked,
                        &tip,
                    )
                    .clicked()
                    {
                        out.push(Cmd::SetLiked(vec![tr.id], !tr.liked));
                    }
                }
            });
            row.col(|ui| {
                ui.label(muted(ui, fmt_time(tr.duration_ms)));
            });

            let resp = row.response();
            if resp.hovered() {
                hovered_now = Some(i);
            }
            if resp.clicked() {
                clicked = Some((i, ui_modifiers(&resp)));
            }
            if resp.double_clicked() {
                double = Some(i);
            }
            if resp.secondary_clicked() {
                context_row = Some(i);
            }
            let selected_ids: Vec<i64> = if st.selected.contains(&tr.id) {
                ids.iter()
                    .copied()
                    .filter(|x| st.selected.contains(x))
                    .collect()
            } else {
                vec![tr.id]
            };
            let positions: Vec<usize> = if playlist.is_some() {
                ids.iter()
                    .enumerate()
                    .filter(|(j, x)| {
                        selected_ids.contains(x) && (st.selected.contains(x) || *j == i)
                    })
                    .map(|(j, _)| j)
                    .collect()
            } else {
                Vec::new()
            };
            resp.context_menu(|ui| {
                super::track_menu(
                    ui,
                    core,
                    st,
                    &selected_ids,
                    MenuCtx {
                        playlist: playlist.map(|p| (p, positions.as_slice())),
                    },
                    out,
                );
            });
        });
    });

    if let Some(f) = footer {
        ui.add_space(12.0);
        ui.label(muted(ui, f));
    }

    st.hovered_row = match hovered_now {
        Some(i) => Some((table_id, i)),
        None if hovered_prev.is_some() => None,
        None => st.hovered_row,
    };
    if hovered_now != hovered_prev {
        ui.ctx().request_repaint();
    }

    if let Some(i) = context_row {
        if !st.selected.contains(&ids[i]) {
            st.selected.clear();
            st.selected.insert(ids[i]);
            st.anchor = Some(i);
        }
    }
    if let Some((i, mods)) = clicked {
        let id = ids[i];
        if mods.command {
            if !st.selected.remove(&id) {
                st.selected.insert(id);
            }
            st.anchor = Some(i);
        } else if mods.shift {
            let a = st.anchor.unwrap_or(i).min(ids.len() - 1);
            let (lo, hi) = if a <= i { (a, i) } else { (i, a) };
            st.selected = ids[lo..=hi].iter().copied().collect();
        } else {
            st.selected.clear();
            st.selected.insert(id);
            st.anchor = Some(i);
        }
    }
    if let Some(i) = double {
        out.push(Cmd::PlayIds {
            ids: ids.to_vec(),
            start: i,
            name: context_name.to_string(),
        });
    }
}

fn ui_modifiers(resp: &egui::Response) -> egui::Modifiers {
    resp.ctx.input(|i| i.modifiers)
}

fn list_header(ui: &mut Ui, heading: &str, sub: &str, ids: &[i64], name: &str, out: &mut Vec<Cmd>) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(title(heading));
            ui.label(muted(ui, sub));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !ids.is_empty() {
                if secondary_button(ui, Some(Icon::Shuffle), &t("action.shuffle")).clicked() {
                    out.push(Cmd::ShuffleIds {
                        ids: ids.to_vec(),
                        name: name.to_string(),
                    });
                }
                if primary_button(ui, Icon::Play, &t("action.play")).clicked() {
                    out.push(Cmd::PlayIds {
                        ids: ids.to_vec(),
                        start: 0,
                        name: name.to_string(),
                    });
                }
            }
        });
    });
    ui.add_space(14.0);
}

/// The heading of a list of songs, and whether you can sort it.
pub(crate) fn list_kind(view: &View) -> (String, bool) {
    match view {
        View::Songs => (t("sidebar.songs"), true),
        View::NoAlbum => (t("albums.loose_title"), true),
        View::Recent => (t("sidebar.recent"), false),
        View::MostPlayed => (t("sidebar.most_played"), false),
        View::Liked => (t("sidebar.liked"), true),
        _ => (String::new(), true),
    }
}

/// "12 songs, 48 minutes".
pub(crate) fn count_and_length(core: &Core, ids: &[i64]) -> String {
    let total: u64 = ids
        .iter()
        .filter_map(|i| core.lib.get(*i))
        .map(|t| t.duration_ms)
        .sum();
    format!(
        "{}, {}",
        tn("count.songs", ids.len() as u64),
        super::fmt_total(total)
    )
}

/// The songs in one of the library's lists, in the chosen order. Kept until
/// the library, the list or the order changes.
pub(crate) fn list_ids(core: &Core, st: &mut UiState, view: &View) -> Vec<i64> {
    let sortable = list_kind(view).1;
    let key = (core.lib.revision, view.clone(), st.sort, String::new());
    let cached = st
        .sorted_cache
        .as_ref()
        .filter(|c| (c.0, &c.1, c.2, &c.3) == (key.0, &key.1, key.2, &key.3))
        .map(|c| c.4.clone());
    match cached {
        Some(ids) => ids,
        None => {
            let mut ids: Vec<i64> = match view {
                View::Songs => core.lib.tracks.iter().map(|t| t.id).collect(),
                View::NoAlbum => core.lib.loose.clone(),
                View::Liked => core
                    .lib
                    .tracks
                    .iter()
                    .filter(|t| t.liked)
                    .map(|t| t.id)
                    .collect(),
                View::Recent => {
                    let mut v: Vec<&Track> = core.lib.tracks.iter().collect();
                    v.sort_by_key(|t| std::cmp::Reverse((t.added_at, t.id)));
                    v.into_iter().take(300).map(|t| t.id).collect()
                }
                View::MostPlayed => {
                    let mut v: Vec<&Track> = core
                        .lib
                        .tracks
                        .iter()
                        .filter(|t| t.play_count > 0)
                        .collect();
                    v.sort_by_key(|t| std::cmp::Reverse((t.play_count, t.listen_ms)));
                    v.into_iter().take(100).map(|t| t.id).collect()
                }
                _ => Vec::new(),
            };
            if sortable {
                sort_ids(core, &mut ids, st.sort.0, st.sort.1);
            }
            st.sorted_cache = Some((key.0, key.1, key.2, key.3, ids.clone()));
            ids
        }
    }
}

pub fn list_page(ui: &mut Ui, core: &Core, st: &mut UiState, out: &mut Vec<Cmd>, view: &View) {
    if core.lib.tracks.is_empty() {
        super::empty_state(
            ui,
            &t("empty.library_title"),
            &super::library_body(core),
            out,
            true,
        );
        return;
    }
    let (heading, sortable) = list_kind(view);
    let ids = list_ids(core, st, view);
    let sub = count_and_length(core, &ids);
    list_header(ui, &heading, &sub, &ids, &heading, out);

    if ids.is_empty() {
        let body = match view {
            View::Liked => t("empty.liked"),
            View::MostPlayed => t("empty.most_played"),
            _ => String::new(),
        };
        ui.label(muted(ui, body));
        return;
    }
    let cols = Columns {
        sortable,
        added: matches!(view, View::Recent),
        plays: !matches!(view, View::Recent),
        ..Columns::list()
    };
    table(
        ui,
        core,
        st,
        out,
        &ids,
        cols,
        &heading,
        None,
        "songs-table",
        None,
    );
}

pub fn playlist_page(ui: &mut Ui, core: &Core, st: &mut UiState, out: &mut Vec<Cmd>, id: i64) {
    let Some(p) = core.lib.playlist(id).cloned() else {
        ui.label(muted(ui, t("playlist.gone")));
        return;
    };
    let sub = count_and_length(core, &p.tracks);
    list_header(ui, &p.name, &sub, &p.tracks, &p.name, out);
    if p.tracks.is_empty() {
        ui.label(muted(ui, t("playlist.empty")));
        return;
    }
    let cols = Columns {
        sortable: false,
        plays: false,
        ..Columns::list()
    };
    table(
        ui,
        core,
        st,
        out,
        &p.tracks,
        cols,
        &p.name,
        Some(id),
        "playlist-table",
        None,
    );
}

pub fn search_page(ui: &mut Ui, core: &Core, st: &mut UiState, out: &mut Vec<Cmd>) {
    let q = st.search.trim().to_string();
    ui.label(title(t("search.title")));
    ui.label(muted(ui, tf("search.query", &[("query", &q)])));
    ui.add_space(14.0);
    if q.is_empty() {
        return;
    }
    let artists = core.lib.search_artists(&q);
    let albums = core.lib.search_albums(&q);
    let tracks = core.lib.search_tracks(&q);
    if artists.is_empty() && albums.is_empty() && tracks.is_empty() {
        ui.label(muted(ui, t("search.nothing")));
        return;
    }
    if !artists.is_empty() {
        ui.label(strong(t("sidebar.artists")));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for a in artists.iter().take(20) {
                if secondary_button(ui, Some(Icon::Artist), a).clicked() {
                    out.push(Cmd::Navigate(View::Artist(a.clone())));
                }
            }
        });
        ui.add_space(16.0);
    }
    if !albums.is_empty() {
        ui.label(strong(t("sidebar.albums")));
        ui.add_space(6.0);
        // One row of albums; the songs below get the rest of the space.
        let (_, cols, row_h) =
            super::albums::grid_metrics(ui.available_width(), core.settings.album_tile);
        let shown: Vec<String> = albums.iter().take(cols).cloned().collect();
        ui.allocate_ui(vec2(ui.available_width(), row_h + 4.0), |ui| {
            super::albums::album_grid(ui, core, st, out, &shown, "search-albums");
        });
        ui.add_space(10.0);
    }
    if !tracks.is_empty() {
        ui.label(strong(t("sidebar.songs")));
        ui.add_space(6.0);
        table(
            ui,
            core,
            st,
            out,
            &tracks,
            Columns {
                sortable: false,
                ..Columns::list()
            },
            &t("search.title"),
            None,
            "search-songs",
            None,
        );
    }
}
