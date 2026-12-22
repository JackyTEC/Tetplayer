//! What plays next.
//!
//! Two parts, like most streaming apps: songs the user explicitly queued
//! ("Play next" / "Add to queue") play first, then playback continues
//! through the context the user started from (an album, playlist, the song
//! list, ...).

use std::collections::VecDeque;

use crate::settings::Repeat;

#[derive(Default)]
pub struct Queue {
    /// The album/playlist/list playback started from.
    context: Vec<i64>,
    /// Playback order as indices into `context`.
    order: Vec<usize>,
    /// Position in `order` of the current context song.
    pos: Option<usize>,
    /// Songs the user queued by hand.
    pub manual: VecDeque<i64>,
    pub current: Option<i64>,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// Label for the context, shown in the queue view.
    pub context_name: String,
    rng: u64,
}

impl Queue {
    pub fn new(shuffle: bool, repeat: Repeat) -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Self {
            shuffle,
            repeat,
            rng: seed | 1,
            ..Default::default()
        }
    }

    fn rand(&mut self) -> u64 {
        // xorshift64*
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn shuffle_from(&mut self, keep_first: Option<usize>) {
        let n = self.context.len();
        let mut order: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() {
            let j = (self.rand() % (i as u64 + 1)) as usize;
            order.swap(i, j);
        }
        if let Some(first) = keep_first {
            if let Some(p) = order.iter().position(|&i| i == first) {
                order.swap(0, p);
            }
        }
        self.order = order;
    }

    /// Start playing `items` from `start`. Returns the song to play.
    pub fn play_context(&mut self, items: Vec<i64>, start: usize, name: String) -> Option<i64> {
        if items.is_empty() {
            return None;
        }
        let start = start.min(items.len() - 1);
        self.context = items;
        self.context_name = name;
        if self.shuffle {
            self.shuffle_from(Some(start));
            self.pos = Some(0);
        } else {
            self.order = (0..self.context.len()).collect();
            self.pos = Some(start);
        }
        self.current = Some(self.context[start]);
        self.current
    }

    /// Start a shuffled run through `items` from a random song.
    pub fn shuffle_context(&mut self, items: Vec<i64>, name: String) -> Option<i64> {
        if items.is_empty() {
            return None;
        }
        self.shuffle = true;
        let start = (self.rand() % items.len() as u64) as usize;
        self.play_context(items, start, name)
    }

    pub fn set_shuffle(&mut self, on: bool) {
        if on == self.shuffle {
            return;
        }
        self.shuffle = on;
        let current_index = self.pos.and_then(|p| self.order.get(p).copied());
        if on {
            self.shuffle_from(current_index);
            self.pos = current_index.map(|_| 0);
        } else {
            self.order = (0..self.context.len()).collect();
            self.pos = current_index;
        }
    }

    pub fn play_next(&mut self, ids: &[i64]) {
        for id in ids.iter().rev() {
            self.manual.push_front(*id);
        }
    }

    pub fn add(&mut self, ids: &[i64]) {
        self.manual.extend(ids.iter().copied());
    }

    /// Advance. `auto` is true when the previous song ended by itself
    /// (repeat-one only applies then).
    pub fn next(&mut self, auto: bool) -> Option<i64> {
        if auto && self.repeat == Repeat::One {
            return self.current;
        }
        if let Some(id) = self.manual.pop_front() {
            self.current = Some(id);
            return self.current;
        }
        let n = self.order.len();
        if n == 0 {
            self.current = None;
            return None;
        }
        let next = match self.pos {
            Some(p) if p + 1 < n => p + 1,
            Some(_) | None => {
                if self.repeat == Repeat::Off && auto {
                    self.pos = None;
                    self.current = None;
                    return None;
                }
                if self.shuffle {
                    self.shuffle_from(None);
                }
                0
            }
        };
        self.pos = Some(next);
        self.current = Some(self.context[self.order[next]]);
        self.current
    }

    pub fn previous(&mut self) -> Option<i64> {
        let p = self.pos?;
        let prev = if p == 0 {
            if self.repeat == Repeat::All {
                self.order.len() - 1
            } else {
                0
            }
        } else {
            p - 1
        };
        self.pos = Some(prev);
        self.current = Some(self.context[self.order[prev]]);
        self.current
    }

    /// The next `limit` songs from the context, after the manual queue.
    pub fn upcoming(&self, limit: usize) -> Vec<i64> {
        let start = self.pos.map(|p| p + 1).unwrap_or(0);
        self.order
            .iter()
            .skip(start)
            .take(limit)
            .map(|&i| self.context[i])
            .collect()
    }

    pub fn remove_everywhere(&mut self, ids: &[i64]) {
        self.manual.retain(|i| !ids.contains(i));
        let current_ctx = self
            .pos
            .and_then(|p| self.order.get(p).map(|&i| self.context[i]));
        self.context.retain(|i| !ids.contains(i));
        self.order = (0..self.context.len()).collect();
        if self.shuffle {
            self.shuffle_from(None);
        }
        self.pos = current_ctx.and_then(|c| self.order.iter().position(|&i| self.context[i] == c));
    }

    /// Jump to a song in the upcoming list (by its offset from the current one).
    pub fn skip_to_upcoming(&mut self, offset: usize) -> Option<i64> {
        let p = self.pos.map(|p| p + 1).unwrap_or(0) + offset;
        if p < self.order.len() {
            self.pos = Some(p);
            self.current = Some(self.context[self.order[p]]);
        }
        self.current
    }

    pub fn clear_manual(&mut self) {
        self.manual.clear();
    }
}
