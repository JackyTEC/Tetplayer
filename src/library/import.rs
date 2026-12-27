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

/// Where imported files are copied or moved to, when they are.
pub struct Placement {
    /// The Tetplayer folder (the download folder).
    pub root: PathBuf,
    pub album_folders: bool,
    /// Move rather than copy.
    pub move_files: bool,
}

impl Placement {
    /// Copies or moves the track's file into the Tetplayer folder, unless it
    /// is already there. Returns the new path, or None if it stays put.
    fn bring(&self, t: &Track) -> Option<PathBuf> {
        if crate::paths::is_inside(&t.path, &self.root) {
            return None;
        }
        let album = t.album.trim();
        let dir = if self.album_folders && !album.is_empty() {
            self.root.join(crate::settings::folder_name(album))
        } else {
            self.root.clone()
        };
        if let Err(e) = std::fs::create_dir_all(&dir) {
            log::warn!("Could not create {}: {e}", dir.display());
            return None;
        }
        let target = crate::paths::free_path(&dir.join(t.path.file_name()?));
        let result = if self.move_files {
            // A rename fails across drives; copy and then remove instead.
            std::fs::rename(&t.path, &target).or_else(|_| {
                std::fs::copy(&t.path, &target)?;
                std::fs::remove_file(&t.path)
            })
        } else {
            std::fs::copy(&t.path, &target).map(|_| ())
        };
        match result {
            Ok(()) => Some(target),
            Err(e) => {
                log::warn!(
                    "Could not bring {} into the Tetplayer folder: {e}",
                    t.path.display()
                );
                // Do not leave half a copy behind.
                if !self.move_files || t.path.exists() {
                    let _ = std::fs::remove_file(&target);
                }
                None
            }
        }
    }
}

fn modified_secs(path: &std::path::Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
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
    /// time; unchanged files are skipped. With `place`, new files are copied
    /// or moved into the Tetplayer folder after their details are read.
    pub fn start(
        inputs: Vec<PathBuf>,
        known: HashMap<PathBuf, i64>,
        place: Option<Placement>,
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
                    modified_secs(f) != stored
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
                    if let Some(new_path) = place.as_ref().and_then(|p| p.bring(&t)) {
                        t.modified = modified_secs(&new_path);
                        t.path = new_path;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(name: &str) -> (PathBuf, PathBuf, Track) {
        let base = std::env::temp_dir().join(format!("tet-import-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let outside = base.join("elsewhere");
        let root = base.join("Tetplayer");
        std::fs::create_dir_all(&outside).unwrap();
        let file = outside.join("song.flac");
        std::fs::write(&file, b"not really audio").unwrap();
        let t = Track {
            path: file,
            album: "Night: Drive".into(),
            ..Default::default()
        };
        (base, root, t)
    }

    #[test]
    fn copies_into_album_folder() {
        let (base, root, t) = setup("copy");
        let place = Placement {
            root: root.clone(),
            album_folders: true,
            move_files: false,
        };
        let new = place.bring(&t).unwrap();
        assert_eq!(new, root.join("Night_ Drive").join("song.flac"));
        assert!(new.is_file() && t.path.is_file(), "copy keeps the original");
        // Already inside the folder: left alone.
        let inside = Track {
            path: new,
            ..t.clone()
        };
        assert!(place.bring(&inside).is_none());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn moves_without_album_folders() {
        let (base, root, t) = setup("move");
        let place = Placement {
            root: root.clone(),
            album_folders: false,
            move_files: true,
        };
        let new = place.bring(&t).unwrap();
        assert_eq!(new, root.join("song.flac"));
        assert!(
            new.is_file() && !t.path.exists(),
            "move removes the original"
        );
        let _ = std::fs::remove_dir_all(base);
    }
}
