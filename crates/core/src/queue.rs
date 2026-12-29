use crate::models::{Track, TrackId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug, Clone)]
pub struct Queue {
    entries: Vec<Track>,
    play_order: Vec<usize>,
    base_order: Vec<usize>,
    cursor: Option<usize>,
    repeat: Repeat,
    shuffle: bool,
}

impl Default for Queue {
    fn default() -> Self {
        Self::new()
    }
}

impl Queue {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            play_order: Vec::new(),
            base_order: Vec::new(),
            cursor: None,
            repeat: Repeat::Off,
            shuffle: false,
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn repeat(&self) -> Repeat {
        self.repeat
    }

    pub fn set_repeat(&mut self, repeat: Repeat) {
        self.repeat = repeat;
    }

    pub fn is_shuffled(&self) -> bool {
        self.shuffle
    }

    pub fn current(&self) -> Option<&Track> {
        self.cursor
            .and_then(|cursor| self.play_order.get(cursor))
            .and_then(|&entry| self.entries.get(entry))
    }

    pub fn current_index(&self) -> Option<usize> {
        self.cursor
    }

    pub fn active_position(&self) -> Option<usize> {
        self.cursor.filter(|_| self.current().is_some())
    }

    pub fn upcoming(&self) -> impl Iterator<Item = &Track> {
        let skip = self.cursor.map_or(0, |cursor| cursor + 1);
        self.play_order
            .iter()
            .skip(skip)
            .filter_map(|&entry| self.entries.get(entry))
    }

    pub fn base_tracks(&self) -> impl Iterator<Item = &Track> {
        self.base_order
            .iter()
            .filter_map(|&entry| self.entries.get(entry))
    }

    pub fn track_ids(&self) -> Vec<TrackId> {
        self.play_order
            .iter()
            .filter_map(|&entry| self.entries.get(entry))
            .map(|track| track.id)
            .collect()
    }

    pub fn replace(&mut self, tracks: Vec<Track>, start: usize, seed: u64) {
        let len = tracks.len();
        self.entries = tracks;
        self.base_order = (0..len).collect();
        self.cursor = None;
        self.play_order = self.base_order.clone();
        if len == 0 {
            return;
        }
        let start = start.min(len - 1);
        if self.shuffle {
            self.play_order = shuffled_after(start, len, seed);
            self.cursor = Some(0);
        } else {
            self.cursor = Some(start);
        }
    }

    pub fn set_shuffle(&mut self, enabled: bool, seed: u64) {
        if enabled == self.shuffle {
            return;
        }
        let current_entry = self.current_entry();
        self.shuffle = enabled;
        if self.entries.is_empty() {
            return;
        }
        if enabled {
            if let Some(current) = current_entry {
                self.play_order = shuffled_after(current, self.entries.len(), seed);
                self.cursor = Some(0);
            } else {
                self.play_order = shuffled_after(self.base_order[0], self.entries.len(), seed);
                self.cursor = Some(0);
            }
        } else {
            self.play_order = self.base_order.clone();
            self.cursor = current_entry
                .and_then(|current| self.play_order.iter().position(|&entry| entry == current));
        }
    }

    pub fn play_next(&mut self, track: Track, _seed: u64) {
        let entry = self.entries.len();
        self.entries.push(track);
        let Some(cursor) = self.cursor else {
            self.base_order.push(entry);
            self.play_order.push(entry);
            self.cursor = Some(self.play_order.len() - 1);
            return;
        };
        let current_entry = self.play_order.get(cursor).copied();
        let base_position = current_entry
            .and_then(|current| self.base_order.iter().position(|&item| item == current))
            .map_or(self.base_order.len(), |position| position + 1);
        self.base_order.insert(base_position, entry);
        let insertion = (cursor + 1).min(self.play_order.len());
        self.play_order.insert(insertion, entry);
    }

    pub fn add_to_end(&mut self, track: Track) {
        let entry = self.entries.len();
        self.entries.push(track);
        self.base_order.push(entry);
        self.play_order.push(entry);
    }

    pub fn jump_to(&mut self, position: usize) -> Option<&Track> {
        if position >= self.play_order.len() {
            return None;
        }
        self.cursor = Some(position);
        self.current()
    }

    pub fn advance(&mut self, auto: bool) -> Option<&Track> {
        let len = self.play_order.len();
        if len == 0 {
            return None;
        }
        if auto && self.repeat == Repeat::One {
            return self.current();
        }
        match self.cursor {
            None => {
                self.cursor = Some(0);
                self.current()
            }
            Some(cursor) if cursor + 1 < len => {
                self.cursor = Some(cursor + 1);
                self.current()
            }
            Some(_) if self.repeat == Repeat::All => {
                self.cursor = Some(0);
                self.current()
            }
            Some(_) => None,
        }
    }

    pub fn previous(&mut self) -> Option<&Track> {
        if self.play_order.is_empty() {
            return None;
        }
        match self.cursor {
            Some(cursor) if cursor > 0 => {
                self.cursor = Some(cursor - 1);
                self.current()
            }
            Some(_) if self.repeat == Repeat::All => {
                self.cursor = Some(self.play_order.len() - 1);
                self.current()
            }
            None => {
                self.cursor = Some(0);
                self.current()
            }
            _ => self.current(),
        }
    }

    fn current_entry(&self) -> Option<usize> {
        self.cursor
            .and_then(|cursor| self.play_order.get(cursor))
            .copied()
    }
}

fn shuffled_after(first: usize, len: usize, seed: u64) -> Vec<usize> {
    let mut remaining: Vec<usize> = (0..len).filter(|&entry| entry != first).collect();
    let mut state = seed ^ 0x9e37_79b9_7f4a_7c15;
    if state == 0 {
        state = 0x2545_f491_4f6c_dd1d;
    }
    for index in (1..remaining.len()).rev() {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        let swap = (state.wrapping_mul(0x2545_f491_4f6c_dd1d) as usize) % (index + 1);
        remaining.swap(index, swap);
    }
    let mut order = Vec::with_capacity(len);
    order.push(first);
    order.extend(remaining);
    order
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn tracks(count: usize) -> Vec<Track> {
        (1..=count)
            .map(|id| Track::new(id as u64, &format!("Track {id}"), "Artist", 180_000))
            .collect()
    }

    fn ids(queue: &Queue) -> Vec<u64> {
        queue
            .play_order
            .iter()
            .filter_map(|&entry| queue.entries.get(entry))
            .map(|track| track.id.0)
            .collect()
    }

    #[test]
    fn replace_starts_at_requested_track() {
        let mut queue = Queue::new();
        queue.replace(tracks(3), 1, 7);
        assert_eq!(queue.current().map(|track| track.id.0), Some(2));
        assert_eq!(
            queue.upcoming().map(|track| track.id.0).collect::<Vec<_>>(),
            vec![3]
        );
    }

    #[test]
    fn repeat_controls_end_of_queue() {
        let mut queue = Queue::new();
        queue.replace(tracks(2), 0, 1);
        assert!(queue.advance(false).is_some());
        assert!(queue.advance(false).is_none());

        queue.set_repeat(Repeat::One);
        assert_eq!(queue.advance(false).map(|track| track.id.0), None);
        assert_eq!(queue.current().map(|track| track.id.0), Some(2));
        assert_eq!(queue.advance(true).map(|track| track.id.0), Some(2));
        assert_eq!(queue.current().map(|track| track.id.0), Some(2));

        queue.set_repeat(Repeat::All);
        assert_eq!(queue.advance(true).map(|track| track.id.0), Some(1));
    }

    #[test]
    fn shuffle_starts_with_current_and_restores_base_order() {
        let mut queue = Queue::new();
        queue.replace(tracks(8), 3, 99);
        let base: Vec<u64> = queue.base_tracks().map(|track| track.id.0).collect();
        queue.set_shuffle(true, 42);
        assert_eq!(queue.current().map(|track| track.id.0), Some(4));
        assert_eq!(ids(&queue).len(), 8);
        let shuffled = ids(&queue);
        assert_ne!(shuffled, base);
        assert_eq!(shuffled.iter().copied().collect::<BTreeSet<_>>().len(), 8);
        queue.advance(false);
        let current = queue.current().map(|track| track.id.0);
        queue.set_shuffle(false, 0);
        assert_eq!(queue.current().map(|track| track.id.0), current);
        assert_eq!(ids(&queue), base);
    }

    #[test]
    fn play_next_keeps_immediate_position() {
        let mut queue = Queue::new();
        queue.replace(tracks(3), 0, 1);
        queue.play_next(Track::new(9, "Next", "Artist", 1000), 0);
        assert_eq!(queue.current().map(|track| track.id.0), Some(1));
        assert_eq!(
            queue.upcoming().map(|track| track.id.0).collect::<Vec<_>>(),
            vec![9, 2, 3]
        );
        assert_eq!(
            queue
                .base_tracks()
                .map(|track| track.id.0)
                .collect::<Vec<_>>(),
            vec![1, 9, 2, 3]
        );
        assert_eq!(queue.len(), 4);
    }

    #[test]
    fn add_to_end_does_not_start_stopped_queue() {
        let mut queue = Queue::new();
        queue.add_to_end(Track::new(5, "Later", "Artist", 1000));
        assert_eq!(queue.len(), 1);
        assert!(queue.current().is_none());
        assert_eq!(queue.advance(false).map(|track| track.id.0), Some(5));
    }

    #[test]
    fn previous_restarts_at_start_or_wraps_with_repeat_all() {
        let mut queue = Queue::new();
        queue.replace(tracks(3), 0, 1);
        assert_eq!(queue.previous().map(|track| track.id.0), Some(1));
        queue.set_repeat(Repeat::All);
        assert_eq!(queue.previous().map(|track| track.id.0), Some(3));
    }

    #[test]
    fn jump_to_selects_visible_upcoming_position() {
        let mut queue = Queue::new();
        queue.replace(tracks(4), 0, 1);
        assert_eq!(queue.jump_to(2).map(|track| track.id.0), Some(3));
        assert!(queue.jump_to(9).is_none());
        assert_eq!(queue.current().map(|track| track.id.0), Some(3));
    }
}
