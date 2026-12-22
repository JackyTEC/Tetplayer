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
//!
//! `PURL` is what yt-dlp writes, so files from either tool read the same.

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

/// Reads the link and channel from the extra fields, if present.
/// Returns (url, uploader).
pub fn read_extras(tag: &Tag) -> (Option<String>, Option<String>) {
    let mut url = None;
    let mut uploader = None;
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
            "PURL" | "URL" | "WEBPAGE_URL" if url.is_none() => url = Some(value),
            "UPLOADER" | "CHANNEL" if uploader.is_none() => uploader = Some(value),
            _ => {}
        }
    }
    (url, uploader)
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

    if extras.source {
        if tt == TagType::Id3v2 {
            // WOAS is the standard frame; many tools also look for TXXX:PURL.
            tag.remove_key(&ItemKey::AudioSourceUrl);
            if !t.source_url.is_empty() {
                tag.insert(TagItem::new(
                    ItemKey::AudioSourceUrl,
                    ItemValue::Locator(t.source_url.clone()),
                ));
            }
        }
        if tt == TagType::Ape {
            put(tag, custom_key(tt, "PURL"), &t.source_url);
            put(tag, custom_key(tt, "UPLOADER"), &t.source_uploader);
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

    if tt == TagType::Id3v2 && extras.source {
        // The generic tag cannot express TXXX frames, so finish in ID3v2 terms.
        let mut id3: Id3v2Tag = tag.clone().into();
        for (desc, value) in [("PURL", &t.source_url), ("UPLOADER", &t.source_uploader)] {
            if value.trim().is_empty() {
                id3.remove_user_text(desc);
            } else {
                id3.insert_user_text(desc.to_string(), value.trim().to_string());
            }
        }
        return id3
            .save_to_path(&t.path, WriteOptions::default())
            .map_err(|e| e.to_string());
    }
    if tt == TagType::VorbisComments && extras.source {
        use lofty::ogg::VorbisComments;
        let mut vc: VorbisComments = tag.clone().into();
        for (key, value) in [("PURL", &t.source_url), ("UPLOADER", &t.source_uploader)] {
            let _ = vc.remove(key).count();
            if !value.trim().is_empty() {
                vc.insert(key.to_string(), value.trim().to_string());
            }
        }
        return vc
            .save_to_path(&t.path, WriteOptions::default())
            .map_err(|e| e.to_string());
    }
    if tt == TagType::Mp4Ilst && extras.source {
        // Same for MP4 freeform atoms.
        use lofty::mp4::{Atom, AtomData, AtomIdent, Ilst};
        let mut ilst: Ilst = tag.clone().into();
        for (name, value) in [("PURL", &t.source_url), ("UPLOADER", &t.source_uploader)] {
            let ident = AtomIdent::Freeform {
                mean: "com.apple.iTunes".into(),
                name: name.into(),
            };
            let _ = ilst.remove(&ident).count();
            if !value.trim().is_empty() {
                ilst.insert(Atom::new(ident, AtomData::UTF8(value.trim().to_string())));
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
    /// set SLOP_TAG_SAMPLES to a folder with one.mp3, one.m4a, one.opus, one.flac.
    #[test]
    fn round_trip() {
        let Ok(dir) = std::env::var("SLOP_TAG_SAMPLES") else {
            return;
        };
        for name in ["one.mp3", "one.m4a", "one.opus", "one.flac"] {
            let src = Path::new(&dir).join(name);
            let tmp = std::env::temp_dir().join(format!("slop-rt-{name}"));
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
            assert!(r.cover.is_some(), "{name}");
        }
    }
}
