use eframe::egui::{self, vec2, CornerRadius, Sense, Ui};

use super::icons::{self, Icon};
use super::{dialogs, palette, Cmd, Dialog, UiState, View};
use crate::app::Core;
use crate::i18n::{t, tn};

fn nav_item(ui: &mut Ui, icon: Icon, label: &str, selected: bool) -> egui::Response {
    let pal = palette(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    if selected || resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(pal.radius),
            if selected { pal.selection } else { pal.surface },
        );
    }
    let icon_rect =
        egui::Rect::from_center_size(rect.left_center() + vec2(18.0, 0.0), vec2(16.0, 16.0));
    icons::paint(
        ui.painter(),
        icon_rect,
        icon,
        if selected { pal.accent } else { pal.text_muted },
    );
    let font = egui::TextStyle::Body.resolve(ui.style());
    let mut job = egui::text::LayoutJob::simple_singleline(label.to_string(), font, pal.text);
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 44.0);
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        rect.left_center() + vec2(36.0, -galley.size().y / 2.0),
        galley,
        pal.text,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn section(ui: &mut Ui, label: &str) {
    ui.add_space(14.0);
    ui.label(
        egui::RichText::new(label)
            .color(palette(ui).text_muted)
            .text_style(egui::TextStyle::Small),
    );
    ui.add_space(2.0);
}

pub fn show(ui: &mut Ui, core: &Core, st: &mut UiState, out: &mut Vec<Cmd>) {
    let pal = palette(ui);

    // Search
    let search_id = egui::Id::new("search");
    egui::Frame::new()
        .fill(pal.surface)
        .corner_radius(CornerRadius::same(pal.radius))
        .inner_margin(egui::Margin {
            left: 10,
            right: 10,
            top: 6,
            bottom: 6,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(16.0, 24.0), Sense::hover());
                icons::paint(
                    ui.painter(),
                    egui::Rect::from_center_size(r.center(), vec2(15.0, 15.0)),
                    Icon::Search,
                    pal.text_muted,
                );
                let edit = egui::TextEdit::singleline(&mut st.search)
                    .id(search_id)
                    .hint_text(super::placeholder(ui, t("sidebar.search")))
                    .frame(false)
                    .desired_width(f32::INFINITY);
                let resp = ui.add(edit);
                if st.focus_search {
                    resp.request_focus();
                    st.focus_search = false;
                }
                if resp.changed() {
                    if st.search.trim().is_empty() {
                        if st.view == View::Search {
                            out.push(Cmd::Back);
                        }
                    } else if st.view != View::Search {
                        out.push(Cmd::Navigate(View::Search));
                    }
                }
                if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    st.search.clear();
                    if st.view == View::Search {
                        out.push(Cmd::Back);
                    }
                }
            });
        });

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .max_height(ui.available_height() - 96.0)
        .show(ui, |ui| {
            section(ui, &t("sidebar.library"));
            let items = [
                (View::Recent, Icon::Recent, t("sidebar.recent")),
                (View::Artists, Icon::Artist, t("sidebar.artists")),
                (View::Albums, Icon::Album, t("sidebar.albums")),
                (View::Songs, Icon::Song, t("sidebar.songs")),
                (View::Liked, Icon::HeartFilled, t("sidebar.liked")),
                (View::MostPlayed, Icon::Chart, t("sidebar.most_played")),
            ];
            for (view, icon, label) in items {
                let selected = st.view == view
                    || matches!(
                        (&st.view, &view),
                        (View::Album(_), View::Albums)
                            | (View::Artist(_), View::Artists)
                            | (View::NoAlbum, View::Albums)
                    );
                if nav_item(ui, icon, &label, selected).clicked() {
                    out.push(Cmd::Navigate(view));
                }
            }

            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(t("sidebar.playlists"))
                        .color(pal.text_muted)
                        .text_style(egui::TextStyle::Small),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icons::button(ui, Icon::Plus, 24.0, false, &t("sidebar.new_playlist"))
                        .clicked()
                    {
                        st.dialog =
                            Some(Dialog::Name(dialogs::NameDialog::new_playlist(Vec::new())));
                    }
                });
            });
            if core.lib.playlists.is_empty() {
                ui.label(egui::RichText::new(t("sidebar.no_playlists")).color(pal.text_muted));
            }
            for p in &core.lib.playlists {
                let resp = nav_item(ui, Icon::Playlist, &p.name, st.view == View::Playlist(p.id));
                if resp.clicked() {
                    out.push(Cmd::Navigate(View::Playlist(p.id)));
                }
                resp.context_menu(|ui| {
                    super::menu_style(ui);
                    ui.set_min_width(180.0);
                    if ui.button(t("playlist.rename")).clicked() {
                        st.dialog = Some(Dialog::Name(dialogs::NameDialog::rename_playlist(
                            p.id, &p.name,
                        )));
                        ui.close_menu();
                    }
                    if ui
                        .button(egui::RichText::new(t("playlist.delete")).color(pal.danger))
                        .clicked()
                    {
                        st.dialog = Some(Dialog::Confirm {
                            text: t("confirm.delete_playlist").replace("{name}", &p.name),
                            ok_label: t("playlist.delete"),
                            cmd: Cmd::DeletePlaylist(p.id),
                        });
                        ui.close_menu();
                    }
                });
            }

            let commands = core.plugin_commands.clone();
            if !commands.is_empty() {
                section(ui, &t("sidebar.plugins"));
                for (i, _plugin, label) in commands {
                    if nav_item(ui, Icon::More, &label, false).clicked() {
                        out.push(Cmd::RunPluginCommand(i));
                    }
                }
            }
        });

    // Bottom: activity, import, settings.
    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
        if nav_item(
            ui,
            Icon::Settings,
            &t("sidebar.settings"),
            st.view == View::Settings,
        )
        .clicked()
        {
            out.push(Cmd::Navigate(View::Settings));
        }
        let resp = nav_item(ui, Icon::Plus, &t("sidebar.import"), false);
        let popup_id = egui::Id::new("import-menu");
        if resp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup_id));
        }
        egui::popup_above_or_below_widget(
            ui,
            popup_id,
            &resp,
            egui::AboveOrBelow::Above,
            egui::PopupCloseBehavior::CloseOnClick,
            |ui| {
                ui.set_min_width(180.0);
                if ui.button(t("import.files")).clicked() {
                    out.push(Cmd::ImportFiles);
                }
                if ui.button(t("import.folder")).clicked() {
                    out.push(Cmd::ImportFolder);
                }
                if ui.button(t("download.menu")).clicked() {
                    out.push(Cmd::OpenDownload(String::new()));
                }
            },
        );
        for line in &core.plugin_status {
            ui.add_space(4.0);
            ui.add(egui::Label::new(egui::RichText::new(line).color(pal.text_muted)).truncate())
                .on_hover_text(line);
        }
        if let Some((done, total)) = core.import_progress {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(if total == 0 {
                        t("import.scanning")
                    } else {
                        format!("{} {done} / {total}", t("import.importing"))
                    })
                    .color(pal.text_muted),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icons::button(ui, Icon::Close, 22.0, false, &t("import.cancel")).clicked() {
                        out.push(Cmd::CancelImport);
                    }
                });
            });
            let frac = if total > 0 {
                done as f32 / total as f32
            } else {
                0.0
            };
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), Sense::hover());
            ui.painter()
                .rect_filled(r, CornerRadius::same(1), pal.border);
            ui.painter().rect_filled(
                egui::Rect::from_min_size(r.min, vec2(r.width() * frac, r.height())),
                CornerRadius::same(1),
                pal.accent,
            );
        }
        if let crate::ytdlp::State::Downloading {
            progress,
            converting,
            retrying,
            ..
        } = &core.download
        {
            let text = if *retrying && *progress == 0.0 {
                t("download.retrying_short")
            } else if *converting {
                t("download.converting")
            } else {
                format!("{} {:.0}%", t("download.downloading"), progress * 100.0)
            };
            let r = ui.add(
                egui::Label::new(egui::RichText::new(text).color(pal.accent)).sense(Sense::click()),
            );
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                out.push(Cmd::OpenDownload(String::new()));
            }
        }
        if core.lookups_pending > 0 {
            ui.label(
                egui::RichText::new(tn("lookup.pending", core.lookups_pending as u64))
                    .color(pal.text_muted),
            );
        }
    });
}
