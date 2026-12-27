//! Audio output. One thread owns the output device and the current sink; the
//! UI talks to it through a channel and reads a shared status.

pub mod buffered;
pub mod queue;
pub mod source;

use crossbeam_channel::{Receiver, Sender};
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

enum Cmd {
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
            .spawn(move || run(rx, st, repaint))
            .expect("spawn audio thread");
        Self { tx, status }
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    pub fn load(&self, path: PathBuf, gain_db: f32, paused: bool, start: Duration) {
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
    /// `v` is the slider value 0..=1; a cubic curve makes it feel even.
    /// `v` is the slider position. Squared, half way is about -12 dB and 10%
    /// about -40 dB: even steps for the ear, and silence at 0. (Cubing it
    /// made the bottom half too quiet.)
    pub fn set_volume(&self, v: f32) {
        let _ = self.tx.send(Cmd::Volume(v.clamp(0.0, 1.0).powi(2)));
    }
}

/// How long the device stays open with nothing playing.
const IDLE_CLOSE: Duration = Duration::from_secs(30);

fn run(rx: Receiver<Cmd>, status: Arc<Mutex<Status>>, repaint: impl Fn()) {
    // Opened lazily so the app starts even without an audio device.
    let mut output: Option<(rodio::OutputStream, rodio::OutputStreamHandle)> = None;
    let mut sink: Option<rodio::Sink> = None;
    let mut volume = 0.5f32;
    // While the device is open it is sent silence. Close it when nothing has
    // played for a while, so other apps (and Bluetooth headphones) are not
    // kept busy by an idle player.
    let mut idle_since: Option<std::time::Instant> = None;

    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(cmd) => match cmd {
                Cmd::Load {
                    path,
                    gain_db,
                    paused,
                    start,
                } => {
                    sink = None;
                    if output.is_none() {
                        match rodio::OutputStream::try_default() {
                            Ok(o) => output = Some(o),
                            Err(e) => {
                                let mut s = status.lock().unwrap();
                                s.error = Some(format!("No audio output: {e}"));
                                s.state = State::Stopped;
                                repaint();
                                continue;
                            }
                        }
                    }
                    let handle = &output.as_ref().unwrap().1;
                    // Gain is applied by the buffer, after decoding.
                    let src = match source::TrackSource::open(&path, 0.0) {
                        Ok(s) => buffered::Buffered::new(s, gain_db),
                        Err(e) => {
                            let mut s = status.lock().unwrap();
                            s.error = Some(format!("{}: {e}", path.display()));
                            s.state = State::Stopped;
                            s.ended += 1;
                            repaint();
                            continue;
                        }
                    };
                    let duration = src.total();
                    match rodio::Sink::try_new(handle) {
                        Ok(new) => {
                            new.set_volume(volume);
                            if paused {
                                new.pause();
                            }
                            new.append(src);
                            if !start.is_zero() {
                                let _ = new.try_seek(start);
                            }
                            let mut s = status.lock().unwrap();
                            s.state = if paused {
                                State::Paused
                            } else {
                                State::Playing
                            };
                            s.position = start;
                            s.duration = duration;
                            s.error = None;
                            sink = Some(new);
                        }
                        Err(e) => {
                            // The device may have gone away; reopen next time.
                            output = None;
                            status.lock().unwrap().error = Some(format!("Audio device error: {e}"));
                        }
                    }
                    repaint();
                }
                Cmd::Play => {
                    if let Some(s) = &sink {
                        s.play();
                        status.lock().unwrap().state = State::Playing;
                    }
                }
                Cmd::Pause => {
                    if let Some(s) = &sink {
                        s.pause();
                        status.lock().unwrap().state = State::Paused;
                    }
                }
                Cmd::Stop => {
                    sink = None;
                    let mut s = status.lock().unwrap();
                    s.state = State::Stopped;
                    s.position = Duration::ZERO;
                }
                Cmd::Seek(to) => {
                    if let Some(s) = &sink {
                        if let Err(e) = s.try_seek(to) {
                            log::warn!("seek failed: {e}");
                        }
                    }
                }
                Cmd::Volume(v) => {
                    volume = v;
                    if let Some(s) = &sink {
                        s.set_volume(v);
                    }
                }
            },
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => return,
        }

        if sink.is_none() && output.is_some() {
            let since = *idle_since.get_or_insert_with(std::time::Instant::now);
            if since.elapsed() >= IDLE_CLOSE {
                output = None;
                idle_since = None;
            }
        } else {
            idle_since = None;
        }

        if let Some(s) = &sink {
            let mut st = status.lock().unwrap();
            if st.state == State::Playing && s.empty() {
                st.state = State::Stopped;
                st.ended += 1;
                drop(st);
                sink = None;
                repaint();
            } else {
                st.position = s.get_pos();
            }
        }
    }
}
