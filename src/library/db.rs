//! SQLite storage for tracks, playlists and listening history.

use rusqlite::{params, Connection, Row};
use std::path::{Path, PathBuf};

use super::track::{Analysis, LookupState, Track};

pub struct Db {
    conn: Connection,
}

const SCHEMA_VERSION: i64 = 1;

const COLUMNS: &str = "path, title, artist, album, album_artist, genre, year, track_no, disc_no, comment,
    duration_ms, file_size, modified, container, codec, lossless, bitrate_kbps, sample_rate, bit_depth,
    channels, tag_formats, replaygain_db, cover, source_kind, source_url, source_uploader, origins,
    lookup, musicbrainz_id, added_at, play_count, skip_count, last_played, listen_ms, liked, analysis";

#[derive(Clone, Debug)]
#[allow(dead_code)] // created_at is kept for sorting options and plugins later.
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub created_at: i64,
    pub tracks: Vec<i64>,
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl Db {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             PRAGMA foreign_keys=ON;
             PRAGMA cache_size=-2000;",
        )?;
        let db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> rusqlite::Result<()> {
        let version: i64 = self
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version < 1 {
            self.conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS tracks (
                    id INTEGER PRIMARY KEY,
                    path TEXT NOT NULL UNIQUE,
                    title TEXT NOT NULL DEFAULT '',
                    artist TEXT NOT NULL DEFAULT '',
                    album TEXT NOT NULL DEFAULT '',
                    album_artist TEXT NOT NULL DEFAULT '',
                    genre TEXT NOT NULL DEFAULT '',
                    year INTEGER,
                    track_no INTEGER,
                    disc_no INTEGER,
                    comment TEXT NOT NULL DEFAULT '',
                    duration_ms INTEGER NOT NULL DEFAULT 0,
                    file_size INTEGER NOT NULL DEFAULT 0,
                    modified INTEGER NOT NULL DEFAULT 0,
                    container TEXT NOT NULL DEFAULT '',
                    codec TEXT NOT NULL DEFAULT '',
                    lossless INTEGER NOT NULL DEFAULT 0,
                    bitrate_kbps INTEGER,
                    sample_rate INTEGER,
                    bit_depth INTEGER,
                    channels INTEGER,
                    tag_formats TEXT NOT NULL DEFAULT '',
                    replaygain_db REAL,
                    cover TEXT,
                    source_kind TEXT NOT NULL DEFAULT '',
                    source_url TEXT NOT NULL DEFAULT '',
                    source_uploader TEXT NOT NULL DEFAULT '',
                    origins TEXT NOT NULL DEFAULT '{}',
                    lookup INTEGER NOT NULL DEFAULT 0,
                    musicbrainz_id TEXT NOT NULL DEFAULT '',
                    added_at INTEGER NOT NULL DEFAULT 0,
                    play_count INTEGER NOT NULL DEFAULT 0,
                    skip_count INTEGER NOT NULL DEFAULT 0,
                    last_played INTEGER,
                    listen_ms INTEGER NOT NULL DEFAULT 0,
                    liked INTEGER NOT NULL DEFAULT 0,
                    analysis TEXT
                );
                CREATE TABLE IF NOT EXISTS playlists (
                    id INTEGER PRIMARY KEY,
                    name TEXT NOT NULL,
                    created_at INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS playlist_items (
                    playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
                    track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
                    position INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS playlist_items_by_list ON playlist_items(playlist_id, position);
                CREATE TABLE IF NOT EXISTS plays (
                    track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
                    at INTEGER NOT NULL,
                    listened_ms INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS plays_by_track ON plays(track_id);",
            )?;
        }
        self.conn
            .pragma_update(None, "user_version", SCHEMA_VERSION)?;
        Ok(())
    }

    fn row_to_track(r: &Row) -> rusqlite::Result<Track> {
        let origins: String = r.get("origins")?;
        let analysis: Option<String> = r.get("analysis")?;
        Ok(Track {
            id: r.get("id")?,
            path: PathBuf::from(r.get::<_, String>("path")?),
            title: r.get("title")?,
            artist: r.get("artist")?,
            album: r.get("album")?,
            album_artist: r.get("album_artist")?,
            genre: r.get("genre")?,
            year: r.get("year")?,
            track_no: r.get("track_no")?,
            disc_no: r.get("disc_no")?,
            comment: r.get("comment")?,
            duration_ms: r.get::<_, i64>("duration_ms")? as u64,
            file_size: r.get::<_, i64>("file_size")? as u64,
            modified: r.get("modified")?,
            container: r.get("container")?,
            codec: r.get("codec")?,
            lossless: r.get("lossless")?,
            bitrate_kbps: r.get("bitrate_kbps")?,
            sample_rate: r.get("sample_rate")?,
            bit_depth: r.get("bit_depth")?,
            channels: r.get("channels")?,
            tag_formats: r.get("tag_formats")?,
            replaygain_db: r.get("replaygain_db")?,
            cover: r.get("cover")?,
            source_kind: r.get("source_kind")?,
            source_url: r.get("source_url")?,
            source_uploader: r.get("source_uploader")?,
            origins: serde_json::from_str(&origins).unwrap_or_default(),
            lookup: LookupState::from_i64(r.get("lookup")?),
            musicbrainz_id: r.get("musicbrainz_id")?,
            added_at: r.get("added_at")?,
            play_count: r.get("play_count")?,
            skip_count: r.get("skip_count")?,
            last_played: r.get("last_played")?,
            listen_ms: r.get::<_, i64>("listen_ms")? as u64,
            liked: r.get("liked")?,
            analysis: analysis.and_then(|a| serde_json::from_str::<Analysis>(&a).ok()),
        })
    }

    pub fn all_tracks(&self) -> rusqlite::Result<Vec<Track>> {
        let mut st = self.conn.prepare("SELECT * FROM tracks")?;
        let rows = st.query_map([], Self::row_to_track)?;
        rows.collect()
    }

    /// Inserts or updates by path. Returns the row id.
    pub fn upsert(&self, t: &Track) -> rusqlite::Result<i64> {
        let sql = format!(
            "INSERT INTO tracks ({COLUMNS}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30,?31,?32,?33,?34,?35,?36)
             ON CONFLICT(path) DO UPDATE SET
               title=excluded.title, artist=excluded.artist, album=excluded.album, album_artist=excluded.album_artist,
               genre=excluded.genre, year=excluded.year, track_no=excluded.track_no, disc_no=excluded.disc_no,
               comment=excluded.comment, duration_ms=excluded.duration_ms, file_size=excluded.file_size,
               modified=excluded.modified, container=excluded.container, codec=excluded.codec,
               lossless=excluded.lossless, bitrate_kbps=excluded.bitrate_kbps, sample_rate=excluded.sample_rate,
               bit_depth=excluded.bit_depth, channels=excluded.channels, tag_formats=excluded.tag_formats,
               replaygain_db=excluded.replaygain_db, cover=excluded.cover, source_kind=excluded.source_kind,
               source_url=excluded.source_url, source_uploader=excluded.source_uploader, origins=excluded.origins,
               lookup=excluded.lookup, musicbrainz_id=excluded.musicbrainz_id, play_count=excluded.play_count,
               skip_count=excluded.skip_count, last_played=excluded.last_played, listen_ms=excluded.listen_ms,
               liked=excluded.liked, analysis=excluded.analysis"
        );
        let analysis = t
            .analysis
            .as_ref()
            .and_then(|a| serde_json::to_string(a).ok());
        self.conn.execute(
            &sql,
            params![
                t.path.to_string_lossy(),
                t.title,
                t.artist,
                t.album,
                t.album_artist,
                t.genre,
                t.year,
                t.track_no,
                t.disc_no,
                t.comment,
                t.duration_ms as i64,
                t.file_size as i64,
                t.modified,
                t.container,
                t.codec,
                t.lossless,
                t.bitrate_kbps,
                t.sample_rate,
                t.bit_depth,
                t.channels,
                t.tag_formats,
                t.replaygain_db,
                t.cover,
                t.source_kind,
                t.source_url,
                t.source_uploader,
                serde_json::to_string(&t.origins).unwrap_or_else(|_| "{}".into()),
                t.lookup as i64,
                t.musicbrainz_id,
                t.added_at,
                t.play_count,
                t.skip_count,
                t.last_played,
                t.listen_ms as i64,
                t.liked,
                analysis,
            ],
        )?;
        self.conn.query_row(
            "SELECT id FROM tracks WHERE path = ?1",
            [t.path.to_string_lossy()],
            |r| r.get(0),
        )
    }

    pub fn begin(&self) {
        let _ = self.conn.execute_batch("BEGIN");
    }

    pub fn commit(&self) {
        let _ = self.conn.execute_batch("COMMIT");
    }

    /// Records that a track's file was moved.
    pub fn set_path(&self, id: i64, path: &std::path::Path) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE tracks SET path = ?2 WHERE id = ?1",
            rusqlite::params![id, path.to_string_lossy()],
        )?;
        Ok(())
    }

    pub fn delete_track(&self, id: i64) -> rusqlite::Result<()> {
        self.conn
            .execute("DELETE FROM tracks WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn record_play(&self, track_id: i64, listened_ms: u64) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO plays (track_id, at, listened_ms) VALUES (?1, ?2, ?3)",
            params![track_id, now(), listened_ms as i64],
        )?;
        Ok(())
    }

    /// Fills in how long the newest play of a track lasted. Plays are
    /// recorded when a song starts, before that is known.
    pub fn set_last_play_listened(&self, track_id: i64, listened_ms: u64) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE plays SET listened_ms = ?2 WHERE rowid =
                (SELECT max(rowid) FROM plays WHERE track_id = ?1)",
            params![track_id, listened_ms as i64],
        )?;
        Ok(())
    }

    /// Unix times of every recorded play for a track, newest first.
    pub fn play_history(&self, track_id: i64, limit: usize) -> Vec<(i64, u64)> {
        let Ok(mut st) = self.conn.prepare(
            "SELECT at, listened_ms FROM plays WHERE track_id = ?1 ORDER BY at DESC LIMIT ?2",
        ) else {
            return Vec::new();
        };
        st.query_map(params![track_id, limit as i64], |r| {
            Ok((r.get(0)?, r.get::<_, i64>(1)? as u64))
        })
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default()
    }

    // Playlists ---------------------------------------------------------

    pub fn playlists(&self) -> rusqlite::Result<Vec<Playlist>> {
        let mut st = self
            .conn
            .prepare("SELECT id, name, created_at FROM playlists ORDER BY name COLLATE NOCASE")?;
        let mut lists: Vec<Playlist> = st
            .query_map([], |r| {
                Ok(Playlist {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    created_at: r.get(2)?,
                    tracks: Vec::new(),
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut items = self.conn.prepare(
            "SELECT track_id FROM playlist_items WHERE playlist_id = ?1 ORDER BY position",
        )?;
        for p in &mut lists {
            p.tracks = items
                .query_map([p.id], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
        }
        Ok(lists)
    }

    pub fn create_playlist(&self, name: &str) -> rusqlite::Result<i64> {
        self.conn.execute(
            "INSERT INTO playlists (name, created_at) VALUES (?1, ?2)",
            params![name, now()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn rename_playlist(&self, id: i64, name: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE playlists SET name = ?2 WHERE id = ?1",
            params![id, name],
        )?;
        Ok(())
    }

    pub fn delete_playlist(&self, id: i64) -> rusqlite::Result<()> {
        self.conn
            .execute("DELETE FROM playlists WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn set_playlist_tracks(&self, id: i64, tracks: &[i64]) -> rusqlite::Result<()> {
        self.begin();
        self.conn
            .execute("DELETE FROM playlist_items WHERE playlist_id = ?1", [id])?;
        {
            let mut st = self.conn.prepare(
                "INSERT INTO playlist_items (playlist_id, track_id, position) VALUES (?1, ?2, ?3)",
            )?;
            for (i, t) in tracks.iter().enumerate() {
                st.execute(params![id, t, i as i64])?;
            }
        }
        self.commit();
        Ok(())
    }
}
