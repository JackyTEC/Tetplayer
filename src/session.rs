//! What was playing, kept across restarts on phones. Android ends apps it
//! needs the memory of without telling them, so this is saved whenever the
//! app goes out of sight and at every change of song.

use serde::{Deserialize, Serialize};

use crate::player::queue::Saved;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub queue: Saved,
    pub current: Option<i64>,
    pub position_ms: u64,
    /// Time spent on the current song that is not in its statistics yet, and
    /// whether this play was counted.
    pub listened_ms: u64,
    pub counted: bool,
    /// Songs whose details still have to be written into the file, which
    /// waits until they stop playing. True: with their cover.
    pub writes: Vec<(i64, bool)>,
    /// Songs that still have to move into their album's folder.
    pub moves: Vec<i64>,
}

fn path() -> std::path::PathBuf {
    crate::paths::data_dir().join("session.json")
}

impl Session {
    pub fn load() -> Self {
        std::fs::read(path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        // Written next to it first, so being ended half way loses nothing.
        let tmp = path().with_extension("tmp");
        let r = serde_json::to_vec(self)
            .map_err(std::io::Error::other)
            .and_then(|b| std::fs::write(&tmp, b))
            .and_then(|_| std::fs::rename(&tmp, path()));
        if let Err(e) = r {
            log::warn!("Could not save what is playing: {e}");
        }
    }
}
