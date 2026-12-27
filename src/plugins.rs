//! Lua plugins.
//!
//! Each plugin is a folder in `plugins/` with a `plugin.toml` manifest and a
//! Lua entry file that returns a table of hook functions. All plugins share
//! one Lua 5.4 state and run on the UI thread, so hooks should return
//! quickly; use `tet.http` (asynchronous) for network calls.
//!
//! The full API is documented in `docs/PLUGINS.md`. When you change the API,
//! bump [`API_VERSION`] and update that file.

use mlua::{Function, Lua, Table, Value};
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::library::Track;

pub const API_VERSION: u32 = 2;

#[derive(Clone, Debug, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_api")]
    pub api: u32,
    #[serde(default = "default_entry")]
    pub entry: String,
    /// False for plugins that stay off until switched on in Settings.
    #[serde(default = "default_on")]
    pub enabled_by_default: bool,
}

fn default_on() -> bool {
    true
}

fn default_api() -> u32 {
    API_VERSION
}
fn default_entry() -> String {
    "plugin.lua".into()
}

/// What a plugin asked the app to do. Collected during a hook call and
/// carried out by the app afterwards.
#[derive(Debug, Clone)]
pub enum Action {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Seek(f64),
    SetVolume(f32),
    PlayTrack(i64),
    QueueTrack(i64),
    PlayNext(i64),
    Notify(String),
    SetField {
        track: i64,
        field: String,
        value: String,
    },
    /// Show a text box; the answer goes back through [`Host::answer`].
    Ask {
        id: u64,
        title: String,
        label: String,
    },
    /// Add files to the library. Each comes with details to fill in where
    /// the file's own tags leave them empty.
    Import(Vec<(PathBuf, Vec<(String, String)>)>),
}

pub struct Command {
    pub plugin: String,
    pub label: String,
    func: Function,
}

pub struct PluginInfo {
    pub manifest: Manifest,
    pub dir: PathBuf,
    pub error: Option<String>,
}

struct Loaded {
    id: String,
    hooks: Table,
}

#[derive(Default)]
struct Shared {
    actions: Vec<Action>,
    commands: Vec<Command>,
    log: Vec<String>,
    current: Option<Track>,
    tracks: Vec<Track>,
    /// Callbacks waiting for HTTP replies, downloads and text boxes, with
    /// the plugin that asked.
    callbacks: HashMap<u64, (String, Function)>,
    /// One line per plugin shown in the sidebar while it works.
    status: Vec<(String, String)>,
    music_dir: PathBuf,
    album_folders: bool,
    timers: Vec<(Instant, String, Function)>,
    next_id: u64,
    /// Plugin whose code is running right now (for logging and storage).
    running: String,
}

enum Reply {
    Http(Result<(u16, String), String>),
    Download(Result<(), String>),
}

type HttpResult = (u64, Reply);

pub struct Host {
    lua: Lua,
    loaded: Vec<Loaded>,
    pub plugins: Vec<PluginInfo>,
    shared: Rc<RefCell<Shared>>,
    http_rx: crossbeam_channel::Receiver<HttpResult>,
    http_tx: crossbeam_channel::Sender<HttpResult>,
    repaint: std::sync::Arc<dyn Fn() + Send + Sync>,
}

fn track_table(lua: &Lua, t: &Track) -> mlua::Result<Table> {
    let tb = lua.create_table()?;
    tb.set("id", t.id)?;
    tb.set("path", t.path.to_string_lossy().to_string())?;
    tb.set("title", t.display_title())?;
    tb.set("artist", t.artist.clone())?;
    tb.set("album", t.album.clone())?;
    tb.set("album_artist", t.album_artist.clone())?;
    tb.set("genre", t.genre.clone())?;
    tb.set("year", t.year)?;
    tb.set("track_no", t.track_no)?;
    tb.set("disc_no", t.disc_no)?;
    tb.set("duration", t.duration_ms as f64 / 1000.0)?;
    tb.set("codec", t.codec.clone())?;
    tb.set("lossless", t.lossless)?;
    tb.set("bitrate", t.bitrate_kbps)?;
    tb.set("sample_rate", t.sample_rate)?;
    tb.set("bit_depth", t.bit_depth)?;
    tb.set("play_count", t.play_count)?;
    tb.set("liked", t.liked)?;
    tb.set("source", t.source_kind.clone())?;
    tb.set("source_url", t.source_url.clone())?;
    tb.set("musicbrainz_id", t.musicbrainz_id.clone())?;
    Ok(tb)
}

fn add_callback(sh: &mut Shared, cb: Option<Function>) -> u64 {
    sh.next_id += 1;
    let id = sh.next_id;
    if let Some(cb) = cb {
        let plugin = sh.running.clone();
        sh.callbacks.insert(id, (plugin, cb));
    }
    id
}

/// Reads `field = value` pairs from a Lua table, skipping the `path` key.
fn fields_of(tb: &Table) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (k, v) in tb.pairs::<String, Value>().flatten() {
        if k == "path" {
            continue;
        }
        let v = match v {
            Value::String(s) => s.to_str().map(|s| s.to_string()).unwrap_or_default(),
            Value::Integer(n) => n.to_string(),
            Value::Number(n) => n.to_string(),
            _ => continue,
        };
        out.push((k, v));
    }
    out
}

fn store_path(plugin: &str) -> PathBuf {
    crate::paths::plugin_data_dir(plugin).join("store.json")
}

impl Host {
    /// `disabled` lists plugins switched off; `enabled` lists plugins that
    /// are off by default and were switched on.
    pub fn new(
        disabled: &[String],
        enabled: &[String],
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let lua = Lua::new();
        let shared = Rc::new(RefCell::new(Shared::default()));
        let (http_tx, http_rx) = crossbeam_channel::unbounded();
        let mut host = Self {
            lua,
            loaded: Vec::new(),
            plugins: Vec::new(),
            shared,
            http_rx,
            http_tx,
            repaint: std::sync::Arc::new(repaint),
        };
        if let Err(e) = host.install_api() {
            log::error!("Plugin API setup failed: {e}");
            return host;
        }
        host.discover(disabled, enabled);
        host
    }

    fn install_api(&self) -> mlua::Result<()> {
        let lua = &self.lua;
        let api = lua.create_table()?;
        api.set("version", env!("CARGO_PKG_VERSION"))?;
        api.set("api_version", API_VERSION)?;

        macro_rules! action_fn {
            ($name:literal, $action:expr) => {{
                let s = self.shared.clone();
                api.set(
                    $name,
                    lua.create_function(move |_, ()| {
                        s.borrow_mut().actions.push($action);
                        Ok(())
                    })?,
                )?;
            }};
        }
        action_fn!("play", Action::Play);
        action_fn!("pause", Action::Pause);
        action_fn!("toggle", Action::Toggle);
        action_fn!("next", Action::Next);
        action_fn!("previous", Action::Previous);

        let s = self.shared.clone();
        api.set(
            "seek",
            lua.create_function(move |_, secs: f64| {
                s.borrow_mut().actions.push(Action::Seek(secs));
                Ok(())
            })?,
        )?;
        let s = self.shared.clone();
        api.set(
            "set_volume",
            lua.create_function(move |_, v: f32| {
                s.borrow_mut().actions.push(Action::SetVolume(v));
                Ok(())
            })?,
        )?;
        let s = self.shared.clone();
        api.set(
            "play_track",
            lua.create_function(move |_, id: i64| {
                s.borrow_mut().actions.push(Action::PlayTrack(id));
                Ok(())
            })?,
        )?;
        let s = self.shared.clone();
        api.set(
            "queue_track",
            lua.create_function(move |_, id: i64| {
                s.borrow_mut().actions.push(Action::QueueTrack(id));
                Ok(())
            })?,
        )?;
        let s = self.shared.clone();
        api.set(
            "play_next",
            lua.create_function(move |_, id: i64| {
                s.borrow_mut().actions.push(Action::PlayNext(id));
                Ok(())
            })?,
        )?;
        let s = self.shared.clone();
        api.set(
            "notify",
            lua.create_function(move |_, msg: String| {
                s.borrow_mut().actions.push(Action::Notify(msg));
                Ok(())
            })?,
        )?;
        let s = self.shared.clone();
        api.set(
            "set_field",
            lua.create_function(move |_, (track, field, value): (i64, String, String)| {
                s.borrow_mut().actions.push(Action::SetField {
                    track,
                    field,
                    value,
                });
                Ok(())
            })?,
        )?;
        let s = self.shared.clone();
        api.set(
            "log",
            lua.create_function(move |_, msg: String| {
                let mut sh = s.borrow_mut();
                let line = format!("[{}] {msg}", sh.running);
                log::info!("{line}");
                sh.log.push(line);
                if sh.log.len() > 500 {
                    sh.log.remove(0);
                }
                Ok(())
            })?,
        )?;
        let s = self.shared.clone();
        api.set(
            "current_track",
            lua.create_function(move |lua, ()| {
                let sh = s.borrow();
                match &sh.current {
                    Some(t) => Ok(Value::Table(track_table(lua, t)?)),
                    None => Ok(Value::Nil),
                }
            })?,
        )?;
        let s = self.shared.clone();
        api.set(
            "tracks",
            lua.create_function(move |lua, ()| {
                let sh = s.borrow();
                let out = lua.create_table()?;
                for (i, t) in sh.tracks.iter().enumerate() {
                    out.set(i + 1, track_table(lua, t)?)?;
                }
                Ok(out)
            })?,
        )?;
        let s = self.shared.clone();
        api.set(
            "register_command",
            lua.create_function(move |_, (label, func): (String, Function)| {
                let mut sh = s.borrow_mut();
                let plugin = sh.running.clone();
                sh.commands.push(Command {
                    plugin,
                    label,
                    func,
                });
                Ok(())
            })?,
        )?;
        api.set(
            "t",
            lua.create_function(|_, key: String| Ok(crate::i18n::try_t(&key)))?,
        )?;
        let s = self.shared.clone();
        api.set(
            "data_dir",
            lua.create_function(move |_, ()| {
                Ok(crate::paths::plugin_data_dir(&s.borrow().running)
                    .to_string_lossy()
                    .to_string())
            })?,
        )?;
        let s = self.shared.clone();
        api.set(
            "store_get",
            lua.create_function(move |_, key: String| {
                let p = store_path(&s.borrow().running);
                let map: HashMap<String, String> = std::fs::read_to_string(p)
                    .ok()
                    .and_then(|x| serde_json::from_str(&x).ok())
                    .unwrap_or_default();
                Ok(map.get(&key).cloned())
            })?,
        )?;
        let s = self.shared.clone();
        api.set(
            "store_set",
            lua.create_function(move |_, (key, value): (String, Option<String>)| {
                let p = store_path(&s.borrow().running);
                let mut map: HashMap<String, String> = std::fs::read_to_string(&p)
                    .ok()
                    .and_then(|x| serde_json::from_str(&x).ok())
                    .unwrap_or_default();
                match value {
                    Some(v) => map.insert(key, v),
                    None => map.remove(&key),
                };
                std::fs::write(p, serde_json::to_string_pretty(&map).unwrap_or_default())
                    .map_err(mlua::Error::external)?;
                Ok(())
            })?,
        )?;
        let s = self.shared.clone();
        api.set(
            "after",
            lua.create_function(move |_, (secs, func): (f64, Function)| {
                let mut sh = s.borrow_mut();
                let plugin = sh.running.clone();
                sh.timers.push((
                    Instant::now() + Duration::from_secs_f64(secs.max(0.0)),
                    plugin,
                    func,
                ));
                Ok(())
            })?,
        )?;
        let s = self.shared.clone();
        let tx = self.http_tx.clone();
        let repaint = self.repaint.clone();
        api.set(
            "http",
            lua.create_function(move |_, (req, cb): (Table, Option<Function>)| {
                let url: String = req.get("url")?;
                let method: String = req
                    .get::<Option<String>>("method")?
                    .unwrap_or_else(|| "GET".into());
                let body: Option<String> = req.get("body")?;
                let mut headers = Vec::new();
                if let Some(h) = req.get::<Option<Table>>("headers")? {
                    for pair in h.pairs::<String, String>() {
                        headers.push(pair?);
                    }
                }
                let id = add_callback(&mut s.borrow_mut(), cb);
                let tx = tx.clone();
                let repaint = repaint.clone();
                std::thread::spawn(move || {
                    let http = crate::metadata::online::Http::for_url(&url);
                    let r = http.request(&method, &url, body.as_deref(), &headers);
                    let _ = tx.send((id, Reply::Http(r)));
                    repaint();
                });
                Ok(id)
            })?,
        )?;
        let s = self.shared.clone();
        let tx = self.http_tx.clone();
        let repaint = self.repaint.clone();
        api.set(
            "download",
            lua.create_function(
                move |_, (url, path, cb): (String, String, Option<Function>)| {
                    let dest = PathBuf::from(&path);
                    if !dest.is_absolute() {
                        return Err(mlua::Error::external(format!(
                            "download needs a full path, got {path}"
                        )));
                    }
                    let id = add_callback(&mut s.borrow_mut(), cb);
                    let tx = tx.clone();
                    let repaint = repaint.clone();
                    std::thread::spawn(move || {
                        let r = dest
                            .parent()
                            .map(std::fs::create_dir_all)
                            .transpose()
                            .map_err(|e| e.to_string())
                            .and_then(|_| {
                                crate::metadata::online::Http::for_url(&url)
                                    .download_to(&url, &dest)
                            });
                        let _ = tx.send((id, Reply::Download(r)));
                        repaint();
                    });
                    Ok(id)
                },
            )?,
        )?;
        let s = self.shared.clone();
        api.set(
            "ask",
            lua.create_function(
                move |_, (title, label, cb): (String, Option<String>, Function)| {
                    let mut sh = s.borrow_mut();
                    let id = add_callback(&mut sh, Some(cb));
                    sh.actions.push(Action::Ask {
                        id,
                        title,
                        label: label.unwrap_or_default(),
                    });
                    Ok(())
                },
            )?,
        )?;
        let s = self.shared.clone();
        api.set(
            "music_dir",
            lua.create_function(move |_, ()| {
                Ok(s.borrow().music_dir.to_string_lossy().to_string())
            })?,
        )?;
        let s = self.shared.clone();
        api.set(
            "album_folder",
            lua.create_function(move |_, album: String| {
                let sh = s.borrow();
                let album = album.trim();
                let dir = if sh.album_folders && !album.is_empty() {
                    sh.music_dir.join(crate::settings::folder_name(album))
                } else {
                    sh.music_dir.clone()
                };
                Ok(dir.to_string_lossy().to_string())
            })?,
        )?;
        let s = self.shared.clone();
        api.set(
            "import",
            lua.create_function(move |_, items: Table| {
                let mut list = Vec::new();
                for item in items.sequence_values::<Value>() {
                    match item? {
                        Value::String(p) => {
                            list.push((PathBuf::from(p.to_str()?.to_string()), Vec::new()))
                        }
                        Value::Table(tb) => {
                            let p: String = tb.get("path")?;
                            list.push((PathBuf::from(p), fields_of(&tb)));
                        }
                        _ => {}
                    }
                }
                if !list.is_empty() {
                    s.borrow_mut().actions.push(Action::Import(list));
                }
                Ok(())
            })?,
        )?;
        let s = self.shared.clone();
        api.set(
            "status",
            lua.create_function(move |_, text: Option<String>| {
                let mut sh = s.borrow_mut();
                let plugin = sh.running.clone();
                sh.status.retain(|(p, _)| *p != plugin);
                if let Some(text) = text.filter(|t| !t.is_empty()) {
                    sh.status.push((plugin, text));
                }
                Ok(())
            })?,
        )?;

        lua.globals().set("tet", api)?;
        Ok(())
    }

    fn discover(&mut self, disabled: &[String], enabled: &[String]) {
        let mut seen = std::collections::HashSet::new();
        for root in crate::paths::resource_dirs("plugins") {
            let Ok(rd) = std::fs::read_dir(&root) else {
                continue;
            };
            let mut dirs: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            dirs.sort();
            for dir in dirs {
                let Ok(src) = std::fs::read_to_string(dir.join("plugin.toml")) else {
                    continue;
                };
                let manifest: Manifest = match toml::from_str(&src) {
                    Ok(m) => m,
                    Err(e) => {
                        log::warn!("Bad plugin.toml in {}: {e}", dir.display());
                        continue;
                    }
                };
                if !seen.insert(manifest.id.clone()) {
                    continue;
                }
                let enabled = if manifest.enabled_by_default {
                    !disabled.contains(&manifest.id)
                } else {
                    enabled.contains(&manifest.id)
                };
                let mut info = PluginInfo {
                    manifest,
                    dir,
                    error: None,
                };
                if info.manifest.api > API_VERSION {
                    info.error = Some(format!(
                        "needs plugin API {}, this build has {}",
                        info.manifest.api, API_VERSION
                    ));
                } else if enabled {
                    if let Err(e) = self.load(&info) {
                        info.error = Some(e);
                    }
                }
                self.plugins.push(info);
            }
        }
    }

    fn load(&mut self, info: &PluginInfo) -> Result<(), String> {
        let path = info.dir.join(&info.manifest.entry);
        let src = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        self.shared.borrow_mut().running = info.manifest.id.clone();
        let hooks: Table = self
            .lua
            .load(&src)
            .set_name(format!("@{}", path.display()))
            .eval()
            .map_err(|e| e.to_string())?;
        self.loaded.push(Loaded {
            id: info.manifest.id.clone(),
            hooks,
        });
        self.call_one(self.loaded.len() - 1, "on_load", ());
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.loaded.is_empty()
    }

    fn call_one(
        &self,
        index: usize,
        hook: &str,
        args: impl mlua::IntoLuaMulti + Clone,
    ) -> Option<Value> {
        let l = &self.loaded[index];
        let f: Option<Function> = l.hooks.get(hook).ok().flatten();
        let f = f?;
        self.shared.borrow_mut().running = l.id.clone();
        match f.call::<Value>(args) {
            Ok(v) => Some(v),
            Err(e) => {
                let line = format!("[{}] {hook} failed: {e}", l.id);
                log::warn!("{line}");
                self.shared.borrow_mut().log.push(line);
                None
            }
        }
    }

    fn call_all(&self, hook: &str, args: impl mlua::IntoLuaMulti + Clone) {
        for i in 0..self.loaded.len() {
            self.call_one(i, hook, args.clone());
        }
    }

    pub fn set_current(&self, t: Option<&Track>) {
        self.shared.borrow_mut().current = t.cloned();
    }

    pub fn set_tracks(&self, tracks: &[Track]) {
        if !self.loaded.is_empty() {
            self.shared.borrow_mut().tracks = tracks.to_vec();
        }
    }

    pub fn track_started(&self, t: &Track) {
        if self.loaded.is_empty() {
            return;
        }
        self.set_current(Some(t));
        if let Ok(tb) = track_table(&self.lua, t) {
            self.call_all("on_track_started", tb);
        }
    }

    pub fn track_finished(&self, t: &Track, listened_ms: u64, counted: bool) {
        if self.loaded.is_empty() {
            return;
        }
        if let Ok(tb) = track_table(&self.lua, t) {
            self.call_all(
                "on_track_finished",
                (tb, listened_ms as f64 / 1000.0, counted),
            );
        }
    }

    pub fn playback_changed(&self, playing: bool) {
        if !self.loaded.is_empty() {
            self.call_all(if playing { "on_resumed" } else { "on_paused" }, ());
        }
    }

    pub fn library_changed(&self, count: usize) {
        if !self.loaded.is_empty() {
            self.call_all("on_library_changed", count);
        }
    }

    pub fn track_imported(&self, t: &Track) {
        if self.loaded.is_empty() {
            return;
        }
        if let Ok(tb) = track_table(&self.lua, t) {
            self.call_all("on_track_imported", tb);
        }
    }

    /// Asks plugins for details about a track. Returns (field, value, plugin id).
    pub fn lookup(&self, t: &Track) -> Vec<(String, String, String)> {
        let mut out = Vec::new();
        if self.loaded.is_empty() {
            return out;
        }
        let Ok(tb) = track_table(&self.lua, t) else {
            return out;
        };
        for i in 0..self.loaded.len() {
            if let Some(Value::Table(res)) = self.call_one(i, "on_lookup", tb.clone()) {
                for pair in res.pairs::<String, Value>().flatten() {
                    let v = match pair.1 {
                        Value::String(s) => s.to_str().map(|s| s.to_string()).unwrap_or_default(),
                        Value::Integer(n) => n.to_string(),
                        Value::Number(n) => n.to_string(),
                        _ => continue,
                    };
                    out.push((pair.0, v, self.loaded[i].id.clone()));
                }
            }
        }
        out
    }

    pub fn commands(&self) -> Vec<(usize, String, String)> {
        self.shared
            .borrow()
            .commands
            .iter()
            .enumerate()
            .map(|(i, c)| (i, c.plugin.clone(), c.label.clone()))
            .collect()
    }

    pub fn run_command(&self, index: usize) {
        let f = {
            let mut sh = self.shared.borrow_mut();
            let Some(c) = sh.commands.get(index) else {
                return;
            };
            let (f, plugin) = (c.func.clone(), c.plugin.clone());
            sh.running = plugin;
            f
        };
        if let Err(e) = f.call::<()>(()) {
            self.shared
                .borrow_mut()
                .log
                .push(format!("command failed: {e}"));
        }
    }

    /// Runs due timers and finished HTTP callbacks. Returns actions to apply
    /// and how soon the app should wake up again for pending timers.
    pub fn poll(&self) -> (Vec<Action>, Option<Duration>) {
        while let Ok((id, result)) = self.http_rx.try_recv() {
            let cb = self.shared.borrow_mut().callbacks.remove(&id);
            if let Some((plugin, cb)) = cb {
                self.shared.borrow_mut().running = plugin;
                let r = match result {
                    Reply::Http(Ok((status, body))) => cb.call::<()>((status, body, Value::Nil)),
                    Reply::Http(Err(e)) => cb.call::<()>((0, Value::Nil, e)),
                    Reply::Download(Ok(())) => cb.call::<()>((true, Value::Nil)),
                    Reply::Download(Err(e)) => cb.call::<()>((false, e)),
                };
                if let Err(e) = r {
                    self.shared
                        .borrow_mut()
                        .log
                        .push(format!("http callback failed: {e}"));
                }
            }
        }
        let now = Instant::now();
        let due: Vec<(String, Function)> = {
            let mut sh = self.shared.borrow_mut();
            let (due, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut sh.timers)
                .into_iter()
                .partition(|(at, _, _)| *at <= now);
            sh.timers = keep;
            due.into_iter().map(|(_, p, f)| (p, f)).collect()
        };
        for (plugin, f) in due {
            self.shared.borrow_mut().running = plugin;
            if let Err(e) = f.call::<()>(()) {
                self.shared
                    .borrow_mut()
                    .log
                    .push(format!("timer failed: {e}"));
            }
        }
        let mut sh = self.shared.borrow_mut();
        let next = sh
            .timers
            .iter()
            .map(|(at, _, _)| at.saturating_duration_since(now))
            .min();
        (std::mem::take(&mut sh.actions), next)
    }

    /// Passes the text typed into a plugin's text box to its callback.
    pub fn answer(&self, id: u64, text: String) {
        let cb = self.shared.borrow_mut().callbacks.remove(&id);
        if let Some((plugin, cb)) = cb {
            self.shared.borrow_mut().running = plugin;
            if let Err(e) = cb.call::<()>(text) {
                self.shared
                    .borrow_mut()
                    .log
                    .push(format!("ask callback failed: {e}"));
            }
        }
    }

    /// Where downloads go, for `tet.music_dir` and `tet.album_folder`.
    pub fn set_folders(&self, music_dir: PathBuf, album_folders: bool) {
        let mut sh = self.shared.borrow_mut();
        sh.music_dir = music_dir;
        sh.album_folders = album_folders;
    }

    /// Status lines plugins set with `tet.status`, as (plugin id, text).
    pub fn status_lines(&self) -> Vec<(String, String)> {
        self.shared.borrow().status.clone()
    }

    pub fn log_lines(&self) -> Vec<String> {
        self.shared.borrow().log.clone()
    }
}
