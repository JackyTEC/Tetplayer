//! Decodes ahead on its own thread.
//!
//! The audio device asks for samples on a real-time thread with a deadline
//! of a few milliseconds. Reading the file and decoding there can miss that
//! deadline whenever the disk or CPU is busy, which is heard as a crackle,
//! and Bluetooth output has even less slack. So a decoder thread keeps about
//! two seconds of audio ready, and the device thread only copies samples.

use std::time::Duration;

use crossbeam_channel::{bounded, select, Receiver, Sender};

use super::source::TrackSource;

/// Frames per chunk sent from the decoder thread.
const CHUNK_FRAMES: usize = 2048;
/// Chunks kept ready: 48 × 2048 frames is about two seconds at 48 kHz.
const CHUNKS_AHEAD: usize = 48;
/// Frames of silence played if the decoder ever falls behind.
const GAP_FRAMES: usize = 256;

enum Msg {
    /// Samples, tagged with the seek they belong to.
    Chunk {
        samples: Vec<f32>,
        channels: u16,
        rate: u32,
        seek: u64,
    },
    /// The song is over (for this seek).
    End { seek: u64 },
}

enum Ctrl {
    Seek {
        to: Duration,
        seek: u64,
        done: Sender<Result<(), String>>,
    },
}

pub struct Buffered {
    rx: Receiver<Msg>,
    ctrl: Sender<Ctrl>,
    buf: Vec<f32>,
    pos: usize,
    channels: u16,
    rate: u32,
    total: Option<Duration>,
    gain: f32,
    /// Increases with each seek; chunks from before it are dropped.
    seek: u64,
    ended: bool,
    /// Never play gaps: wait for the decoder however long it takes. For
    /// reading a whole file faster than real time (tests).
    no_gaps: bool,
    /// How often the decoder fell behind; logged when the song is dropped.
    gaps: usize,
}

impl Drop for Buffered {
    fn drop(&mut self) {
        if self.gaps > 0 {
            log::warn!(
                "Playback ran dry {} times (the decoder fell behind)",
                self.gaps
            );
        }
    }
}

impl Buffered {
    pub fn new(src: TrackSource, gain_db: f32) -> Self {
        let channels = src.channels().max(1);
        let rate = src.sample_rate();
        let total = src.total();
        let (tx, rx) = bounded(CHUNKS_AHEAD);
        let (ctrl, ctrl_rx) = bounded::<Ctrl>(4);
        std::thread::Builder::new()
            .name("decode".into())
            .spawn(move || decode(src, tx, ctrl_rx))
            .expect("spawn decoder thread");
        let mut me = Self {
            rx,
            ctrl,
            buf: Vec::new(),
            pos: 0,
            channels,
            rate,
            total,
            gain: 10f32.powf(gain_db / 20.0),
            seek: 0,
            ended: false,
            no_gaps: false,
            gaps: 0,
        };
        // Wait for the first chunks here, before the device starts asking,
        // so playback starts with real audio and some in reserve.
        me.take_next(true);
        me.fill_reserve();
        me
    }

    /// Like `new`, but never plays gaps (see `no_gaps`).
    #[cfg(test)]
    fn without_gaps(src: TrackSource) -> Self {
        let mut b = Self::new(src, 0.0);
        b.no_gaps = true;
        b
    }

    /// Waits briefly until a few chunks are ready (or the song is short).
    fn fill_reserve(&self) {
        let start = std::time::Instant::now();
        while self.rx.len() < 4 && start.elapsed() < Duration::from_millis(250) {
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    pub fn total(&self) -> Option<Duration> {
        self.total
    }

    /// Moves on to the next chunk. With `wait`, blocks until it arrives;
    /// without, plays a short gap if the decoder has fallen behind.
    fn take_next(&mut self, wait: bool) {
        self.buf.clear();
        self.pos = 0;
        if self.ended {
            return;
        }
        loop {
            // Even when not waiting, give the decoder a few milliseconds:
            // that is still well inside the device's deadline, and much
            // better than a gap.
            let patience = if wait || self.no_gaps {
                Duration::from_secs(5)
            } else {
                Duration::from_millis(3)
            };
            let msg = self.rx.recv_timeout(patience).ok();
            match msg {
                Some(Msg::Chunk {
                    samples,
                    channels,
                    rate,
                    seek,
                }) => {
                    if seek != self.seek {
                        continue;
                    }
                    self.channels = channels.max(1);
                    self.rate = rate;
                    self.buf = samples;
                    return;
                }
                Some(Msg::End { seek }) => {
                    if seek == self.seek {
                        self.ended = true;
                        return;
                    }
                }
                None if wait || self.no_gaps => {
                    // The decoder thread is gone or stuck; end the song.
                    self.ended = true;
                    return;
                }
                None => {
                    // Fell behind: a whole number of silent frames, so the
                    // channels stay in step.
                    self.gaps += 1;
                    self.buf.resize(GAP_FRAMES * self.channels as usize, 0.0);
                    return;
                }
            }
        }
    }
}

/// The decoder thread: fills chunks until the song ends, and seeks when
/// asked, also after the end (seeking back from there).
fn decode(mut src: TrackSource, tx: Sender<Msg>, ctrl: Receiver<Ctrl>) {
    let mut seek = 0u64;
    let mut at_end = false;
    loop {
        let msg = if at_end {
            Msg::End { seek }
        } else {
            let channels = src.channels().max(1);
            let mut samples = vec![0.0; CHUNK_FRAMES * channels as usize];
            let n = src.read_block(&mut samples);
            // Keep whole frames only.
            samples.truncate(n - n % channels as usize);
            if samples.is_empty() {
                at_end = true;
                Msg::End { seek }
            } else {
                Msg::Chunk {
                    samples,
                    channels,
                    rate: src.sample_rate(),
                    seek,
                }
            }
        };
        // Wait for room in the buffer, or for a seek, whichever comes first.
        let mut pending = Some(msg);
        while let Some(m) = pending.take() {
            select! {
                send(tx, m) -> r => {
                    if r.is_err() {
                        return; // The player dropped this song.
                    }
                    if at_end {
                        // Sent the end; now only a seek can bring more.
                        match ctrl.recv() {
                            Ok(Ctrl::Seek { to, seek: s, done }) => {
                                seek = s;
                                let _ = done.send(src.seek(to));
                                at_end = false;
                            }
                            Err(_) => return,
                        }
                    }
                }
                recv(ctrl) -> c => match c {
                    Ok(Ctrl::Seek { to, seek: s, done }) => {
                        // The message waiting to be sent belongs to the old
                        // position; drop it.
                        seek = s;
                        let _ = done.send(src.seek(to));
                        at_end = false;
                    }
                    Err(_) => return,
                },
            }
        }
    }
}

impl Iterator for Buffered {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<f32> {
        if self.pos >= self.buf.len() {
            self.take_next(false);
            if self.ended {
                return None;
            }
        }
        let s = self.buf[self.pos];
        self.pos += 1;
        // Load the next chunk straight away: rodio reads current_frame_len
        // between samples, and an empty buffer there means the song ended.
        if self.pos >= self.buf.len() {
            self.take_next(false);
        }
        Some(s * self.gain)
    }
}

impl rodio::Source for Buffered {
    fn current_frame_len(&self) -> Option<usize> {
        Some(self.buf.len().saturating_sub(self.pos))
    }

    fn channels(&self) -> u16 {
        self.channels
    }

    fn sample_rate(&self) -> u32 {
        self.rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.total
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        let err = |e: String| rodio::source::SeekError::Other(Box::new(std::io::Error::other(e)));
        self.seek += 1;
        let (done, result) = bounded(1);
        self.ctrl
            .send(Ctrl::Seek {
                to: pos,
                seek: self.seek,
                done,
            })
            .map_err(|_| err("decoder stopped".into()))?;
        result
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| err("seek timed out".into()))?
            .map_err(err)?;
        self.ended = false;
        self.take_next(true);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays a file through the buffer and checks nothing is lost: the same
    /// samples come out as from the file directly.
    #[test]
    fn same_samples_as_direct() {
        let Ok(path) = std::env::var("TET_TEST_AUDIO") else {
            return;
        };
        let path = std::path::Path::new(&path);
        let direct: Vec<f32> = TrackSource::open(path, 0.0).unwrap().collect();
        let buffered: Vec<f32> =
            Buffered::without_gaps(TrackSource::open(path, 0.0).unwrap()).collect();
        assert_eq!(direct.len(), buffered.len());
        assert!(direct == buffered);
    }

    #[test]
    fn seek_then_play_to_end() {
        let Ok(path) = std::env::var("TET_TEST_AUDIO") else {
            return;
        };
        use rodio::Source;
        let path = std::path::Path::new(&path);
        let mut b = Buffered::without_gaps(TrackSource::open(path, 0.0).unwrap());
        let total = b.total_duration().unwrap();
        // Play to the end, then seek back to the middle and finish again.
        let first = b.by_ref().count();
        b.try_seek(total / 2).unwrap();
        let second = b.by_ref().count();
        assert!(second > 0 && second < first, "{second} vs {first}");
    }

    /// Pulls samples the way a sound card does, in small blocks at real
    /// time, while other threads keep the CPU busy. Nothing should run dry.
    #[test]
    fn keeps_up_in_real_time() {
        let Ok(path) = std::env::var("TET_TEST_AUDIO") else {
            return;
        };
        use rodio::Source;
        let mut b = Buffered::new(
            TrackSource::open(std::path::Path::new(&path), 0.0).unwrap(),
            0.0,
        );
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let busy: Vec<_> = (0..2)
            .map(|_| {
                let stop = stop.clone();
                std::thread::spawn(move || {
                    let mut x = 0u64;
                    while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                        x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
                    }
                    x
                })
            })
            .collect();
        let block = 480 * b.channels() as usize; // 10 ms at 48 kHz
        let start = std::time::Instant::now();
        for i in 0..300u32 {
            for _ in 0..block {
                if b.next().is_none() {
                    break;
                }
            }
            let due = start + Duration::from_millis(10 * (i as u64 + 1));
            if let Some(wait) = due.checked_duration_since(std::time::Instant::now()) {
                std::thread::sleep(wait);
            }
        }
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        for t in busy {
            let _ = t.join();
        }
        assert_eq!(b.gaps, 0, "ran dry {} times", b.gaps);
    }
}
