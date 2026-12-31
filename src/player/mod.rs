//! Audio output. One thread owns the output device and the current song; the
//! UI talks to it through a channel and reads a shared status. That thread is
//! `device.rs` on the desktop and `android/audio.rs` on Android.

pub mod buffered;
#[cfg(not(target_os = "android"))]
mod device;
#[cfg(target_os = "android")]
use crate::android::audio as device;
mod opus;
pub mod queue;
pub mod source;

use crossbeam_channel::Sender;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Stopped,
    Playing,
    Paused,
}

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub state: State,
    pub position: Duration,
    pub duration: Option<Duration>,
    /// Bumped each time a track plays to its end.
    pub ended: u64,
    pub error: Option<String>,
}

pub(crate) enum Cmd {
    Load {
        path: PathBuf,
        gain_db: f32,
        paused: bool,
        start: Duration,
    },
    Play,
    Pause,
    Stop,
    Seek(Duration),
    Volume(f32),
}

pub struct Engine {
    tx: Sender<Cmd>,
    status: Arc<Mutex<Status>>,
}

impl Engine {
    pub fn start(repaint: impl Fn() + Send + 'static) -> Self {
        let (tx, rx) = crossbeam_channel::unbounded();
        let status = Arc::new(Mutex::new(Status::default()));
        let st = status.clone();
        std::thread::Builder::new()
            .name("audio".into())
            .spawn(move || device::run(rx, st, repaint))
            .expect("spawn audio thread");
        Self { tx, status }
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    pub fn load(&self, path: PathBuf, gain_db: f32, paused: bool, start: Duration) {
        // Between two songs it must not look as if playing had stopped, or
        // Android's controls would let the phone go to sleep there.
        if cfg!(target_os = "android") {
            let mut s = self.status.lock().unwrap();
            s.state = if paused {
                State::Paused
            } else {
                State::Playing
            };
            s.position = start;
        }
        let _ = self.tx.send(Cmd::Load {
            path,
            gain_db,
            paused,
            start,
        });
    }
    pub fn play(&self) {
        let _ = self.tx.send(Cmd::Play);
    }
    pub fn pause(&self) {
        let _ = self.tx.send(Cmd::Pause);
    }
    pub fn stop(&self) {
        let _ = self.tx.send(Cmd::Stop);
    }
    pub fn seek(&self, to: Duration) {
        // Update immediately so the UI does not jump back while the audio
        // thread catches up.
        self.status.lock().unwrap().position = to;
        let _ = self.tx.send(Cmd::Seek(to));
    }
    /// `v` is the slider position. Squared, half way is about -12 dB and 10%
    /// about -40 dB: even steps for the ear, and silence at 0. (Cubing it
    /// made the bottom half too quiet.)
    pub fn set_volume(&self, v: f32) {
        let _ = self.tx.send(Cmd::Volume(v.clamp(0.0, 1.0).powi(2)));
    }
}
