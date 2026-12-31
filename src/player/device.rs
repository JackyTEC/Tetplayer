//! The audio thread on Windows and Linux: rodio plays through the system's
//! default output.

use crossbeam_channel::Receiver;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::buffered::Buffered;
use super::{buffered, source, Cmd, State, Status};

/// How rodio reads a song. The methods named here are the type's own.
impl rodio::Source for Buffered {
    fn current_frame_len(&self) -> Option<usize> {
        // rodio re-reads channels and sample rate after this many samples.
        Some(self.samples_left())
    }

    fn channels(&self) -> u16 {
        Buffered::channels(self)
    }

    fn sample_rate(&self) -> u32 {
        Buffered::sample_rate(self)
    }

    fn total_duration(&self) -> Option<Duration> {
        self.total()
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        self.seek_to(pos)
            .map_err(|e| rodio::source::SeekError::Other(Box::new(std::io::Error::other(e))))
    }
}

/// How long the device stays open with nothing playing.
const IDLE_CLOSE: Duration = Duration::from_secs(30);

pub fn run(rx: Receiver<Cmd>, status: Arc<Mutex<Status>>, repaint: impl Fn()) {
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

#[cfg(test)]
mod tests {
    use crate::player::source::TrackSource;

    impl rodio::Source for TrackSource {
        fn current_frame_len(&self) -> Option<usize> {
            Some(self.samples_left())
        }

        fn channels(&self) -> u16 {
            TrackSource::channels(self)
        }

        fn sample_rate(&self) -> u32 {
            TrackSource::sample_rate(self)
        }

        fn total_duration(&self) -> Option<std::time::Duration> {
            self.total()
        }
    }

    #[test]
    fn resampled_length() {
        let Ok(path) = std::env::var("TET_TEST_AUDIO") else {
            return;
        };
        let src = TrackSource::open(std::path::Path::new(&path), 0.0).unwrap();
        let (ch, sr) = (src.channels(), src.sample_rate());
        let total = src.total();
        let n = rodio::source::UniformSourceIterator::<_, f32>::new(src, 2, 48_000).count();
        eprintln!(
            "{path}: {ch} ch {sr} Hz, total {total:?}, resampled frames {} = {:.2}s",
            n / 2,
            n as f64 / 2.0 / 48_000.0
        );
    }
}
