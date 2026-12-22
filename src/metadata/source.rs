//! Working out where a file came from (YouTube, SoundCloud, Bandcamp, ...).
//!
//! Downloaders leave clues: yt-dlp writes `<name>.info.json` next to the file
//! when asked, puts the page URL in a `purl`/comment tag with
//! `--embed-metadata`, and its default file name ends in `[<video id>]`.
//! spotDL and others put a URL in the comment tag.

/// (kind id, matching host fragment). Kind ids have labels under
/// `source.kind.<id>` in the locale files.
const HOSTS: &[(&str, &str)] = &[
    ("youtube_music", "music.youtube.com"),
    ("youtube", "youtube.com"),
    ("youtube", "youtu.be"),
    ("soundcloud", "soundcloud.com"),
    ("bandcamp", "bandcamp.com"),
    ("spotify", "open.spotify.com"),
    ("apple_music", "music.apple.com"),
    ("deezer", "deezer.com"),
    ("tidal", "tidal.com"),
    ("bilibili", "bilibili.com"),
    ("niconico", "nicovideo.jp"),
    ("vimeo", "vimeo.com"),
    ("archive", "archive.org"),
];

pub fn kind_from_url(url: &str) -> Option<&'static str> {
    let lower = url.to_lowercase();
    let host = lower
        .split("://")
        .nth(1)
        .unwrap_or(&lower)
        .split('/')
        .next()
        .unwrap_or("");
    HOSTS
        .iter()
        .find(|(_, h)| host == *h || host.ends_with(&format!(".{h}")))
        .map(|(k, _)| *k)
}

/// Maps a yt-dlp `extractor_key` to a kind id.
pub fn kind_from_extractor(extractor: &str) -> String {
    let e = extractor.to_lowercase();
    for (kind, needle) in [
        ("youtube", "youtube"),
        ("soundcloud", "soundcloud"),
        ("bandcamp", "bandcamp"),
        ("bilibili", "bilibili"),
        ("niconico", "niconico"),
        ("vimeo", "vimeo"),
    ] {
        if e.contains(needle) {
            return kind.to_string();
        }
    }
    e
}

/// First http(s) URL in a block of text.
pub fn find_url(text: &str) -> Option<String> {
    let start = text.find("https://").or_else(|| text.find("http://"))?;
    let rest = &text[start..];
    let end = rest
        .find(|c: char| {
            c.is_whitespace() || c == '"' || c == '<' || c == '>' || c == ')' || c == ']'
        })
        .unwrap_or(rest.len());
    Some(rest[..end].trim_end_matches(['.', ',']).to_string())
}

fn is_yt_id(s: &str) -> bool {
    s.len() == 11
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Video id from a YouTube URL.
pub fn youtube_id(url: &str) -> Option<String> {
    let u = url.trim();
    if let Some(i) = u.find("youtu.be/") {
        let id: String = u[i + 9..].chars().take(11).collect();
        return is_yt_id(&id).then_some(id);
    }
    for key in ["v=", "/shorts/", "/embed/", "/live/"] {
        if let Some(i) = u.find(key) {
            let id: String = u[i + key.len()..].chars().take(11).collect();
            if is_yt_id(&id) {
                return Some(id);
            }
        }
    }
    None
}

/// yt-dlp's default name is `Title [VIDEOID].ext`. Returns (title part, id).
pub fn split_bracket_id(stem: &str) -> (String, Option<String>) {
    let s = stem.trim_end();
    if s.ends_with(']') {
        if let Some(open) = s.rfind('[') {
            let inner = &s[open + 1..s.len() - 1];
            if is_yt_id(inner) {
                return (s[..open].trim_end().to_string(), Some(inner.to_string()));
            }
        }
    }
    (s.to_string(), None)
}

pub fn youtube_url(id: &str) -> String {
    format!("https://www.youtube.com/watch?v={id}")
}

/// Guesses artist and title from text like "Artist - Title (Official Video)".
pub fn split_artist_title(text: &str) -> (Option<String>, String) {
    let cleaned = strip_video_noise(text);
    for sep in [" - ", " – ", " — ", " | ", "｜", " / "] {
        if let Some(i) = cleaned.find(sep) {
            let a = cleaned[..i].trim();
            let t = cleaned[i + sep.len()..].trim();
            if !a.is_empty() && !t.is_empty() {
                return (Some(a.to_string()), t.to_string());
            }
        }
    }
    (None, cleaned.trim().to_string())
}

/// Removes things like "(Official Music Video)", "[Lyrics]", "【MV】".
pub fn strip_video_noise(text: &str) -> String {
    const NOISE: &[&str] = &[
        "official",
        "video",
        "audio",
        "lyric",
        "lyrics",
        "mv",
        "m/v",
        "hd",
        "4k",
        "visualizer",
        "visualiser",
        "music video",
        "full album",
        "explicit",
        "clean",
        "remastered audio",
        "pv",
    ];
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let close = match c {
            '(' => Some(')'),
            '[' => Some(']'),
            '【' => Some('】'),
            _ => None,
        };
        if let Some(close) = close {
            let inner: String = chars.clone().take_while(|&x| x != close).collect();
            let lower = inner.to_lowercase();
            if NOISE.iter().any(|n| {
                lower
                    .split(|ch: char| !ch.is_alphanumeric() && ch != '/')
                    .any(|w| w == *n)
                    || lower == *n
            }) {
                // Skip the group and its closing bracket.
                for x in chars.by_ref() {
                    if x == close {
                        break;
                    }
                }
                continue;
            }
        }
        out.push(c);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Strips a leading track number such as "01 - ", "1. ", "03 ".
pub fn strip_track_number(stem: &str) -> (Option<u32>, String) {
    let digits: String = stem.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() || digits.len() > 3 {
        return (None, stem.to_string());
    }
    let rest = &stem[digits.len()..];
    // "7 Rings" is a title, "07 Rings" or "7. Rings" is a numbered file.
    let numbered = digits.len() >= 2
        || rest.starts_with('.')
        || rest.starts_with(" -")
        || rest.starts_with('-')
        || rest.starts_with('_');
    if !numbered {
        return (None, stem.to_string());
    }
    let trimmed = rest
        .trim_start_matches([' ', '.', '-', '_', ')'])
        .to_string();
    if trimmed.len() == rest.len() || trimmed.is_empty() {
        return (None, stem.to_string());
    }
    (digits.parse().ok(), trimmed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids() {
        assert_eq!(
            youtube_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=1").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            youtube_id("https://youtu.be/dQw4w9WgXcQ").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        let (t, id) = split_bracket_id("Never Gonna Give You Up [dQw4w9WgXcQ]");
        assert_eq!(t, "Never Gonna Give You Up");
        assert_eq!(id.as_deref(), Some("dQw4w9WgXcQ"));
    }

    #[test]
    fn titles() {
        let (a, t) =
            split_artist_title("Rick Astley - Never Gonna Give You Up (Official Music Video)");
        assert_eq!(a.as_deref(), Some("Rick Astley"));
        assert_eq!(t, "Never Gonna Give You Up");
        assert_eq!(strip_video_noise("Song [Lyrics] (Live)"), "Song (Live)");
        assert_eq!(
            strip_track_number("03 - Song"),
            (Some(3), "Song".to_string())
        );
        assert_eq!(strip_track_number("1979"), (None, "1979".to_string()));
    }

    #[test]
    fn hosts() {
        assert_eq!(
            kind_from_url("https://music.youtube.com/watch?v=x"),
            Some("youtube_music")
        );
        assert_eq!(
            kind_from_url("https://artist.bandcamp.com/track/y"),
            Some("bandcamp")
        );
        assert_eq!(
            find_url("Downloaded from https://soundcloud.com/a/b."),
            Some("https://soundcloud.com/a/b".into())
        );
    }
}
