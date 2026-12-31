//! Menus. They cover the bottom of the page, within reach of a thumb, and
//! close when you tap outside them or go back.

use egui::{pos2, vec2, Align2, CornerRadius, FontId, Id, Rect, Sense, Ui};

use super::widgets::{insets, PAD};
use super::Cx;
use crate::i18n::{t, tf, tn};
use crate::ui::dialogs::NameDialog;
use crate::ui::icons::{self, Icon};
use crate::ui::{albums, palette, palette_ctx, AlbumSort, Cmd, Dialog, SortBy, View};

#[derive(Clone)]
pub enum Sheet {
    Import,
    /// Everything that can be done with songs. From a playlist, also which
    /// places in it they have.
    Songs {
        ids: Vec<i64>,
        playlist: Option<(i64, Vec<usize>)>,
    },
    AddToPlaylist(Vec<i64>),
    PutInAlbum(Vec<i64>),
    Album(String),
    Artist(String),
    Playlist(i64),
    SortSongs,
    SortAlbums,
    /// Pick one of several values, as in Settings.
    Choice {
        title: String,
        /// Label, and what picking it does.
        options: Vec<(String, Cmd)>,
        current: Option<usize>,
    },
}

/// What a tap in a sheet leads to.
enum Then {
    Stay,
    Close,
    Open(Sheet),
}

struct Item<'a> {
    icon: Option<Icon>,
    label: &'a str,
    extra: &'a str,
    on: bool,
    danger: bool,
}

fn item(ui: &mut Ui, it: Item) -> bool {
    let pal = palette(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, 0.0, pal.surface_hover);
    }
    let color = if it.danger {
        pal.danger
    } else if it.on {
        pal.accent
    } else {
        pal.text
    };
    let mut x = rect.left() + PAD + 4.0;
    if let Some(icon) = it.icon {
        let r = Rect::from_center_size(pos2(x + 10.0, rect.center().y), vec2(20.0, 20.0));
        let c = if it.danger || it.on {
            color
        } else {
            pal.text_muted
        };
        icons::paint(ui.painter(), r, icon, c);
        x += 36.0;
    }
    let mut right = rect.right() - PAD;
    if it.on {
        let r = Rect::from_center_size(pos2(right - 9.0, rect.center().y), vec2(18.0, 18.0));
        icons::paint(ui.painter(), r, Icon::Check, pal.accent);
        right -= 26.0;
    }
    let mut job = egui::text::LayoutJob::default();
    let font = FontId::proportional(pal.body_size);
    job.append(it.label, 0.0, egui::TextFormat::simple(font.clone(), color));
    if !it.extra.is_empty() {
        let small = FontId::proportional(pal.small_size);
        job.append(
            it.extra,
            10.0,
            egui::TextFormat::simple(small, pal.text_muted),
        );
    }
    job.wrap = egui::text::TextWrapping::truncate_at_width(right - x);
    let g = ui.painter().layout_job(job);
    ui.painter()
        .galley(pos2(x, rect.center().y - g.size().y / 2.0), g, color);
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, it.on, it.label)
    });
    resp.clicked()
}

fn action(ui: &mut Ui, icon: Icon, label: &str) -> bool {
    item(
        ui,
        Item {
            icon: Some(icon),
            label,
            extra: "",
            on: false,
            danger: false,
        },
    )
}

fn danger(ui: &mut Ui, label: &str) -> bool {
    item(
        ui,
        Item {
            icon: Some(Icon::Close),
            label,
            extra: "",
            on: false,
            danger: true,
        },
    )
}

fn line(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
    ui.painter().hline(
        r.shrink2(vec2(PAD, 0.0)).x_range(),
        r.center().y,
        egui::Stroke::new(1.0_f32, palette(ui).border),
    );
}

pub fn show(ctx: &egui::Context, cx: &mut Cx) {
    let Some(sheet) = cx.p.sheet.clone() else {
        return;
    };
    let pal = palette_ctx(ctx);
    let screen = ctx.screen_rect();
    let ins = insets(ctx);
    let outside = egui::Area::new(Id::new("sheet-dim"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let resp = ui.allocate_rect(screen, Sense::click_and_drag());
            let dark = if pal.dark { 140 } else { 90 };
            ui.painter()
                .rect_filled(screen, 0.0, egui::Color32::from_black_alpha(dark));
            resp.clicked()
        })
        .inner;

    let bottom = ins.keyboard.max(0.0);
    let max_h = (screen.height() - ins.top - bottom) * 0.78 - ins.bottom;
    let mut then = Then::Stay;
    // A name of its own per kind, so each starts scrolled to the top.
    let id = Id::new(("sheet", std::mem::discriminant(&sheet)));
    egui::Area::new(id)
        .order(egui::Order::Foreground)
        .anchor(Align2::LEFT_BOTTOM, vec2(0.0, -bottom))
        .show(ctx, |ui| {
            // Else the list only gets the room it had in the frame before.
            ui.set_max_height(screen.height());
            egui::Frame::new()
                .fill(pal.sidebar)
                .corner_radius(CornerRadius {
                    nw: 14,
                    ne: 14,
                    sw: 0,
                    se: 0,
                })
                .show(ui, |ui| {
                    ui.set_width(screen.width());
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    let (r, _) = ui.allocate_exact_size(vec2(screen.width(), 16.0), Sense::hover());
                    let grip = Rect::from_center_size(r.center(), vec2(36.0, 4.0));
                    ui.painter()
                        .rect_filled(grip, CornerRadius::same(2), pal.border);
                    let title = heading(cx, &sheet);
                    if !title.is_empty() {
                        let (r, _) =
                            ui.allocate_exact_size(vec2(screen.width(), 36.0), Sense::hover());
                        let font = FontId::new(
                            pal.body_size + 1.0,
                            egui::FontFamily::Name("strong".into()),
                        );
                        let mut job =
                            egui::text::LayoutJob::simple_singleline(title, font, pal.text);
                        job.wrap = egui::text::TextWrapping::truncate_at_width(
                            screen.width() - 2.0 * PAD - 8.0,
                        );
                        let g = ui.painter().layout_job(job);
                        let at = pos2(r.left() + PAD + 4.0, r.center().y - g.size().y / 2.0);
                        ui.painter().galley(at, g, pal.text);
                    }
                    egui::ScrollArea::vertical()
                        .max_height(max_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| then = body(ui, cx, &sheet));
                    ui.add_space(8.0 + ins.bottom);
                });
        });
    match then {
        Then::Stay if outside => cx.p.sheet = None,
        Then::Stay => {}
        // Something in the sheet may have opened another page already.
        Then::Close => cx.p.sheet = None,
        Then::Open(s) => cx.p.sheet = Some(s),
    }
}

fn heading(cx: &Cx, sheet: &Sheet) -> String {
    let lib = &cx.core.lib;
    match sheet {
        Sheet::Import => t("sidebar.import"),
        Sheet::Songs { ids, .. } if ids.len() == 1 => lib
            .get(ids[0])
            .map(|t| format!("{}  ·  {}", t.display_title(), t.display_artist()))
            .unwrap_or_default(),
        Sheet::Songs { ids, .. } => tn("count.songs", ids.len() as u64),
        Sheet::AddToPlaylist(_) => t("menu.add_to_playlist"),
        Sheet::PutInAlbum(_) => t("menu.add_to_album"),
        Sheet::Album(key) => lib.album(key).map(|a| a.title.clone()).unwrap_or_default(),
        Sheet::Artist(name) => name.clone(),
        Sheet::Playlist(id) => lib
            .playlist(*id)
            .map(|p| p.name.clone())
            .unwrap_or_default(),
        Sheet::SortSongs | Sheet::SortAlbums => t("sort.label"),
        Sheet::Choice { title, .. } => title.clone(),
    }
}

fn body(ui: &mut Ui, cx: &mut Cx, sheet: &Sheet) -> Then {
    match sheet {
        Sheet::Import => import(ui, cx),
        Sheet::Songs { ids, playlist } => songs(ui, cx, ids, playlist.as_ref()),
        Sheet::AddToPlaylist(ids) => add_to_playlist(ui, cx, ids),
        Sheet::PutInAlbum(ids) => put_in_album(ui, cx, ids),
        Sheet::Album(key) => album(ui, cx, key),
        Sheet::Artist(name) => {
            let Some(a) = cx.core.lib.artist(name) else {
                return Then::Close;
            };
            play_items(ui, cx, &a.tracks, &a.name).unwrap_or(Then::Stay)
        }
        Sheet::Playlist(id) => playlist(ui, cx, *id),
        Sheet::SortSongs => sort_songs(ui, cx),
        Sheet::SortAlbums => {
            for by in [
                AlbumSort::Artist,
                AlbumSort::Title,
                AlbumSort::Added,
                AlbumSort::Year,
            ] {
                let it = Item {
                    icon: None,
                    label: &albums::sort_label(by),
                    extra: "",
                    on: cx.st.album_sort == by,
                    danger: false,
                };
                if item(ui, it) {
                    cx.st.album_sort = by;
                    return Then::Close;
                }
            }
            Then::Stay
        }
        Sheet::Choice {
            options, current, ..
        } => {
            for (i, (label, cmd)) in options.iter().enumerate() {
                let it = Item {
                    icon: None,
                    label,
                    extra: "",
                    on: *current == Some(i),
                    danger: false,
                };
                if item(ui, it) {
                    cx.out.push(cmd.clone());
                    return Then::Close;
                }
            }
            Then::Stay
        }
    }
}

fn import(ui: &mut Ui, cx: &mut Cx) -> Then {
    let cmd = if action(ui, Icon::Song, &t("import.files")) {
        Cmd::ImportFiles
    } else if action(ui, Icon::Folder, &t("import.folder")) {
        Cmd::ImportFolder
    } else if action(ui, Icon::Download, &t("download.menu")) {
        Cmd::OpenDownload(String::new())
    } else {
        return Then::Stay;
    };
    cx.out.push(cmd);
    Then::Close
}

/// Play, shuffle and queue for an album, an artist or a playlist.
fn play_items(ui: &mut Ui, cx: &mut Cx, ids: &[i64], name: &str) -> Option<Then> {
    let ids = ids.to_vec();
    let name = name.to_string();
    let cmd = if action(ui, Icon::Play, &t("menu.play")) {
        Cmd::PlayIds {
            ids,
            start: 0,
            name,
        }
    } else if action(ui, Icon::Shuffle, &t("menu.shuffle")) {
        Cmd::ShuffleIds { ids, name }
    } else if action(ui, Icon::Next, &t("menu.play_next")) {
        Cmd::PlayNext(ids)
    } else if action(ui, Icon::Queue, &t("menu.add_to_queue")) {
        Cmd::AddToQueue(ids)
    } else if action(ui, Icon::Plus, &t("menu.add_to_playlist")) {
        return Some(Then::Open(Sheet::AddToPlaylist(ids)));
    } else {
        return None;
    };
    cx.out.push(cmd);
    Some(Then::Close)
}

fn songs(ui: &mut Ui, cx: &mut Cx, ids: &[i64], playlist: Option<&(i64, Vec<usize>)>) -> Then {
    let core = cx.core;
    let n = ids.len() as u64;
    let one = (n == 1).then(|| ids[0]);
    let list = ids.to_vec();
    let mut then = Then::Stay;
    let mut run = |cmd: Cmd| {
        cx.out.push(cmd);
        cx.st.selected.clear();
        then = Then::Close;
    };
    if action(ui, Icon::Play, &t("menu.play")) {
        run(Cmd::PlayIds {
            ids: list.clone(),
            start: 0,
            name: t("queue.selection"),
        });
    }
    if action(ui, Icon::Next, &t("menu.play_next")) {
        run(Cmd::PlayNext(list.clone()));
    }
    if action(ui, Icon::Queue, &t("menu.add_to_queue")) {
        run(Cmd::AddToQueue(list.clone()));
    }
    if action(ui, Icon::Plus, &t("menu.add_to_playlist")) {
        return Then::Open(Sheet::AddToPlaylist(list));
    }
    if action(ui, Icon::Album, &t("menu.add_to_album")) {
        return Then::Open(Sheet::PutInAlbum(list));
    }
    if let Some((pl, positions)) = playlist {
        line(ui);
        if action(ui, Icon::Close, &t("menu.remove_from_playlist")) {
            run(Cmd::RemoveFromPlaylist {
                playlist: *pl,
                positions: positions.clone(),
            });
        }
        if let [p] = positions[..] {
            let len = core.lib.playlist(*pl).map(|x| x.tracks.len()).unwrap_or(0);
            // The sheet stays open, so a song can be moved several places.
            for (icon, key, to) in [
                (Icon::Up, "menu.move_up", p.checked_sub(1)),
                (Icon::Down, "menu.move_down", Some(p + 1)),
            ] {
                let Some(to) = to.filter(|to| *to < len) else {
                    continue;
                };
                if action(ui, icon, &t(key)) {
                    cx.out.push(Cmd::MoveInPlaylist {
                        playlist: *pl,
                        from: p,
                        to,
                    });
                    return Then::Open(Sheet::Songs {
                        ids: list,
                        playlist: Some((*pl, vec![to])),
                    });
                }
            }
        }
    }
    line(ui);
    let all_liked = ids
        .iter()
        .all(|i| core.lib.get(*i).map(|t| t.liked).unwrap_or(false));
    let (icon, key) = if all_liked {
        (Icon::HeartFilled, "menu.unlike")
    } else {
        (Icon::Heart, "menu.like")
    };
    if action(ui, icon, &t(key)) {
        run(Cmd::SetLiked(list.clone(), !all_liked));
    }
    if let Some(id) = one {
        if action(ui, Icon::Song, &t("menu.info")) {
            cx.st.selected.clear();
            cx.go(View::Info(id));
            return Then::Close;
        }
    }
    let edit = match one {
        Some(_) => t("menu.edit"),
        None => tf("menu.edit_many", &[("count", &n)]),
    };
    if action(ui, Icon::Settings, &edit) {
        run(Cmd::OpenEdit(list.clone()));
    }
    if core.settings.online_lookup && action(ui, Icon::Search, &t("menu.lookup")) {
        run(Cmd::Lookup(list.clone()));
    }
    if action(ui, Icon::Album, &t("menu.set_cover")) {
        run(Cmd::PickCover(list.clone()));
    }
    if let Some(id) = one {
        if action(ui, Icon::Folder, &t("menu.show_file")) {
            run(Cmd::ShowInFolder(id));
        }
        if let Some(tr) = core.lib.get(id) {
            if !tr.source_url.is_empty() && action(ui, Icon::Forward, &t("menu.open_source")) {
                run(Cmd::OpenUrl(tr.source_url.clone()));
            }
        }
    }
    line(ui);
    if danger(ui, &tn("menu.remove", n)) {
        cx.st.dialog = Some(Dialog::Confirm {
            text: tn("confirm.remove", n),
            ok_label: t("confirm.remove_ok"),
            cmd: Cmd::Remove(list),
        });
        return Then::Close;
    }
    then
}

fn add_to_playlist(ui: &mut Ui, cx: &mut Cx, ids: &[i64]) -> Then {
    if action(ui, Icon::Plus, &t("menu.new_playlist")) {
        cx.st.dialog = Some(Dialog::Name(NameDialog::new_playlist(ids.to_vec())));
        cx.st.selected.clear();
        cx.p.player = false;
        cx.p.queue = false;
        return Then::Close;
    }
    for p in &cx.core.lib.playlists {
        if action(ui, Icon::Playlist, &p.name) {
            cx.out.push(Cmd::AddToPlaylist {
                playlist: p.id,
                ids: ids.to_vec(),
            });
            cx.st.selected.clear();
            return Then::Close;
        }
    }
    Then::Stay
}

fn put_in_album(ui: &mut Ui, cx: &mut Cx, ids: &[i64]) -> Then {
    if action(ui, Icon::Plus, &t("menu.new_album")) {
        cx.st.dialog = Some(Dialog::Name(NameDialog::new_album(ids.to_vec())));
        cx.st.selected.clear();
        return Then::Close;
    }
    let mut recent: Vec<&crate::library::Album> = cx.core.lib.albums.iter().collect();
    recent.sort_by_key(|a| std::cmp::Reverse(a.added_at));
    for a in recent.into_iter().take(60) {
        let it = Item {
            icon: Some(Icon::Album),
            label: &a.title,
            extra: &a.artist,
            on: false,
            danger: false,
        };
        if item(ui, it) {
            cx.out.push(Cmd::SetAlbum {
                ids: ids.to_vec(),
                album: a.title.clone(),
                artist: a.artist.clone(),
            });
            cx.st.selected.clear();
            return Then::Close;
        }
    }
    Then::Stay
}

fn album(ui: &mut Ui, cx: &mut Cx, key: &str) -> Then {
    let core = cx.core;
    let Some(a) = core.lib.album(key) else {
        return Then::Close;
    };
    if let Some(then) = play_items(ui, cx, &a.tracks, &a.title) {
        return then;
    }
    line(ui);
    let cmd = if action(ui, Icon::Settings, &t("album.edit")) {
        Cmd::OpenEdit(a.tracks.clone())
    } else if action(ui, Icon::Album, &t("menu.set_cover")) {
        Cmd::PickCover(a.tracks.clone())
    } else if core.settings.online_lookup && action(ui, Icon::Search, &t("menu.lookup")) {
        Cmd::Lookup(a.tracks.clone())
    } else if action(ui, Icon::Artist, &t("phone.album.artist")) {
        cx.go(View::Artist(a.artist.clone()));
        return Then::Close;
    } else {
        return Then::Stay;
    };
    cx.out.push(cmd);
    Then::Close
}

fn playlist(ui: &mut Ui, cx: &mut Cx, id: i64) -> Then {
    let core = cx.core;
    let Some(p) = core.lib.playlist(id) else {
        return Then::Close;
    };
    if !p.tracks.is_empty() {
        if let Some(then) = play_items(ui, cx, &p.tracks, &p.name) {
            return then;
        }
        line(ui);
    }
    if action(ui, Icon::Settings, &t("playlist.rename")) {
        cx.st.dialog = Some(Dialog::Name(NameDialog::rename_playlist(id, &p.name)));
        return Then::Close;
    }
    if danger(ui, &t("playlist.delete")) {
        cx.st.dialog = Some(Dialog::Confirm {
            text: t("confirm.delete_playlist").replace("{name}", &p.name),
            ok_label: t("playlist.delete"),
            cmd: Cmd::DeletePlaylist(id),
        });
        return Then::Close;
    }
    Then::Stay
}

/// Picking the current order again turns it around, as clicking a column
/// does on the desktop.
fn sort_songs(ui: &mut Ui, cx: &mut Cx) -> Then {
    for (by, key) in [
        (SortBy::Title, "column.title"),
        (SortBy::Artist, "column.artist"),
        (SortBy::Album, "column.album"),
        (SortBy::Format, "column.format"),
        (SortBy::Plays, "column.plays"),
        (SortBy::Added, "column.added"),
        (SortBy::Duration, "column.time"),
    ] {
        let on = cx.st.sort.0 == by;
        let way = match (on, cx.st.sort.1) {
            (false, _) => String::new(),
            (true, true) => t("phone.sort.up"),
            (true, false) => t("phone.sort.down"),
        };
        let it = Item {
            icon: None,
            label: &t(key),
            extra: &way,
            on,
            danger: false,
        };
        if item(ui, it) {
            if on {
                cx.st.sort.1 = !cx.st.sort.1;
                return Then::Stay;
            }
            cx.st.sort = (by, !matches!(by, SortBy::Plays | SortBy::Added));
            return Then::Close;
        }
    }
    Then::Stay
}
