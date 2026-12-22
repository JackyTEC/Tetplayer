//! System media controls.
//!
//! - Windows: System Media Transport Controls, so the volume flyout, lock
//!   screen, keyboard media keys and Bluetooth headsets work.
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

pub struct Media {
    controls: Option<MediaControls>,
    pub rx: crossbeam_channel::Receiver<Event>,
}

impl Media {
    /// `hwnd` is the main window handle (required on Windows, ignored elsewhere).
    pub fn new(
        hwnd: Option<*mut std::ffi::c_void>,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let (tx, rx) = crossbeam_channel::unbounded();
        if !session_bus_available() {
            log::info!("No D-Bus session bus; media controls are off");
            return Self { controls: None, rx };
        }
        let config = PlatformConfig {
            display_name: "Slopplayer",
            dbus_name: "slopplayer",
            hwnd,
        };
        let controls = match MediaControls::new(config) {
            Ok(mut c) => {
                let res = c.attach(move |e: MediaControlEvent| {
                    let ev = match e {
                        MediaControlEvent::Play => Event::Play,
                        MediaControlEvent::Pause => Event::Pause,
                        MediaControlEvent::Toggle => Event::Toggle,
                        MediaControlEvent::Next => Event::Next,
                        MediaControlEvent::Previous => Event::Previous,
                        MediaControlEvent::Stop => Event::Stop,
                        MediaControlEvent::Seek(SeekDirection::Forward) => Event::SeekBy(10.0),
                        MediaControlEvent::Seek(SeekDirection::Backward) => Event::SeekBy(-10.0),
                        MediaControlEvent::SeekBy(SeekDirection::Forward, d) => {
                            Event::SeekBy(d.as_secs_f64())
                        }
                        MediaControlEvent::SeekBy(SeekDirection::Backward, d) => {
                            Event::SeekBy(-d.as_secs_f64())
                        }
                        MediaControlEvent::SetPosition(MediaPosition(p)) => Event::SetPosition(p),
                        MediaControlEvent::SetVolume(v) => Event::SetVolume(v),
                        MediaControlEvent::Raise => Event::Raise,
                        MediaControlEvent::Quit => Event::Quit,
                        MediaControlEvent::OpenUri(_) => return,
                    };
                    let _ = tx.send(ev);
                    repaint();
                });
                match res {
                    Ok(()) => Some(c),
                    Err(e) => {
                        log::warn!("Media controls unavailable: {e:?}");
                        None
                    }
                }
            }
            Err(e) => {
                log::warn!("Media controls unavailable: {e:?}");
                None
            }
        };
        Self { controls, rx }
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
        if let Some(c) = &mut self.controls {
            let _ = c.set_metadata(MediaMetadata {
                title: Some(title),
                artist: Some(artist),
                album: Some(album),
                cover_url,
                duration,
            });
        }
    }

    pub fn set_state(&mut self, playing: bool, stopped: bool, position: Duration) {
        if let Some(c) = &mut self.controls {
            let progress = Some(MediaPosition(position));
            let p = if stopped {
                MediaPlayback::Stopped
            } else if playing {
                MediaPlayback::Playing { progress }
            } else {
                MediaPlayback::Paused { progress }
            };
            let _ = c.set_playback(p);
        }
    }

    #[allow(unused_variables)]
    pub fn set_volume(&mut self, v: f64) {
        #[cfg(target_os = "linux")]
        if let Some(c) = &mut self.controls {
            let _ = c.set_volume(v);
        }
    }
}
