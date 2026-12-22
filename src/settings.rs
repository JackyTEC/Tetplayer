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
    /// A play counts once this fraction of the song has been heard
    /// (or 4 minutes, whichever comes first).
    pub count_play_after: f32,
    pub disabled_plugins: Vec<String>,
    pub last_import_dir: Option<PathBuf>,
    pub album_tile: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "en".into(),
            theme: "dark".into(),
            volume: 0.8,
            muted: false,
            shuffle: false,
            repeat: Repeat::Off,
            normalize: false,
            online_lookup: true,
            lookup_on_import: true,
            fetch_covers: true,
            cjk_font: CjkFont::Auto,
            count_play_after: 0.5,
            disabled_plugins: Vec::new(),
            last_import_dir: None,
            album_tile: 168.0,
        }
    }
}

impl Settings {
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
