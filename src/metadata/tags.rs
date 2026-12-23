//! Writing details into the music file itself, so they travel with it.
//!
//! Standard fields (title, artist, album, ...) and the front cover go in the
//! usual places every player reads. Two extras have no standard field in
//! most formats, so they use the names other tools already use:
//!
//! | Detail   | ID3v2 (MP3)          | Vorbis (FLAC, Ogg, Opus) | MP4 (M4A)                        | APE      |
//! |----------|----------------------|--------------------------|----------------------------------|----------|
//! | Link     | `WOAS` + TXXX `PURL` | `PURL`                   | `----:com.apple.iTunes:PURL`     | `PURL`   |
//! | Channel  | TXXX `UPLOADER`      | `UPLOADER`               | `----:com.apple.iTunes:UPLOADER` | `UPLOADER` |
//! | Added    | TXXX `DATE_ADDED`    | `DATE_ADDED`             | `----:com.apple.iTunes:DATE_ADDED` | `DATE_ADDED` |
//!
//! `PURL` is what yt-dlp writes, so files from either tool read the same.
//! `DATE_ADDED` is when the song first came into Tetplayer, as UTC in
//! ISO 8601 (`2026-12-22T07:12:00Z`), so it survives moving the file or
//! starting a new library.

use lofty::config::WriteOptions;
use lofty::id3::v2::Id3v2Tag;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::prelude::*;
use lofty::tag::{ItemValue, Tag, TagItem, TagType};
use std::path::Path;

use crate::library::Track;

/// Formats lofty cannot write tags into.
pub fn can_hold_tags(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    !matches!(ext.as_str(), "webm" | "mka" | "caf")
}

fn custom_key(tag_type: TagType, name: &str) -> ItemKey {
    match tag_type {
        TagType::Mp4Ilst => ItemKey::Unknown(format!("----:com.apple.iTunes:{name}")),
        _ => ItemKey::Unknown(name.to_string()),
    }
}

fn put(tag: &mut Tag, key: ItemKey, value: &str) {
    if value.trim().is_empty() {
        tag.remove_key(&key);
    } else {
        tag.insert_text(key, value.trim().to_string());
    }
}

/// Extra fields found in a file.
#[derive(Default)]
pub struct Found {
    pub url: Option<String>,
    pub uploader: Option<String>,
    /// Unix seconds.
    pub added: Option<i64>,
}

/// Reads the link, channel and date added from the extra fields, if present.
pub fn read_extras(tag: &Tag) -> Found {
    let mut found = Found::default();
    for item in tag.items() {
        let key = match item.key() {
            ItemKey::Unknown(k) => k.rsplit(':').next().unwrap_or(k).to_uppercase(),
            ItemKey::AudioSourceUrl => "PURL".into(),
            _ => continue,
        };
        let value = match item.value() {
            ItemValue::Text(s) | ItemValue::Locator(s) => s.trim().to_string(),
            _ => continue,
        };
        if value.is_empty() {
            continue;
        }
        match key.as_str() {
            "PURL" | "URL" | "WEBPAGE_URL" if found.url.is_none() => found.url = Some(value),
            "UPLOADER" | "CHANNEL" if found.uploader.is_none() => found.uploader = Some(value),
            "DATE_ADDED" if found.added.is_none() => found.added = parse_time(&value),
            _ => {}
        }
    }
    found
}

/// Formats Unix seconds as `2026-12-22T07:12:00Z`.
pub fn format_time(ts: i64) -> String {
    let days = ts.div_euclid(86_400);
    let secs = ts.rem_euclid(86_400);
    // Days to a civil date (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

/// Reads `2026-12-22T07:12:00Z`, `2026-12-22 07:12:00` or `2026-12-22`
/// (taken as UTC) back into Unix seconds.
pub fn parse_time(s: &str) -> Option<i64> {
    let s = s.trim().trim_end_matches('Z');
    let (date, time) = match s.split_once(['T', ' ']) {
        Some((d, t)) => (d, t),
        None => (s, "00:00:00"),
    };
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) || d.next().is_some() {
        return None;
    }
    let mut t = time
        .split(':')
        .map(|p| p.split('.').next()?.parse::<i64>().ok());
    let hh = t.next().flatten().unwrap_or(0);
    let mm = t.next().flatten().unwrap_or(0);
    let ss = t.next().flatten().unwrap_or(0);
    // Civil date to days.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hh * 3600 + mm * 60 + ss)
}

/// What to write besides the editable fields.
#[derive(Default)]
pub struct Extras<'a> {
    /// JPEG or PNG bytes for the front cover.
    pub cover: Option<&'a [u8]>,
    /// Write `source_url` and `source_uploader` too.
    pub source: bool,
}

/// Writes the editable fields (and optionally cover and source) of `t`
/// into its file.
pub fn write(t: &Track, extras: Extras) -> Result<(), String> {
    if !can_hold_tags(&t.path) {
        return Err("this file type cannot hold tags".into());
    }
    let mut tagged = lofty::read_from_path(&t.path).map_err(|e| e.to_string())?;
    if tagged.primary_tag().is_none() {
        let tt: TagType = tagged.primary_tag_type();
        tagged.insert_tag(Tag::new(tt));
    }
    let tag = tagged.primary_tag_mut().ok_or("no tag")?;
    let tt = tag.tag_type();

    put(tag, ItemKey::TrackTitle, &t.title);
    put(tag, ItemKey::TrackArtist, &t.artist);
    put(tag, ItemKey::AlbumTitle, &t.album);
    put(tag, ItemKey::AlbumArtist, &t.album_artist);
    put(tag, ItemKey::Genre, &t.genre);
    put(tag, ItemKey::Comment, &t.comment);
    match t.year {
        Some(y) => tag.set_year(y as u32),
        None => tag.remove_year(),
    }
    match t.track_no {
        Some(n) => tag.set_track(n),
        None => tag.remove_track(),
    }
    match t.disc_no {
        Some(n) => tag.set_disk(n),
        None => tag.remove_disk(),
    }

    if extras.source && tt == TagType::Id3v2 {
        // WOAS is the standard frame; many tools also look for TXXX:PURL.
        tag.remove_key(&ItemKey::AudioSourceUrl);
        if !t.source_url.is_empty() {
            tag.insert(TagItem::new(
                ItemKey::AudioSourceUrl,
                ItemValue::Locator(t.source_url.clone()),
            ));
        }
    }

    // Free-form fields, written in each format's own way below.
    let mut custom: Vec<(&str, String)> = Vec::new();
    if extras.source {
        custom.push(("PURL", t.source_url.trim().to_string()));
        custom.push(("UPLOADER", t.source_uploader.trim().to_string()));
    }
    if t.added_at > 0 {
        custom.push(("DATE_ADDED", format_time(t.added_at)));
    }
    if tt == TagType::Ape {
        for (name, value) in &custom {
            put(tag, custom_key(tt, name), value);
        }
    }

    if let Some(bytes) = extras.cover {
        let mime = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
            MimeType::Png
        } else {
            MimeType::Jpeg
        };
        tag.remove_picture_type(PictureType::CoverFront);
        tag.push_picture(Picture::new_unchecked(
            PictureType::CoverFront,
            Some(mime),
            None,
            bytes.to_vec(),
        ));
    }

    if tt == TagType::Id3v2 && !custom.is_empty() {
        // The generic tag cannot express TXXX frames, so finish in ID3v2 terms.
        let mut id3: Id3v2Tag = tag.clone().into();
        for (desc, value) in custom {
            if value.is_empty() {
                id3.remove_user_text(desc);
            } else {
                id3.insert_user_text(desc.to_string(), value);
            }
        }
        return id3
            .save_to_path(&t.path, WriteOptions::default())
            .map_err(|e| e.to_string());
    }
    if tt == TagType::VorbisComments && !custom.is_empty() {
        use lofty::ogg::VorbisComments;
        let mut vc: VorbisComments = tag.clone().into();
        for (key, value) in custom {
            let _ = vc.remove(key).count();
            if !value.is_empty() {
                vc.insert(key.to_string(), value);
            }
        }
        return vc
            .save_to_path(&t.path, WriteOptions::default())
            .map_err(|e| e.to_string());
    }
    if tt == TagType::Mp4Ilst && !custom.is_empty() {
        // Same for MP4 freeform atoms.
        use lofty::mp4::{Atom, AtomData, AtomIdent, Ilst};
        let mut ilst: Ilst = tag.clone().into();
        for (name, value) in custom {
            let ident = AtomIdent::Freeform {
                mean: "com.apple.iTunes".into(),
                name: name.into(),
            };
            let _ = ilst.remove(&ident).count();
            if !value.is_empty() {
                ilst.insert(Atom::new(ident, AtomData::UTF8(value)));
            }
        }
        return ilst
            .save_to_path(&t.path, WriteOptions::default())
            .map_err(|e| e.to_string());
    }
    tag.save_to_path(&t.path, WriteOptions::default())
        .map_err(|e| e.to_string())
}

/// The file's modification time, for keeping the library in step after a write.
pub fn modified_time(path: &Path) -> Option<i64> {
    std::fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Round-trips every field through each format. Needs sample files:
    /// set TET_TAG_SAMPLES to a folder with one.mp3, one.m4a, one.opus, one.flac.
    #[test]
    fn round_trip() {
        let Ok(dir) = std::env::var("TET_TAG_SAMPLES") else {
            return;
        };
        for name in ["one.mp3", "one.m4a", "one.opus", "one.flac"] {
            let src = Path::new(&dir).join(name);
            let tmp = std::env::temp_dir().join(format!("tet-rt-{name}"));
            std::fs::copy(&src, &tmp).unwrap();
            let t = Track {
                path: tmp.clone(),
                title: "Título 夜".into(),
                artist: "Artist".into(),
                album: "Album".into(),
                album_artist: "Album Artist".into(),
                genre: "Pop".into(),
                year: Some(2019),
                track_no: Some(3),
                source_url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".into(),
                source_uploader: "Some Channel".into(),
                added_at: 1_700_000_000,
                ..Default::default()
            };
            let jpeg = std::fs::read(Path::new(&dir).join("cover.jpg")).unwrap();
            write(
                &t,
                Extras {
                    cover: Some(&jpeg),
                    source: true,
                },
            )
            .unwrap();
            let r = crate::metadata::read(&tmp);
            let g = &r.track;
            eprintln!(
                "{name}: title={} artist={} album={} aa={} genre={} year={:?} track={:?} url={} up={} cover={}",
                g.title, g.artist, g.album, g.album_artist, g.genre, g.year, g.track_no, g.source_url, g.source_uploader,
                r.cover.as_ref().map(|c| c.0.len()).unwrap_or(0)
            );
            assert_eq!(g.title, t.title, "{name}");
            assert_eq!(g.album_artist, t.album_artist, "{name}");
            assert_eq!(g.year, t.year, "{name}");
            assert_eq!(g.source_url, t.source_url, "{name}");
            assert_eq!(g.source_uploader, t.source_uploader, "{name}");
            assert_eq!(g.added_at, t.added_at, "{name}");
            assert!(r.cover.is_some(), "{name}");
        }
    }

    #[test]
    fn dates() {
        for ts in [0, 951_782_400, 1_700_000_000, 1_798_528_320, 4_102_444_799] {
            assert_eq!(parse_time(&format_time(ts)), Some(ts), "{ts}");
        }
        assert_eq!(format_time(1_798_528_320), "2026-12-29T07:12:00Z");
        assert_eq!(parse_time("2026-12-29"), Some(1_798_502_400));
        assert_eq!(parse_time("2026-12-29 07:12:00"), Some(1_798_528_320));
        assert_eq!(parse_time("2026-12-29T07:12:00.123Z"), Some(1_798_528_320));
        assert_eq!(parse_time("yesterday"), None);
        assert_eq!(parse_time("2026-13-01"), None);
    }
}
