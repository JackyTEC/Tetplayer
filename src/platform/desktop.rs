//! Windows and Linux.

use crate::i18n::t;
use std::path::{Path, PathBuf};

/// The user's music folder.
pub fn music_dir() -> Option<PathBuf> {
    directories::UserDirs::new().and_then(|u| u.audio_dir().map(Path::to_path_buf))
}

/// Shows the system's file dialog and waits for the answer. `kind` is
/// "files", "folder", "dlfolder", "ytdlp", "cover" or "dlcover".
pub fn pick(kind: &str, start: Option<&Path>) -> Option<Vec<PathBuf>> {
    let mut dlg = rfd::FileDialog::new();
    if let Some(dir) = start {
        dlg = dlg.set_directory(dir);
    }
    let one = |p: PathBuf| vec![p];
    match kind {
        "files" => dlg
            .add_filter(t("import.filter_audio"), crate::metadata::AUDIO_EXTENSIONS)
            .pick_files(),
        "folder" | "dlfolder" => dlg.pick_folder().map(one),
        "ytdlp" => dlg.pick_file().map(one),
        _ => dlg
            .add_filter(t("import.filter_images"), &["jpg", "jpeg", "png", "webp"])
            .pick_file()
            .map(one),
    }
}

/// Opens a file, folder or URL with the system's default handler.
pub fn open_external(target: &str) {
    #[cfg(windows)]
    let r = std::process::Command::new("explorer").arg(target).spawn();
    #[cfg(target_os = "linux")]
    let r = std::process::Command::new("xdg-open").arg(target).spawn();
    #[cfg(not(any(windows, target_os = "linux")))]
    let r = std::process::Command::new("open").arg(target).spawn();
    if let Err(e) = r {
        log::warn!("Could not open {target}: {e}");
    }
}

/// Opens a web page in the default browser.
pub fn open_url(url: &str) {
    let url = url.trim();
    let url = if url.contains("://") {
        url.to_string()
    } else {
        format!("https://{url}")
    };
    // Explorer mishandles some web links (those with `&`, for one), so go
    // through the URL handler Windows itself uses for links.
    #[cfg(windows)]
    let r = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", &url])
        .spawn();
    #[cfg(target_os = "linux")]
    let r = std::process::Command::new("xdg-open").arg(&url).spawn();
    #[cfg(not(any(windows, target_os = "linux")))]
    let r = std::process::Command::new("open").arg(&url).spawn();
    if let Err(e) = r {
        log::warn!("Could not open {url}: {e}");
    }
}

pub fn show_in_folder(path: &std::path::Path) {
    if !path.exists() {
        // The file was moved or deleted; open the folder it was in, if any.
        if let Some(dir) = path.parent().filter(|d| d.is_dir()) {
            open_external(&dir.to_string_lossy());
        }
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Explorer's /select needs backslashes; with forward slashes it
        // silently opens Documents instead.
        let shown = path.display().to_string().replace('/', "\\");
        let _ = std::process::Command::new("explorer")
            .raw_arg(format!("/select,\"{shown}\""))
            .spawn();
    }
    #[cfg(not(windows))]
    {
        // Ask the file manager to highlight the file; fall back to opening the folder.
        let uri = format!("file://{}", path.display());
        let ok = std::process::Command::new("dbus-send")
            .args([
                "--session",
                "--dest=org.freedesktop.FileManager1",
                "--type=method_call",
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1.ShowItems",
                &format!("array:string:{uri}"),
                "string:",
            ])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            if let Some(dir) = path.parent() {
                open_external(&dir.to_string_lossy());
            }
        }
    }
}

// What only the phone layout asks for. Here for `--phone`, which opens that
// layout on a desktop.

/// Places to start browsing for files: (name, folder).
pub fn storage_roots() -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    if let Some(u) = directories::UserDirs::new() {
        if let Some(m) = u.audio_dir() {
            out.push((t("phone.browse.music"), m.to_path_buf()));
        }
        if let Some(d) = u.download_dir() {
            out.push((t("phone.browse.downloads"), d.to_path_buf()));
        }
        out.push((t("phone.browse.storage"), u.home_dir().to_path_buf()));
    }
    out
}

/// Whether music files can be read.
pub fn has_storage_access() -> bool {
    true
}

/// Asks for access to the phone's files.
pub fn request_storage_access() {}

/// A short vibration, as a long press gives.
pub fn haptic() {}

/// Leaves the app without ending it, as going back from the first page does.
pub fn leave_app(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
}

/// Ends the app and starts it again.
pub fn restart() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe)
            .args(std::env::args_os().skip(1))
            .spawn();
    }
    std::process::exit(0);
}
