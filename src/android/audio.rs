//! The audio thread on Android. AAudio asks for samples on a thread of its
//! own; this one opens the output, loads songs and keeps the shared status.
//! It keeps running with the screen off, and asks for large buffers so that
//! the phone can sleep in between.

use crossbeam_channel::{Receiver, RecvTimeoutError};
use ndk::audio::{
    AudioCallbackResult, AudioDirection, AudioFormat, AudioPerformanceMode, AudioSharingMode,
    AudioStream, AudioStreamBuilder,
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::player::buffered::Buffered;
use crate::player::{source, Cmd, State, Status};

/// How long the output stays open with nothing playing.
const IDLE_CLOSE: Duration = Duration::from_secs(30);
const TICK: Duration = Duration::from_millis(100);

/// The song, shared with AAudio's thread.
struct Playing {
    song: Option<Buffered>,
    /// Channels of the song, and how far it is, in frames of its own rate.
    channels: usize,
    rate: u32,
    played: f64,
    start: Duration,
    ended: bool,
    volume: f32,
    /// The volume right now; it moves towards `volume` to avoid clicks.
    level: f32,
    /// The last two frames read, for when the output runs at another rate.
    before: [f32; 2],
    after: [f32; 2],
    between: f64,
}

impl Playing {
    /// The song's next frame, as left and right.
    fn read(&mut self) -> Option<[f32; 2]> {
        let song = self.song.as_mut()?;
        self.channels = Buffered::channels(song) as usize;
        self.rate = Buffered::sample_rate(song);
        let left = song.next()?;
        let mut frame = [left, left];
        for c in 1..self.channels {
            let s = song.next()?;
            match c {
                1 => frame[1] = s,
                // Centre (and others) into both sides; the fourth channel of
                // a 5.1 file is the deep bass, which small speakers lack.
                3 => {}
                _ => {
                    frame[0] += s * 0.5;
                    frame[1] += s * 0.5;
                }
            }
        }
        Some(frame)
    }

    /// The next frame for an output at `rate`.
    fn next(&mut self, rate: u32) -> Option<[f32; 2]> {
        if self.rate == rate {
            let f = self.read()?;
            self.played += 1.0;
            return Some(f);
        }
        let step = self.rate as f64 / rate as f64;
        self.between += step;
        while self.between >= 1.0 {
            self.between -= 1.0;
            self.before = self.after;
            self.after = self.read()?;
        }
        self.played += step;
        let t = self.between as f32;
        Some([0, 1].map(|c| self.before[c] + (self.after[c] - self.before[c]) * t))
    }

    fn fill(&mut self, out: &mut [f32], channels: usize, rate: u32) {
        let toward = self.volume;
        for f in out.chunks_exact_mut(channels) {
            self.level += (toward - self.level) * 0.005;
            let s = if self.ended { None } else { self.next(rate) };
            let [l, r] = match s {
                Some(s) => s,
                None => {
                    self.ended = self.song.is_some();
                    [0.0, 0.0]
                }
            };
            if channels == 1 {
                f[0] = (l + r) * 0.5 * self.level;
            } else {
                f.fill(0.0);
                f[0] = l * self.level;
                f[1] = r * self.level;
            }
        }
    }

    fn position(&self) -> Duration {
        self.start + Duration::from_secs_f64(self.played / self.rate.max(1) as f64)
    }

    fn restart_at(&mut self, start: Duration) {
        self.start = start;
        self.played = 0.0;
        self.ended = false;
        self.between = 0.0;
        self.before = [0.0; 2];
        self.after = [0.0; 2];
    }
}

/// How long AAudio's thread has to stay away before its stream is closed.
const QUIET: Duration = Duration::from_millis(100);

/// When AAudio's thread was last here.
struct Visits {
    since: Instant,
    /// Milliseconds after `since`; `u64::MAX` while it is here.
    last: AtomicU64,
}

impl Visits {
    fn now(&self) -> u64 {
        self.since.elapsed().as_millis() as u64
    }
}

struct Output {
    stream: AudioStream,
    visits: Arc<Visits>,
    rate: i32,
    /// Set when headphones were unplugged or another speaker took over.
    lost: Arc<AtomicBool>,
    running: bool,
}

impl Output {
    fn open(playing: &Arc<Mutex<Playing>>, rate: u32) -> Result<Self, String> {
        // The song's own rate, so that nothing is resampled twice. If this
        // phone does not want that, whatever it prefers.
        Self::try_open(playing, Some(rate)).or_else(|e| {
            log::info!("No output at {rate} Hz: {e}");
            Self::try_open(playing, None)
        })
    }

    fn try_open(playing: &Arc<Mutex<Playing>>, rate: Option<u32>) -> Result<Self, String> {
        let lost = Arc::new(AtomicBool::new(false));
        let gone = lost.clone();
        let playing = playing.clone();
        let visits = Arc::new(Visits {
            since: Instant::now(),
            last: AtomicU64::new(0),
        });
        let visit = visits.clone();
        // Without being told otherwise AAudio takes it for music.
        let mut b = AudioStreamBuilder::new()
            .map_err(|e| e.to_string())?
            .direction(AudioDirection::Output)
            .sharing_mode(AudioSharingMode::Shared)
            .performance_mode(AudioPerformanceMode::PowerSaving)
            .format(AudioFormat::PCM_Float)
            .channel_count(2);
        if let Some(r) = rate {
            b = b.sample_rate(r as i32);
        }
        let stream = b
            .data_callback(Box::new(move |s, data, frames| {
                visit.last.store(u64::MAX, Ordering::SeqCst);
                let channels = s.channel_count().max(1) as usize;
                // SAFETY: AAudio gives room for `frames` frames of floats.
                let out = unsafe {
                    std::slice::from_raw_parts_mut(data.cast::<f32>(), frames as usize * channels)
                };
                // Taken only while a song is swapped or moved within.
                match playing.try_lock() {
                    Ok(mut p) => p.fill(out, channels, s.sample_rate() as u32),
                    Err(_) => out.fill(0.0),
                }
                visit.last.store(visit.now(), Ordering::SeqCst);
                AudioCallbackResult::Continue
            }))
            .error_callback(Box::new(move |_, e| {
                log::info!("The audio output went away: {e}");
                gone.store(true, Ordering::Relaxed);
            }))
            .open_stream()
            .map_err(|e| e.to_string())?;
        let rate = stream.sample_rate();
        Ok(Self {
            stream,
            visits,
            rate,
            lost,
            running: false,
        })
    }

    fn run(&mut self, on: bool) -> Result<(), String> {
        if on == self.running {
            return Ok(());
        }
        let r = if on {
            self.stream.request_start()
        } else {
            self.stream.request_pause()
        };
        r.map_err(|e| e.to_string())?;
        self.running = on;
        Ok(())
    }

    /// How much was handed over but not heard yet.
    fn waiting(&self) -> Duration {
        let frames = self.stream.frames_written() - self.stream.frames_read();
        Duration::from_secs_f64(frames.max(0) as f64 / self.rate.max(1) as f64)
    }
}

impl Drop for Output {
    /// Up to Android 11, closing a stream while its thread is still on the
    /// way out of a callback crashes the app, so stop it and wait for that.
    fn drop(&mut self) {
        let _ = self.stream.request_stop();
        let from = self.visits.now();
        for _ in 0..200 {
            let last = self.visits.last.load(Ordering::SeqCst);
            let quiet = self.visits.now().saturating_sub(last.max(from));
            if last != u64::MAX && quiet >= QUIET.as_millis() as u64 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

pub fn run(rx: Receiver<Cmd>, status: Arc<Mutex<Status>>, repaint: impl Fn()) {
    let playing = Arc::new(Mutex::new(Playing {
        song: None,
        channels: 2,
        rate: 48_000,
        played: 0.0,
        start: Duration::ZERO,
        ended: false,
        volume: 0.5,
        level: 0.0,
        before: [0.0; 2],
        after: [0.0; 2],
        between: 0.0,
    }));
    let mut output: Option<Output> = None;
    let mut state = State::Stopped;
    let mut idle_since = Instant::now();
    let mut early: Option<Cmd> = None;

    let fail = |status: &Mutex<Status>, e: String| {
        let mut s = status.lock().unwrap();
        s.error = Some(e);
        s.state = State::Stopped;
    };

    loop {
        // Sleep for good when there is nothing to watch over.
        let cmd = if let Some(c) = early.take() {
            Ok(c)
        } else if output.is_some() {
            rx.recv_timeout(TICK)
        } else {
            rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match cmd {
            Ok(Cmd::Load {
                path,
                gain_db,
                paused,
                start,
            }) => {
                let song = match source::TrackSource::open(&path, 0.0) {
                    // Gain is applied by the buffer, after decoding.
                    Ok(s) => Buffered::new(s, gain_db),
                    Err(e) => {
                        playing.lock().unwrap().song = None;
                        state = State::Stopped;
                        idle_since = Instant::now();
                        fail(&status, format!("{}: {e}", path.display()));
                        status.lock().unwrap().ended += 1;
                        repaint();
                        continue;
                    }
                };
                let rate = Buffered::sample_rate(&song);
                let duration = song.total();
                // Songs at the same rate follow each other without a gap.
                if output.as_ref().is_some_and(|o| o.rate != rate as i32) {
                    if let (State::Stopped, Some(o)) = (state, &output) {
                        // Let the end of the song before be heard.
                        std::thread::sleep(o.waiting().min(Duration::from_millis(600)));
                    }
                    output = None;
                }
                let old = {
                    let mut p = playing.lock().unwrap();
                    p.rate = rate;
                    p.channels = Buffered::channels(&song) as usize;
                    let old = p.song.replace(song);
                    p.restart_at(start);
                    if !start.is_zero() {
                        if let Some(s) = &mut p.song {
                            if let Err(e) = s.seek_to(start) {
                                log::warn!("seek failed: {e}");
                            }
                        }
                    }
                    old
                };
                drop(old); // Closes its file, so not while holding the lock.
                state = if paused {
                    State::Paused
                } else {
                    State::Playing
                };
                let mut s = status.lock().unwrap();
                s.state = state;
                s.position = start;
                s.duration = duration;
                s.error = None;
                drop(s);
                repaint();
            }
            Ok(Cmd::Play) => {
                if playing.lock().unwrap().song.is_some() {
                    state = State::Playing;
                    status.lock().unwrap().state = state;
                }
            }
            Ok(Cmd::Pause) => {
                if state == State::Playing {
                    state = State::Paused;
                    status.lock().unwrap().state = state;
                }
            }
            Ok(Cmd::Stop) => {
                let old = playing.lock().unwrap().song.take();
                drop(old);
                state = State::Stopped;
                let mut s = status.lock().unwrap();
                s.state = state;
                s.position = Duration::ZERO;
            }
            Ok(Cmd::Seek(to)) => {
                let mut p = playing.lock().unwrap();
                if let Some(s) = &mut p.song {
                    match s.seek_to(to) {
                        Ok(()) => p.restart_at(to),
                        Err(e) => log::warn!("seek failed: {e}"),
                    }
                }
            }
            Ok(Cmd::Volume(v)) => playing.lock().unwrap().volume = v,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }

        // Another output took over (headphones, a speaker): open it anew
        // and go on where the song was.
        if output
            .as_ref()
            .is_some_and(|o| o.lost.load(Ordering::Relaxed))
        {
            output = None;
        }

        if state == State::Playing {
            idle_since = Instant::now();
            if output.is_none() {
                let rate = playing.lock().unwrap().rate;
                match Output::open(&playing, rate) {
                    Ok(o) => output = Some(o),
                    Err(e) => {
                        state = State::Stopped;
                        playing.lock().unwrap().song = None;
                        fail(&status, format!("No audio output: {e}"));
                        repaint();
                        continue;
                    }
                }
            }
        }
        let Some(out) = &mut output else {
            continue;
        };
        if let Err(e) = out.run(state == State::Playing) {
            log::warn!("Audio output: {e}");
            output = None;
            continue;
        }

        let (ended, position) = {
            let p = playing.lock().unwrap();
            (p.ended, p.position())
        };
        if state == State::Playing && ended {
            // Not paused: the next song usually follows at once, and the end
            // of this one is still on its way to the speaker.
            let old = playing.lock().unwrap().song.take();
            drop(old);
            state = State::Stopped;
            let mut s = status.lock().unwrap();
            s.state = state;
            s.ended += 1;
            drop(s);
            repaint();
            // Give the app a moment to load the next song before pausing.
            early = rx.recv_timeout(Duration::from_millis(400)).ok();
            idle_since = Instant::now();
            continue;
        } else if state != State::Stopped {
            let heard = position.saturating_sub(out.waiting());
            let start = playing.lock().unwrap().start;
            status.lock().unwrap().position = heard.max(start.min(position));
        }

        if state == State::Stopped && idle_since.elapsed() >= IDLE_CLOSE
            || state == State::Paused && idle_since.elapsed() >= IDLE_CLOSE * 4
        {
            output = None;
        }
    }
}
