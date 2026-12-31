//! The phone's media controls. The media session, its notification and the
//! service that keeps the app running are Android's and live in
//! `Controls.java`; this passes on what plays and brings back the buttons.

use crossbeam_channel::{Receiver, Sender};
use std::sync::OnceLock;
use std::time::Duration;

use super::jni;
use crate::media::Event;

static TX: OnceLock<Sender<Event>> = OnceLock::new();

/// From a button on the lock screen, a headset, a watch...
pub fn pressed(e: Event) {
    if let Some(tx) = TX.get() {
        let _ = tx.send(e);
        super::wake();
    }
}

pub struct Media {
    pub rx: Receiver<Event>,
}

impl Media {
    pub fn new() -> Self {
        let (tx, rx) = crossbeam_channel::unbounded();
        let _ = TX.set(tx);
        Self { rx }
    }

    pub fn available(&self) -> bool {
        true
    }

    pub fn set_track(
        &mut self,
        title: &str,
        artist: &str,
        album: &str,
        cover_url: Option<&str>,
        duration: Option<Duration>,
    ) {
        let cover = cover_url
            .and_then(|u| u.strip_prefix("file://"))
            .unwrap_or_default();
        let ms = duration.map_or(-1, |d| d.as_millis() as i64);
        jni::track(title, artist, album, cover, ms);
    }

    pub fn set_state(&mut self, playing: bool, stopped: bool, position: Duration) {
        let state = match (playing, stopped) {
            (true, _) => 1,
            (_, true) => 0,
            _ => 2,
        };
        jni::playback(state, position.as_millis() as i64);
    }

    /// Android's side keeps its own time for letting go after a pause.
    pub fn tick(&mut self) {}

    /// The volume keys set the phone's volume; Tetplayer's own is on top of it.
    pub fn set_volume(&mut self, _v: f64) {}
}
