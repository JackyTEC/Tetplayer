//! A file browser. The phone's own pickers hand out copies of files or
//! handles that other programs cannot open, and Tetplayer reads music where
//! it is, so it needs real paths.

use egui::{vec2, Id, Rect, Ui};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::widgets::{self, icon_button, Hit, Lead, Tile, TAP, TILE_H};
use super::Cx;
use crate::i18n::{t, tn};
use crate::ui::icons::{self, Icon};
use crate::ui::{fmt_size, muted, palette, Cmd};

struct Entry {
    name: String,
    path: PathBuf,
    dir: bool,
    size: u64,
}

pub struct Browser {
    kind: &'static str,
    roots: Vec<(String, PathBuf)>,
    /// None shows the places to start from.
    dir: Option<PathBuf>,
    entries: Vec<Entry>,
    error: Option<String>,
    picked: BTreeSet<PathBuf>,
}

impl Browser {
    pub fn new(kind: &'static str, start: Option<&Path>) -> Self {
        let mut b = Self {
            kind,
            roots: crate::platform::storage_roots(),
            dir: None,
            entries: Vec::new(),
            error: None,
            picked: BTreeSet::new(),
        };
        // Start where files were last chosen, if you can still get back to
        // the list of places from there.
        let start = start.filter(|p| p.is_dir() && b.roots.iter().any(|(_, r)| p.starts_with(r)));
        if let (Some(p), "files") = (start, kind) {
            b.open(p.to_path_buf());
        }
        b
    }

    fn open(&mut self, dir: PathBuf) {
        self.entries.clear();
        self.error = None;
        match std::fs::read_dir(&dir) {
            Ok(rd) => {
                for e in rd.flatten() {
                    let path = e.path();
                    let name = e.file_name().to_string_lossy().into_owned();
                    if name.starts_with('.') {
                        continue;
                    }
                    // Follow links, as the importer does.
                    let Ok(meta) = std::fs::metadata(&path) else {
                        continue;
                    };
                    if !meta.is_dir() && !self.shows(&path) {
                        continue;
                    }
                    self.entries.push(Entry {
                        name,
                        path,
                        dir: meta.is_dir(),
                        size: meta.len(),
                    });
                }
                self.entries
                    .sort_by_key(|e| (!e.dir, e.name.to_lowercase()));
            }
            Err(e) => self.error = Some(e.to_string()),
        }
        self.dir = Some(dir);
    }

    /// Which files to list: music when choosing music, and none when
    /// choosing a folder to save in.
    fn shows(&self, path: &Path) -> bool {
        match self.kind {
            "files" | "folder" => path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| {
                    let e = e.to_ascii_lowercase();
                    crate::metadata::AUDIO_EXTENSIONS.contains(&e.as_str())
                }),
            "ytdlp" => true,
            _ => false,
        }
    }

    /// One folder up. False at the places to start from.
    pub fn up(&mut self) -> bool {
        let Some(dir) = self.dir.take() else {
            return false;
        };
        if self.roots.iter().any(|(_, r)| *r == dir) {
            self.entries.clear();
            self.error = None;
        } else if let Some(p) = dir.parent() {
            self.open(p.to_path_buf());
        }
        true
    }

    fn whole_folder(&self) -> bool {
        matches!(self.kind, "folder" | "dlfolder")
    }
}

pub fn page(ui: &mut Ui, cx: &mut Cx) {
    let Some(mut b) = cx.p.browse.take() else {
        return;
    };
    let heading = match b.kind {
        "files" => t("import.files"),
        "folder" => t("import.folder"),
        "dlfolder" => t("download.save_to"),
        _ => t("download.choose_ytdlp"),
    };
    let mut close = false;
    let lead = if b.dir.is_some() {
        Lead::Back
    } else {
        Lead::Close
    };
    let mut done: Option<Vec<PathBuf>> = None;
    let all: Vec<PathBuf> = b
        .entries
        .iter()
        .filter(|e| !e.dir && b.kind == "files")
        .map(|e| e.path.clone())
        .collect();
    let back = widgets::app_bar(ui, cx, lead, &heading, |ui| {
        close = b.dir.is_some()
            && icon_button(ui, Icon::Close, false, &t("common.close")).clicked();
        if !all.is_empty()
            && icon_button(ui, Icon::Check, false, &t("phone.text.select_all")).clicked()
        {
            if all.iter().all(|p| b.picked.contains(p)) {
                for p in &all {
                    b.picked.remove(p);
                }
            } else {
                b.picked.extend(all.iter().cloned());
            }
        }
    });
    if back && !b.up() {
        close = true;
    }

    // The button to finish with stays at the bottom.
    let button = if b.whole_folder() && b.dir.is_some() {
        Some(if b.kind == "folder" {
            t("phone.browse.use_import")
        } else {
            t("phone.browse.use_save")
        })
    } else if !b.picked.is_empty() {
        Some(tn("phone.browse.import", b.picked.len() as u64))
    } else {
        None
    };
    if let Some(label) = button {
        egui::TopBottomPanel::bottom("browse-done")
            .exact_height(TAP + 24.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(palette(ui).background))
            .show_inside(ui, |ui| {
                ui.add_space(12.0);
                widgets::pad(ui, |ui| {
                    if widgets::button(ui, None, &label, true) {
                        done = Some(if b.whole_folder() {
                            b.dir.iter().cloned().collect()
                        } else {
                            b.picked.iter().cloned().collect()
                        });
                    }
                });
            });
    }

    let mut open = None;
    match b.dir.clone() {
        None => widgets::scroll(ui, "browse-roots", |ui| {
            widgets::pad(ui, super::library::access_card);
            for (label, path) in &b.roots {
                if widgets::nav_row(ui, Some(Icon::Folder), label, "", true).clicked() {
                    open = Some(path.clone());
                }
            }
        }),
        Some(dir) => widgets::scroll(ui, ("browse", &dir), |ui| {
            widgets::pad(ui, |ui| {
                ui.add_space(6.0);
                let path = dir.display().to_string();
                ui.add(egui::Label::new(muted(ui, path)).wrap());
            });
            if let Some(e) = &b.error {
                widgets::pad(ui, |ui| {
                    super::library::access_card(ui);
                    let text = egui::RichText::new(e).color(palette(ui).danger);
                    ui.add(egui::Label::new(text).wrap());
                });
                return;
            }
            if b.kind == "dlfolder" && dir.file_name().is_none_or(|n| n != "Tetplayer") {
                let label = t("phone.browse.new_folder");
                if widgets::nav_row(ui, Some(Icon::Plus), &label, "", false).clicked() {
                    let new = dir.join("Tetplayer");
                    match std::fs::create_dir_all(&new) {
                        Ok(()) => open = Some(new),
                        Err(e) => cx.st.toast(e.to_string()),
                    }
                }
            }
            if b.entries.is_empty() {
                return widgets::empty(ui, &t("phone.browse.empty"));
            }
            let entries = &b.entries;
            let mut toggle = None;
            widgets::rows(ui, entries.len(), TILE_H, |ui, i, rect| {
                let e = &entries[i];
                let size = fmt_size(e.size);
                let tile = Tile {
                    title: &e.name,
                    sub: if e.dir { "" } else { &size },
                    cover: None,
                    icon: if e.dir { Icon::Folder } else { Icon::Song },
                    round: false,
                    more: false,
                };
                let hit = widgets::tile(ui, cx, rect, Id::new(("file", i)), tile);
                if b.picked.contains(&e.path) {
                    let r = Rect::from_center_size(
                        rect.right_center() - vec2(26.0, 0.0),
                        vec2(22.0, 22.0),
                    );
                    ui.painter()
                        .circle_filled(r.center(), 13.0, palette(ui).accent);
                    icons::paint(
                        ui.painter(),
                        r.shrink(3.0),
                        Icon::Check,
                        palette(ui).accent_text,
                    );
                }
                if hit == Hit::Tap {
                    if e.dir {
                        open = Some(e.path.clone());
                    } else {
                        toggle = Some(e.path.clone());
                    }
                }
            });
            if let Some(p) = toggle {
                match b.kind {
                    "files" => {
                        if !b.picked.remove(&p) {
                            b.picked.insert(p);
                        }
                    }
                    "ytdlp" => done = Some(vec![p]),
                    // Files in a folder to import are there to look at.
                    _ => {}
                }
            }
            ui.add_space(12.0);
        }),
    }
    if let Some(dir) = open {
        b.open(dir);
    }
    if let Some(paths) = done {
        cx.out.push(Cmd::Picked(b.kind, paths));
    } else if !close {
        cx.p.browse = Some(b);
    }
}
