use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::i18n::t;

/// Results of the optional audio check (see `analysis.rs`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Analysis {
    /// Highest frequency with real content, in Hz.
    pub cutoff_hz: f32,
    pub peak_dbfs: f32,
    pub rms_dbfs: f32,
    /// Peak minus RMS. Heavily compressed masters sit around 8 dB or lower.
    pub crest_db: f32,
    /// Samples at or above full scale.
    pub clipped: u64,
    /// The file claims more than 16 bits but every sample fits 16 bits.
    pub padded_16bit: bool,
    /// Stereo file whose two channels are identical.
    pub fake_stereo: bool,
    pub analysed_at: i64,
}

/// Lookup status for online details.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LookupState {
    #[default]
    NotTried = 0,
    Found = 1,
    NothingFound = 2,
    Failed = 3,
}

impl LookupState {
    pub fn from_i64(v: i64) -> Self {
        match v {
            1 => Self::Found,
            2 => Self::NothingFound,
            3 => Self::Failed,
            _ => Self::NotTried,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Track {
    pub id: i64,
    pub path: PathBuf,

    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub genre: String,
    pub year: Option<i32>,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub comment: String,

    pub duration_ms: u64,
    pub file_size: u64,
    pub modified: i64,
    /// Container, e.g. "FLAC", "MPEG", "MP4", "Ogg", "WebM".
    pub container: String,
    /// Codec, e.g. "FLAC", "MP3", "AAC", "ALAC", "Opus".
    pub codec: String,
    pub lossless: bool,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
    /// Tag formats found in the file, e.g. "ID3v2, ID3v1".
    pub tag_formats: String,
    pub replaygain_db: Option<f32>,

    /// Key of the cached cover image, if any.
    pub cover: Option<String>,

    /// Where the file came from: "youtube", "soundcloud", "bandcamp", ...
    /// Empty when unknown.
    pub source_kind: String,
    pub source_url: String,
    pub source_uploader: String,

    /// Which source filled each field (field name -> origin id).
    pub origins: BTreeMap<String, String>,
    pub lookup: LookupState,
    pub musicbrainz_id: String,

    pub added_at: i64,
    pub play_count: u32,
    pub skip_count: u32,
    pub last_played: Option<i64>,
    pub listen_ms: u64,
    pub liked: bool,

    pub analysis: Option<Analysis>,
}

impl Track {
    pub fn file_stem(&self) -> String {
        self.path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn display_title(&self) -> String {
        if self.title.is_empty() {
            self.file_stem()
        } else {
            self.title.clone()
        }
    }

    pub fn display_artist(&self) -> String {
        if self.artist.is_empty() {
            t("common.unknown_artist")
        } else {
            self.artist.clone()
        }
    }

    pub fn display_album(&self) -> String {
        if self.album.is_empty() {
            t("common.no_album")
        } else {
            self.album.clone()
        }
    }

    /// The artist an album should be filed under.
    pub fn album_owner(&self) -> &str {
        if !self.album_artist.is_empty() {
            &self.album_artist
        } else {
            &self.artist
        }
    }

    pub fn extension(&self) -> String {
        self.path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    }

    /// Text used for search matching.
    pub fn haystack(&self) -> String {
        format!(
            "{} {} {} {} {} {}",
            self.display_title(),
            self.artist,
            self.album,
            self.album_artist,
            self.genre,
            self.source_uploader
        )
        .to_lowercase()
    }

    /// Fields a user can edit, by name. Used by the edit dialog, metadata
    /// merging and plugins so they all agree on field names.
    pub fn get_field(&self, name: &str) -> String {
        match name {
            "title" => self.title.clone(),
            "artist" => self.artist.clone(),
            "album" => self.album.clone(),
            "album_artist" => self.album_artist.clone(),
            "genre" => self.genre.clone(),
            "year" => self.year.map(|y| y.to_string()).unwrap_or_default(),
            "track_no" => self.track_no.map(|y| y.to_string()).unwrap_or_default(),
            "disc_no" => self.disc_no.map(|y| y.to_string()).unwrap_or_default(),
            "comment" => self.comment.clone(),
            "source_url" => self.source_url.clone(),
            "source_uploader" => self.source_uploader.clone(),
            _ => String::new(),
        }
    }

    /// Returns false for unknown field names or unparsable numbers.
    pub fn set_field(&mut self, name: &str, value: &str) -> bool {
        let v = value.trim();
        let num = |s: &str| -> Option<Option<u32>> {
            if s.is_empty() {
                Some(None)
            } else {
                s.split('/').next()?.trim().parse().ok().map(Some)
            }
        };
        match name {
            "title" => self.title = v.into(),
            "artist" => self.artist = v.into(),
            "album" => self.album = v.into(),
            "album_artist" => self.album_artist = v.into(),
            "genre" => self.genre = v.into(),
            "comment" => self.comment = v.into(),
            "source_url" => self.source_url = v.into(),
            "source_uploader" => self.source_uploader = v.into(),
            "year" => {
                if v.is_empty() {
                    self.year = None
                } else if let Ok(y) = v.get(..4).unwrap_or(v).parse() {
                    self.year = Some(y)
                } else {
                    return false;
                }
            }
            "track_no" => match num(v) {
                Some(n) => self.track_no = n,
                None => return false,
            },
            "disc_no" => match num(v) {
                Some(n) => self.disc_no = n,
                None => return false,
            },
            _ => return false,
        }
        true
    }
}

pub const EDITABLE_FIELDS: &[&str] = &[
    "title",
    "artist",
    "album",
    "album_artist",
    "genre",
    "year",
    "track_no",
    "disc_no",
    "comment",
    "source_url",
    "source_uploader",
];

/// Origin ids recorded in `Track::origins`. Each has a label in the locale
/// file under `origin.<id>`.
pub mod origin {
    pub const TAGS: &str = "tags";
    pub const FILENAME: &str = "filename";
    pub const YTDLP: &str = "ytdlp";
    pub const MUSICBRAINZ: &str = "musicbrainz";
    pub const YOUTUBE: &str = "youtube";
    pub const USER: &str = "user";
    pub const FOLDER: &str = "folder";
    pub const COVERART: &str = "coverart";
}
