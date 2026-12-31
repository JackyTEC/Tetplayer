//! Albums grid, album page, artists list and artist page.

use egui::{self, vec2, CornerRadius, Sense, Ui};

use super::icons::{self, Icon};
use super::songs::{self, Columns};
use super::{
    fmt_total, muted, page_heading, palette, primary_button, secondary_button, strong, title,
    AlbumSort, Cmd, UiState, View,
};
use crate::app::Core;
use crate::i18n::{t, tn};
use crate::library::Album;

const GAP: f32 = 22.0;
const LABEL_H: f32 = 46.0;

fn album_menu(ui: &mut Ui, core: &Core, st: &mut UiState, album: &Album, out: &mut Vec<Cmd>) {
    super::menu_style(ui);
    ui.set_min_width(220.0);
    if ui.button(t("menu.play")).clicked() {
        out.push(Cmd::PlayIds {
            ids: album.tracks.clone(),
            start: 0,
            name: album.title.clone(),
        });
        ui.close_menu();
    }
    if ui.button(t("menu.shuffle")).clicked() {
        out.push(Cmd::ShuffleIds {
            ids: album.tracks.clone(),
            name: album.title.clone(),
        });
        ui.close_menu();
    }
    if ui.button(t("menu.play_next")).clicked() {
        out.push(Cmd::PlayNext(album.tracks.clone()));
        ui.close_menu();
    }
    if ui.button(t("menu.add_to_queue")).clicked() {
        out.push(Cmd::AddToQueue(album.tracks.clone()));
        ui.close_menu();
    }
    ui.separator();
    ui.menu_button(t("menu.add_to_playlist"), |ui| {
        super::menu_style(ui);
        ui.set_min_width(220.0);
        if ui.button(t("menu.new_playlist")).clicked() {
            st.dialog = Some(super::Dialog::Name(
                super::dialogs::NameDialog::new_playlist(album.tracks.clone()),
            ));
            ui.close_menu();
        }
        for p in &core.lib.playlists {
            if ui.button(&p.name).clicked() {
                out.push(Cmd::AddToPlaylist {
                    playlist: p.id,
                    ids: album.tracks.clone(),
                });
                ui.close_menu();
            }
        }
    });
    if ui.button(t("album.edit")).clicked() {
        out.push(Cmd::OpenEdit(album.tracks.clone()));
        ui.close_menu();
    }
    if ui.button(t("menu.set_cover")).clicked() {
        out.push(Cmd::PickCover(album.tracks.clone()));
        ui.close_menu();
    }
    if core.settings.online_lookup && ui.button(t("menu.lookup")).clicked() {
        out.push(Cmd::Lookup(album.tracks.clone()));
        ui.close_menu();
    }
}

/// Tile size, columns and row height for a grid `width` pixels wide.
pub fn grid_metrics(width: f32, preferred: f32) -> (f32, usize, f32) {
    let tile = preferred.clamp(120.0, 260.0);
    let width = width - 8.0;
    let cols = (((width + GAP) / (tile + GAP)).floor() as usize).max(1);
    // Stretch tiles to fill the row so the right edge lines up.
    let tile = ((width + GAP) / cols as f32 - GAP).min(tile * 1.25);
    (tile, cols, tile + LABEL_H + GAP * 0.6)
}

/// Virtualised grid of album tiles.
pub fn album_grid(
    ui: &mut Ui,
    core: &Core,
    st: &mut UiState,
    out: &mut Vec<Cmd>,
    keys: &[String],
    id: &str,
) {
    let (tile, cols, row_h) = grid_metrics(ui.available_width(), core.settings.album_tile);
    let rows = keys.len().div_ceil(cols);
    let pal = palette(ui);

    egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, false])
        .show_rows(ui, row_h, rows, |ui, range| {
            for row in range {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP;
                    for col in 0..cols {
                        let Some(key) = keys.get(row * cols + col) else {
                            break;
                        };
                        let Some(album) = core.lib.album(key) else {
                            continue;
                        };
                        ui.allocate_ui_with_layout(
                            vec2(tile, row_h),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(tile);
                                ui.spacing_mut().item_spacing.y = 2.0;
                                let resp = super::cover(
                                    ui,
                                    &mut st.covers,
                                    album.cover.as_deref(),
                                    &album.title,
                                    tile,
                                    Sense::click(),
                                );
                                let rect = resp.rect;
                                if resp.hovered() {
                                    // Small play button in the corner; the cover itself stays unobscured.
                                    let c = rect.right_bottom() - vec2(24.0, 24.0);
                                    let btn = egui::Rect::from_center_size(c, vec2(34.0, 34.0));
                                    let over = ui.rect_contains_pointer(btn);
                                    ui.painter().circle_filled(
                                        c,
                                        17.0,
                                        if over { pal.accent } else { pal.text },
                                    );
                                    icons::paint(
                                        ui.painter(),
                                        btn.shrink(10.0),
                                        Icon::Play,
                                        pal.background,
                                    );
                                    if over && resp.clicked() {
                                        out.push(Cmd::PlayIds {
                                            ids: album.tracks.clone(),
                                            start: 0,
                                            name: album.title.clone(),
                                        });
                                    } else if resp.clicked() {
                                        out.push(Cmd::Navigate(View::Album(album.key.clone())));
                                    }
                                }
                                if resp.double_clicked() {
                                    out.push(Cmd::PlayIds {
                                        ids: album.tracks.clone(),
                                        start: 0,
                                        name: album.title.clone(),
                                    });
                                }
                                resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .context_menu(|ui| album_menu(ui, core, st, album, out));
                                ui.add_space(6.0);
                                ui.add(egui::Label::new(strong(&album.title)).truncate());
                                let artist = ui.add(
                                    egui::Label::new(muted(ui, &album.artist))
                                        .truncate()
                                        .sense(Sense::click()),
                                );
                                if artist.clicked() {
                                    out.push(Cmd::Navigate(View::Artist(album.artist.clone())));
                                }
                            },
                        );
                    }
                });
                ui.add_space(GAP * 0.4);
            }
        });
}

pub(crate) fn sort_label(by: AlbumSort) -> String {
    match by {
        AlbumSort::Title => t("sort.title"),
        AlbumSort::Artist => t("sort.artist"),
        AlbumSort::Added => t("sort.added"),
        AlbumSort::Year => t("sort.year"),
    }
}

/// Every album's key, in the chosen order.
pub(crate) fn sorted_keys(core: &Core, by: AlbumSort) -> Vec<String> {
    let mut albums: Vec<&Album> = core.lib.albums.iter().collect();
    match by {
        AlbumSort::Title => {}
        AlbumSort::Artist => albums.sort_by(|a, b| {
            a.artist
                .to_lowercase()
                .cmp(&b.artist.to_lowercase())
                .then(a.year.cmp(&b.year))
        }),
        AlbumSort::Added => albums.sort_by_key(|a| std::cmp::Reverse(a.added_at)),
        AlbumSort::Year => albums.sort_by_key(|a| std::cmp::Reverse(a.year)),
    }
    albums.iter().map(|a| a.key.clone()).collect()
}

pub fn grid_page(ui: &mut Ui, core: &Core, st: &mut UiState, out: &mut Vec<Cmd>) {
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
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(title(t("sidebar.albums")));
            ui.label(muted(ui, tn("count.albums", core.lib.albums.len() as u64)));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let label = sort_label(st.album_sort);
            egui::ComboBox::from_id_salt("album-sort")
                .selected_text(label)
                .width(150.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut st.album_sort, AlbumSort::Artist, t("sort.artist"));
                    ui.selectable_value(&mut st.album_sort, AlbumSort::Title, t("sort.title"));
                    ui.selectable_value(&mut st.album_sort, AlbumSort::Added, t("sort.added"));
                    ui.selectable_value(&mut st.album_sort, AlbumSort::Year, t("sort.year"));
                });
            ui.label(muted(ui, t("sort.label")));
        });
    });
    ui.add_space(14.0);

    let keys = sorted_keys(core, st.album_sort);

    if !core.lib.loose.is_empty() {
        let link = ui.add(
            egui::Label::new(
                egui::RichText::new(tn("albums.loose", core.lib.loose.len() as u64))
                    .color(palette(ui).accent),
            )
            .sense(Sense::click()),
        );
        if link
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            out.push(Cmd::Navigate(View::NoAlbum));
        }
        ui.add_space(10.0);
    }
    album_grid(ui, core, st, out, &keys, "albums");
}

fn back_button(ui: &mut Ui, out: &mut Vec<Cmd>) {
    if icons::button(ui, Icon::Back, 30.0, false, &t("nav.back")).clicked() {
        out.push(Cmd::Back);
    }
    ui.add_space(4.0);
}

pub fn album_page(ui: &mut Ui, core: &Core, st: &mut UiState, out: &mut Vec<Cmd>, key: &str) {
    let Some(album) = core.lib.album(key).cloned() else {
        back_button(ui, out);
        ui.label(muted(ui, t("album.gone")));
        return;
    };
    back_button(ui, out);
    egui::ScrollArea::vertical()
        .id_salt("album-page")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            album_body(ui, core, st, out, &album);
        });
}

/// True if the album has more than one disc.
pub(crate) fn has_discs(core: &Core, album: &Album) -> bool {
    album
        .tracks
        .iter()
        .filter_map(|id| core.lib.get(*id))
        .any(|t| t.disc_no.unwrap_or(1) > 1)
}

fn album_body(ui: &mut Ui, core: &Core, st: &mut UiState, out: &mut Vec<Cmd>, album: &Album) {
    let album = album.clone();
    let pal = palette(ui);
    ui.horizontal_top(|ui| {
        let size = 220.0_f32.min(ui.available_width() * 0.35);
        super::cover(
            ui,
            &mut st.covers,
            album.cover.as_deref(),
            &album.title,
            size,
            Sense::hover(),
        );
        ui.add_space(20.0);
        ui.vertical(|ui| {
            ui.add_space(size - 150.0_f32.min(size));
            ui.add(egui::Label::new(title(&album.title)).wrap());
            let a = ui.add(
                egui::Label::new(
                    egui::RichText::new(&album.artist)
                        .color(pal.accent)
                        .size(pal.heading_size - 2.0),
                )
                .sense(Sense::click()),
            );
            if a.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                out.push(Cmd::Navigate(View::Artist(album.artist.clone())));
            }
            let mut meta = Vec::new();
            if !album.genre.is_empty() {
                meta.push(album.genre.clone());
            }
            if let Some(y) = album.year {
                meta.push(y.to_string());
            }
            if !meta.is_empty() {
                ui.label(muted(ui, meta.join("  ·  ")));
            }
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if primary_button(ui, Icon::Play, &t("action.play")).clicked() {
                    out.push(Cmd::PlayIds {
                        ids: album.tracks.clone(),
                        start: 0,
                        name: album.title.clone(),
                    });
                }
                if secondary_button(ui, Some(Icon::Shuffle), &t("action.shuffle")).clicked() {
                    out.push(Cmd::ShuffleIds {
                        ids: album.tracks.clone(),
                        name: album.title.clone(),
                    });
                }
                let more = icons::button(ui, Icon::More, 34.0, false, &t("action.more"));
                let id = egui::Id::new("album-more");
                if more.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(id));
                }
                egui::popup_below_widget(
                    ui,
                    id,
                    &more,
                    egui::PopupCloseBehavior::CloseOnClickOutside,
                    |ui| {
                        album_menu(ui, core, st, &album, out);
                    },
                );
            });
        });
    });
    ui.add_space(20.0);
    let footer = format!(
        "{}, {}",
        tn("count.songs", album.tracks.len() as u64),
        fmt_total(album.duration_ms)
    );
    let multi_disc = has_discs(core, &album);
    songs::table(
        ui,
        core,
        st,
        out,
        &album.tracks,
        Columns {
            number: true,
            artist_if_differs: Some(album.artist.clone()),
            disc: multi_disc,
            ..Columns::album()
        },
        &album.title,
        None,
        "album-table",
        Some(&footer),
    );
}

pub fn artists_page(ui: &mut Ui, core: &Core, st: &mut UiState, out: &mut Vec<Cmd>) {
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
    page_heading(
        ui,
        &t("sidebar.artists"),
        Some(&tn("count.artists", core.lib.artists.len() as u64)),
    );
    let pal = palette(ui);
    let row_h = 56.0;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, row_h, core.lib.artists.len(), |ui, range| {
            for i in range {
                let a = &core.lib.artists[i];
                let (rect, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width() - 8.0, row_h), Sense::click());
                if resp.hovered() {
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(pal.radius), pal.surface);
                }
                let img = egui::Rect::from_min_size(rect.min + vec2(8.0, 6.0), vec2(44.0, 44.0));
                // Round for artists, square for albums, as in most players.
                if let Some(tex) = a
                    .cover
                    .as_deref()
                    .and_then(|k| st.covers.get(k, 44.0 * ui.ctx().pixels_per_point()))
                {
                    egui::Image::new((tex, img.size()))
                        .corner_radius(CornerRadius::same(22))
                        .paint_at(ui, img);
                } else {
                    ui.painter()
                        .circle_filled(img.center(), 22.0, pal.surface_hover);
                    icons::paint(ui.painter(), img.shrink(12.0), Icon::Artist, pal.text_muted);
                }
                let x = img.right() + 14.0;
                ui.painter().text(
                    egui::pos2(x, rect.center().y - 9.0),
                    egui::Align2::LEFT_CENTER,
                    &a.name,
                    egui::FontId::new(pal.body_size, egui::FontFamily::Name("strong".into())),
                    pal.text,
                );
                let sub = if a.albums.is_empty() {
                    tn("count.songs", a.tracks.len() as u64)
                } else {
                    format!(
                        "{}, {}",
                        tn("count.albums", a.albums.len() as u64),
                        tn("count.songs", a.tracks.len() as u64)
                    )
                };
                ui.painter().text(
                    egui::pos2(x, rect.center().y + 10.0),
                    egui::Align2::LEFT_CENTER,
                    sub,
                    egui::TextStyle::Small.resolve(ui.style()),
                    pal.text_muted,
                );
                if resp.clicked() {
                    out.push(Cmd::Navigate(View::Artist(a.name.clone())));
                }
                if resp.double_clicked() {
                    out.push(Cmd::PlayIds {
                        ids: a.tracks.clone(),
                        start: 0,
                        name: a.name.clone(),
                    });
                }
                resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            }
        });
}

pub(crate) fn songs_without_album(core: &Core, ids: &[i64]) -> Vec<i64> {
    ids.iter()
        .copied()
        .filter(|id| {
            core.lib
                .get(*id)
                .map(|t| t.album.trim().is_empty())
                .unwrap_or(false)
        })
        .collect()
}

pub fn artist_page(ui: &mut Ui, core: &Core, st: &mut UiState, out: &mut Vec<Cmd>, name: &str) {
    back_button(ui, out);
    let Some(artist) = core.lib.artist(name).cloned() else {
        ui.label(muted(ui, t("artist.gone")));
        return;
    };
    ui.label(title(&artist.name));
    ui.label(muted(
        ui,
        format!(
            "{}, {}",
            tn("count.albums", artist.albums.len() as u64),
            tn("count.songs", artist.tracks.len() as u64)
        ),
    ));
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        if primary_button(ui, Icon::Play, &t("action.play")).clicked() {
            out.push(Cmd::PlayIds {
                ids: artist.tracks.clone(),
                start: 0,
                name: artist.name.clone(),
            });
        }
        if secondary_button(ui, Some(Icon::Shuffle), &t("action.shuffle")).clicked() {
            out.push(Cmd::ShuffleIds {
                ids: artist.tracks.clone(),
                name: artist.name.clone(),
            });
        }
    });
    ui.add_space(20.0);

    let loose = songs_without_album(core, &artist.tracks);
    if !artist.albums.is_empty() {
        ui.label(strong(t("artist.albums")).size(palette(ui).heading_size));
        ui.add_space(10.0);
        let (_, cols, row_h) = grid_metrics(ui.available_width(), core.settings.album_tile);
        let rows = artist.albums.len().div_ceil(cols);
        let h = if loose.is_empty() {
            ui.available_height()
        } else {
            (rows as f32 * (row_h + GAP * 0.4)).min(ui.available_height() * 0.6)
        };
        ui.allocate_ui(vec2(ui.available_width(), h), |ui| {
            album_grid(ui, core, st, out, &artist.albums, "artist-albums");
        });
    }
    if !loose.is_empty() {
        ui.add_space(10.0);
        ui.label(strong(t("artist.other_songs")).size(palette(ui).heading_size));
        ui.add_space(8.0);
        songs::table(
            ui,
            core,
            st,
            out,
            &loose,
            Columns::list(),
            &artist.name,
            None,
            "artist-songs",
            None,
        );
    }
}
