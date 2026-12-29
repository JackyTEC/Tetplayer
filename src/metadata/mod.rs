//! Reading details out of music files.
//!
//! Order of trust for each field, highest first:
//! 1. the file's own tags,
//! 2. a yt-dlp `.info.json` sidecar,
//! 3. the file name ("Artist - Title [id].ext", "03 - Title.flac").
//!
//! Online lookups (`online.rs`) only fill what is still empty afterwards.

pub mod online;
pub mod quality;
pub mod source;
pub mod tags;

use lofty::prelude::*;
use std::path::{Path, PathBuf};

use crate::library::track::origin;
use crate::library::{now, Track};

pub const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "m4a", "mp4", "aac", "alac", "ogg", "oga", "opus", "wav", "wave", "aif", "aiff",
    "aifc", "webm", "mka", "caf",
];

pub fn is_audio(path: &Path) -> bool {
    // macOS leaves `._Song.mp3` files next to songs on USB sticks and network
    // drives. They hold Finder details, not sound.
    if path
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with("._"))
    {
        return false;
    }
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| AUDIO_EXTENSIONS.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

fn container_name(ext: &str) -> &'static str {
    match ext {
        "mp3" => "MPEG audio",
        "flac" => "FLAC",
        "m4a" | "mp4" | "alac" => "MPEG-4",
        "aac" => "ADTS",
        "ogg" | "oga" | "opus" => "Ogg",
        "wav" | "wave" => "WAVE",
        "aif" | "aiff" | "aifc" => "AIFF",
        "webm" => "WebM",
        "mka" => "Matroska",
        "caf" => "Core Audio",
        _ => "",
    }
}

fn tag_type_name(t: lofty::tag::TagType) -> &'static str {
    use lofty::tag::TagType::*;
    match t {
        Ape => "APE",
        Id3v1 => "ID3v1",
        Id3v2 => "ID3v2",
        Mp4Ilst => "MP4",
        VorbisComments => "Vorbis comments",
        RiffInfo => "RIFF INFO",
        AiffText => "AIFF text",
        _ => "other",
    }
}

fn set_if_empty(t: &mut Track, field: &str, value: &str, from: &str) {
    let v = value.trim();
    if v.is_empty() || !t.get_field(field).is_empty() {
        return;
    }
    if t.set_field(field, v) {
        t.origins.insert(field.to_string(), from.to_string());
    }
}

pub struct ReadResult {
    pub track: Track,
    /// Raw cover bytes and whether they should be cropped to a square
    /// (video thumbnails).
    pub cover: Option<(Vec<u8>, bool, &'static str)>,
}

/// Reads everything we can learn about a file without the network.
pub fn read(path: &Path) -> ReadResult {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let mut t = Track {
        path: path.to_path_buf(),
        added_at: now(),
        container: container_name(&ext).to_string(),
        ..Default::default()
    };
    let mut cover: Option<(Vec<u8>, bool, &'static str)> = None;

    if let Ok(md) = std::fs::metadata(path) {
        t.file_size = md.len();
        t.modified = md
            .modified()
            .ok()
            .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        // Without a date in the file, the best guess at when the song
        // arrived is when the file was created on this computer.
        if let Some(created) = md
            .created()
            .ok()
            .and_then(|c| c.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .filter(|&c| c > 0 && c < t.added_at)
        {
            t.added_at = created;
            t.origins.insert("added_at".into(), "file".into());
        }
    }

    if let Some(p) = crate::player::source::probe(path) {
        t.codec = p.codec;
        t.lossless = p.lossless;
        t.sample_rate = p.sample_rate;
        t.channels = p.channels;
        t.bit_depth = p.bit_depth;
        t.duration_ms = p.duration_ms.unwrap_or(0);
    }

    let mut urls: Vec<String> = Vec::new();

    match lofty::read_from_path(path) {
        Ok(tagged) => {
            let props = tagged.properties();
            let d = props.duration().as_millis() as u64;
            if d > 0 {
                t.duration_ms = d;
            }
            t.bitrate_kbps = props
                .audio_bitrate()
                .or(props.overall_bitrate())
                .filter(|b| *b > 0);
            t.sample_rate = props.sample_rate().or(t.sample_rate);
            t.channels = props.channels().or(t.channels);
            if t.lossless {
                t.bit_depth = props.bit_depth().or(t.bit_depth);
            }

            let names: Vec<&str> = tagged
                .tags()
                .iter()
                .map(|tag| tag_type_name(tag.tag_type()))
                .collect();
            t.tag_formats = names.join(", ");

            // Primary tag first, then the rest fill any gaps.
            let mut tags: Vec<&lofty::tag::Tag> = Vec::new();
            if let Some(p) = tagged.primary_tag() {
                tags.push(p);
            }
            for tag in tagged.tags() {
                if !tags.iter().any(|x| std::ptr::eq(*x, tag)) {
                    tags.push(tag);
                }
            }
            for tag in &tags {
                set_if_empty(
                    &mut t,
                    "title",
                    tag.title().as_deref().unwrap_or(""),
                    origin::TAGS,
                );
                set_if_empty(
                    &mut t,
                    "artist",
                    tag.artist().as_deref().unwrap_or(""),
                    origin::TAGS,
                );
                set_if_empty(
                    &mut t,
                    "album",
                    tag.album().as_deref().unwrap_or(""),
                    origin::TAGS,
                );
                set_if_empty(
                    &mut t,
                    "album_artist",
                    tag.get_string(&ItemKey::AlbumArtist).unwrap_or(""),
                    origin::TAGS,
                );
                set_if_empty(
                    &mut t,
                    "genre",
                    tag.genre().as_deref().unwrap_or(""),
                    origin::TAGS,
                );
                set_if_empty(
                    &mut t,
                    "comment",
                    tag.comment().as_deref().unwrap_or(""),
                    origin::TAGS,
                );
                if t.year.is_none() {
                    let y = tag
                        .year()
                        .map(|y| y.to_string())
                        .or_else(|| tag.get_string(&ItemKey::RecordingDate).map(String::from))
                        .or_else(|| {
                            tag.get_string(&ItemKey::OriginalReleaseDate)
                                .map(String::from)
                        })
                        .unwrap_or_default();
                    set_if_empty(&mut t, "year", &y, origin::TAGS);
                }
                if t.track_no.is_none() {
                    t.track_no = tag.track();
                }
                if t.disc_no.is_none() {
                    t.disc_no = tag.disk();
                }
                if t.replaygain_db.is_none() {
                    t.replaygain_db = tag.get_string(&ItemKey::ReplayGainTrackGain).and_then(|s| {
                        s.trim()
                            .trim_end_matches("dB")
                            .trim_end_matches("db")
                            .trim()
                            .parse()
                            .ok()
                    });
                }
                if t.musicbrainz_id.is_empty() {
                    if let Some(id) = tag.get_string(&ItemKey::MusicBrainzRecordingId) {
                        t.musicbrainz_id = id.to_string();
                    }
                }
                let found = tags::read_extras(tag);
                if let Some(ts) = found.added {
                    t.added_at = ts;
                    t.origins.insert("added_at".into(), origin::TAGS.into());
                }
                if let Some(u) = found.url {
                    // A dedicated link field beats a URL found in a comment.
                    urls.insert(0, u);
                }
                if let Some(up) = found.uploader {
                    if t.source_uploader.is_empty() {
                        t.source_uploader = up;
                        t.origins
                            .insert("source_uploader".into(), origin::TAGS.into());
                    }
                }
                for item in tag.items() {
                    let text = match item.value() {
                        lofty::tag::ItemValue::Text(s) | lofty::tag::ItemValue::Locator(s) => {
                            s.as_str()
                        }
                        _ => continue,
                    };
                    if let Some(u) = source::find_url(text) {
                        urls.push(u);
                    }
                }
                if cover.is_none() {
                    let pics = tag.pictures();
                    let front = pics
                        .iter()
                        .find(|p| p.pic_type() == lofty::picture::PictureType::CoverFront)
                        .or_else(|| pics.first());
                    if let Some(p) = front {
                        cover = Some((p.data().to_vec(), false, origin::TAGS));
                    }
                }
            }
        }
        Err(e) => log::debug!("no tags in {}: {e}", path.display()),
    }

    if t.bitrate_kbps.is_none() && t.duration_ms > 0 {
        t.bitrate_kbps = Some((t.file_size * 8 / t.duration_ms) as u32);
    }

    // yt-dlp sidecar
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let info_path = path.with_file_name(format!("{stem}.info.json"));
    if let Some(info) = std::fs::read_to_string(&info_path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
    {
        let s = |k: &str| {
            info.get(k)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        };
        let title = s("track");
        let artist = {
            let a = s("artist");
            if a.is_empty() {
                s("creator")
            } else {
                a
            }
        };
        if !title.is_empty() {
            set_if_empty(&mut t, "title", &title, origin::YTDLP);
        }
        set_if_empty(&mut t, "artist", &artist, origin::YTDLP);
        set_if_empty(&mut t, "album", &s("album"), origin::YTDLP);
        set_if_empty(&mut t, "album_artist", &s("album_artist"), origin::YTDLP);
        set_if_empty(&mut t, "genre", &s("genre"), origin::YTDLP);
        let year = info
            .get("release_year")
            .and_then(|v| v.as_i64())
            .map(|y| y.to_string())
            .unwrap_or_else(|| s("release_date").chars().take(4).collect::<String>())
            .to_string();
        let year = if year.is_empty() {
            s("upload_date").chars().take(4).collect()
        } else {
            year
        };
        set_if_empty(&mut t, "year", &year, origin::YTDLP);
        let url = s("webpage_url");
        if !url.is_empty() {
            t.source_url = url;
            t.origins.insert("source_url".into(), origin::YTDLP.into());
        }
        let uploader = {
            let u = s("channel");
            if u.is_empty() {
                s("uploader")
            } else {
                u
            }
        };
        if !uploader.is_empty() {
            t.source_uploader = uploader.clone();
            t.origins
                .insert("source_uploader".into(), origin::YTDLP.into());
        }
        let ex = s("extractor_key");
        if !ex.is_empty() {
            t.source_kind = source::kind_from_extractor(&ex);
        }
        // No song title? Use the video title, cleaned up.
        if t.title.is_empty() {
            let (a, ti) = source::split_artist_title(&s("title"));
            set_if_empty(&mut t, "title", &ti, origin::YTDLP);
            if let Some(a) = a {
                set_if_empty(&mut t, "artist", &a, origin::YTDLP);
            }
        }
        if t.artist.is_empty() {
            let up = uploader.trim_end_matches(" - Topic").to_string();
            set_if_empty(&mut t, "artist", &up, origin::YTDLP);
        }
    }

    // URL found in tags
    if t.source_url.is_empty() {
        if let Some(u) = urls
            .iter()
            .find(|u| source::kind_from_url(u).is_some())
            .or(urls.first())
        {
            t.source_url = u.clone();
            t.origins.insert("source_url".into(), origin::TAGS.into());
        }
    }

    // File name
    let (name_part, yt_id) = source::split_bracket_id(&stem);
    if t.source_url.is_empty() {
        if let Some(id) = &yt_id {
            t.source_url = source::youtube_url(id);
            t.origins
                .insert("source_url".into(), origin::FILENAME.into());
        }
    }
    if t.title.is_empty() {
        let (num, rest) = source::strip_track_number(&name_part);
        let (artist, title) = source::split_artist_title(&rest);
        set_if_empty(&mut t, "title", &title, origin::FILENAME);
        if let Some(a) = artist {
            set_if_empty(&mut t, "artist", &a, origin::FILENAME);
        }
        if t.track_no.is_none() && num.is_some() && t.album.is_empty() {
            t.track_no = num;
        }
    }

    if t.source_kind.is_empty() && !t.source_url.is_empty() {
        t.source_kind = source::kind_from_url(&t.source_url)
            .unwrap_or("web")
            .to_string();
    }

    tidy_video_title(&mut t);

    // Cover art next to the file
    if cover.is_none() {
        cover = folder_cover(path, &stem);
    }

    ReadResult { track: t, cover }
}

/// Video downloads often carry the video title ("Artist - Song (Official
/// Video)") as the song title and the channel as the artist. Split those.
pub fn tidy_video_title(t: &mut Track) {
    let from_video = matches!(
        t.source_kind.as_str(),
        "youtube" | "youtube_music" | "bilibili" | "niconico" | "vimeo"
    );
    if !from_video {
        return;
    }
    if t.artist.ends_with(" - Topic") {
        t.artist = t.artist.trim_end_matches(" - Topic").to_string();
    }
    let artist_is_channel = t.artist.is_empty()
        || t.artist.eq_ignore_ascii_case(&t.source_uploader)
        || t.artist.to_lowercase().ends_with("vevo");
    let (a, title) = source::split_artist_title(&t.title);
    if let (Some(a), true) = (a, artist_is_channel) {
        t.artist = a;
        t.title = title;
        let o = t
            .origins
            .get("title")
            .cloned()
            .unwrap_or_else(|| origin::FILENAME.into());
        t.origins.insert("artist".into(), o);
    } else {
        let cleaned = source::strip_video_noise(&t.title);
        if !cleaned.is_empty() {
            t.title = cleaned;
        }
    }
}

fn folder_cover(path: &Path, stem: &str) -> Option<(Vec<u8>, bool, &'static str)> {
    let dir = path.parent()?;
    // yt-dlp --write-thumbnail saves "<name>.webp" / ".jpg" next to the audio.
    for ext in ["jpg", "jpeg", "png", "webp"] {
        let p = dir.join(format!("{stem}.{ext}"));
        if let Ok(b) = std::fs::read(&p) {
            return Some((b, true, origin::YTDLP));
        }
    }
    let names = ["cover", "folder", "front", "album", "albumart", "artwork"];
    let entries = std::fs::read_dir(dir).ok()?;
    let mut best: Option<PathBuf> = None;
    for e in entries.flatten() {
        let p = e.path();
        let Some(ext) = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
        else {
            continue;
        };
        if !["jpg", "jpeg", "png", "webp"].contains(&ext.as_str()) {
            continue;
        }
        let name = p
            .file_stem()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if names.iter().any(|n| {
            name == *n || name.starts_with(&format!("{n}_")) || name.starts_with(&format!("{n} "))
        }) {
            best = Some(p);
            break;
        }
    }
    best.and_then(|p| std::fs::read(p).ok())
        .map(|b| (b, false, origin::FOLDER))
}
