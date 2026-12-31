//! Song details: everything known about one file.

use egui::{self, RichText, Sense, Ui};

use super::icons::{self, Icon};
use super::{
    fmt_ago, fmt_date, fmt_size, fmt_time, muted, palette, primary_button, secondary_button,
    strong, title, Cmd, UiState, View,
};
use crate::app::Core;
use crate::i18n::{t, tf, tn};
use crate::library::{LookupState, Track};
use crate::metadata::quality;

fn section(ui: &mut Ui, heading: &str, id: &str, rows: impl FnOnce(&mut Ui)) {
    ui.add_space(26.0);
    ui.label(strong(heading).size(palette(ui).heading_size - 2.0));
    ui.add_space(8.0);
    if super::is_phone(ui.ctx()) {
        ui.push_id(id, rows);
        return;
    }
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([28.0, 9.0])
        .min_col_width(170.0)
        .show(ui, rows);
}

/// One line of a section: the label, and what `value` draws next to it.
fn line(ui: &mut Ui, label: &str, value: impl FnOnce(&mut Ui)) {
    if super::is_phone(ui.ctx()) {
        // A grid cannot wrap long values to the width that is left.
        ui.horizontal_top(|ui| {
            let left = (ui.available_width() * 0.38).min(150.0);
            ui.allocate_ui_with_layout(
                egui::vec2(left, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(left);
                    ui.add(egui::Label::new(muted(ui, label)).wrap());
                },
            );
            ui.add_space(6.0);
            ui.vertical(value);
        });
        ui.add_space(3.0);
    } else {
        ui.label(muted(ui, label));
        value(ui);
        ui.end_row();
    }
}

fn row(ui: &mut Ui, label: &str, value: impl Into<RichText>) {
    let v: RichText = value.into();
    line(ui, label, |ui| {
        ui.add(egui::Label::new(v).wrap());
    });
}

/// A measured value. Same font as the other values: a code font among
/// them looked like a mistake.
fn mono(text: impl Into<String>) -> RichText {
    RichText::new(text)
}

fn channels_label(n: Option<u8>) -> String {
    match n {
        Some(1) => t("info.mono"),
        Some(2) => t("info.stereo"),
        Some(n) => tn("info.channels_n", n as u64),
        None => t("info.unknown"),
    }
}

fn origin_label(id: &str) -> String {
    crate::i18n::try_t(&format!("origin.{id}"))
        .unwrap_or_else(|| tf("origin.plugin", &[("name", &id)]))
}

pub fn show(ui: &mut Ui, core: &Core, st: &mut UiState, out: &mut Vec<Cmd>, id: i64) {
    if icons::button(ui, Icon::Back, 30.0, false, &t("nav.back")).clicked() {
        out.push(Cmd::Back);
    }
    let Some(tr) = core.lib.get(id) else {
        ui.label(muted(ui, t("info.gone")));
        return;
    };
    let tr: Track = tr.clone();
    egui::ScrollArea::vertical()
        .id_salt("info")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(900.0);
            body(ui, core, st, out, &tr);
            ui.add_space(30.0);
        });
}

fn body(ui: &mut Ui, core: &Core, st: &mut UiState, out: &mut Vec<Cmd>, tr: &Track) {
    let pal = palette(ui);
    ui.add_space(6.0);
    ui.horizontal_top(|ui| {
        super::cover(
            ui,
            &mut st.covers,
            tr.cover.as_deref(),
            &tr.display_album(),
            168.0,
            Sense::hover(),
        );
        ui.add_space(18.0);
        ui.vertical(|ui| {
            ui.add(egui::Label::new(title(tr.display_title())).wrap());
            let a = ui.add(
                egui::Label::new(
                    RichText::new(tr.display_artist())
                        .color(pal.accent)
                        .size(pal.heading_size - 3.0),
                )
                .sense(Sense::click()),
            );
            if a.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                out.push(Cmd::Navigate(View::Artist(
                    if tr.album_owner().is_empty() {
                        t("common.unknown_artist")
                    } else {
                        tr.album_owner().to_string()
                    },
                )));
            }
            if !tr.album.is_empty() {
                let al = ui.add(egui::Label::new(muted(ui, &tr.album)).sense(Sense::click()));
                if al.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    if let Some(k) = core.lib.album_key_of(tr) {
                        out.push(Cmd::Navigate(View::Album(k)));
                    }
                }
            }
            ui.add_space(14.0);
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, Icon::Play, &t("action.play")).clicked() {
                    out.push(Cmd::PlayIds {
                        ids: vec![tr.id],
                        start: 0,
                        name: tr.display_title(),
                    });
                }
                if secondary_button(ui, None, &t("menu.edit")).clicked() {
                    out.push(Cmd::OpenEdit(vec![tr.id]));
                }
                if core.settings.online_lookup {
                    let busy = core.lookups_running.contains(&tr.id);
                    let label = if busy {
                        t("info.looking_up")
                    } else {
                        t("menu.lookup")
                    };
                    let r = ui
                        .add_enabled_ui(!busy, |ui| secondary_button(ui, None, &label))
                        .inner;
                    if r.clicked() {
                        out.push(Cmd::Lookup(vec![tr.id]));
                    }
                }
                let busy = core.analysing.contains(&tr.id);
                let label = if busy {
                    t("info.checking")
                } else if tr.analysis.is_some() {
                    t("info.check_again")
                } else {
                    t("info.check")
                };
                let r = ui
                    .add_enabled_ui(!busy, |ui| secondary_button(ui, None, &label))
                    .inner;
                if r.on_hover_text(t("info.check_about")).clicked() {
                    out.push(Cmd::Analyse(tr.id));
                }
                if secondary_button(ui, None, &t("menu.show_file")).clicked() {
                    out.push(Cmd::ShowInFolder(tr.id));
                }
            });
        });
    });

    facts(ui, core, out, tr);
}

/// A link that wraps on a phone, where long ones would run off the screen.
fn link(ui: &mut Ui, text: &str) -> bool {
    if !super::is_phone(ui.ctx()) {
        return ui.link(text).clicked();
    }
    let text = RichText::new(text).color(palette(ui).accent);
    ui.add(egui::Label::new(text).wrap().sense(Sense::click()))
        .clicked()
}

/// Everything below the title: quality, audio, source, file, listening.
pub(crate) fn facts(ui: &mut Ui, core: &Core, out: &mut Vec<Cmd>, tr: &Track) {
    let pal = palette(ui);
    let tier = quality::tier(tr);
    ui.add_space(26.0);
    ui.label(strong(t("info.quality")).size(pal.heading_size - 2.0));
    ui.add_space(6.0);
    ui.label(strong(tier.label()).size(pal.body_size + 2.0).color(
        if tier >= quality::Tier::Lossless {
            pal.accent
        } else {
            pal.text
        },
    ));
    ui.add(egui::Label::new(muted(ui, tier.about())).wrap());
    let flags = quality::flags(tr);
    if !flags.is_empty() {
        ui.add_space(6.0);
        for f in flags {
            ui.horizontal(|ui| {
                ui.label(RichText::new("!").color(pal.danger).strong());
                ui.add(egui::Label::new(t(&format!("quality.flag.{f}"))).wrap());
            });
        }
    } else if tr.analysis.is_some() {
        ui.add_space(4.0);
        ui.label(muted(ui, t("quality.no_flags")));
    }

    section(ui, &t("info.audio"), "info-audio", |ui| {
        row(
            ui,
            &t("info.codec"),
            if tr.codec.is_empty() {
                t("info.unknown")
            } else {
                tr.codec.clone()
            },
        );
        row(
            ui,
            &t("info.container"),
            format!("{}  (.{})", tr.container, tr.extension()),
        );
        row(
            ui,
            &t("info.compression"),
            if tr.lossless {
                t("info.lossless")
            } else {
                t("info.lossy")
            },
        );
        if let Some(b) = tr.bitrate_kbps {
            let mut v = format!("{b} kbps");
            if !tr.lossless {
                if let Some(eq) = quality::mp3_equivalent_kbps(tr) {
                    if (eq - b as f32).abs() > 1.0 {
                        v.push_str(&format!(
                            "   ({})",
                            tf("info.mp3_equiv", &[("kbps", &(eq.round() as u32))])
                        ));
                    }
                }
            }
            row(ui, &t("info.bitrate"), mono(v));
        }
        if let Some(r) = tr.sample_rate {
            row(
                ui,
                &t("info.sample_rate"),
                mono(format!("{:.1} kHz", r as f32 / 1000.0).replace(".0 ", " ")),
            );
        }
        if let Some(b) = tr.bit_depth {
            row(ui, &t("info.bit_depth"), mono(format!("{b}-bit")));
        }
        row(ui, &t("info.channels"), channels_label(tr.channels));
        row(ui, &t("info.duration"), mono(fmt_time(tr.duration_ms)));
        if let Some(g) = tr.replaygain_db {
            row(ui, &t("info.replaygain"), mono(format!("{g:+.2} dB")));
        }
    });

    section(ui, &t("info.check_title"), "info-check", |ui| {
        match &tr.analysis {
            None => {
                ui.label(muted(ui, t("info.not_checked")));
                ui.end_row();
            }
            Some(a) => {
                let khz = a.cutoff_hz / 1000.0;
                let meaning = t(&format!(
                    "quality.cutoff.{}",
                    quality::cutoff_meaning(a.cutoff_hz)
                ));
                row(
                    ui,
                    &t("info.cutoff"),
                    RichText::new(format!("{khz:.1} kHz   {meaning}")),
                );
                row(
                    ui,
                    &t("info.peak"),
                    mono(format!("{:.1} dBFS", a.peak_dbfs)),
                );
                row(ui, &t("info.rms"), mono(format!("{:.1} dBFS", a.rms_dbfs)));
                row(ui, &t("info.crest"), mono(format!("{:.1} dB", a.crest_db)));
                row(ui, &t("info.clipped"), mono(a.clipped.to_string()));
                row(ui, &t("info.checked"), fmt_ago(a.analysed_at));
            }
        }
    });

    section(ui, &t("info.source"), "info-source", |ui| {
        let kind = if tr.source_kind.is_empty() {
            t("source.kind.unknown")
        } else {
            crate::i18n::try_t(&format!("source.kind.{}", tr.source_kind))
                .unwrap_or_else(|| tr.source_kind.clone())
        };
        row(ui, &t("info.came_from"), kind);
        if !tr.source_url.is_empty() {
            line(ui, &t("info.link"), |ui| {
                if link(ui, &tr.source_url) {
                    out.push(Cmd::OpenUrl(tr.source_url.clone()));
                }
            });
        }
        if !tr.source_uploader.is_empty() {
            row(ui, &t("info.uploader"), tr.source_uploader.clone());
        }
        if !tr.musicbrainz_id.is_empty() {
            let url = format!("https://musicbrainz.org/recording/{}", tr.musicbrainz_id);
            line(ui, &t("info.musicbrainz"), |ui| {
                if link(ui, &tr.musicbrainz_id) {
                    out.push(Cmd::OpenUrl(url));
                }
            });
        }
        let lookup = match tr.lookup {
            LookupState::NotTried => t("lookup.state.not_tried"),
            LookupState::Found => t("lookup.state.found"),
            LookupState::NothingFound => t("lookup.state.nothing"),
            LookupState::Failed => t("lookup.state.failed"),
        };
        row(ui, &t("info.lookup"), lookup);
    });

    section(ui, &t("info.details"), "info-details", |ui| {
        let fields = [
            ("title", t("field.title")),
            ("artist", t("field.artist")),
            ("album", t("field.album")),
            ("album_artist", t("field.album_artist")),
            ("genre", t("field.genre")),
            ("year", t("field.year")),
            ("track_no", t("field.track_no")),
            ("disc_no", t("field.disc_no")),
        ];
        for (f, label) in fields {
            let v = tr.get_field(f);
            if v.is_empty() {
                continue;
            }
            let from = tr.origins.get(f).map(|o| origin_label(o));
            line(ui, &label, |ui| {
                let cell = |ui: &mut Ui| {
                    ui.add(egui::Label::new(&v).truncate());
                    if let Some(o) = &from {
                        ui.label(muted(ui, o).text_style(egui::TextStyle::Small));
                    }
                };
                if super::is_phone(ui.ctx()) {
                    cell(ui);
                } else {
                    ui.horizontal(cell);
                }
            });
        }
        if let Some(o) = tr.origins.get("cover") {
            row(ui, &t("field.cover"), muted(ui, origin_label(o)));
        }
        if !tr.comment.is_empty() {
            row(
                ui,
                &t("field.comment"),
                tr.comment.chars().take(300).collect::<String>(),
            );
        }
    });

    section(ui, &t("info.file"), "info-file", |ui| {
        line(ui, &t("info.location"), |ui| {
            ui.add(
                egui::Label::new(tr.path.display().to_string())
                    .wrap()
                    .selectable(true),
            );
        });
        row(ui, &t("info.size"), mono(fmt_size(tr.file_size)));
        if tr.modified > 0 {
            row(ui, &t("info.modified"), fmt_date(tr.modified));
        }
        row(
            ui,
            &t("info.tags"),
            if tr.tag_formats.is_empty() {
                t("info.no_tags")
            } else {
                tr.tag_formats.clone()
            },
        );
        let note = match tr.origins.get("added_at").map(String::as_str) {
            Some(crate::library::track::origin::TAGS) => t("info.added_tag"),
            Some("file") => t("info.added_created"),
            _ => t("info.added_import"),
        };
        line(ui, &t("info.added"), |ui| {
            let r = ui.add(egui::Label::new(fmt_date(tr.added_at)).wrap());
            if super::is_phone(ui.ctx()) {
                // Nothing to hover with on a phone.
                ui.add(egui::Label::new(muted(ui, note).text_style(egui::TextStyle::Small)).wrap());
            } else {
                r.on_hover_text(note);
            }
        });
    });

    section(ui, &t("info.listening"), "info-listening", |ui| {
        row(ui, &t("info.plays"), mono(tr.play_count.to_string()));
        row(ui, &t("info.skips"), mono(tr.skip_count.to_string()));
        row(
            ui,
            &t("info.last_played"),
            tr.last_played
                .map(fmt_ago)
                .unwrap_or_else(|| t("info.never")),
        );
        row(ui, &t("info.time_listened"), super::fmt_total(tr.listen_ms));
        row(
            ui,
            &t("info.liked"),
            if tr.liked {
                t("common.yes")
            } else {
                t("common.no")
            },
        );
    });

    let history = core.lib.db.play_history(tr.id, 8);
    if !history.is_empty() {
        ui.add_space(18.0);
        ui.label(muted(ui, t("info.recent_plays")));
        for (at, ms) in history {
            ui.label(format!("{}   {}", fmt_date(at), fmt_time(ms)));
        }
    }
}
