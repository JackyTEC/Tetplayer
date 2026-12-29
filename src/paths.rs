//! Where things live on disk.
//!
//! User data (library database, settings, cover cache) goes in the OS data
//! folder. Editable resources (locales, themes, plugins) are looked up next to
//! the executable first, then in the working directory, then in the data
//! folder, so a portable install, `cargo run` from the repo, and a system
//! install all work without configuration.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

/// `%APPDATA%\Tetplayer` on Windows, `~/.local/share/tetplayer` on Linux,
/// `~/Library/Application Support/Tetplayer` on macOS.
/// Set `TETPLAYER_DATA` to override (handy for testing or portable installs).
pub fn data_dir() -> &'static Path {
    DATA_DIR.get_or_init(|| {
        let dir = if let Ok(custom) = std::env::var("TETPLAYER_DATA") {
            PathBuf::from(custom)
        } else if let Some(p) = directories::ProjectDirs::from("", "", "Tetplayer") {
            let dir = p.data_dir().to_path_buf();
            migrate_old_name(&dir);
            dir
        } else {
            PathBuf::from(".tetplayer")
        };
        let _ = std::fs::create_dir_all(&dir);
        dir
    })
}

/// The app used to be called Slopplayer. If its data folder exists and the
/// new one does not, move it over so the library, settings and covers carry
/// on.
fn migrate_old_name(new: &Path) {
    if new.exists() {
        return;
    }
    let Some(old) =
        directories::ProjectDirs::from("", "", "Slopplayer").map(|p| p.data_dir().to_path_buf())
    else {
        return;
    };
    if !old.is_dir() {
        return;
    }
    if let Some(parent) = new.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match std::fs::rename(&old, new) {
        Ok(()) => log::info!("Moved data from {} to {}", old.display(), new.display()),
        Err(e) => log::warn!("Could not move old data folder {}: {e}", old.display()),
    }
}

pub fn covers_dir() -> PathBuf {
    let d = data_dir().join("covers");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn database_path() -> PathBuf {
    data_dir().join("library.sqlite")
}

pub fn settings_path() -> PathBuf {
    data_dir().join("settings.toml")
}

/// The `Contents` folder of the .app bundle that `exe` runs from, if any.
pub fn bundle_contents(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let app = contents.parent()?;
    (macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && app.extension().is_some_and(|e| e == "app"))
    .then(|| contents.to_path_buf())
}

/// Every directory that may contain a resource folder such as `locales`,
/// in priority order. Later entries are only used if earlier ones lack the
/// requested file.
pub fn resource_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    // Changing files inside a signed .app breaks its signature, and an update
    // replaces them. So on macOS your own copies live in the data folder and
    // win over the ones in the app.
    if cfg!(target_os = "macos") {
        roots.push(data_dir().to_path_buf());
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(contents) = bundle_contents(&exe) {
            roots.push(contents.join("Resources"));
        }
        if let Some(dir) = exe.parent() {
            roots.push(dir.to_path_buf());
            // target/debug/tetplayer -> repo root during development.
            if let Some(repo) = dir.parent().and_then(|p| p.parent()) {
                if repo.join("Cargo.toml").exists() {
                    roots.push(repo.to_path_buf());
                }
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }
    if !cfg!(target_os = "macos") {
        roots.push(data_dir().to_path_buf());
    }
    #[cfg(target_os = "linux")]
    {
        roots.push(PathBuf::from("/usr/share/tetplayer"));
        roots.push(PathBuf::from("/usr/local/share/tetplayer"));
    }
    roots.dedup();
    roots
}

/// All existing directories named `name` across the resource roots.
pub fn resource_dirs(name: &str) -> Vec<PathBuf> {
    resource_roots()
        .into_iter()
        .map(|r| r.join(name))
        .filter(|p| p.is_dir())
        .collect()
}

/// Folder where plugins can keep their own files.
pub fn plugin_data_dir(plugin_id: &str) -> PathBuf {
    let d = data_dir().join("plugin-data").join(plugin_id);
    let _ = std::fs::create_dir_all(&d);
    d
}

/// True when two paths name the same folder. Windows and macOS paths ignore
/// case, and Windows accepts either slash.
pub fn same_dir(a: &std::path::Path, b: &std::path::Path) -> bool {
    let norm = |p: &std::path::Path| {
        let mut s = p.to_string_lossy().to_string();
        if !cfg!(target_os = "macos") {
            s = s.replace('\\', "/");
        }
        let s = s.trim_end_matches('/').to_string();
        if cfg!(any(windows, target_os = "macos")) {
            s.to_lowercase()
        } else {
            s
        }
    };
    norm(a) == norm(b)
}

/// `path`, or `name (2).ext`, `name (3).ext`... if that is taken.
pub fn free_path(path: &std::path::Path) -> std::path::PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (2..)
        .map(|n| path.with_file_name(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .unwrap_or_else(|| path.to_path_buf())
}

/// True when `path` is inside the folder `dir`, at any depth.
pub fn is_inside(path: &std::path::Path, dir: &std::path::Path) -> bool {
    path.ancestors().skip(1).any(|a| same_dir(a, dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_app_bundle() {
        assert_eq!(
            bundle_contents(Path::new(
                "/Applications/Tetplayer.app/Contents/MacOS/tetplayer"
            )),
            Some(PathBuf::from("/Applications/Tetplayer.app/Contents"))
        );
        assert_eq!(
            bundle_contents(Path::new("/src/target/release/tetplayer")),
            None
        );
        assert_eq!(bundle_contents(Path::new("tetplayer")), None);
    }
}
