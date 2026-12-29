//! Glue between the library, the audio engine, the OS media controls,
//! plugins and the interface.

use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::i18n::{t, tf, tn};
use crate::library::import::{self, Import};
use crate::library::track::origin;
use crate::library::{Analysis, Library, LookupState};
use crate::media::{self, Media};
use crate::metadata::online::{self, Outcome, Query};
use crate::player::queue::Queue;
use crate::player::{Engine, State, Status};
use crate::plugins;
use crate::settings::{CjkFont, ImportMode, Repeat, Settings};
use crate::ui::{self, Cmd, Dialog, UiState, View};

/// Read-only state the interface draws from.
pub struct Core {
    pub lib: Library,
    pub settings: Settings,
    pub queue: Queue,
    pub status: Status,
    pub current: Option<i64>,
    pub import_progress: Option<(usize, usize)>,
    pub lookups_pending: usize,
    pub lookups_running: HashSet<i64>,
    pub analysing: HashSet<i64>,
    pub plugin_commands: Vec<(usize, String, String)>,
    /// (id, name, version, description, error)
    /// (id, name, version and author, description, error, on by default)
    pub plugins: Vec<(String, String, String, String, Option<String>, bool)>,
    /// What plugins are busy with, shown in the sidebar.
    pub plugin_status: Vec<String>,
    pub plugin_log: Vec<String>,
    pub media_available: bool,
    pub download: crate::ytdlp::State,
    pub tools: crate::ytdlp::Tools,
    pub ytdlp_version: Option<String>,
    /// Set while yt-dlp is being installed or updated.
    pub tool_busy: Option<String>,
    /// Setting up yt-dlp on its own failed, so the dialog asks for it.
    pub setup_failed: bool,
}

enum Picked {
    Import(Vec<PathBuf>),
    Cover(Vec<i64>, PathBuf),
    YtDlp(PathBuf),
    DownloadCover(PathBuf),
    DownloadFolder(PathBuf),
}

pub struct App {
    core: Core,
    ui: UiState,
    engine: Engine,
    media: Media,
    host: plugins::Host,
    lookup: online::Worker,
    import: Option<Import>,
    /// Imports waiting for the running one; true for those you started,
    /// which follow the import setting.
    pending_imports: Vec<(PathBuf, bool)>,
    /// Details plugins gave for files they asked to import, filled in once
    /// the files are in the library.
    plugin_fills: HashMap<PathBuf, Vec<(String, String)>>,
    user_lookups: HashSet<i64>,
    analysis_tx: crossbeam_channel::Sender<(i64, PathBuf)>,
    analysis_rx: crossbeam_channel::Receiver<(i64, Result<Analysis, String>)>,
    picker_tx: crossbeam_channel::Sender<Picked>,
    picker_rx: crossbeam_channel::Receiver<Picked>,
    listened_ms: u64,
    last_tick: Instant,
    counted: bool,
    last_ended: u64,
    last_error: Option<String>,
    media_sent: (State, Option<i64>, u64),
    cjk_loaded: bool,
    plugin_rev: u64,
    settings_dirty: Option<Instant>,
    ctx: egui::Context,
    dl_tx: crossbeam_channel::Sender<crate::ytdlp::Msg>,
    dl_rx: crossbeam_channel::Receiver<crate::ytdlp::Msg>,
    dl_child: crate::ytdlp::ChildSlot,
    /// A finished download, waiting for its import: (file, look up afterwards).
    dl_pending: Option<(PathBuf, bool)>,
    dl_lookup_after: bool,
    /// Deno is downloaded on its own at most once per run.
    js_tried: bool,
    ytdlp_tried: bool,
    /// Tag writes held back because the song is playing right now.
    deferred_writes: std::collections::HashMap<i64, Option<Vec<u8>>>,
    /// Songs to move into their album folder once they stop playing.
    deferred_moves: std::collections::HashSet<i64>,
    /// A Control-click is in progress; see `control_click`.
    #[cfg(target_os = "macos")]
    control_held: bool,
}

fn repainter(ctx: &egui::Context) -> impl Fn() + Send + Sync + Clone + 'static {
    let c = ctx.clone();
    move || c.request_repaint()
}

/// Opens a file, folder or URL with the system's default handler.
pub fn open_external(target: &str) {
    #[cfg(windows)]
    let r = std::process::Command::new("explorer").arg(target).spawn();
    #[cfg(target_os = "linux")]
    let r = std::process::Command::new("xdg-open").arg(target).spawn();
    #[cfg(not(any(windows, target_os = "linux")))]
    let r = std::process::Command::new("open").arg(target).spawn();
    if let Err(e) = r {
        log::warn!("Could not open {target}: {e}");
    }
}

impl App {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        let ctx = cc.egui_ctx.clone();
        let settings = Settings::load();
        crate::i18n::init(&settings.language);
        let palette = crate::theme::palette_for(&settings.theme, &settings.accent);
        crate::theme::apply(&ctx, &palette);
        ui::set_palette(&ctx, palette);

        let lib = match Library::open() {
            Ok(l) => l,
            Err(e) => {
                // A broken database should not stop the app from starting.
                log::error!("Could not open the library database: {e}");
                let bad = crate::paths::database_path();
                let _ = std::fs::rename(&bad, bad.with_extension("sqlite.broken"));
                Library::open().expect("create a fresh library database")
            }
        };

        let cjk = match settings.cjk_font {
            CjkFont::Always => true,
            CjkFont::Never => false,
            CjkFont::Auto => lib.has_cjk() || crate::fonts::has_cjk(&crate::i18n::t("meta.name")),
        };
        crate::fonts::install(&ctx, cjk, &settings.font);

        let engine = Engine::start(repainter(&ctx));
        engine.set_volume(if settings.muted { 0.0 } else { settings.volume });

        #[cfg(windows)]
        let hwnd = {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            cc.window_handle().ok().and_then(|h| match h.as_raw() {
                RawWindowHandle::Win32(w) => Some(w.hwnd.get() as *mut std::ffi::c_void),
                _ => None,
            })
        };
        #[cfg(not(windows))]
        let hwnd = None;
        let media = Media::new(hwnd, repainter(&ctx));

        let host = plugins::Host::new(
            &settings.disabled_plugins,
            &settings.enabled_plugins,
            repainter(&ctx),
        );
        host.set_folders(settings.download_folder(), settings.album_folders);
        let lookup = online::Worker::start(repainter(&ctx));

        let (analysis_tx, rx) = crossbeam_channel::unbounded::<(i64, PathBuf)>();
        let (done_tx, analysis_rx) = crossbeam_channel::unbounded();
        let rp = repainter(&ctx);
        std::thread::Builder::new()
            .name("analysis".into())
            .spawn(move || {
                while let Ok((id, path)) = rx.recv() {
                    let r = crate::analysis::analyse(&path);
                    if done_tx.send((id, r)).is_err() {
                        return;
                    }
                    rp();
                }
            })
            .expect("spawn analysis thread");
        let (picker_tx, picker_rx) = crossbeam_channel::unbounded();

        let core = Core {
            queue: Queue::new(settings.shuffle, settings.repeat),
            plugins: host
                .plugins
                .iter()
                .map(|p| {
                    let by = if p.manifest.author.is_empty() {
                        p.manifest.version.clone()
                    } else {
                        format!("{}  ·  {}", p.manifest.version, p.manifest.author)
                    };
                    (
                        p.manifest.id.clone(),
                        p.manifest.name.clone(),
                        by,
                        p.manifest.description.clone(),
                        p.error.clone(),
                        p.manifest.enabled_by_default,
                    )
                })
                .collect(),
            plugin_commands: host.commands(),
            plugin_status: Vec::new(),
            plugin_log: host.log_lines(),
            media_available: media.available(),
            lib,
            settings,
            status: Status::default(),
            current: None,
            import_progress: None,
            lookups_pending: 0,
            lookups_running: HashSet::new(),
            analysing: HashSet::new(),
            download: Default::default(),
            tools: Default::default(),
            ytdlp_version: None,
            tool_busy: None,
            setup_failed: false,
        };
        let mut ui_state = UiState::new(&ctx);
        if core.lib.albums.is_empty() && !core.lib.tracks.is_empty() {
            ui_state.view = View::Songs;
        }
        host.set_tracks(&core.lib.tracks);
        let plugin_rev = core.lib.revision;

        // Files or folders passed on the command line ("Open with") are imported.
        let from_args: Vec<PathBuf> = std::env::args()
            .skip(1)
            .map(PathBuf::from)
            .filter(|p| p.exists())
            .collect();

        crate::metadata::online::set_proxy(&core.settings.proxy);
        let (dl_tx, dl_rx) = crossbeam_channel::unbounded();
        let mut app = Self {
            core,
            ui: ui_state,
            engine,
            media,
            host,
            lookup,
            import: None,
            pending_imports: Vec::new(),
            plugin_fills: HashMap::new(),
            user_lookups: HashSet::new(),
            analysis_tx,
            analysis_rx,
            picker_tx,
            picker_rx,
            listened_ms: 0,
            last_tick: Instant::now(),
            counted: false,
            last_ended: 0,
            last_error: None,
            media_sent: (State::Stopped, None, 0),
            cjk_loaded: cjk,
            plugin_rev,
            settings_dirty: None,
            ctx,
            dl_tx,
            dl_rx,
            dl_child: Default::default(),
            dl_pending: None,
            dl_lookup_after: false,
            js_tried: false,
            ytdlp_tried: false,
            deferred_writes: Default::default(),
            deferred_moves: Default::default(),
            #[cfg(target_os = "macos")]
            control_held: false,
        };
        app.refresh_tools();
        app.start_import(from_args, false, true);
        #[cfg(target_os = "macos")]
        crate::macos::on_files(repainter(&app.ctx));
        app
    }

    // --- playback -------------------------------------------------------

    fn start_track(&mut self, id: i64) {
        self.finish_current(false);
        let Some(tr) = self.core.lib.get(id).cloned() else {
            return;
        };
        log::debug!("playing {}", tr.path.display());
        let gain = if self.core.settings.normalize {
            tr.replaygain_db.unwrap_or(0.0).clamp(-18.0, 12.0)
        } else {
            0.0
        };
        self.engine
            .load(tr.path.clone(), gain, false, Duration::ZERO);
        self.core.current = Some(id);
        self.core.queue.current = Some(id);
        self.listened_ms = 0;
        self.counted = false;
        let cover = tr.cover.as_deref().map(crate::covers::cover_url);
        self.media.set_track(
            &tr.display_title(),
            &tr.display_artist(),
            &tr.album,
            cover.as_deref(),
            Some(Duration::from_millis(tr.duration_ms)),
        );
        self.ctx
            .send_viewport_cmd(egui::ViewportCommand::Title(format!(
                "{}  ·  {}",
                tr.display_title(),
                tr.display_artist()
            )));
        self.host.track_started(&tr);
        self.flush_deferred_writes();
    }

    /// Books the time spent on the current song. `skipped` is true when the
    /// user moved on before the song finished.
    fn finish_current(&mut self, skipped: bool) {
        self.tick();
        let Some(id) = self.core.current else { return };
        let listened = std::mem::take(&mut self.listened_ms);
        let counted = self.counted;
        if let Some(tr) = self.core.lib.get_mut(id) {
            tr.listen_ms += listened;
            if skipped && listened < 30_000 {
                tr.skip_count += 1;
            }
            let snapshot = tr.clone();
            if counted {
                let _ = self.core.lib.db.set_last_play_listened(id, listened);
            }
            self.core.lib.save_stats(id);
            self.host.track_finished(&snapshot, listened, counted);
        }
        self.counted = false;
    }

    fn tick(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick);
        self.last_tick = now;
        if self.core.status.state != State::Playing {
            return;
        }
        self.listened_ms += dt.as_millis().min(5_000) as u64;
        if self.counted {
            return;
        }
        // A play counts as soon as the song is actually playing.
        let Some(id) = self.core.current else { return };
        let Some(tr) = self.core.lib.get_mut(id) else {
            return;
        };
        self.counted = true;
        tr.play_count += 1;
        tr.last_played = Some(crate::library::now());
        let _ = self.core.lib.db.record_play(id, self.listened_ms);
        self.core.lib.save_stats(id);
    }

    fn play_ids(&mut self, ids: Vec<i64>, start: usize, name: String) {
        if let Some(id) = self.core.queue.play_context(ids, start, name) {
            self.start_track(id);
        }
    }

    fn toggle(&mut self) {
        match self.core.status.state {
            State::Playing => {
                self.engine.pause();
                self.core.status.state = State::Paused;
                self.host.playback_changed(false);
            }
            State::Paused => {
                self.engine.play();
                self.core.status.state = State::Playing;
                self.last_tick = Instant::now();
                self.host.playback_changed(true);
            }
            State::Stopped => {
                if let Some(id) = self.core.current {
                    self.start_track(id);
                } else {
                    let ids: Vec<i64> = self.visible_or_all();
                    self.play_ids(ids, 0, t("sidebar.songs"));
                }
            }
        }
    }

    fn visible_or_all(&self) -> Vec<i64> {
        if let Some((_, _, _, _, ids)) = &self.ui.sorted_cache {
            if !ids.is_empty() {
                return ids.clone();
            }
        }
        let mut ids: Vec<i64> = self
            .core
            .lib
            .albums
            .iter()
            .flat_map(|a| a.tracks.iter().copied())
            .collect();
        ids.extend(self.core.lib.loose.iter().copied());
        ids
    }

    fn next(&mut self, auto: bool) {
        self.finish_current(!auto);
        match self.core.queue.next(auto) {
            Some(id) => {
                // finish_current already ran; stop start_track booking twice.
                self.core.current = None;
                self.start_track(id);
            }
            None => {
                self.engine.stop();
                self.core.status.state = State::Stopped;
                self.ctx
                    .send_viewport_cmd(egui::ViewportCommand::Title("Tetplayer".into()));
            }
        }
    }

    fn previous(&mut self) {
        if self.core.status.position > Duration::from_secs(3) {
            self.engine.seek(Duration::ZERO);
            return;
        }
        self.finish_current(true);
        if let Some(id) = self.core.queue.previous() {
            self.core.current = None;
            self.start_track(id);
        }
    }

    fn set_volume(&mut self, v: f32) {
        self.core.settings.volume = v.clamp(0.0, 1.0);
        self.core.settings.muted = false;
        self.engine.set_volume(self.core.settings.volume);
        self.media.set_volume(self.core.settings.volume as f64);
        self.settings_dirty = Some(Instant::now());
    }

    fn sync_media(&mut self) {
        self.media.tick();
        let st = &self.core.status;
        let secs = st.position.as_secs();
        let (state, cur, last_secs) = self.media_sent;
        let jumped = secs.abs_diff(last_secs) > 3 && st.state == State::Playing;
        if state != st.state
            || cur != self.core.current
            || jumped
            || (st.state == State::Paused && secs != last_secs)
        {
            self.media.set_state(
                st.state == State::Playing,
                st.state == State::Stopped,
                st.position,
            );
            self.media_sent = (st.state, self.core.current, secs);
        } else if st.state == State::Playing {
            self.media_sent.2 = secs;
        }
    }

    // --- import and lookup ----------------------------------------------

    /// `by_user` is true for files and folders you chose or dropped: those
    /// follow the import setting. Rescans and downloads never copy or move.
    fn start_import(&mut self, paths: Vec<PathBuf>, force: bool, by_user: bool) {
        if paths.is_empty() {
            return;
        }
        if self.import.is_some() {
            self.pending_imports
                .extend(paths.into_iter().map(|p| (p, by_user)));
            return;
        }
        let known = if force {
            Default::default()
        } else {
            self.core
                .lib
                .tracks
                .iter()
                .map(|t| (t.path.clone(), t.modified))
                .collect()
        };
        let s = &self.core.settings;
        let place = (by_user && s.import_mode != ImportMode::Leave).then(|| import::Placement {
            root: s.download_folder(),
            album_folders: s.album_folders,
            move_files: s.import_mode == ImportMode::Move,
        });
        self.import = Some(Import::start(paths, known, place, repainter(&self.ctx)));
        self.core.import_progress = Some((0, 0));
    }

    fn poll_import(&mut self) {
        let Some(imp) = &mut self.import else { return };
        let mut finished = false;
        let mut batches = Vec::new();
        while let Ok(msg) = imp.rx.try_recv() {
            match msg {
                import::Msg::Found(n) => {
                    imp.total = n;
                }
                import::Msg::Batch {
                    tracks,
                    done,
                    total,
                } => {
                    imp.done = done;
                    imp.total = total;
                    batches.push(tracks);
                }
                import::Msg::Finished => finished = true,
            }
        }
        let progress = (imp.done, imp.total);
        for tracks in batches {
            let needs_cjk = !self.cjk_loaded
                && self.core.settings.cjk_font == CjkFont::Auto
                && tracks.iter().any(|t| {
                    crate::fonts::has_cjk(&t.title)
                        || crate::fonts::has_cjk(&t.artist)
                        || crate::fonts::has_cjk(&t.album)
                        || crate::fonts::has_cjk(&t.file_stem())
                });
            let ids = self.core.lib.add_tracks(tracks);
            if !self.plugin_fills.is_empty() {
                self.fill_from_plugins(&ids);
            }
            for id in &ids {
                if let Some(t) = self.core.lib.get(*id) {
                    self.host.track_imported(t);
                }
            }
            if let Some((path, lookup)) = self.dl_pending.clone() {
                if let Some(id) = ids.iter().copied().find(|id| {
                    self.core
                        .lib
                        .get(*id)
                        .map(|t| t.path == path)
                        .unwrap_or(false)
                }) {
                    self.dl_pending = None;
                    if lookup {
                        self.submit_lookup(id, false);
                    }
                    if !matches!(self.ui.dialog, Some(Dialog::Download(_))) {
                        self.apply(Cmd::Navigate(View::Info(id)));
                    }
                }
            }
            if let Some(imp) = &mut self.import {
                imp.imported.extend(ids);
            }
            if needs_cjk {
                crate::fonts::install(&self.ctx, true, &self.core.settings.font);
                self.cjk_loaded = true;
            }
        }
        self.core.import_progress = Some(progress);
        if finished {
            let imp = self.import.take().unwrap();
            self.core.import_progress = None;
            let n = imp.imported.len() as u64;
            self.ui.toast(if n == 0 {
                t("import.nothing_new")
            } else {
                tn("import.done", n)
            });
            self.host.library_changed(self.core.lib.tracks.len());
            if self.core.settings.online_lookup && self.core.settings.lookup_on_import {
                let ids: Vec<i64> = imp
                    .imported
                    .iter()
                    .copied()
                    .filter(|id| self.core.lib.get(*id).map(needs_lookup).unwrap_or(false))
                    .collect();
                for id in ids {
                    self.submit_lookup(id, false);
                }
            }
            if let Some(&(_, by_user)) = self.pending_imports.first() {
                // One kind at a time; the rest wait for the next round.
                let (next, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pending_imports)
                    .into_iter()
                    .partition(|(_, u)| *u == by_user);
                self.pending_imports = rest;
                self.start_import(next.into_iter().map(|(p, _)| p).collect(), false, by_user);
            }
        }
    }

    /// Fills details a plugin gave with `tet.import`, where the file's tags
    /// left them empty or they were only guessed from the file name. A
    /// `cover` value is a picture file, used when the song has none.
    fn fill_from_plugins(&mut self, ids: &[i64]) {
        let mut changed = Vec::new();
        for &id in ids {
            let Some(path) = self.core.lib.get(id).map(|t| t.path.clone()) else {
                continue;
            };
            let Some(fields) = self.plugin_fills.remove(&path) else {
                continue;
            };
            let mut cover = None;
            if let Some(tr) = self.core.lib.get_mut(id) {
                for (field, value) in fields {
                    if field == "cover" {
                        if tr.cover.is_none() {
                            cover = std::fs::read(&value).ok();
                        }
                    } else if (tr.get_field(&field).is_empty()
                        || tr.origins.get(&field).map(String::as_str) == Some(origin::FILENAME))
                        && tr.set_field(&field, &value)
                    {
                        tr.origins.insert(field, "plugin".into());
                    }
                }
                if let Some(key) = cover
                    .as_deref()
                    .and_then(|b| crate::covers::store(b, false))
                {
                    tr.cover = Some(key);
                    tr.origins.insert("cover".into(), "plugin".into());
                }
            }
            self.core.lib.save(id);
            let embed = cover
                .as_deref()
                .and_then(|b| crate::covers::prepare_embed(b, false, 1200));
            changed.push((id, embed));
        }
        for (id, embed) in changed {
            self.write_files(&[id], embed, false);
        }
    }

    fn submit_lookup(&mut self, id: i64, from_user: bool) {
        if !self.core.settings.online_lookup || self.core.lookups_running.contains(&id) {
            return;
        }
        let Some(tr) = self.core.lib.get(id) else {
            return;
        };
        let q = Query {
            track_id: id,
            title: tr.display_title(),
            artist: tr.artist.clone(),
            album: tr.album.clone(),
            duration_ms: tr.duration_ms,
            source_kind: tr.source_kind.clone(),
            source_url: tr.source_url.clone(),
            has_cover: tr.cover.is_some(),
            fetch_covers: self.core.settings.fetch_covers,
            ..Default::default()
        };
        self.core.lookups_running.insert(id);
        if from_user {
            self.user_lookups.insert(id);
        }
        self.lookup.submit(q);
    }

    fn poll_lookups(&mut self) {
        let mut covers_changed = HashSet::new();
        let mut changed = Vec::new();
        while let Ok((id, outcome)) = self.lookup.rx.try_recv() {
            self.core.lookups_running.remove(&id);
            let from_user = self.user_lookups.remove(&id);
            let Some(tr) = self.core.lib.get_mut(id) else {
                continue;
            };
            let mut filled = 0;
            match outcome {
                Outcome::Found(found) => {
                    for (field, value, from) in found.fields {
                        let existing = tr.get_field(&field);
                        let guess = matches!(
                            tr.origins.get(&field).map(|s| s.as_str()),
                            Some(origin::FILENAME)
                        );
                        // MusicBrainz knows better than our guess from a video title.
                        let video_guess = from == origin::MUSICBRAINZ
                            && matches!(
                                tr.origins.get(&field).map(|s| s.as_str()),
                                Some(origin::YOUTUBE)
                            )
                            && matches!(field.as_str(), "title" | "artist");
                        if (existing.is_empty() || guess || video_guess)
                            && existing != value
                            && tr.set_field(&field, &value)
                        {
                            tr.origins.insert(field, from.to_string());
                            filled += 1;
                        }
                    }
                    if let Some((key, from)) = found.cover {
                        if tr.cover.is_none()
                            || matches!(
                                tr.origins.get("cover").map(|s| s.as_str()),
                                Some(origin::YOUTUBE)
                            ) && from != origin::YOUTUBE
                        {
                            tr.cover = Some(key);
                            tr.origins.insert("cover".into(), from.into());
                            covers_changed.insert(id);
                            filled += 1;
                        }
                    }
                    if let Some(mb) = found.musicbrainz_id {
                        tr.musicbrainz_id = mb;
                    }
                    tr.lookup = LookupState::Found;
                }
                Outcome::NothingFound => tr.lookup = LookupState::NothingFound,
                Outcome::Failed(e) => {
                    tr.lookup = LookupState::Failed;
                    if from_user {
                        self.ui.toast(tf("lookup.failed", &[("error", &e)]));
                    }
                }
            }
            let snapshot = tr.clone();
            for (field, value, plugin) in self.host.lookup(&snapshot) {
                if let Some(tr) = self.core.lib.get_mut(id) {
                    if tr.get_field(&field).is_empty() && tr.set_field(&field, &value) {
                        tr.origins.insert(field, plugin);
                        filled += 1;
                    }
                }
            }
            if from_user {
                let name = snapshot.display_title();
                self.ui.toast(if filled > 0 {
                    tf("lookup.updated", &[("title", &name)])
                } else {
                    tf("lookup.nothing_new", &[("title", &name)])
                });
            }
            changed.push(id);
        }
        if !changed.is_empty() {
            self.core.lib.save_many(&changed);
            for id in &changed {
                let cover = if covers_changed.contains(id) {
                    self.cover_bytes(*id)
                } else {
                    None
                };
                self.write_files(&[*id], cover, false);
            }
            self.share_album_covers(&changed);
        }
        self.core.lookups_pending = self.lookup.pending();
    }

    /// When one song of an album gets a cover, give it to the rest too.
    fn share_album_covers(&mut self, ids: &[i64]) {
        let mut extra = Vec::new();
        for id in ids {
            let Some(tr) = self.core.lib.get(*id) else {
                continue;
            };
            let (Some(cover), Some(key)) = (tr.cover.clone(), self.core.lib.album_key_of(tr))
            else {
                continue;
            };
            let from = tr.origins.get("cover").cloned().unwrap_or_default();
            let Some(album) = self.core.lib.album(&key) else {
                continue;
            };
            let others: Vec<i64> = album.tracks.clone();
            for o in others {
                if let Some(t2) = self.core.lib.get_mut(o) {
                    if t2.cover.is_none() {
                        t2.cover = Some(cover.clone());
                        t2.origins.insert("cover".into(), from.clone());
                        extra.push(o);
                    }
                }
            }
        }
        if !extra.is_empty() {
            self.core.lib.save_many(&extra);
            for id in &extra {
                let cover = self.cover_bytes(*id);
                self.write_files(&[*id], cover, false);
            }
        }
    }

    fn poll_workers(&mut self) {
        while let Ok((id, result)) = self.analysis_rx.try_recv() {
            self.core.analysing.remove(&id);
            match result {
                Ok(a) => {
                    if let Some(tr) = self.core.lib.get_mut(id) {
                        tr.analysis = Some(a);
                    }
                    self.core.lib.save_stats(id);
                }
                Err(e) => self.ui.toast(tf("info.check_failed", &[("error", &e)])),
            }
        }
        while let Ok(p) = self.picker_rx.try_recv() {
            match p {
                Picked::Import(paths) => {
                    if let Some(first) = paths.first() {
                        self.core.settings.last_import_dir = first
                            .parent()
                            .map(|p| p.to_path_buf())
                            .or(Some(first.clone()));
                        self.settings_dirty = Some(Instant::now());
                    }
                    self.start_import(paths, false, true);
                }
                Picked::Cover(ids, path) => {
                    let bytes = std::fs::read(&path).ok();
                    match bytes
                        .as_deref()
                        .and_then(|b| crate::covers::store(b, false))
                    {
                        Some(key) => {
                            for id in &ids {
                                if let Some(tr) = self.core.lib.get_mut(*id) {
                                    tr.cover = Some(key.clone());
                                    tr.origins.insert("cover".into(), origin::USER.into());
                                }
                            }
                            self.core.lib.save_many(&ids);
                            let embed = bytes
                                .as_deref()
                                .and_then(|b| crate::covers::prepare_embed(b, false, 1200));
                            self.write_files(&ids, embed, false);
                        }
                        None => self.ui.toast(t("cover.unreadable")),
                    }
                }
                Picked::DownloadCover(path) => {
                    let ok = match (std::fs::read(&path), &mut self.ui.dialog) {
                        (Ok(bytes), Some(Dialog::Download(f))) => {
                            f.set_picture(&self.ctx, bytes, false)
                        }
                        (Ok(_), _) => true,
                        (Err(_), _) => false,
                    };
                    if !ok {
                        self.ui.toast(t("cover.unreadable"));
                    }
                }
                Picked::YtDlp(path) => {
                    self.core.settings.ytdlp_path = path.to_string_lossy().into_owned();
                    self.settings_dirty = Some(Instant::now());
                    self.refresh_tools();
                }
                Picked::DownloadFolder(path) => {
                    self.core.settings.download_folder = Some(path);
                    self.settings_dirty = Some(Instant::now());
                }
            }
        }
    }

    fn pick(&self, kind: &'static str, ids: Vec<i64>) {
        let tx = self.picker_tx.clone();
        let start = self.core.settings.last_import_dir.clone();
        let rp = repainter(&self.ctx);
        std::thread::spawn(move || {
            let mut dlg = rfd::FileDialog::new();
            if let Some(dir) = &start {
                dlg = dlg.set_directory(dir);
            }
            let picked = match kind {
                "files" => dlg
                    .add_filter(t("import.filter_audio"), crate::metadata::AUDIO_EXTENSIONS)
                    .pick_files()
                    .map(Picked::Import),
                "folder" => dlg.pick_folder().map(|f| Picked::Import(vec![f])),
                "dlfolder" => dlg.pick_folder().map(Picked::DownloadFolder),
                "ytdlp" => dlg.pick_file().map(Picked::YtDlp),
                "dlcover" => dlg
                    .add_filter(t("import.filter_images"), &["jpg", "jpeg", "png", "webp"])
                    .pick_file()
                    .map(Picked::DownloadCover),
                _ => dlg
                    .add_filter(t("import.filter_images"), &["jpg", "jpeg", "png", "webp"])
                    .pick_file()
                    .map(|f| Picked::Cover(ids, f)),
            };
            if let Some(p) = picked {
                let _ = tx.send(p);
                rp();
            }
        });
    }

    fn apply_plugin_actions(&mut self) -> Option<Duration> {
        let (actions, next) = self.host.poll();
        for a in actions {
            match a {
                plugins::Action::Play => {
                    if self.core.status.state != State::Playing {
                        self.toggle()
                    }
                }
                plugins::Action::Pause => {
                    if self.core.status.state == State::Playing {
                        self.toggle()
                    }
                }
                plugins::Action::Toggle => self.toggle(),
                plugins::Action::Next => self.next(false),
                plugins::Action::Previous => self.previous(),
                plugins::Action::Seek(s) => self.engine.seek(Duration::from_secs_f64(s.max(0.0))),
                plugins::Action::SetVolume(v) => self.set_volume(v),
                plugins::Action::PlayTrack(id) => self.play_ids(vec![id], 0, t("queue.plugin")),
                plugins::Action::QueueTrack(id) => self.core.queue.add(&[id]),
                plugins::Action::PlayNext(id) => self.core.queue.play_next(&[id]),
                plugins::Action::Notify(msg) => self.ui.toast(msg),
                plugins::Action::SetField {
                    track,
                    field,
                    value,
                } => {
                    if let Some(tr) = self.core.lib.get_mut(track) {
                        if tr.set_field(&field, &value) {
                            tr.origins.insert(field, "plugin".into());
                            self.core.lib.save(track);
                            self.write_files(&[track], None, false);
                        }
                    }
                }
                plugins::Action::Ask { id, title, label } => {
                    self.ui.dialog = Some(Dialog::Name(
                        crate::ui::dialogs::NameDialog::plugin_ask(id, title, label),
                    ));
                }
                plugins::Action::Import(items) => {
                    let mut paths = Vec::new();
                    for (path, fields) in items {
                        if !path.is_file() {
                            log::warn!(
                                "plugin asked to import {}, which isn't there",
                                path.display()
                            );
                            continue;
                        }
                        if !fields.is_empty() {
                            self.plugin_fills.insert(path.clone(), fields);
                        }
                        paths.push(path);
                    }
                    self.start_import(paths, true, false);
                }
            }
        }
        self.core.plugin_commands = self.host.commands();
        self.core.plugin_log = self.host.log_lines();
        self.core.plugin_status = self
            .host
            .status_lines()
            .into_iter()
            .map(|(_, text)| text)
            .collect();
        if self.core.lib.revision != self.plugin_rev && !self.host.is_empty() {
            self.plugin_rev = self.core.lib.revision;
            self.host.set_tracks(&self.core.lib.tracks);
        }
        next
    }

    fn handle_media_events(&mut self) {
        while let Ok(ev) = self.media.rx.try_recv() {
            match ev {
                media::Event::Play => {
                    if self.core.status.state != State::Playing {
                        self.toggle();
                    }
                }
                media::Event::Pause => {
                    if self.core.status.state == State::Playing {
                        self.toggle();
                    }
                }
                media::Event::Toggle => self.toggle(),
                media::Event::Next => self.next(false),
                media::Event::Previous => self.previous(),
                media::Event::Stop => {
                    self.finish_current(true);
                    self.engine.stop();
                    self.core.status.state = State::Stopped;
                }
                media::Event::SeekBy(s) => {
                    let p = self.core.status.position.as_secs_f64() + s;
                    self.engine.seek(Duration::from_secs_f64(p.max(0.0)));
                }
                media::Event::SetPosition(p) => self.engine.seek(p),
                media::Event::SetVolume(v) => self.set_volume(v as f32),
                media::Event::Raise => self.ctx.send_viewport_cmd(egui::ViewportCommand::Focus),
                media::Event::Quit => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }
    }

    fn handle_input(&mut self, cmds: &mut Vec<Cmd>) {
        let typing = self.ctx.wants_keyboard_input();
        let dropped: Vec<PathBuf> = self.ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            self.start_import(dropped, false, true);
        }
        #[cfg(target_os = "macos")]
        {
            let opened = crate::macos::take_files();
            if !opened.is_empty() {
                self.start_import(opened, false, true);
            }
        }
        // Command and Option with the arrow keys move the cursor in text on
        // macOS, so they are only shortcuts outside text boxes there.
        let arrows = !(cfg!(target_os = "macos") && typing);
        let mut window = None;
        self.ctx.input_mut(|i| {
            use egui::{Key, KeyboardShortcut, Modifiers};
            if i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::F)) {
                self.ui.focus_search = true;
            }
            if arrows
                && i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::ArrowRight))
            {
                cmds.push(Cmd::Next);
            }
            if arrows
                && i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::ArrowLeft))
            {
                cmds.push(Cmd::Previous);
            }
            if arrows
                && i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::ArrowUp))
            {
                cmds.push(Cmd::SetVolume((self.core.settings.volume + 0.05).min(1.0)));
            }
            if arrows
                && i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::ArrowDown))
            {
                cmds.push(Cmd::SetVolume((self.core.settings.volume - 0.05).max(0.0)));
            }
            if (arrows
                && i.consume_shortcut(&KeyboardShortcut::new(Modifiers::ALT, Key::ArrowLeft)))
                || i.pointer.button_pressed(egui::PointerButton::Extra1)
            {
                cmds.push(Cmd::Back);
            }
            // What Mac apps are expected to have.
            if cfg!(target_os = "macos") {
                let mut pressed =
                    |key| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, key));
                if pressed(Key::OpenBracket) {
                    cmds.push(Cmd::Back);
                }
                if pressed(Key::Comma) {
                    cmds.push(Cmd::Navigate(View::Settings));
                }
                if pressed(Key::W) {
                    window = Some(egui::ViewportCommand::Close);
                }
                if pressed(Key::M) {
                    window = Some(egui::ViewportCommand::Minimized(true));
                }
            }
            // Pasting a link anywhere outside a text box opens the download dialog.
            if !typing && self.ui.dialog.is_none() {
                for e in &i.events {
                    if let egui::Event::Paste(text) = e {
                        let text = text.trim();
                        if text.starts_with("http://") || text.starts_with("https://") {
                            cmds.push(Cmd::OpenDownload(text.to_string()));
                        }
                    }
                }
            }
            if !typing && self.ui.dialog.is_none() && i.consume_key(Modifiers::NONE, Key::Space) {
                cmds.push(Cmd::Toggle);
            }
        });
        if let Some(cmd) = window {
            self.ctx.send_viewport_cmd(cmd);
        }
    }

    fn apply(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::PlayIds { ids, start, name } => self.play_ids(ids, start, name),
            Cmd::ShuffleIds { ids, name } => {
                self.core.settings.shuffle = true;
                if let Some(id) = self.core.queue.shuffle_context(ids, name) {
                    self.start_track(id);
                }
            }
            Cmd::PlayNext(ids) => {
                self.ui.toast(tn("queue.added_next", ids.len() as u64));
                self.core.queue.play_next(&ids);
            }
            Cmd::AddToQueue(ids) => {
                self.ui.toast(tn("queue.added", ids.len() as u64));
                self.core.queue.add(&ids);
            }
            Cmd::Toggle => self.toggle(),
            Cmd::Next => self.next(false),
            Cmd::Previous => self.previous(),
            Cmd::Seek(d) => {
                self.engine.seek(d);
                self.core.status.position = d;
                self.media
                    .set_state(self.core.status.state == State::Playing, false, d);
            }
            Cmd::SetVolume(v) => self.set_volume(v),
            Cmd::ToggleMute => {
                self.core.settings.muted = !self.core.settings.muted;
                self.engine.set_volume(if self.core.settings.muted {
                    0.0
                } else {
                    self.core.settings.volume
                });
                self.settings_dirty = Some(Instant::now());
            }
            Cmd::SetShuffle(on) => {
                self.core.queue.set_shuffle(on);
                self.core.settings.shuffle = on;
                self.settings_dirty = Some(Instant::now());
            }
            Cmd::CycleRepeat => {
                let r = match self.core.queue.repeat {
                    Repeat::Off => Repeat::All,
                    Repeat::All => Repeat::One,
                    Repeat::One => Repeat::Off,
                };
                self.core.queue.repeat = r;
                self.core.settings.repeat = r;
                self.settings_dirty = Some(Instant::now());
            }
            Cmd::SetLiked(ids, on) => {
                for id in &ids {
                    if let Some(tr) = self.core.lib.get_mut(*id) {
                        tr.liked = on;
                    }
                    self.core.lib.save_stats(*id);
                }
            }
            Cmd::Navigate(view) => {
                if self.ui.view != view {
                    let prev = std::mem::replace(&mut self.ui.view, view);
                    if prev != View::Search || self.ui.view != View::Search {
                        self.ui.history.push(prev);
                    }
                    if self.ui.history.len() > 50 {
                        self.ui.history.remove(0);
                    }
                    self.ui.selected.clear();
                    self.ui.anchor = None;
                }
            }
            Cmd::Back => {
                if let Some(v) = self.ui.history.pop() {
                    self.ui.view = v;
                    self.ui.selected.clear();
                }
            }
            Cmd::ImportFiles => self.pick("files", Vec::new()),
            Cmd::ImportFolder => self.pick("folder", Vec::new()),
            Cmd::PickCover(ids) => self.pick("cover", ids),
            Cmd::CancelImport => {
                if let Some(i) = &self.import {
                    i.cancel();
                }
                self.pending_imports.clear();
            }
            Cmd::OpenEdit(ids) => {
                self.ui.dialog = Some(Dialog::Edit(ui::dialogs::EditDialog::new(&self.core, ids)));
            }
            Cmd::SaveEdit {
                ids,
                changes,
                write_file,
            } => {
                for id in &ids {
                    if let Some(tr) = self.core.lib.get_mut(*id) {
                        for (field, value) in &changes {
                            if tr.set_field(field, value) {
                                tr.origins.insert(field.clone(), origin::USER.into());
                            }
                        }
                    }
                }
                self.core.lib.save_many(&ids);
                if write_file {
                    self.write_files(&ids, None, true);
                }
            }
            Cmd::Lookup(ids) => {
                if !self.core.settings.online_lookup {
                    self.ui.toast(t("lookup.disabled"));
                }
                for id in ids {
                    self.submit_lookup(id, true);
                }
            }
            Cmd::LookupAllMissing => {
                let ids: Vec<i64> = self
                    .core
                    .lib
                    .tracks
                    .iter()
                    .filter(|t| {
                        matches!(t.lookup, LookupState::NotTried | LookupState::Failed)
                            && needs_lookup(t)
                    })
                    .map(|t| t.id)
                    .collect();
                self.ui.toast(tn("lookup.queued", ids.len() as u64));
                for id in ids {
                    self.submit_lookup(id, false);
                }
            }
            Cmd::Analyse(id) => {
                if let Some(tr) = self.core.lib.get(id) {
                    self.core.analysing.insert(id);
                    let _ = self.analysis_tx.send((id, tr.path.clone()));
                }
            }
            Cmd::ShowInFolder(id) => {
                if let Some(tr) = self.core.lib.get(id) {
                    show_in_folder(&tr.path);
                }
            }
            Cmd::OpenUrl(u) => open_url(&u),
            Cmd::OpenDataFolder => open_external(&crate::paths::data_dir().to_string_lossy()),
            Cmd::SortIntoAlbumFolders => {
                let ids: Vec<i64> = self.core.lib.tracks.iter().map(|t| t.id).collect();
                let moved = self.place_files(&ids);
                self.ui.toast(tn("settings.sorted_folders", moved as u64));
            }
            Cmd::Remove(ids) => {
                if self.core.current.map(|c| ids.contains(&c)).unwrap_or(false) {
                    self.finish_current(true);
                    self.engine.stop();
                    self.core.current = None;
                }
                self.core.queue.remove_everywhere(&ids);
                self.core.lib.remove_tracks(&ids);
                self.ui.selected.clear();
                self.ui.toast(tn("library.removed", ids.len() as u64));
            }
            Cmd::RemoveMissing => {
                let gone: Vec<i64> = self
                    .core
                    .lib
                    .tracks
                    .iter()
                    .filter(|t| !t.path.exists())
                    .map(|t| t.id)
                    .collect();
                let n = gone.len() as u64;
                self.apply(Cmd::Remove(gone));
                if n == 0 {
                    self.ui.toast(t("library.none_missing"));
                }
            }
            Cmd::Rescan => {
                let paths: Vec<PathBuf> = self
                    .core
                    .lib
                    .tracks
                    .iter()
                    .map(|t| t.path.clone())
                    .filter(|p| p.exists())
                    .collect();
                self.start_import(paths, true, false);
            }
            Cmd::NewPlaylist { name, tracks } => match self.core.lib.db.create_playlist(&name) {
                Ok(id) => {
                    if !tracks.is_empty() {
                        let _ = self.core.lib.db.set_playlist_tracks(id, &tracks);
                    }
                    self.core.lib.reload_playlists();
                    self.apply(Cmd::Navigate(View::Playlist(id)));
                }
                Err(e) => log::warn!("create playlist: {e}"),
            },
            Cmd::PluginAnswer(id, text) => self.host.answer(id, text),
            Cmd::RenamePlaylist(id, name) => {
                let _ = self.core.lib.db.rename_playlist(id, &name);
                self.core.lib.reload_playlists();
            }
            Cmd::DeletePlaylist(id) => {
                let _ = self.core.lib.db.delete_playlist(id);
                self.core.lib.reload_playlists();
                if self.ui.view == View::Playlist(id) {
                    self.ui.view = View::Albums;
                }
            }
            Cmd::AddToPlaylist { playlist, ids } => {
                let name = self
                    .core
                    .lib
                    .playlist(playlist)
                    .map(|p| p.name.clone())
                    .unwrap_or_default();
                self.core.lib.add_to_playlist(playlist, &ids);
                self.ui
                    .toast(tn("playlist.added", ids.len() as u64).replace("{name}", &name));
            }
            Cmd::RemoveFromPlaylist {
                playlist,
                positions,
            } => {
                if let Some(p) = self.core.lib.playlist(playlist) {
                    let tracks: Vec<i64> = p
                        .tracks
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| !positions.contains(i))
                        .map(|(_, t)| *t)
                        .collect();
                    self.core.lib.set_playlist(playlist, tracks);
                }
            }
            Cmd::MoveInPlaylist { playlist, from, to } => {
                if let Some(p) = self.core.lib.playlist(playlist) {
                    let mut tracks = p.tracks.clone();
                    if from < tracks.len() && to < tracks.len() {
                        let x = tracks.remove(from);
                        tracks.insert(to, x);
                        self.core.lib.set_playlist(playlist, tracks);
                    }
                }
            }
            Cmd::SetAlbum {
                mut ids,
                album,
                artist,
            } => {
                // Songs without an album artist are grouped by folder, so a
                // song added from elsewhere would make a second album with
                // the same name. Give the album's songs the album artist too.
                let added = ids.len() as u64;
                if !artist.is_empty() {
                    let existing: Vec<i64> = self
                        .core
                        .lib
                        .albums
                        .iter()
                        .filter(|a| a.title == album && a.artist == artist)
                        .flat_map(|a| a.tracks.iter().copied())
                        .filter(|id| {
                            self.core
                                .lib
                                .get(*id)
                                .is_some_and(|t| t.album_artist.trim().is_empty())
                        })
                        .collect();
                    for id in existing {
                        if !ids.contains(&id) {
                            ids.push(id);
                        }
                    }
                }
                for id in &ids {
                    if let Some(tr) = self.core.lib.get_mut(*id) {
                        tr.album = album.clone();
                        tr.origins.insert("album".into(), origin::USER.into());
                        if !artist.is_empty() {
                            tr.album_artist = artist.clone();
                            tr.origins
                                .insert("album_artist".into(), origin::USER.into());
                        }
                    }
                }
                self.core.lib.save_many(&ids);
                self.write_files(&ids, None, false);
                self.ui
                    .toast(tn("album.added", added).replace("{name}", &album));
            }
            Cmd::SkipToUpcoming(offset) => {
                self.finish_current(true);
                if let Some(id) = self.core.queue.skip_to_upcoming(offset) {
                    self.core.current = None;
                    self.start_track(id);
                }
            }
            Cmd::RemoveFromQueue(i) => {
                self.core.queue.manual.remove(i);
            }
            Cmd::ClearQueue => self.core.queue.clear_manual(),
            Cmd::RunPluginCommand(i) => self.host.run_command(i),
            Cmd::ApplySettings(new) => self.apply_settings(*new),
            Cmd::SetSidebarWidth(w) => {
                self.core.settings.sidebar_width = w.clamp(ui::SIDEBAR_MIN, ui::SIDEBAR_MAX);
                self.settings_dirty = Some(Instant::now());
            }
            Cmd::OpenDownload(url) => {
                let url = url.trim().to_string();
                let fetch = !url.is_empty() && !self.core.download.busy();
                self.ui.dialog = Some(Dialog::Download(Box::new(ui::download::DownloadForm::new(
                    url.clone(),
                ))));
                if fetch {
                    self.apply(Cmd::FetchVideo(url));
                }
            }
            Cmd::FetchVideo(url) => {
                if self.core.download.busy() {
                    return;
                }
                // Rather than make people find and install programs, fetch
                // them the first time they are needed: Tetplayer's own
                // yt-dlp, and for YouTube a JavaScript runtime (Deno).
                let custom = self.core.settings.ytdlp_path.clone();
                let need_ytdlp = !crate::ytdlp::has_own_ytdlp(&custom) && !self.ytdlp_tried;
                let need_js = self.core.tools.js.is_none()
                    && crate::ytdlp::is_youtube(&url)
                    && !self.js_tried;
                self.ytdlp_tried |= need_ytdlp;
                self.js_tried |= need_js;
                let set_up = need_ytdlp || need_js;
                self.core.download = if set_up {
                    crate::ytdlp::State::SettingUp
                } else {
                    crate::ytdlp::State::Fetching
                };
                let mut tools = self.core.tools.clone();
                let tx = self.dl_tx.clone();
                let rp = repainter(&self.ctx);
                std::thread::spawn(move || {
                    if set_up {
                        let mut errors = Vec::new();
                        if need_ytdlp {
                            if let Err(e) = crate::ytdlp::install() {
                                errors.push(format!("yt-dlp: {e}"));
                            }
                        }
                        if need_js {
                            if let Err(e) = crate::ytdlp::install_deno() {
                                errors.push(format!("Deno: {e}"));
                            }
                        }
                        tools = crate::ytdlp::find(&custom);
                        let _ = tx.send(crate::ytdlp::Msg::SetUp(errors));
                        rp();
                    } else if let Some(v) = crate::ytdlp::keep_fresh() {
                        let _ = tx.send(crate::ytdlp::Msg::Version(Some(v)));
                        rp();
                    }
                    let info = crate::ytdlp::fetch_info(&tools, &url).map(Box::new);
                    let _ = tx.send(crate::ytdlp::Msg::Info(info));
                    rp();
                });
            }
            Cmd::StartDownload(req) => {
                if self.core.download.busy() {
                    return;
                }
                let title = if req.track.title.is_empty() {
                    req.file_stem.clone()
                } else {
                    req.track.title.clone()
                };
                self.core.download = crate::ytdlp::State::Downloading {
                    title,
                    progress: 0.0,
                    converting: false,
                    retrying: false,
                };
                let tools = self.core.tools.clone();
                let tx = self.dl_tx.clone();
                let slot = self.dl_child.clone();
                let rp = repainter(&self.ctx);
                self.dl_pending = None;
                let lookup_after = req.lookup_after;
                std::thread::spawn(move || {
                    let tx2 = tx.clone();
                    let rp2 = rp.clone();
                    let r = crate::ytdlp::download(&tools, &req, &slot, move |p| {
                        let _ = tx2.send(crate::ytdlp::Msg::Progress(p));
                        rp2();
                    });
                    let _ = tx.send(crate::ytdlp::Msg::Done(r));
                    rp();
                });
                self.dl_lookup_after = lookup_after;
            }
            Cmd::CancelDownload => crate::ytdlp::cancel(&self.dl_child),
            Cmd::ClearDownload => {
                if !self.core.download.busy() {
                    self.core.download = crate::ytdlp::State::Idle;
                }
            }
            Cmd::InstallYtDlp => {
                self.core.tool_busy = Some(t("download.installing"));
                let tx = self.dl_tx.clone();
                let rp = repainter(&self.ctx);
                std::thread::spawn(move || {
                    let r = crate::ytdlp::install()
                        .and_then(|p| crate::ytdlp::version(&p))
                        .map(|v| format!("yt-dlp {v}"));
                    let _ = tx.send(crate::ytdlp::Msg::Tool(r));
                    rp();
                });
            }
            Cmd::UpdateYtDlp => {
                let Some(path) = self.core.tools.ytdlp.clone() else {
                    return;
                };
                self.core.tool_busy = Some(t("settings.ytdlp_updating"));
                let tx = self.dl_tx.clone();
                let rp = repainter(&self.ctx);
                std::thread::spawn(move || {
                    let _ = tx.send(crate::ytdlp::Msg::Tool(
                        crate::ytdlp::update(&path).map(|v| format!("yt-dlp {v}")),
                    ));
                    rp();
                });
            }
            Cmd::PickYtDlp => self.pick("ytdlp", Vec::new()),
            Cmd::PickDownloadFolder => self.pick("dlfolder", Vec::new()),
            Cmd::PickDownloadCover => self.pick("dlcover", Vec::new()),
            Cmd::InstallDeno => {
                self.core.tool_busy = Some(t("download.installing_deno"));
                let tx = self.dl_tx.clone();
                let rp = repainter(&self.ctx);
                std::thread::spawn(move || {
                    let _ = tx.send(crate::ytdlp::Msg::Tool(crate::ytdlp::install_deno()));
                    rp();
                });
            }
            Cmd::InstallFfmpeg => {
                self.core.tool_busy = Some(t("download.installing_ffmpeg"));
                let tx = self.dl_tx.clone();
                let rp = repainter(&self.ctx);
                std::thread::spawn(move || {
                    let _ = tx.send(crate::ytdlp::Msg::Tool(crate::ytdlp::install_ffmpeg()));
                    rp();
                });
            }
        }
    }

    /// Looks for yt-dlp and ffmpeg again and reads yt-dlp's version in the
    /// background.
    fn refresh_tools(&mut self) {
        self.core.tools = crate::ytdlp::find(&self.core.settings.ytdlp_path);
        self.core.ytdlp_version = None;
        if let Some(p) = self.core.tools.ytdlp.clone() {
            let tx = self.dl_tx.clone();
            let rp = repainter(&self.ctx);
            std::thread::spawn(move || {
                let _ = tx.send(crate::ytdlp::Msg::Version(crate::ytdlp::version(&p).ok()));
                rp();
            });
        }
    }

    fn poll_downloads(&mut self) {
        use crate::ytdlp::{Msg, Progress, State};
        while let Ok(msg) = self.dl_rx.try_recv() {
            match msg {
                Msg::Info(Ok(info)) => self.core.download = State::Ready(info),
                Msg::Info(Err(e)) => self.core.download = State::Failed(e),
                Msg::Progress(p) => {
                    if let State::Downloading {
                        progress,
                        converting,
                        retrying,
                        ..
                    } = &mut self.core.download
                    {
                        match p {
                            Progress::Percent(v) => *progress = v,
                            Progress::Converting => *converting = true,
                            Progress::Retrying => {
                                *retrying = true;
                                *progress = 0.0;
                                *converting = false;
                            }
                        }
                    }
                }
                Msg::Done(Ok((path, warning))) => {
                    let name = path
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    self.ui.toast(tf("download.saved", &[("name", &name)]));
                    self.dl_pending = Some((path.clone(), self.dl_lookup_after));
                    self.start_import(vec![path.clone()], true, false);
                    self.core.download = State::Done { path, warning };
                }
                Msg::Done(Err(e)) => {
                    if e == "cancelled" {
                        self.ui.toast(t("download.cancelled"));
                        self.core.download = State::Idle;
                    } else {
                        self.core.download = State::Failed(e);
                    }
                }
                Msg::Tool(r) => {
                    self.core.tool_busy = None;
                    match r {
                        Ok(v) => {
                            self.ui.toast(tf("settings.tool_ready", &[("name", &v)]));
                            self.refresh_tools();
                        }
                        Err(e) => self.ui.toast(tf("settings.tool_failed", &[("error", &e)])),
                    }
                }
                Msg::Version(v) => self.core.ytdlp_version = v,
                Msg::SetUp(errors) => {
                    for e in &errors {
                        // The dialog offers the buttons again for what failed.
                        log::warn!("Could not set up {e}");
                    }
                    self.refresh_tools();
                    self.core.setup_failed = self.core.tools.ytdlp.is_none();
                    if matches!(self.core.download, State::SettingUp) {
                        self.core.download = State::Fetching;
                    }
                }
            }
        }
    }

    /// Cover bytes from the cache, for embedding.
    fn cover_bytes(&self, id: i64) -> Option<Vec<u8>> {
        let key = self.core.lib.get(id)?.cover.clone()?;
        std::fs::read(crate::covers::cover_path(&key)).ok()
    }

    /// Writes the library's details for `ids` into the files. `force` writes
    /// even when "save changes into the music files" is off (the user ticked
    /// the box in the edit dialog). The song that is playing is written once
    /// it stops, so the decoder is not reading a file being rewritten.
    fn write_files(&mut self, ids: &[i64], cover: Option<Vec<u8>>, force: bool) {
        // Details may have changed the album, so tidy the folders too.
        self.place_files(ids);
        if !force && !self.core.settings.save_to_files {
            return;
        }
        let mut failed = 0u64;
        let mut cannot = 0u64;
        for id in ids {
            if Some(*id) == self.core.current && self.core.status.state != State::Stopped {
                let entry = self.deferred_writes.entry(*id).or_insert(None);
                if cover.is_some() {
                    *entry = cover.clone();
                }
                continue;
            }
            match self.write_one(*id, cover.as_deref()) {
                Ok(()) => {}
                Err(true) => cannot += 1,
                Err(false) => failed += 1,
            }
        }
        if failed > 0 {
            self.ui.toast(tn("edit.write_failed", failed));
        }
        if force && cannot > 0 {
            self.ui.toast(tn("edit.cannot_hold", cannot));
        }
    }

    /// Err(true): the format cannot hold tags. Err(false): writing failed.
    fn write_one(&mut self, id: i64, cover: Option<&[u8]>) -> Result<(), bool> {
        let Some(tr) = self.core.lib.get(id) else {
            return Ok(());
        };
        if !crate::metadata::tags::can_hold_tags(&tr.path) {
            return Err(true);
        }
        if let Err(e) = crate::metadata::tags::write(
            tr,
            crate::metadata::tags::Extras {
                cover,
                source: true,
            },
        ) {
            log::warn!("Writing tags to {} failed: {e}", tr.path.display());
            return Err(false);
        }
        let modified = crate::metadata::tags::modified_time(&tr.path);
        if let (Some(tr), Some(m)) = (self.core.lib.get_mut(id), modified) {
            tr.modified = m;
        }
        self.core.lib.save_stats(id);
        Ok(())
    }

    /// Moves songs kept in the download folder into the folder for their
    /// album. Songs anywhere else are never moved. Returns how many moved.
    fn place_files(&mut self, ids: &[i64]) -> usize {
        if !self.core.settings.album_folders {
            return 0;
        }
        let root = self.core.settings.download_folder();
        let mut moved = 0;
        for &id in ids {
            let Some(tr) = self.core.lib.get(id) else {
                continue;
            };
            let Some(parent) = tr.path.parent().map(|p| p.to_path_buf()) else {
                continue;
            };
            // Only the download folder itself and the album folders in it.
            let in_root = crate::paths::same_dir(&parent, &root)
                || parent
                    .parent()
                    .is_some_and(|g| crate::paths::same_dir(g, &root));
            if !in_root {
                continue;
            }
            let target_dir = self.core.settings.album_folder(&tr.album);
            if crate::paths::same_dir(&parent, &target_dir) {
                continue;
            }
            // The file is open while it plays; move it once it stops.
            if Some(id) == self.core.current && self.core.status.state != State::Stopped {
                self.deferred_moves.insert(id);
                continue;
            }
            let Some(name) = tr.path.file_name() else {
                continue;
            };
            if let Err(e) = std::fs::create_dir_all(&target_dir) {
                log::warn!("Could not create {}: {e}", target_dir.display());
                continue;
            }
            let target = crate::paths::free_path(&target_dir.join(name));
            match std::fs::rename(&tr.path, &target) {
                Ok(()) => {
                    self.core.lib.set_path(id, target);
                    moved += 1;
                    // Leave no empty album folders behind.
                    if !crate::paths::same_dir(&parent, &root) {
                        let _ = std::fs::remove_dir(&parent);
                    }
                }
                Err(e) => log::warn!("Could not move {}: {e}", tr.path.display()),
            }
        }
        moved
    }

    fn flush_deferred_writes(&mut self) {
        let ready: Vec<i64> = self
            .deferred_moves
            .iter()
            .copied()
            .filter(|id| Some(*id) != self.core.current || self.core.status.state == State::Stopped)
            .collect();
        for id in &ready {
            self.deferred_moves.remove(id);
        }
        if !ready.is_empty() {
            self.place_files(&ready);
        }
        let pending: Vec<(i64, Option<Vec<u8>>)> = self
            .deferred_writes
            .iter()
            .filter(|(id, _)| {
                Some(**id) != self.core.current || self.core.status.state == State::Stopped
            })
            .map(|(id, c)| (*id, c.clone()))
            .collect();
        for (id, cover) in pending {
            self.deferred_writes.remove(&id);
            let _ = self.write_one(id, cover.as_deref());
        }
    }

    fn apply_settings(&mut self, new: Settings) {
        let old = std::mem::replace(&mut self.core.settings, new);
        let s = &self.core.settings;
        if old.language != s.language {
            crate::i18n::init(&s.language);
            self.core.lib.rebuild();
        }
        if old.theme != s.theme || old.accent != s.accent {
            let p = crate::theme::palette_for(&s.theme, &s.accent);
            crate::theme::apply(&self.ctx, &p);
            ui::set_palette(&self.ctx, p);
        }
        if old.cjk_font != s.cjk_font || old.font != s.font {
            let want = match s.cjk_font {
                CjkFont::Always => true,
                CjkFont::Never => false,
                CjkFont::Auto => self.core.lib.has_cjk(),
            };
            if want != self.cjk_loaded || old.font != s.font {
                crate::fonts::install(&self.ctx, want, &s.font);
                self.cjk_loaded = want;
            }
        }
        if old.proxy != s.proxy {
            crate::metadata::online::set_proxy(&s.proxy);
        }
        if old.ytdlp_path != s.ytdlp_path {
            self.refresh_tools();
        }
        let s = &self.core.settings;
        self.host.set_folders(s.download_folder(), s.album_folders);
        if old.disabled_plugins != s.disabled_plugins || old.enabled_plugins != s.enabled_plugins {
            self.ui.toast(t("settings.restart_plugins"));
        }
        self.settings_dirty = Some(Instant::now());
    }
}

fn needs_lookup(t: &crate::library::Track) -> bool {
    t.lookup == LookupState::NotTried
        && (t.album.is_empty()
            || t.artist.is_empty()
            || t.cover.is_none()
            || t.year.is_none()
            || matches!(
                t.origins.get("title").map(|s| s.as_str()),
                Some(origin::FILENAME)
            ))
}

/// Opens a web page in the default browser.
fn open_url(url: &str) {
    let url = url.trim();
    let url = if url.contains("://") {
        url.to_string()
    } else {
        format!("https://{url}")
    };
    // Explorer mishandles some web links (those with `&`, for one), so go
    // through the URL handler Windows itself uses for links.
    #[cfg(windows)]
    let r = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", &url])
        .spawn();
    #[cfg(target_os = "linux")]
    let r = std::process::Command::new("xdg-open").arg(&url).spawn();
    #[cfg(not(any(windows, target_os = "linux")))]
    let r = std::process::Command::new("open").arg(&url).spawn();
    if let Err(e) = r {
        log::warn!("Could not open {url}: {e}");
    }
}

fn show_in_folder(path: &std::path::Path) {
    if !path.exists() {
        // The file was moved or deleted; open the folder it was in, if any.
        if let Some(dir) = path.parent().filter(|d| d.is_dir()) {
            open_external(&dir.to_string_lossy());
        }
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Explorer's /select needs backslashes; with forward slashes it
        // silently opens Documents instead.
        let shown = path.display().to_string().replace('/', "\\");
        let _ = std::process::Command::new("explorer")
            .raw_arg(format!("/select,\"{shown}\""))
            .spawn();
    }
    #[cfg(target_os = "macos")]
    if let Err(e) = std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .spawn()
    {
        log::warn!("Could not show {}: {e}", path.display());
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        // Ask the file manager to highlight the file; fall back to opening the folder.
        let uri = format!("file://{}", path.display());
        let ok = std::process::Command::new("dbus-send")
            .args([
                "--session",
                "--dest=org.freedesktop.FileManager1",
                "--type=method_call",
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1.ShowItems",
                &format!("array:string:{uri}"),
                "string:",
            ])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            if let Some(dir) = path.parent() {
                open_external(&dir.to_string_lossy());
            }
        }
    }
}

/// Control-click is a right click on a Mac, but winit reports it as a plain
/// click. Turns those into right clicks. `held` remembers one between the press
/// and the release, since Control can be let go first.
#[cfg(any(target_os = "macos", test))]
fn control_click(events: &mut [egui::Event], held: &mut bool) {
    for e in events {
        if let egui::Event::PointerButton {
            button,
            pressed,
            modifiers,
            ..
        } = e
        {
            if *button != egui::PointerButton::Primary {
                continue;
            }
            if *pressed {
                *held = modifiers.ctrl;
            }
            if *held {
                *button = egui::PointerButton::Secondary;
            }
            if !*pressed {
                *held = false;
            }
        }
    }
}

impl eframe::App for App {
    #[cfg(target_os = "macos")]
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        control_click(&mut raw.events, &mut self.control_held);
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.core.status = self.engine.status();
        if self.core.status.error != self.last_error {
            if let Some(e) = &self.core.status.error {
                self.ui.toast(tf("player.error", &[("error", e)]));
            }
            self.last_error = self.core.status.error.clone();
        }
        if self.core.status.ended != self.last_ended {
            self.last_ended = self.core.status.ended;
            self.next(true);
        }
        self.tick();
        self.handle_media_events();
        self.poll_import();
        self.poll_lookups();
        self.poll_workers();
        self.poll_downloads();
        let timer = self.apply_plugin_actions();

        let mut cmds = Vec::new();
        self.handle_input(&mut cmds);
        ui::draw(ctx, &self.core, &mut self.ui, &mut cmds);
        for c in cmds {
            self.apply(c);
        }
        self.sync_media();

        if let Some(at) = self.settings_dirty {
            if at.elapsed() > Duration::from_secs(1) {
                self.core.settings.save();
                self.settings_dirty = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(1100));
            }
        }

        // Redraw only as often as needed: a few times a second while playing
        // so the clock moves, rarely when minimised, never when idle.
        let minimised = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if self.core.status.state == State::Playing {
            let every = if minimised {
                5_000
            } else if focused {
                250
            } else {
                1_000
            };
            ctx.request_repaint_after(Duration::from_millis(every));
        }
        if let Some(t) = timer {
            ctx.request_repaint_after(t);
        }
        if self.import.is_some() || self.core.lookups_pending > 0 || !self.core.analysing.is_empty()
        {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.finish_current(false);
        self.engine.stop();
        self.core.status.state = State::Stopped;
        self.flush_deferred_writes();
        self.core.settings.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_click_is_a_right_click() {
        let click = |pressed, ctrl| egui::Event::PointerButton {
            pos: egui::Pos2::ZERO,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers {
                ctrl,
                ..Default::default()
            },
        };
        let secondary = |e: &egui::Event| {
            matches!(
                e,
                egui::Event::PointerButton {
                    button: egui::PointerButton::Secondary,
                    ..
                }
            )
        };
        let mut held = false;
        // Control let go before the button still releases the right button.
        let mut events = [click(true, true)];
        control_click(&mut events, &mut held);
        assert!(secondary(&events[0]));
        let mut events = [click(false, false), click(true, false), click(false, true)];
        control_click(&mut events, &mut held);
        assert!(secondary(&events[0]));
        assert!(!secondary(&events[1]) && !secondary(&events[2]));
    }
}
