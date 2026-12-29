//! Downloading songs with yt-dlp.
//!
//! yt-dlp is a separate program. Tetplayer finds it (Settings path, its own
//! tools folder, then PATH) or installs the official standalone build from
//! GitHub into the tools folder when the user asks. ffmpeg is optional: with
//! it, downloads can be Opus or MP3; without it, the native M4A stream is
//! saved as-is.
//!
//! YouTube signs its download links with JavaScript, so yt-dlp needs a
//! JavaScript runtime for it: Deno or Node.js 22+. Without one, YouTube
//! answers most downloads with HTTP 403. Release builds ship Deno in a
//! `tools` folder next to the program; otherwise Tetplayer can download it.
//!
//! Tags and cover art are written by Tetplayer itself (see
//! `metadata/tags.rs`), so they end up in the file even without ffmpeg.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use crate::library::Track;
use crate::metadata::source;

#[derive(Clone, Debug, Default)]
pub struct Tools {
    pub ytdlp: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
    pub js: Option<JsRuntime>,
}

/// A JavaScript runtime yt-dlp can use to solve YouTube's challenges.
#[derive(Clone, Debug)]
pub struct JsRuntime {
    /// The name yt-dlp knows it by: "deno" or "node".
    pub kind: &'static str,
    pub path: PathBuf,
}

pub fn tools_dir() -> PathBuf {
    let d = crate::paths::data_dir().join("tools");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn exe(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// Where Homebrew and MacPorts put programs. Apps opened from Finder get a
/// short PATH without these.
#[cfg(target_os = "macos")]
const EXTRA_PATHS: &[&str] = &["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"];
#[cfg(not(target_os = "macos"))]
const EXTRA_PATHS: &[&str] = &[];

fn on_path(name: &str) -> Option<PathBuf> {
    let file = exe(name);
    let paths = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&paths)
        .chain(EXTRA_PATHS.iter().map(PathBuf::from))
        .map(|p| p.join(&file))
        .find(|p| p.is_file())
}

/// The `tools` folder that ships next to the program in release builds. In a
/// macOS app, programs belong in `Contents/Helpers`.
fn bundled_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = match crate::paths::bundle_contents(&exe) {
        Some(contents) => contents.join("Helpers"),
        None => exe.parent()?.join("tools"),
    };
    dir.is_dir().then_some(dir)
}

/// A tool shipped with Tetplayer or downloaded into its tools folder.
fn own_copy(name: &str) -> Option<PathBuf> {
    let file = exe(name);
    bundled_dir()
        .map(|d| d.join(&file))
        .filter(|p| p.is_file())
        .or_else(|| Some(tools_dir().join(&file)).filter(|p| p.is_file()))
        .inspect(|p| make_runnable(p))
}

/// True when Tetplayer has a yt-dlp it can rely on: its own copy, or the one
/// chosen in Settings. A yt-dlp found on PATH does not count, since it is
/// often old and, when installed with pip, lacks the YouTube solver scripts
/// and cannot update itself.
pub fn has_own_ytdlp(custom: &str) -> bool {
    let custom = custom.trim();
    (!custom.is_empty() && Path::new(custom).is_file()) || own_copy("yt-dlp").is_some()
}

/// Updates Tetplayer's own yt-dlp if it was last checked more than three
/// days ago, since sites change often. Returns the new version if it ran.
pub fn keep_fresh() -> Option<String> {
    let path = own_copy("yt-dlp")?;
    let stamp = tools_dir().join("yt-dlp.checked");
    let checked = std::fs::metadata(&stamp)
        .or_else(|_| std::fs::metadata(&path))
        .and_then(|m| m.modified())
        .ok()?;
    if checked.elapsed().ok()? < std::time::Duration::from_secs(3 * 86_400) {
        return None;
    }
    let result = update(&path);
    let _ = std::fs::write(&stamp, b"");
    match result {
        Ok(v) => Some(v),
        Err(e) => {
            log::info!("yt-dlp update: {e}");
            None
        }
    }
}

/// Zip files do not keep the executable bit, so set it if it is missing.
fn make_runnable(_path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(md) = std::fs::metadata(_path) {
            if md.permissions().mode() & 0o111 == 0 {
                let mut perms = md.permissions();
                perms.set_mode(perms.mode() | 0o755);
                let _ = std::fs::set_permissions(_path, perms);
            }
        }
    }
}

/// Looks for yt-dlp and ffmpeg. `custom` is the path from Settings.
pub fn find(custom: &str) -> Tools {
    let ytdlp = Some(PathBuf::from(custom.trim()))
        .filter(|p| !custom.trim().is_empty() && p.is_file())
        .or_else(|| own_copy("yt-dlp"))
        .or_else(|| on_path("yt-dlp"));
    let ffmpeg = own_copy("ffmpeg").or_else(|| on_path("ffmpeg"));
    // Deno is what yt-dlp recommends; Node works too.
    let js = own_copy("deno")
        .or_else(|| on_path("deno"))
        .map(|path| JsRuntime { kind: "deno", path })
        .or_else(|| {
            on_path("node")
                .filter(|p| node_is_new_enough(p))
                .map(|path| JsRuntime { kind: "node", path })
        });
    Tools { ytdlp, ffmpeg, js }
}

/// yt-dlp needs Node.js 22 or newer and ignores older ones.
fn node_is_new_enough(node: &Path) -> bool {
    command(node)
        .arg("--version")
        .output()
        .ok()
        .and_then(|o| {
            // "v22.11.0"
            let v = String::from_utf8_lossy(&o.stdout);
            v.trim()
                .trim_start_matches('v')
                .split('.')
                .next()?
                .parse::<u32>()
                .ok()
        })
        .is_some_and(|major| major >= 22)
}

impl JsRuntime {
    pub fn name(&self) -> &'static str {
        if self.kind == "deno" {
            "Deno"
        } else {
            "Node.js"
        }
    }
}

/// yt-dlp's full output from the last failed run, kept so it can be copied
/// into a bug report.
pub fn log_path() -> PathBuf {
    crate::paths::data_dir().join("yt-dlp.log")
}

/// Saves yt-dlp's output after a failure, with the proxy address (which can
/// hold a password) taken out.
fn save_log(what: &str, stderr: &str) {
    let mut text = format!("{what}\n\n{stderr}");
    let proxy = crate::metadata::online::proxy();
    if !proxy.is_empty() {
        text = text.replace(&proxy, "<proxy>");
    }
    if let Err(e) = std::fs::write(log_path(), text) {
        log::warn!("Could not save the yt-dlp log: {e}");
    }
}

/// True for YouTube and YouTube Music links.
pub fn is_youtube(url: &str) -> bool {
    let host = url
        .trim()
        .split("://")
        .nth(1)
        .unwrap_or(url)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    host == "youtu.be" || host == "youtube.com" || host.ends_with(".youtube.com")
}

/// True for the errors YouTube gives when it refuses a download.
pub fn is_forbidden(error: &str) -> bool {
    error.contains("403")
}

/// A command that does not flash a console window on Windows and talks UTF-8.
fn command(program: &Path) -> Command {
    let mut c = Command::new(program);
    c.env("PYTHONIOENCODING", "utf-8").env("PYTHONUTF8", "1");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

fn common_args(c: &mut Command, tools: &Tools) {
    c.args(["--no-playlist", "--encoding", "utf-8"]);
    if let Some(js) = &tools.js {
        c.arg("--js-runtimes")
            .arg(format!("{}:{}", js.kind, js.path.display()));
    }
    let proxy = crate::metadata::online::proxy();
    if !proxy.is_empty() {
        c.args(["--proxy", &proxy]);
    }
}

/// What yt-dlp knows about a video, plus its thumbnail.
#[derive(Clone, Debug, Default)]
pub struct VideoInfo {
    pub id: String,
    pub url: String,
    pub extractor: String,
    pub title: String,
    pub channel: String,
    pub artist: String,
    pub track: String,
    pub album: String,
    pub album_artist: String,
    pub genre: String,
    pub track_number: Option<u32>,
    pub release_year: Option<i32>,
    pub upload_year: Option<i32>,
    pub description: String,
    pub duration_s: f64,
    pub thumbnail: Option<Vec<u8>>,
    /// Set when the link was opened from a playlist (a YouTube Music album,
    /// for example).
    pub playlist_title: String,
    pub playlist_channel: String,
    /// 1-based position of this video in the playlist.
    pub playlist_index: Option<u32>,
}

fn s(v: &serde_json::Value, k: &str) -> String {
    match v.get(k) {
        Some(serde_json::Value::String(x)) => x.trim().to_string(),
        // Newer yt-dlp versions give lists for artists and similar.
        Some(serde_json::Value::Array(a)) => a
            .iter()
            .filter_map(|x| x.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}

fn year(text: &str) -> Option<i32> {
    text.get(..4).and_then(|y| y.parse().ok())
}

pub fn parse_info(v: &serde_json::Value) -> VideoInfo {
    let artist = {
        let a = s(v, "artists");
        if a.is_empty() {
            s(v, "artist")
        } else {
            a
        }
    };
    let album_artist = {
        let a = s(v, "album_artists");
        if a.is_empty() {
            s(v, "album_artist")
        } else {
            a
        }
    };
    let channel = {
        let c = s(v, "channel");
        if c.is_empty() {
            s(v, "uploader")
        } else {
            c
        }
    };
    VideoInfo {
        id: s(v, "id"),
        url: {
            let u = s(v, "webpage_url");
            if u.is_empty() {
                s(v, "original_url")
            } else {
                u
            }
        },
        extractor: source::kind_from_extractor(&s(v, "extractor_key")),
        title: s(v, "title"),
        channel,
        artist,
        track: s(v, "track"),
        album: s(v, "album"),
        album_artist,
        genre: {
            let g = s(v, "genres");
            if g.is_empty() {
                s(v, "genre")
            } else {
                g
            }
        },
        track_number: v
            .get("track_number")
            .and_then(|x| x.as_u64())
            .map(|n| n as u32),
        release_year: v
            .get("release_year")
            .and_then(|x| x.as_i64())
            .map(|y| y as i32)
            .or_else(|| year(&s(v, "release_date"))),
        upload_year: year(&s(v, "upload_date")),
        description: s(v, "description"),
        duration_s: v.get("duration").and_then(|x| x.as_f64()).unwrap_or(0.0),
        thumbnail: None,
        playlist_title: String::new(),
        playlist_channel: String::new(),
        playlist_index: None,
    }
}

fn last_error(stderr: &str) -> String {
    stderr
        .lines()
        .rev()
        .find(|l| l.contains("ERROR"))
        .or_else(|| stderr.lines().rev().find(|l| !l.trim().is_empty()))
        .map(|l| l.trim().trim_start_matches("ERROR:").trim().to_string())
        .unwrap_or_else(|| "yt-dlp stopped without saying why".into())
}

/// Playlist id from a link like `watch?v=...&list=...`. Auto-generated
/// "mix" lists (ids starting with RD) are ignored; they are not albums.
pub fn playlist_id(url: &str) -> Option<String> {
    let i = url.find("list=")?;
    let id: String = url[i + 5..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    (!id.is_empty() && !id.starts_with("RD")).then_some(id)
}

/// Fills in the playlist's name, its channel, and the video's position in it.
fn add_playlist(ytdlp: &Path, list: &str, url: &str, info: &mut VideoInfo) -> Result<(), String> {
    let list_url = if info.extractor.starts_with("youtube") {
        format!("https://www.youtube.com/playlist?list={list}")
    } else {
        url.to_string()
    };
    let mut c = command(ytdlp);
    c.args([
        "--no-warnings",
        "--encoding",
        "utf-8",
        "--flat-playlist",
        "--yes-playlist",
        "-J",
    ]);
    let proxy = crate::metadata::online::proxy();
    if !proxy.is_empty() {
        c.args(["--proxy", &proxy]);
    }
    c.arg("--").arg(&list_url);
    let out = c.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(last_error(&String::from_utf8_lossy(&out.stderr)));
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let title = s(&v, "title");
    // YouTube Music album playlists are titled "Album - <name>".
    info.playlist_title = title
        .strip_prefix("Album - ")
        .unwrap_or(&title)
        .trim()
        .to_string();
    let channel = {
        let c = s(&v, "channel");
        if c.is_empty() {
            s(&v, "uploader")
        } else {
            c
        }
    };
    info.playlist_channel = channel.trim_end_matches(" - Topic").trim().to_string();
    if let Some(entries) = v.get("entries").and_then(|e| e.as_array()) {
        info.playlist_index = entries
            .iter()
            .position(|e| e.get("id").and_then(|x| x.as_str()) == Some(info.id.as_str()))
            .map(|i| i as u32 + 1);
    }
    Ok(())
}

/// Asks yt-dlp for the video's details (no download), then fetches the
/// thumbnail.
pub fn fetch_info(tools: &Tools, url: &str) -> Result<VideoInfo, String> {
    let ytdlp = tools.ytdlp.as_ref().ok_or("yt-dlp not found")?;
    let mut c = command(ytdlp);
    common_args(&mut c, tools);
    c.args(["-J", "--", url]);
    let out = c
        .output()
        .map_err(|e| format!("could not start yt-dlp: {e}"))?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    log_warnings(&stderr);
    if !out.status.success() {
        save_log(&format!("Getting details for {url}"), &stderr);
        return Err(last_error(&stderr));
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("unexpected yt-dlp output: {e}"))?;
    if v.get("_type").and_then(|t| t.as_str()) == Some("playlist") {
        return Err("playlist".into());
    }
    let mut info = parse_info(&v);
    if let Some(list) = playlist_id(url) {
        if let Err(e) = add_playlist(ytdlp, &list, url, &mut info) {
            log::info!("No playlist details: {e}");
        }
    }

    // Thumbnail: the full-size JPEG for YouTube, otherwise what yt-dlp offers.
    let http = crate::metadata::online::Http::new();
    let mut candidates = Vec::new();
    if info.extractor.starts_with("youtube") && !info.id.is_empty() {
        candidates.push(format!(
            "https://i.ytimg.com/vi/{}/maxresdefault.jpg",
            info.id
        ));
        candidates.push(format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", info.id));
    }
    let thumb = s(&v, "thumbnail");
    if !thumb.is_empty() {
        candidates.push(thumb);
    }
    for u in candidates {
        if let Ok(Some(bytes)) = http.bytes(&u) {
            if image::load_from_memory(&bytes).is_ok() {
                info.thumbnail = Some(bytes);
                break;
            }
        }
    }
    Ok(info)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    /// Opus, the stream YouTube sends at its best quality. Needs ffmpeg.
    #[default]
    Opus,
    /// AAC in M4A. Works without ffmpeg.
    M4a,
    /// Re-encoded to MP3 for old players. Needs ffmpeg.
    Mp3,
}

impl Format {
    pub fn needs_ffmpeg(self) -> bool {
        matches!(self, Format::Opus | Format::Mp3)
    }
}

/// Removes characters that are not allowed in file names on Windows.
pub fn safe_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_end_matches(['.', ' ']).to_string();
    let mut out: String = cleaned.chars().take(150).collect();
    if out.is_empty() {
        out = "download".into();
    }
    out
}

#[derive(Clone, Debug)]
pub struct Request {
    pub url: String,
    /// Run an online lookup for anything still empty after the download.
    pub lookup_after: bool,
    pub folder: PathBuf,
    pub file_stem: String,
    pub format: Format,
    /// The details to write into the file. `path` is filled in after download.
    pub track: Track,
    /// Cover image bytes to embed, already cropped.
    pub cover: Option<Vec<u8>>,
}

/// Where the download dialog is up to. Lives in `Core` so the dialog can be
/// closed and reopened while a download runs.
#[derive(Clone, Debug, Default)]
pub enum State {
    #[default]
    Idle,
    /// Downloading Deno before the first YouTube link, once.
    SettingUp,
    Fetching,
    Ready(Box<VideoInfo>),
    Downloading {
        title: String,
        progress: f32,
        converting: bool,
        retrying: bool,
    },
    Done {
        path: PathBuf,
        warning: Option<String>,
    },
    Failed(String),
}

impl State {
    pub fn busy(&self) -> bool {
        matches!(
            self,
            State::SettingUp | State::Fetching | State::Downloading { .. }
        )
    }
}

pub enum Msg {
    Info(Result<Box<VideoInfo>, String>),
    Progress(Progress),
    Done(Result<(PathBuf, Option<String>), String>),
    /// Result of installing or updating yt-dlp: its version.
    Tool(Result<String, String>),
    Version(Option<String>),
    /// yt-dlp and/or Deno were set up on their own before a link. Holds
    /// what went wrong, if anything.
    SetUp(Vec<String>),
}

pub enum Progress {
    Percent(f32),
    Converting,
    /// The first try was refused; yt-dlp was updated and is trying again.
    Retrying,
}

/// Kept so the download can be cancelled.
pub type ChildSlot = Arc<Mutex<Option<Child>>>;

/// Downloads, then writes the chosen details into the file. Returns the
/// file and a warning if the tags could not be written.
pub fn download(
    tools: &Tools,
    req: &Request,
    slot: &ChildSlot,
    progress: impl Fn(Progress),
) -> Result<(PathBuf, Option<String>), String> {
    let ytdlp = tools.ytdlp.as_ref().ok_or("yt-dlp not found")?;
    let _ = std::fs::create_dir_all(&req.folder);

    // Don't overwrite a file with the same name.
    let mut stem = safe_file_name(&req.file_stem);
    let taken = |stem: &str| {
        ["opus", "m4a", "mp3", "webm", "ogg"]
            .iter()
            .any(|e| req.folder.join(format!("{stem}.{e}")).exists())
    };
    if taken(&stem) {
        let base = stem.clone();
        let mut n = 2;
        while taken(&format!("{base} ({n})")) {
            n += 1;
        }
        stem = format!("{base} ({n})");
    }
    let template = req.folder.join(format!("{stem}.%(ext)s"));

    // A 403 is usually an outdated yt-dlp or a stale cached signature, so
    // update, clear the cache and try once more before giving up.
    let path = match run_download(tools, req, &template, slot, &progress, false) {
        Err(e) if is_forbidden(&e) => {
            log::info!("Download refused, updating yt-dlp and retrying: {e}");
            progress(Progress::Retrying);
            if let Err(u) = update(ytdlp) {
                log::info!("yt-dlp update: {u}");
            }
            run_download(tools, req, &template, slot, &progress, true)?
        }
        r => r?,
    };

    let mut track = req.track.clone();
    track.path = path.clone();
    let warning = crate::metadata::tags::write(
        &track,
        crate::metadata::tags::Extras {
            cover: req.cover.as_deref(),
            source: true,
        },
    )
    .err();
    Ok((path, warning))
}

/// One run of yt-dlp. Returns the downloaded file.
fn run_download(
    tools: &Tools,
    req: &Request,
    template: &Path,
    slot: &ChildSlot,
    progress: &impl Fn(Progress),
    fresh: bool,
) -> Result<PathBuf, String> {
    let ytdlp = tools.ytdlp.as_ref().ok_or("yt-dlp not found")?;
    let mut c = command(ytdlp);
    common_args(&mut c, tools);
    if fresh {
        // Second try: clear cached signatures, avoid IPv6 (YouTube is
        // stricter with it) and keep the full output for the log.
        c.args(["--rm-cache-dir", "--force-ipv4", "--verbose"]);
    }
    c.args(["--newline", "--quiet", "--progress", "--no-mtime"]);
    c.args([
        "--progress-template",
        "download:TETPCT %(progress._percent_str)s",
    ]);
    c.args(["--print", "after_move:TETFILE %(filepath)s"]);
    c.arg("-o").arg(template);
    let ffmpeg = tools.ffmpeg.as_ref();
    if let Some(f) = ffmpeg {
        c.arg("--ffmpeg-location").arg(f);
    }
    match (req.format, ffmpeg.is_some()) {
        (Format::Opus, true) => c.args(["-f", "bestaudio", "-x", "--audio-format", "opus"]),
        (Format::Mp3, true) => c.args([
            "-f",
            "bestaudio",
            "-x",
            "--audio-format",
            "mp3",
            "--audio-quality",
            "0",
        ]),
        (_, true) => c.args([
            "-f",
            "bestaudio[ext=m4a]/bestaudio",
            "-x",
            "--audio-format",
            "m4a",
        ]),
        // No ffmpeg: take the M4A stream as it is.
        (_, false) => c.args(["-f", "bestaudio[ext=m4a]/bestaudio"]),
    };
    c.arg("--").arg(&req.url);
    c.stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null());

    let mut child = c
        .spawn()
        .map_err(|e| format!("could not start yt-dlp: {e}"))?;
    let stdout = child.stdout.take().ok_or("no output from yt-dlp")?;
    let mut stderr = child.stderr.take().ok_or("no output from yt-dlp")?;
    *slot.lock().unwrap() = Some(child);
    let err_thread = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        s
    });

    let mut file: Option<PathBuf> = None;
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        if let Some(p) = line.strip_prefix("TETFILE ") {
            file = Some(PathBuf::from(p.trim()));
        } else if let Some(p) = line.strip_prefix("TETPCT ") {
            let pct: f32 = p.trim().trim_end_matches('%').trim().parse().unwrap_or(0.0);
            progress(if pct >= 100.0 {
                Progress::Converting
            } else {
                Progress::Percent(pct / 100.0)
            });
        }
    }
    let status = slot.lock().unwrap().take().map(|mut c| c.wait());
    let stderr = err_thread.join().unwrap_or_default();
    log_warnings(&stderr);
    match status {
        Some(Ok(s)) if s.success() => {}
        Some(Ok(_)) => {
            let attempt = if fresh { "second try" } else { "first try" };
            save_log(&format!("Downloading {} ({attempt})", req.url), &stderr);
            return Err(last_error(&stderr));
        }
        Some(Err(e)) => return Err(e.to_string()),
        None => return Err("cancelled".into()),
    }
    Ok(file
        .filter(|p| p.is_file())
        .ok_or("yt-dlp finished but the file is missing")?)
}

/// yt-dlp's warnings explain most failures (a missing JavaScript runtime,
/// for one), so keep them in the log.
fn log_warnings(stderr: &str) {
    for line in stderr.lines().filter(|l| l.starts_with("WARNING:")) {
        log::warn!("yt-dlp: {line}");
    }
}

pub fn cancel(slot: &ChildSlot) {
    if let Some(child) = slot.lock().unwrap().as_mut() {
        let _ = child.kill();
    }
}

/// Whether [`install_ffmpeg`] works here. On Linux ffmpeg comes from the
/// package manager.
pub const CAN_INSTALL_FFMPEG: bool = cfg!(any(windows, target_os = "macos"));

/// Downloads ffmpeg into the tools folder. yt-dlp's authors publish no macOS
/// build, so this takes the standalone programs from the ffmpeg-static project.
#[cfg(target_os = "macos")]
pub fn install_ffmpeg() -> Result<String, String> {
    use std::os::unix::fs::PermissionsExt;
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    // ffmpeg last: Tetplayer looks for that one, so it only counts as
    // installed once both are there.
    for name in ["ffprobe", "ffmpeg"] {
        let url = format!(
            "https://github.com/eugeneware/ffmpeg-static/releases/latest/download/{name}-darwin-{arch}"
        );
        let dest = tools_dir().join(name);
        crate::metadata::online::Http::new().download_to(&url, &dest)?;
        let checked = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755))
            .and_then(|_| command(&dest).arg("-version").output());
        match checked {
            Ok(o) if o.status.success() => {}
            other => {
                let _ = std::fs::remove_file(&dest);
                return Err(match other {
                    Ok(o) => format!("{name} does not run on this Mac ({})", o.status),
                    Err(e) => format!("{name}: {e}"),
                });
            }
        }
    }
    Ok("ffmpeg".into())
}

/// Downloads ffmpeg (the build yt-dlp's authors publish for it) into the tools
/// folder. Windows only; on Linux ffmpeg comes from the package manager.
#[cfg(not(target_os = "macos"))]
pub fn install_ffmpeg() -> Result<String, String> {
    if !cfg!(windows) {
        return Err("install ffmpeg with your package manager".into());
    }
    let url = "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";
    let zip_path = tools_dir().join("ffmpeg-download.zip");
    crate::metadata::online::Http::new().download_to(url, &zip_path)?;
    let file = std::fs::File::open(&zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut found = 0;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().replace('\\', "/");
        let Some(file_name) = name.rsplit('/').next() else {
            continue;
        };
        if name.contains("/bin/") && matches!(file_name, "ffmpeg.exe" | "ffprobe.exe") {
            let dest = tools_dir().join(file_name);
            let mut out = std::fs::File::create(&dest).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
            found += 1;
        }
    }
    drop(archive);
    let _ = std::fs::remove_file(&zip_path);
    if found == 0 {
        return Err("ffmpeg was not in the download".into());
    }
    Ok("ffmpeg".into())
}

/// Downloads Deno, the JavaScript runtime yt-dlp recommends for YouTube,
/// from its GitHub releases into the tools folder.
pub fn install_deno() -> Result<String, String> {
    let target = if cfg!(windows) {
        "x86_64-pc-windows-msvc"
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        "x86_64-unknown-linux-gnu"
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        "aarch64-unknown-linux-gnu"
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        "x86_64-apple-darwin"
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "aarch64-apple-darwin"
    } else {
        return Err("no Deno build for this system".into());
    };
    let url =
        format!("https://github.com/denoland/deno/releases/latest/download/deno-{target}.zip");
    let zip_path = tools_dir().join("deno-download.zip");
    crate::metadata::online::Http::new().download_to(&url, &zip_path)?;
    let dest = tools_dir().join(exe("deno"));
    let unpacked = (|| {
        let file = std::fs::File::open(&zip_path).map_err(|e| e.to_string())?;
        let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
        let mut entry = archive.by_name(&exe("deno")).map_err(|e| e.to_string())?;
        // macOS remembers a program's signature by file, and stops one that was
        // overwritten in place. Start with a new file.
        let _ = std::fs::remove_file(&dest);
        let mut out = std::fs::File::create(&dest).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        Ok::<(), String>(())
    })();
    let _ = std::fs::remove_file(&zip_path);
    unpacked?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755));
    }
    let out = command(&dest)
        .arg("--version")
        .output()
        .map_err(|e| e.to_string())?;
    // "deno 2.5.6 (stable, release, ...)"
    let version = String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .nth(1)
        .unwrap_or_default()
        .to_string();
    Ok(format!("Deno {version}").trim().to_string())
}

/// Official standalone yt-dlp builds, so no Python is needed.
fn release_asset() -> Option<&'static str> {
    if cfg!(windows) {
        Some("yt-dlp.exe")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("yt-dlp_linux")
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        Some("yt-dlp_linux_aarch64")
    } else if cfg!(target_os = "macos") {
        // One file for Apple silicon and Intel.
        Some("yt-dlp_macos")
    } else {
        None
    }
}

/// Downloads yt-dlp from its GitHub releases into the tools folder.
pub fn install() -> Result<PathBuf, String> {
    let asset = release_asset().ok_or("no yt-dlp build for this system")?;
    let url = format!("https://github.com/yt-dlp/yt-dlp/releases/latest/download/{asset}");
    let dest = tools_dir().join(exe("yt-dlp"));
    crate::metadata::online::Http::new().download_to(&url, &dest)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755));
    }
    version(&dest).map(|_| dest)
}

pub fn version(ytdlp: &Path) -> Result<String, String> {
    let out = command(ytdlp)
        .arg("--version")
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(last_error(&String::from_utf8_lossy(&out.stderr)))
    }
}

/// Runs yt-dlp's own updater. Sites change often, so an old yt-dlp is the
/// most common reason downloads fail.
pub fn update(ytdlp: &Path) -> Result<String, String> {
    let mut c = command(ytdlp);
    let proxy = crate::metadata::online::proxy();
    if !proxy.is_empty() {
        c.args(["--proxy", &proxy]);
    }
    let out = c.arg("-U").output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    if out.status.success() {
        version(ytdlp)
    } else {
        Err(last_error(&(text + &String::from_utf8_lossy(&out.stderr))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlists() {
        assert_eq!(
            playlist_id("https://www.youtube.com/watch?v=abc&list=OLAK5uy_x-1&index=3").as_deref(),
            Some("OLAK5uy_x-1")
        );
        assert_eq!(
            playlist_id("https://www.youtube.com/watch?v=abc&list=RDabc"),
            None
        );
        assert_eq!(playlist_id("https://youtu.be/abc"), None);
    }

    #[test]
    fn youtube_links() {
        assert!(is_youtube("https://www.youtube.com/watch?v=abc"));
        assert!(is_youtube("https://music.youtube.com/watch?v=abc"));
        assert!(is_youtube("youtu.be/abc"));
        assert!(!is_youtube("https://notyoutube.com/x"));
        assert!(!is_youtube("https://soundcloud.com/a/b"));
    }

    #[test]
    fn names() {
        assert_eq!(
            safe_file_name("AC/DC: Back in Black?"),
            "AC_DC_ Back in Black_"
        );
        assert_eq!(safe_file_name("  ...  "), "download");
    }

    #[test]
    fn info_from_youtube_music() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"id":"abc","webpage_url":"https://www.youtube.com/watch?v=abc","extractor_key":"Youtube",
            "title":"Song","channel":"Band - Topic","artists":["Band","Guest"],"track":"Song","album":"LP",
            "release_year":2020,"upload_date":"20200101"}"#,
        )
        .unwrap();
        let i = parse_info(&v);
        assert_eq!(i.artist, "Band, Guest");
        assert_eq!(i.album, "LP");
        assert_eq!(i.release_year, Some(2020));
        assert_eq!(i.extractor, "youtube");
    }
}
