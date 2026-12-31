//! Android's version of `platform/desktop.rs`.

use crossbeam_channel::Sender;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use super::{jni, setup};
use crate::i18n::t;

static STORAGE: AtomicBool = AtomicBool::new(false);
static PICKING: Mutex<Option<Sender<Option<PathBuf>>>> = Mutex::new(None);

pub fn set_storage_access(on: bool) {
    STORAGE.store(on, Ordering::Relaxed);
}

/// Whether music files can be read.
pub fn has_storage_access() -> bool {
    STORAGE.load(Ordering::Relaxed)
}

/// Asks for access to the phone's files.
pub fn request_storage_access() {
    jni::ask_storage();
}

pub fn music_dir() -> Option<PathBuf> {
    Some(setup::places().storage.join("Music"))
}

/// Documents/Tetplayer, for people's own themes, languages and plugins.
pub fn user_dir() -> Option<PathBuf> {
    has_storage_access().then(|| setup::places().storage.join("Documents/Tetplayer"))
}

/// Shows the phone's picture picker and waits for the answer. Everything
/// else is chosen in the app's own file browser.
pub fn pick(kind: &str, _start: Option<&Path>) -> Option<Vec<PathBuf>> {
    if !matches!(kind, "cover" | "dlcover") {
        return None;
    }
    let (tx, rx) = crossbeam_channel::bounded(1);
    // Asking again replaces a question that was never answered.
    *PICKING.lock().unwrap() = Some(tx);
    jni::pick_image();
    rx.recv().ok().flatten().map(|p| vec![p])
}

/// The answer from the picker.
pub fn picked(path: Option<PathBuf>) {
    if let Some(tx) = PICKING.lock().unwrap().take() {
        let _ = tx.send(path);
    }
}

/// Opens a file, folder or link in whatever app handles it.
pub fn open_external(target: &str) {
    if target.contains("://") {
        open_url(target);
        return;
    }
    let path = Path::new(target);
    if user_dir().is_some_and(|d| d == path) {
        // First time here: make the places people can put things in.
        for d in ["themes", "locales", "plugins"] {
            let _ = std::fs::create_dir_all(path.join(d));
        }
    }
    let opened = if path.is_dir() {
        jni::open_folder(target)
    } else {
        jni::open_file(target)
    };
    if !opened {
        log::warn!("Nothing opens {target}");
    }
}

pub fn open_url(url: &str) {
    let url = url.trim();
    if url.contains("://") {
        jni::open_url(url);
    } else {
        jni::open_url(&format!("https://{url}"));
    }
}

/// Android's file apps cannot point at one file, so this opens its folder.
pub fn show_in_folder(path: &Path) {
    if let Some(dir) = path.parent().filter(|d| d.is_dir()) {
        open_external(&dir.to_string_lossy());
    }
}

/// Places to start browsing for files: (name, folder).
pub fn storage_roots() -> Vec<(String, PathBuf)> {
    let base = &setup::places().storage;
    let mut out = Vec::new();
    for (name, dir) in [
        ("phone.browse.music", base.join("Music")),
        ("phone.browse.downloads", base.join("Download")),
        ("phone.browse.storage", base.clone()),
    ] {
        if dir.is_dir() {
            out.push((t(name), dir));
        }
    }
    for card in jni::cards() {
        let label = card
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        out.push((format!("{} {label}", t("phone.browse.card")), card));
    }
    out
}

/// A short vibration, as a long press gives.
pub fn haptic() {
    jni::haptic();
}

/// Leaves the app without ending it, as going back from the first page does.
pub fn leave_app(_ctx: &egui::Context) {
    jni::leave();
}

/// Ends the app and starts it again.
pub fn restart() {
    jni::restart();
}
