//! Filling in missing details from the internet.
//!
//! Built-in providers, run in this order on a background thread:
//! 1. **YouTube** (oEmbed, no key needed): for files that came from YouTube,
//!    gets the real video title and channel so the next step has something to
//!    search for. Its thumbnail is kept as a last-resort cover.
//! 2. **MusicBrainz**: searches for the recording and fills album, album
//!    artist, year, track number and genre.
//! 3. **Cover Art Archive**: front cover for the MusicBrainz release.
//!
//! Only empty fields are ever filled. To add a provider, implement
//! [`Provider`] and add it to [`default_providers`]. Lua plugins can also
//! supply details through the `on_lookup` hook (see `docs/PLUGINS.md`).

use std::io::Read;
use std::time::{Duration, Instant};

use crate::library::track::origin;
use crate::metadata::source;

#[derive(Clone, Debug, Default)]
pub struct Query {
    pub track_id: i64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
    pub source_kind: String,
    pub source_url: String,
    /// MusicBrainz release and release group, found during lookup.
    pub release_id: String,
    pub release_group: String,
    pub has_cover: bool,
    pub fetch_covers: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Found {
    /// (field, value, origin id)
    pub fields: Vec<(String, String, &'static str)>,
    /// Cache key of a stored cover.
    pub cover: Option<(String, &'static str)>,
    pub musicbrainz_id: Option<String>,
    /// Used only if nothing better turns up: (url, crop to square, origin).
    fallback_cover: Option<(String, bool, &'static str)>,
}

impl Found {
    fn push(&mut self, field: &str, value: &str, from: &'static str) {
        let v = value.trim();
        if !v.is_empty() && !self.fields.iter().any(|(f, _, _)| f == field) {
            self.fields.push((field.to_string(), v.to_string(), from));
        }
    }

    pub fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.cover.is_none() && self.musicbrainz_id.is_none()
    }
}

#[derive(Clone, Debug)]
pub enum Outcome {
    Found(Found),
    NothingFound,
    Failed(String),
}

/// Proxy for every outgoing request (lookups, covers, yt-dlp), from
/// Settings. Empty means "use HTTPS_PROXY / ALL_PROXY if set".
static PROXY: std::sync::RwLock<String> = std::sync::RwLock::new(String::new());

pub fn set_proxy(p: &str) {
    *PROXY.write().unwrap() = p.trim().to_string();
}

pub fn proxy() -> String {
    PROXY.read().unwrap().clone()
}

pub struct Http {
    agent: ureq::Agent,
    proxy: String,
}

/// True when NO_PROXY (or no_proxy) says to reach `host` directly: an exact
/// name, a domain suffix (`example.com`, `.example.com`, `*.example.com`), or
/// `*` for everything. Covers local servers when a proxy is set.
fn no_proxy_for(host: &str) -> bool {
    let list = std::env::var("NO_PROXY")
        .or_else(|_| std::env::var("no_proxy"))
        .unwrap_or_default();
    let host = host.trim_matches(['[', ']']).to_ascii_lowercase();
    list.split(',')
        .map(|e| e.trim().to_ascii_lowercase())
        .any(|e| {
            if e.is_empty() {
                return false;
            }
            if e == "*" {
                return true;
            }
            let e = e.trim_start_matches("*.").trim_start_matches('.');
            host == e || host.ends_with(&format!(".{e}"))
        })
}

impl Http {
    /// A client for one address, going around the proxy when NO_PROXY lists
    /// its host and no proxy is set in Tetplayer's settings.
    pub fn for_url(url: &str) -> Self {
        let host = url
            .split("://")
            .nth(1)
            .and_then(|rest| rest.split(['/', '?', '#']).next())
            .map(|h| h.rsplit_once('@').map(|(_, h)| h).unwrap_or(h))
            .map(|h| match h.rfind(':') {
                Some(i) if !h.ends_with(']') => &h[..i],
                _ => h,
            })
            .unwrap_or_default();
        if proxy().is_empty() && no_proxy_for(host) {
            Self::build(false)
        } else {
            Self::new()
        }
    }

    pub fn new() -> Self {
        Self::build(true)
    }

    fn build(env_proxy: bool) -> Self {
        let proxy = if env_proxy { proxy() } else { String::new() };
        let mut builder = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .user_agent(&format!(
                "Tetplayer/{} ( {} )",
                env!("CARGO_PKG_VERSION"),
                crate::APP_URL
            ))
            // Respect HTTPS_PROXY / ALL_PROXY so lookups work behind a proxy.
            .try_proxy_from_env(env_proxy);
        if !proxy.is_empty() {
            match ureq::Proxy::new(&proxy) {
                Ok(p) => builder = builder.proxy(p),
                Err(e) => log::warn!("Ignoring proxy {proxy}: {e}"),
            }
        }
        Self {
            agent: builder.build(),
            proxy,
        }
    }

    pub fn json(
        &self,
        url: &str,
        query: &[(&str, &str)],
    ) -> Result<Option<serde_json::Value>, String> {
        let mut req = self.agent.get(url);
        for (k, v) in query {
            req = req.query(k, v);
        }
        match req.call() {
            Ok(r) => r.into_json().map(Some).map_err(|e| e.to_string()),
            Err(ureq::Error::Status(404, _)) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    /// True if the proxy setting changed since this client was made.
    pub fn stale(&self) -> bool {
        self.proxy != proxy()
    }

    /// Streams a large download to `dest` (used to install yt-dlp).
    pub fn download_to(&self, url: &str, dest: &std::path::Path) -> Result<(), String> {
        let resp = self
            .agent
            .get(url)
            .timeout(Duration::from_secs(300))
            .call()
            .map_err(|e| e.to_string())?;
        let tmp = dest.with_extension("part");
        let mut out = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        std::io::copy(&mut resp.into_reader().take(200 * 1024 * 1024), &mut out)
            .map_err(|e| e.to_string())?;
        drop(out);
        std::fs::rename(&tmp, dest).map_err(|e| e.to_string())
    }

    pub fn bytes(&self, url: &str) -> Result<Option<Vec<u8>>, String> {
        match self.agent.get(url).call() {
            Ok(r) => {
                let mut buf = Vec::new();
                r.into_reader()
                    .take(15 * 1024 * 1024)
                    .read_to_end(&mut buf)
                    .map_err(|e| e.to_string())?;
                Ok(Some(buf))
            }
            Err(ureq::Error::Status(404, _)) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Generic request for plugins.
    pub fn request(
        &self,
        method: &str,
        url: &str,
        body: Option<&str>,
        headers: &[(String, String)],
    ) -> Result<(u16, String), String> {
        let mut req = self.agent.request(method, url);
        for (k, v) in headers {
            req = req.set(k, v);
        }
        let res = match body {
            Some(b) => req.send_string(b),
            None => req.call(),
        };
        let resp = match res {
            Ok(r) => r,
            Err(ureq::Error::Status(_, r)) => r,
            Err(e) => return Err(e.to_string()),
        };
        let status = resp.status();
        let mut s = String::new();
        resp.into_reader()
            .take(4 * 1024 * 1024)
            .read_to_string(&mut s)
            .map_err(|e| e.to_string())?;
        Ok((status, s))
    }
}

impl Default for Http {
    fn default() -> Self {
        Self::new()
    }
}

/// A source of song details. Implementations may update `q` (for example to
/// fill in an artist) so later providers can search better.
pub trait Provider: Send {
    fn id(&self) -> &'static str;
    fn lookup(&mut self, http: &Http, q: &mut Query, out: &mut Found) -> Result<(), String>;
}

pub fn default_providers() -> Vec<Box<dyn Provider>> {
    vec![
        Box::new(YouTube),
        Box::new(MusicBrainz::default()),
        Box::new(CoverArtArchive),
    ]
}

// --- YouTube -------------------------------------------------------------

pub struct YouTube;

impl Provider for YouTube {
    fn id(&self) -> &'static str {
        origin::YOUTUBE
    }

    fn lookup(&mut self, http: &Http, q: &mut Query, out: &mut Found) -> Result<(), String> {
        if !q.source_kind.starts_with("youtube") {
            return Ok(());
        }
        let Some(id) = source::youtube_id(&q.source_url) else {
            return Ok(());
        };
        let url = source::youtube_url(&id);
        if let Some(v) = http.json(
            "https://www.youtube.com/oembed",
            &[("format", "json"), ("url", &url)],
        )? {
            let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("");
            let author = v.get("author_name").and_then(|x| x.as_str()).unwrap_or("");
            out.push("source_uploader", author, origin::YOUTUBE);
            let (artist, song) = if let Some(a) = author.strip_suffix(" - Topic") {
                // Auto-generated "Artist - Topic" channels use the real song title.
                (Some(a.to_string()), title.to_string())
            } else {
                source::split_artist_title(title)
            };
            if q.title.is_empty() || q.title == title {
                out.push("title", &song, origin::YOUTUBE);
                q.title = song;
            }
            if q.artist.is_empty() || q.artist == author {
                let a = artist.unwrap_or_else(|| author.trim_end_matches("VEVO").to_string());
                out.push("artist", &a, origin::YOUTUBE);
                q.artist = a;
            }
        }
        if !q.has_cover && q.fetch_covers {
            out.fallback_cover = Some((
                format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"),
                true,
                origin::YOUTUBE,
            ));
        }
        Ok(())
    }
}

// --- MusicBrainz ---------------------------------------------------------

#[derive(Default)]
pub struct MusicBrainz {
    last: Option<Instant>,
}

fn lucene_phrase(s: &str) -> String {
    let escaped: String = s
        .chars()
        .flat_map(|c| {
            if c == '"' || c == '\\' {
                vec!['\\', c]
            } else {
                vec![c]
            }
        })
        .collect();
    format!("\"{escaped}\"")
}

fn credit_names(v: &serde_json::Value) -> String {
    v.as_array()
        .map(|parts| {
            parts
                .iter()
                .map(|p| {
                    let name = p.get("name").and_then(|n| n.as_str()).unwrap_or("");
                    let join = p.get("joinphrase").and_then(|n| n.as_str()).unwrap_or("");
                    format!("{name}{join}")
                })
                .collect::<String>()
        })
        .unwrap_or_default()
}

fn title_case(s: &str) -> String {
    s.split(' ')
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl Provider for MusicBrainz {
    fn id(&self) -> &'static str {
        origin::MUSICBRAINZ
    }

    fn lookup(&mut self, http: &Http, q: &mut Query, out: &mut Found) -> Result<(), String> {
        if q.title.trim().is_empty() {
            return Ok(());
        }
        // MusicBrainz asks for at most one request per second.
        if let Some(last) = self.last {
            let wait = Duration::from_millis(1100).saturating_sub(last.elapsed());
            std::thread::sleep(wait);
        }
        self.last = Some(Instant::now());

        let mut query = format!(
            "recording:{}",
            lucene_phrase(source::strip_video_noise(&q.title).as_str())
        );
        if !q.artist.is_empty() {
            query.push_str(&format!(" AND artist:{}", lucene_phrase(&q.artist)));
        }
        if !q.album.is_empty() {
            query.push_str(&format!(" AND release:{}", lucene_phrase(&q.album)));
        }
        let Some(v) = http.json(
            "https://musicbrainz.org/ws/2/recording",
            &[("query", &query), ("fmt", "json"), ("limit", "8")],
        )?
        else {
            return Ok(());
        };
        let recordings = v
            .get("recordings")
            .and_then(|r| r.as_array())
            .cloned()
            .unwrap_or_default();
        let min_score = if q.artist.is_empty() { 97 } else { 88 };
        let best = recordings.iter().find(|r| {
            let score = r.get("score").and_then(|s| s.as_i64()).unwrap_or(0);
            let len = r.get("length").and_then(|s| s.as_u64());
            let close = match (len, q.duration_ms) {
                (Some(l), d) if d > 0 => (l as i64 - d as i64).abs() < 10_000,
                _ => !q.artist.is_empty(),
            };
            score >= min_score && close
        });
        let Some(rec) = best else { return Ok(()) };

        if let Some(id) = rec.get("id").and_then(|x| x.as_str()) {
            out.musicbrainz_id = Some(id.to_string());
        }
        let rec_title = rec.get("title").and_then(|x| x.as_str()).unwrap_or("");
        out.push("title", rec_title, origin::MUSICBRAINZ);
        let rec_artist = credit_names(rec.get("artist-credit").unwrap_or(&serde_json::Value::Null));
        out.push("artist", &rec_artist, origin::MUSICBRAINZ);
        if q.artist.is_empty() {
            q.artist = rec_artist.clone();
        }

        let releases = rec
            .get("releases")
            .and_then(|r| r.as_array())
            .cloned()
            .unwrap_or_default();
        let rank = |r: &serde_json::Value| -> i32 {
            let rg = r.get("release-group");
            let primary = rg
                .and_then(|g| g.get("primary-type"))
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let secondary = rg
                .and_then(|g| g.get("secondary-types"))
                .and_then(|x| x.as_array())
                .map(|a| a.len())
                .unwrap_or(0);
            let official = r.get("status").and_then(|x| x.as_str()) == Some("Official");
            let matches_album = !q.album.is_empty()
                && r.get("title")
                    .and_then(|x| x.as_str())
                    .map(|t| t.eq_ignore_ascii_case(&q.album))
                    .unwrap_or(false);
            (matches_album as i32) * 100
                + match primary {
                    "Album" => 30,
                    "EP" => 20,
                    "Single" => 10,
                    _ => 0,
                }
                + (official as i32) * 5
                - (secondary as i32) * 15
        };
        if let Some(rel) = releases.iter().max_by_key(|r| rank(r)) {
            let album = rel.get("title").and_then(|x| x.as_str()).unwrap_or("");
            out.push("album", album, origin::MUSICBRAINZ);
            let rel_artist =
                credit_names(rel.get("artist-credit").unwrap_or(&serde_json::Value::Null));
            if !rel_artist.is_empty() && rel_artist != rec_artist {
                out.push("album_artist", &rel_artist, origin::MUSICBRAINZ);
            }
            let date = rel
                .get("date")
                .and_then(|x| x.as_str())
                .or_else(|| rec.get("first-release-date").and_then(|x| x.as_str()))
                .unwrap_or("");
            out.push(
                "year",
                &date.chars().take(4).collect::<String>(),
                origin::MUSICBRAINZ,
            );
            if let Some(media) = rel
                .get("media")
                .and_then(|m| m.as_array())
                .and_then(|m| m.first())
            {
                if let Some(n) = media
                    .get("track")
                    .and_then(|t| t.as_array())
                    .and_then(|t| t.first())
                    .and_then(|t| t.get("number"))
                    .and_then(|n| n.as_str())
                {
                    out.push("track_no", n, origin::MUSICBRAINZ);
                }
                if let Some(p) = media.get("position").and_then(|p| p.as_u64()) {
                    if p > 1 {
                        out.push("disc_no", &p.to_string(), origin::MUSICBRAINZ);
                    }
                }
            }
            if let Some(id) = rel.get("id").and_then(|x| x.as_str()) {
                q.release_id = id.to_string();
            }
            if let Some(rg) = rel
                .get("release-group")
                .and_then(|g| g.get("id"))
                .and_then(|x| x.as_str())
            {
                q.release_group = rg.to_string();
            }
        }
        if let Some(tag) = rec
            .get("tags")
            .and_then(|t| t.as_array())
            .and_then(|tags| {
                tags.iter()
                    .max_by_key(|t| t.get("count").and_then(|c| c.as_i64()).unwrap_or(0))
            })
            .and_then(|t| t.get("name"))
            .and_then(|n| n.as_str())
        {
            out.push("genre", &title_case(tag), origin::MUSICBRAINZ);
        }
        Ok(())
    }
}

// --- Cover Art Archive ---------------------------------------------------

pub struct CoverArtArchive;

impl Provider for CoverArtArchive {
    fn id(&self) -> &'static str {
        origin::COVERART
    }

    fn lookup(&mut self, http: &Http, q: &mut Query, out: &mut Found) -> Result<(), String> {
        if q.has_cover || !q.fetch_covers || q.release_id.is_empty() {
            return Ok(());
        }
        let mut urls = vec![format!(
            "https://coverartarchive.org/release/{}/front-500",
            q.release_id
        )];
        if !q.release_group.is_empty() {
            let rg = &q.release_group;
            urls.push(format!(
                "https://coverartarchive.org/release-group/{rg}/front-500"
            ));
        }
        for url in urls {
            if let Some(bytes) = http.bytes(&url)? {
                if let Some(key) = crate::covers::store(&bytes, false) {
                    out.cover = Some((key, origin::COVERART));
                    return Ok(());
                }
            }
        }
        Ok(())
    }
}

// --- Worker ----------------------------------------------------------------

pub struct Worker {
    tx: crossbeam_channel::Sender<Query>,
    pub rx: crossbeam_channel::Receiver<(i64, Outcome)>,
    pending: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl Worker {
    pub fn start(repaint: impl Fn() + Send + 'static) -> Self {
        let (tx, rx_q) = crossbeam_channel::unbounded::<Query>();
        let (tx_r, rx) = crossbeam_channel::unbounded();
        let pending = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let p2 = pending.clone();
        std::thread::Builder::new()
            .name("lookup".into())
            .spawn(move || {
                let mut http = Http::new();
                let mut providers = default_providers();
                while let Ok(mut q) = rx_q.recv() {
                    if http.stale() {
                        http = Http::new();
                    }
                    let id = q.track_id;
                    let mut found = Found::default();
                    let mut error = None;
                    for p in providers.iter_mut() {
                        if let Err(e) = p.lookup(&http, &mut q, &mut found) {
                            log::warn!("{} lookup failed: {e}", p.id());
                            error = Some(e);
                        }
                        // Let later providers search with what earlier ones found.
                        for (field, value, _) in &found.fields {
                            match field.as_str() {
                                "artist" if q.artist.is_empty() => q.artist = value.clone(),
                                "title" if q.title.is_empty() => q.title = value.clone(),
                                _ => {}
                            }
                        }
                        if found.cover.is_some() {
                            q.has_cover = true;
                        }
                    }
                    if found.cover.is_none() {
                        if let Some((url, square, from)) = found.fallback_cover.take() {
                            let bytes = http
                                .bytes(&url.replace("hqdefault", "maxresdefault"))
                                .ok()
                                .flatten()
                                .or_else(|| http.bytes(&url).ok().flatten());
                            if let Some(key) = bytes.and_then(|b| crate::covers::store(&b, square))
                            {
                                found.cover = Some((key, from));
                            }
                        }
                    }
                    let outcome = if !found.is_empty() {
                        Outcome::Found(found)
                    } else if let Some(e) = error {
                        Outcome::Failed(e)
                    } else {
                        Outcome::NothingFound
                    };
                    p2.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
                    if tx_r.send((id, outcome)).is_err() {
                        return;
                    }
                    repaint();
                }
            })
            .expect("spawn lookup thread");
        Self { tx, rx, pending }
    }

    pub fn submit(&self, q: Query) {
        self.pending
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let _ = self.tx.send(q);
    }

    pub fn pending(&self) -> usize {
        self.pending.load(std::sync::atomic::Ordering::Relaxed)
    }
}
