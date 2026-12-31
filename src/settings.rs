use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CjkFont {
    /// Load only if the library has CJK text in it.
    #[default]
    Auto,
    Always,
    Never,
}

/// What happens to files you import.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImportMode {
    /// Read them where they are.
    #[default]
    Leave,
    /// Copy them into the Tetplayer folder; the originals stay.
    Copy,
    /// Move them into the Tetplayer folder.
    Move,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: String,
    pub theme: String,
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// Use ReplayGain tags to even out loudness between songs.
    pub normalize: bool,
    /// Allow requests to MusicBrainz, Cover Art Archive and YouTube.
    pub online_lookup: bool,
    /// Look up missing details automatically after importing.
    pub lookup_on_import: bool,
    /// Copy found cover art into the cache (never into your files).
    pub fetch_covers: bool,
    pub cjk_font: CjkFont,
    pub disabled_plugins: Vec<String>,
    /// Plugins that are off by default and were switched on.
    pub enabled_plugins: Vec<String>,
    pub last_import_dir: Option<PathBuf>,
    pub album_tile: f32,
    /// Write edits, covers and found details into the music files, so they
    /// travel with the file. Play counts, likes and playlists stay here.
    pub save_to_files: bool,
    /// Where downloads go. None means Music/Tetplayer.
    pub download_folder: Option<PathBuf>,
    /// Keep songs in the download folder in one folder per album.
    pub album_folders: bool,
    /// Whether imported files are copied or moved into the download folder.
    pub import_mode: ImportMode,
    pub download_format: crate::ytdlp::Format,
    /// Full path to yt-dlp, if it is somewhere Tetplayer cannot find.
    pub ytdlp_path: String,
    /// Proxy for downloads and lookups, e.g. "http://127.0.0.1:7890".
    pub proxy: String,
    pub sidebar_width: f32,
    /// Highlight colour as "#rrggbb"; empty uses the theme's own.
    pub accent: String,
    /// Interface font by family name; empty uses the system's own.
    pub font: String,
    /// Pattern across the top bar (see ui::pattern); empty for none.
    pub pattern: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "en".into(),
            theme: "dark".into(),
            // On a phone the volume keys do the work, so start at full.
            volume: if cfg!(target_os = "android") {
                1.0
            } else {
                0.8
            },
            muted: false,
            shuffle: false,
            repeat: Repeat::Off,
            normalize: false,
            online_lookup: true,
            lookup_on_import: true,
            fetch_covers: true,
            cjk_font: CjkFont::Auto,
            disabled_plugins: Vec::new(),
            enabled_plugins: Vec::new(),
            last_import_dir: None,
            album_tile: 168.0,
            save_to_files: true,
            download_folder: None,
            album_folders: true,
            import_mode: ImportMode::Leave,
            download_format: crate::ytdlp::Format::Opus,
            ytdlp_path: String::new(),
            proxy: String::new(),
            sidebar_width: 228.0,
            accent: String::new(),
            font: String::new(),
            pattern: String::new(),
        }
    }
}

impl Settings {
    /// The folder in the download folder for `album`, or the download
    /// folder itself for songs without an album (or with album folders off).
    pub fn album_folder(&self, album: &str) -> PathBuf {
        let root = self.download_folder();
        let album = album.trim();
        if !self.album_folders || album.is_empty() {
            return root;
        }
        root.join(folder_name(album))
    }

    pub fn download_folder(&self) -> PathBuf {
        self.download_folder.clone().unwrap_or_else(|| {
            crate::platform::music_dir()
                .unwrap_or_else(|| crate::paths::data_dir().join("downloads"))
                .join("Tetplayer")
        })
    }

    pub fn load() -> Self {
        std::fs::read_to_string(crate::paths::settings_path())
            .ok()
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        match toml::to_string_pretty(self) {
            Ok(s) => {
                if let Err(e) = std::fs::write(crate::paths::settings_path(), s) {
                    log::warn!("Could not save settings: {e}");
                }
            }
            Err(e) => log::warn!("Could not encode settings: {e}"),
        }
    }
}

/// A folder name that is valid on Windows and Linux.
pub fn folder_name(name: &str) -> String {
    let mut out = crate::ytdlp::safe_file_name(name);
    // Windows refuses these names whatever the extension.
    let upper = out.to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&upper.as_str())
        || ((upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.len() == 4
            && upper.as_bytes()[3].is_ascii_digit());
    if reserved {
        out.push('_');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_names() {
        assert_eq!(folder_name("Northern Lines"), "Northern Lines");
        assert_eq!(folder_name("AC/DC: Live?"), "AC_DC_ Live_");
        assert_eq!(folder_name("Hits..."), "Hits");
        assert_eq!(folder_name("con"), "con_");
        assert_eq!(folder_name("COM1"), "COM1_");
        assert_eq!(folder_name("Comet"), "Comet");
    }
}
