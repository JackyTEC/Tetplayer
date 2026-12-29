//! System media controls.
//!
//! - Windows: System Media Transport Controls, so the volume flyout, lock
//!   screen, keyboard media keys and Bluetooth headsets work.
//! - macOS: Now Playing, so the menu bar's Now Playing item, Control Centre, the
//!   lock screen, media keys and headset buttons work.
//! - Linux: MPRIS over D-Bus, used by GNOME, KDE, waybar, playerctl, etc.

use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
    SeekDirection,
};
use std::time::Duration;

#[derive(Debug, Clone)]
pub enum Event {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
    SeekBy(f64),
    SetPosition(Duration),
    SetVolume(f64),
    Raise,
    Quit,
}

/// souvlaki's Linux backend panics on a background thread when there is no
/// session bus (minimal window managers, containers), so check first.
fn session_bus_available() -> bool {
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some() {
            return true;
        }
        match std::env::var_os("XDG_RUNTIME_DIR") {
            Some(dir) => std::path::Path::new(&dir).join("bus").exists(),
            None => false,
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

/// How long a paused song keeps the media controls before they let go.
const PAUSED_GRACE: Duration = Duration::from_secs(60);

pub struct Media {
    controls: Option<MediaControls>,
    /// Whether the system currently shows Tetplayer as a media source.
    attached: bool,
    tx: crossbeam_channel::Sender<Event>,
    repaint: std::sync::Arc<dyn Fn() + Send + Sync>,
    /// Sent again each time the controls attach.
    metadata: Option<Metadata>,
    paused_since: Option<std::time::Instant>,
    pub rx: crossbeam_channel::Receiver<Event>,
}

#[derive(Clone)]
struct Metadata {
    title: String,
    artist: String,
    album: String,
    cover_url: Option<String>,
    duration: Option<Duration>,
}

fn translate(e: MediaControlEvent) -> Option<Event> {
    Some(match e {
        MediaControlEvent::Play => Event::Play,
        MediaControlEvent::Pause => Event::Pause,
        MediaControlEvent::Toggle => Event::Toggle,
        MediaControlEvent::Next => Event::Next,
        MediaControlEvent::Previous => Event::Previous,
        MediaControlEvent::Stop => Event::Stop,
        MediaControlEvent::Seek(SeekDirection::Forward) => Event::SeekBy(10.0),
        MediaControlEvent::Seek(SeekDirection::Backward) => Event::SeekBy(-10.0),
        MediaControlEvent::SeekBy(SeekDirection::Forward, d) => Event::SeekBy(d.as_secs_f64()),
        MediaControlEvent::SeekBy(SeekDirection::Backward, d) => Event::SeekBy(-d.as_secs_f64()),
        MediaControlEvent::SetPosition(MediaPosition(p)) => Event::SetPosition(p),
        MediaControlEvent::SetVolume(v) => Event::SetVolume(v),
        MediaControlEvent::Raise => Event::Raise,
        MediaControlEvent::Quit => Event::Quit,
        MediaControlEvent::OpenUri(_) => return None,
    })
}

impl Media {
    /// `hwnd` is the main window handle (required on Windows, ignored elsewhere).
    /// Nothing is shown to the system until a song plays.
    pub fn new(
        hwnd: Option<*mut std::ffi::c_void>,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let (tx, rx) = crossbeam_channel::unbounded();
        let mut me = Self {
            controls: None,
            attached: false,
            tx,
            repaint: std::sync::Arc::new(repaint),
            metadata: None,
            paused_since: None,
            rx,
        };
        if !session_bus_available() {
            log::info!("No D-Bus session bus; media controls are off");
            return me;
        }
        let config = PlatformConfig {
            display_name: "Tetplayer",
            dbus_name: "tetplayer",
            hwnd,
        };
        match MediaControls::new(config) {
            Ok(c) => me.controls = Some(c),
            Err(e) => log::warn!("Media controls unavailable: {e:?}"),
        }
        me
    }

    /// Shows Tetplayer in the system's media controls.
    fn attach(&mut self) {
        if self.attached {
            return;
        }
        let Some(c) = &mut self.controls else {
            return;
        };
        let tx = self.tx.clone();
        let repaint = self.repaint.clone();
        match c.attach(move |e| {
            if let Some(ev) = translate(e) {
                let _ = tx.send(ev);
                repaint();
            }
        }) {
            Ok(()) => {
                self.attached = true;
                if let Some(m) = self.metadata.clone() {
                    self.send_metadata(&m);
                }
            }
            Err(e) => log::warn!("Could not attach media controls: {e:?}"),
        }
    }

    /// Takes Tetplayer out of the system's media controls.
    fn detach(&mut self) {
        if !self.attached {
            return;
        }
        if let Some(c) = &mut self.controls {
            if let Err(e) = c.detach() {
                log::warn!("Could not detach media controls: {e:?}");
            }
            // On macOS detaching only drops the buttons; the song would stay in
            // Now Playing until Tetplayer quits.
            #[cfg(target_os = "macos")]
            {
                let _ = c.set_metadata(MediaMetadata::default());
                let _ = c.set_playback(MediaPlayback::Stopped);
            }
        }
        self.attached = false;
    }

    fn send_metadata(&mut self, m: &Metadata) {
        if let (true, Some(c)) = (self.attached, &mut self.controls) {
            let _ = c.set_metadata(MediaMetadata {
                title: Some(&m.title),
                artist: Some(&m.artist),
                album: Some(&m.album),
                cover_url: m.cover_url.as_deref(),
                duration: m.duration,
            });
        }
    }

    pub fn available(&self) -> bool {
        self.controls.is_some()
    }

    pub fn set_track(
        &mut self,
        title: &str,
        artist: &str,
        album: &str,
        cover_url: Option<&str>,
        duration: Option<Duration>,
    ) {
        let m = Metadata {
            title: title.to_string(),
            artist: artist.to_string(),
            album: album.to_string(),
            cover_url: cover_url.map(str::to_string),
            duration,
        };
        self.send_metadata(&m);
        self.metadata = Some(m);
    }

    /// Attaches while a song plays. A paused song keeps the controls for a
    /// minute, so pausing from a media key or the overlay can be undone;
    /// after that, or when playback stops, they let go.
    pub fn set_state(&mut self, playing: bool, stopped: bool, position: Duration) {
        if playing {
            self.paused_since = None;
            self.attach();
        } else if stopped {
            self.paused_since = None;
            self.detach();
            return;
        } else if self.paused_since.is_none() {
            self.paused_since = Some(std::time::Instant::now());
        }
        if let (true, Some(c)) = (self.attached, &mut self.controls) {
            let progress = Some(MediaPosition(position));
            let p = if playing {
                MediaPlayback::Playing { progress }
            } else {
                MediaPlayback::Paused { progress }
            };
            let _ = c.set_playback(p);
        }
    }

    /// Call regularly: lets go of the controls once paused for too long.
    pub fn tick(&mut self) {
        if self
            .paused_since
            .is_some_and(|t| t.elapsed() >= PAUSED_GRACE)
        {
            self.paused_since = None;
            self.detach();
        }
    }

    #[allow(unused_variables)]
    pub fn set_volume(&mut self, v: f64) {
        #[cfg(target_os = "linux")]
        if let (true, Some(c)) = (self.attached, &mut self.controls) {
            let _ = c.set_volume(v);
        }
    }
}
