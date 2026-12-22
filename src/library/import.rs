//! Background import: walks folders, reads each file and hands finished
//! tracks back to the UI thread in batches.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::Track;

pub enum Msg {
    Found(usize),
    Batch {
        tracks: Vec<Track>,
        done: usize,
        total: usize,
    },
    Finished,
}

pub struct Import {
    pub rx: crossbeam_channel::Receiver<Msg>,
    cancel: Arc<AtomicBool>,
    pub done: usize,
    pub total: usize,
    pub imported: Vec<i64>,
}

impl Import {
    /// `known` maps paths already in the library to their stored modification
    /// time; unchanged files are skipped.
    pub fn start(
        inputs: Vec<PathBuf>,
        known: HashMap<PathBuf, i64>,
        repaint: impl Fn() + Send + 'static,
    ) -> Self {
        let (tx, rx) = crossbeam_channel::unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        std::thread::Builder::new()
            .name("import".into())
            .spawn(move || {
                let mut files = Vec::new();
                for input in inputs {
                    if input.is_dir() {
                        for e in walkdir::WalkDir::new(&input)
                            .follow_links(true)
                            .into_iter()
                            .flatten()
                        {
                            if e.file_type().is_file() && crate::metadata::is_audio(e.path()) {
                                files.push(e.into_path());
                            }
                        }
                    } else if crate::metadata::is_audio(&input) {
                        files.push(input);
                    }
                }
                files.sort();
                files.dedup();
                files.retain(|f| {
                    let Some(&stored) = known.get(f) else {
                        return true;
                    };
                    let now = std::fs::metadata(f)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs() as i64)
                        .unwrap_or(0);
                    now != stored
                });
                let total = files.len();
                let _ = tx.send(Msg::Found(total));
                repaint();

                let mut batch = Vec::new();
                for (i, f) in files.into_iter().enumerate() {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let r = crate::metadata::read(&f);
                    let mut t = r.track;
                    if let Some((bytes, square, from)) = r.cover {
                        if let Some(key) = crate::covers::store(&bytes, square) {
                            t.cover = Some(key);
                            t.origins.insert("cover".into(), from.into());
                        }
                    }
                    batch.push(t);
                    if batch.len() >= 40 || i + 1 == total {
                        let _ = tx.send(Msg::Batch {
                            tracks: std::mem::take(&mut batch),
                            done: i + 1,
                            total,
                        });
                        repaint();
                    }
                }
                if !batch.is_empty() {
                    let _ = tx.send(Msg::Batch {
                        tracks: batch,
                        done: total,
                        total,
                    });
                }
                let _ = tx.send(Msg::Finished);
                repaint();
            })
            .expect("spawn import thread");
        Self {
            rx,
            cancel,
            done: 0,
            total: 0,
            imported: Vec::new(),
        }
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
