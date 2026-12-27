//! The music library: tracks in memory, backed by SQLite, plus the album and
//! artist groupings derived from them.

pub mod db;
pub mod import;
pub mod track;

use std::collections::HashMap;

pub use db::{now, Db, Playlist};
pub use track::{Analysis, LookupState, Track};

use crate::i18n::t;

#[derive(Clone, Debug)]
pub struct Album {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub year: Option<i32>,
    pub genre: String,
    /// Track ids in disc/track order.
    pub tracks: Vec<i64>,
    pub cover: Option<String>,
    pub duration_ms: u64,
    pub added_at: i64,
}

#[derive(Clone, Debug)]
pub struct Artist {
    pub name: String,
    pub tracks: Vec<i64>,
    pub albums: Vec<String>,
    pub cover: Option<String>,
}

pub struct Library {
    pub db: Db,
    pub tracks: Vec<Track>,
    index: HashMap<i64, usize>,
    pub albums: Vec<Album>,
    album_index: HashMap<String, usize>,
    pub artists: Vec<Artist>,
    pub playlists: Vec<Playlist>,
    /// Tracks that have no album tag.
    pub loose: Vec<i64>,
    /// Increases on every change, so views can cache sorted lists.
    pub revision: u64,
}

fn album_key(t: &Track) -> String {
    let album = t.album.trim().to_lowercase();
    if !t.album_artist.trim().is_empty() {
        format!("{}\u{1f}{}", t.album_artist.trim().to_lowercase(), album)
    } else {
        // Without an album artist, songs in the same folder with the same album
        // name belong together even if their track artists differ
        // (compilations, soundtracks).
        let dir = t
            .path
            .parent()
            .map(|p| p.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        format!("{album}\u{1f}{dir}")
    }
}

impl Library {
    pub fn open() -> rusqlite::Result<Self> {
        let db = Db::open(&crate::paths::database_path())?;
        let tracks = db.all_tracks()?;
        let playlists = db.playlists()?;
        let mut lib = Self {
            db,
            tracks,
            index: HashMap::new(),
            albums: Vec::new(),
            album_index: HashMap::new(),
            artists: Vec::new(),
            playlists,
            loose: Vec::new(),
            revision: 0,
        };
        lib.rebuild();
        Ok(lib)
    }

    pub fn get(&self, id: i64) -> Option<&Track> {
        self.index.get(&id).map(|&i| &self.tracks[i])
    }

    pub fn get_mut(&mut self, id: i64) -> Option<&mut Track> {
        self.index
            .get(&id)
            .copied()
            .map(move |i| &mut self.tracks[i])
    }

    pub fn album(&self, key: &str) -> Option<&Album> {
        self.album_index.get(key).map(|&i| &self.albums[i])
    }

    pub fn album_key_of(&self, track: &Track) -> Option<String> {
        if track.album.trim().is_empty() {
            None
        } else {
            Some(album_key(track))
        }
    }

    pub fn artist(&self, name: &str) -> Option<&Artist> {
        self.artists.iter().find(|a| a.name == name)
    }

    pub fn has_cjk(&self) -> bool {
        self.tracks.iter().any(|t| {
            crate::fonts::has_cjk(&t.title)
                || crate::fonts::has_cjk(&t.artist)
                || crate::fonts::has_cjk(&t.album)
                || crate::fonts::has_cjk(&t.file_stem())
        })
    }

    /// Writes a changed track to disk and refreshes groupings.
    pub fn save(&mut self, id: i64) {
        if let Some(t) = self.get(id) {
            if let Err(e) = self.db.upsert(t) {
                log::warn!("Could not save track {id}: {e}");
            }
        }
        self.rebuild();
    }

    /// Saves a track whose grouping did not change (play counts, analysis),
    /// skipping the album rebuild.
    pub fn save_stats(&mut self, id: i64) {
        if let Some(t) = self.get(id) {
            if let Err(e) = self.db.upsert(t) {
                log::warn!("Could not save track {id}: {e}");
            }
        }
        self.revision += 1;
    }

    /// Records that a track's file now lives at `path`.
    pub fn set_path(&mut self, id: i64, path: std::path::PathBuf) {
        if let Err(e) = self.db.set_path(id, &path) {
            log::warn!("Could not save the new location of track {id}: {e}");
            return;
        }
        if let Some(t) = self.get_mut(id) {
            t.path = path;
        }
        self.revision += 1;
    }

    /// Like `save` but for many tracks at once.
    pub fn save_many(&mut self, ids: &[i64]) {
        self.db.begin();
        for id in ids {
            if let Some(t) = self.get(*id) {
                let _ = self.db.upsert(t);
            }
        }
        self.db.commit();
        self.rebuild();
    }

    /// Adds newly imported tracks. Paths already in the library are updated
    /// but keep their play history.
    pub fn add_tracks(&mut self, new: Vec<Track>) -> Vec<i64> {
        let mut ids = Vec::with_capacity(new.len());
        self.db.begin();
        for mut t in new {
            if let Some(existing) = self.tracks.iter().find(|e| e.path == t.path) {
                t.play_count = existing.play_count;
                t.skip_count = existing.skip_count;
                t.last_played = existing.last_played;
                t.listen_ms = existing.listen_ms;
                t.liked = existing.liked;
                t.added_at = existing.added_at;
                t.analysis = existing.analysis.clone();
                // Keep details the user or a lookup already filled in.
                for (field, origin) in &existing.origins {
                    if origin != track::origin::TAGS && origin != track::origin::FILENAME {
                        let v = existing.get_field(field);
                        if !v.is_empty() {
                            t.set_field(field, &v);
                            t.origins.insert(field.clone(), origin.clone());
                        }
                    }
                }
                if t.cover.is_none() {
                    t.cover = existing.cover.clone();
                }
                t.lookup = existing.lookup;
                t.musicbrainz_id = existing.musicbrainz_id.clone();
            }
            match self.db.upsert(&t) {
                Ok(id) => {
                    t.id = id;
                    ids.push(id);
                    if let Some(&i) = self.index.get(&id) {
                        self.tracks[i] = t;
                    } else {
                        self.index.insert(id, self.tracks.len());
                        self.tracks.push(t);
                    }
                }
                Err(e) => log::warn!("Could not add {}: {e}", t.path.display()),
            }
        }
        self.db.commit();
        self.rebuild();
        ids
    }

    pub fn remove_tracks(&mut self, ids: &[i64]) {
        self.db.begin();
        for id in ids {
            let _ = self.db.delete_track(*id);
        }
        self.db.commit();
        self.tracks.retain(|t| !ids.contains(&t.id));
        for p in &mut self.playlists {
            p.tracks.retain(|t| !ids.contains(t));
        }
        self.rebuild();
    }

    pub fn reload_playlists(&mut self) {
        if let Ok(p) = self.db.playlists() {
            self.playlists = p;
        }
        self.revision += 1;
    }

    pub fn playlist(&self, id: i64) -> Option<&Playlist> {
        self.playlists.iter().find(|p| p.id == id)
    }

    pub fn add_to_playlist(&mut self, playlist: i64, tracks: &[i64]) {
        if let Some(p) = self.playlists.iter_mut().find(|p| p.id == playlist) {
            p.tracks.extend_from_slice(tracks);
            let list = p.tracks.clone();
            let _ = self.db.set_playlist_tracks(playlist, &list);
        }
        self.revision += 1;
    }

    pub fn set_playlist(&mut self, playlist: i64, tracks: Vec<i64>) {
        let _ = self.db.set_playlist_tracks(playlist, &tracks);
        if let Some(p) = self.playlists.iter_mut().find(|p| p.id == playlist) {
            p.tracks = tracks;
        }
        self.revision += 1;
    }

    /// Recomputes the index, albums and artists from `tracks`.
    pub fn rebuild(&mut self) {
        self.revision += 1;
        self.index = self
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| (t.id, i))
            .collect();

        let mut albums: Vec<Album> = Vec::new();
        let mut album_index: HashMap<String, usize> = HashMap::new();
        let mut loose = Vec::new();
        for t in &self.tracks {
            if t.album.trim().is_empty() {
                loose.push(t.id);
                continue;
            }
            let key = album_key(t);
            let i = *album_index.entry(key.clone()).or_insert_with(|| {
                albums.push(Album {
                    key: key.clone(),
                    title: t.album.trim().to_string(),
                    artist: String::new(),
                    year: None,
                    genre: String::new(),
                    tracks: Vec::new(),
                    cover: None,
                    duration_ms: 0,
                    added_at: 0,
                });
                albums.len() - 1
            });
            let a = &mut albums[i];
            a.tracks.push(t.id);
            a.duration_ms += t.duration_ms;
            a.added_at = a.added_at.max(t.added_at);
            if a.year.is_none() {
                a.year = t.year;
            }
            if a.genre.is_empty() {
                a.genre = t.genre.clone();
            }
            if a.cover.is_none() {
                a.cover = t.cover.clone();
            }
        }
        for a in &mut albums {
            a.tracks.sort_by_key(|id| {
                let t = &self.tracks[self.index[id]];
                (
                    t.disc_no.unwrap_or(1),
                    t.track_no.unwrap_or(u32::MAX),
                    t.display_title().to_lowercase(),
                )
            });
            let first = &self.tracks[self.index[&a.tracks[0]]];
            a.artist = if !first.album_artist.is_empty() {
                first.album_artist.clone()
            } else {
                let mut names: Vec<&str> = a
                    .tracks
                    .iter()
                    .map(|id| self.tracks[self.index[id]].artist.as_str())
                    .collect();
                names.sort();
                names.dedup();
                match names.as_slice() {
                    [] | [""] => t("common.unknown_artist"),
                    [one] => one.to_string(),
                    _ => t("common.various_artists"),
                }
            };
        }
        albums.sort_by_key(|a| a.title.to_lowercase());
        self.album_index = albums
            .iter()
            .enumerate()
            .map(|(i, a)| (a.key.clone(), i))
            .collect();

        let mut artists: HashMap<String, Artist> = HashMap::new();
        for t in &self.tracks {
            let name = if t.album_owner().trim().is_empty() {
                crate::i18n::t("common.unknown_artist")
            } else {
                t.album_owner().trim().to_string()
            };
            let e = artists
                .entry(name.to_lowercase())
                .or_insert_with(|| Artist {
                    name: name.clone(),
                    tracks: Vec::new(),
                    albums: Vec::new(),
                    cover: None,
                });
            e.tracks.push(t.id);
            if e.cover.is_none() {
                e.cover = t.cover.clone();
            }
            if !t.album.trim().is_empty() {
                let k = album_key(t);
                if !e.albums.contains(&k) {
                    e.albums.push(k);
                }
            }
        }
        let mut artists: Vec<Artist> = artists.into_values().collect();
        artists.sort_by_key(|a| a.name.to_lowercase());

        self.albums = albums;
        self.artists = artists;
        self.loose = loose;
    }

    /// Tracks matching every word of the query.
    pub fn search_tracks(&self, query: &str) -> Vec<i64> {
        let words: Vec<String> = query
            .to_lowercase()
            .split_whitespace()
            .map(String::from)
            .collect();
        if words.is_empty() {
            return Vec::new();
        }
        self.tracks
            .iter()
            .filter(|t| {
                let h = t.haystack();
                words.iter().all(|w| h.contains(w.as_str()))
            })
            .map(|t| t.id)
            .collect()
    }

    pub fn search_albums(&self, query: &str) -> Vec<String> {
        let q = query.to_lowercase();
        self.albums
            .iter()
            .filter(|a| a.title.to_lowercase().contains(&q) || a.artist.to_lowercase().contains(&q))
            .map(|a| a.key.clone())
            .collect()
    }

    pub fn search_artists(&self, query: &str) -> Vec<String> {
        let q = query.to_lowercase();
        self.artists
            .iter()
            .filter(|a| a.name.to_lowercase().contains(&q))
            .map(|a| a.name.clone())
            .collect()
    }
}
