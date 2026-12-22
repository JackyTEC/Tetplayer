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

/// `%APPDATA%\Slopplayer` on Windows, `~/.local/share/slopplayer` on Linux.
/// Set `SLOPPLAYER_DATA` to override (handy for testing or portable installs).
pub fn data_dir() -> &'static Path {
    DATA_DIR.get_or_init(|| {
        let dir = if let Ok(custom) = std::env::var("SLOPPLAYER_DATA") {
            PathBuf::from(custom)
        } else if let Some(p) = directories::ProjectDirs::from("", "", "Slopplayer") {
            p.data_dir().to_path_buf()
        } else {
            PathBuf::from(".slopplayer")
        };
        let _ = std::fs::create_dir_all(&dir);
        dir
    })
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

/// Every directory that may contain a resource folder such as `locales`,
/// in priority order. Later entries are only used if earlier ones lack the
/// requested file.
pub fn resource_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            roots.push(dir.to_path_buf());
            // target/debug/slopplayer -> repo root during development.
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
    roots.push(data_dir().to_path_buf());
    #[cfg(target_os = "linux")]
    {
        roots.push(PathBuf::from("/usr/share/slopplayer"));
        roots.push(PathBuf::from("/usr/local/share/slopplayer"));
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
