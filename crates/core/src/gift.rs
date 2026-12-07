//! Gift streak aggregation.
//!
//! TikTok reports a combo gift as a series of events sharing one streak
//! identifier. The [`GiftBook`] merges those updates into a single visible line
//! and only counts diamonds once the streak ends, so the earned total never
//! double counts intermediate updates.

use std::collections::VecDeque;

use crate::model::{GiftEvent, User};

/// Default number of gift lines kept in memory.
pub const DEFAULT_CAPACITY: usize = 200;

/// One aggregated row of the gift panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GiftLine {
    /// Streak identifier the line was built from.
    pub streak_id: String,
    /// Sender.
    pub user: User,
    /// Gift identifier.
    pub gift_id: String,
    /// Human readable gift name.
    pub gift_name: String,
    /// Current repeat count of the streak.
    pub repeat: u32,
    /// Diamonds a single copy costs.
    pub diamond_cost: u32,
    /// `true` once the platform reported the end of the streak.
    pub finished: bool,
    /// `true` once the diamonds of this line were added to the session total.
    pub counted: bool,
}

impl GiftLine {
    /// Diamonds this line contributes: cost times repeat.
    #[must_use]
    pub fn diamonds(&self) -> u64 {
        u64::from(self.repeat) * u64::from(self.diamond_cost)
    }
}

/// Outcome of applying a gift event to the book.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GiftApplied {
    /// Diamonds that must be added to the session total by the caller.
    pub diamonds: u64,
    /// `true` when the event started a brand new line.
    pub new_line: bool,
}

/// Bounded collection of gift lines with streak merging.
#[derive(Debug, Clone)]
pub struct GiftBook {
    lines: VecDeque<GiftLine>,
    capacity: usize,
}

impl Default for GiftBook {
    fn default() -> Self {
        Self::new(DEFAULT_CAPACITY)
    }
}

impl GiftBook {
    /// Create a book that holds at most `capacity` lines.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            lines: VecDeque::with_capacity(capacity.max(1)),
            capacity: capacity.max(1),
        }
    }

    /// Maximum number of retained lines.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Number of retained lines.
    #[must_use]
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// `true` when no gift was recorded yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Iterate from the oldest to the newest line.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &GiftLine> {
        self.lines.iter()
    }

    /// Line at `index`, counting from the oldest.
    ///
    /// Constant time, so a virtualised list can fetch only the rows it draws.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&GiftLine> {
        self.lines.get(index)
    }

    /// The newest line, if any.
    #[must_use]
    pub fn last(&self) -> Option<&GiftLine> {
        self.lines.back()
    }

    /// Remove every line.
    pub fn clear(&mut self) {
        self.lines.clear();
    }

    /// Merge `event` into the book.
    ///
    /// An existing line with the same [`GiftEvent::streak_id`] is updated in
    /// place; otherwise a new line is appended (evicting the oldest line when
    /// the book is full). Diamonds are reported exactly once per line, when the
    /// streak finishes.
    pub fn apply(&mut self, event: GiftEvent) -> GiftApplied {
        let mut outcome = GiftApplied::default();

        if let Some(line) = self
            .lines
            .iter_mut()
            .find(|line| line.streak_id == event.streak_id)
        {
            line.repeat = line.repeat.max(event.repeat);
            line.finished |= event.streak_finished;
        } else {
            if self.lines.len() == self.capacity {
                self.lines.pop_front();
            }
            self.lines.push_back(GiftLine {
                streak_id: event.streak_id.clone(),
                user: event.user.clone(),
                gift_id: event.gift_id.clone(),
                gift_name: event.gift_name.clone(),
                repeat: event.repeat.max(1),
                diamond_cost: event.diamond_cost,
                finished: event.streak_finished,
                counted: false,
            });
            outcome.new_line = true;
        }

        if event.streak_finished {
            if let Some(line) = self
                .lines
                .iter_mut()
                .find(|line| line.streak_id == event.streak_id)
            {
                if !line.counted {
                    line.counted = true;
                    outcome.diamonds = line.diamonds();
                }
            }
        }

        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gift(streak: &str, repeat: u32, cost: u32, finished: bool) -> GiftEvent {
        GiftEvent {
            streak_id: streak.to_owned(),
            user: User::new("1", "Nick", "handle", None),
            gift_id: "5655".to_owned(),
            gift_name: "Rose".to_owned(),
            repeat,
            diamond_cost: cost,
            streak_finished: finished,
        }
    }

    #[test]
    fn streak_updates_merge_into_one_line() {
        let mut book = GiftBook::default();
        assert!(book.apply(gift("g1", 1, 1, false)).new_line);
        assert!(!book.apply(gift("g1", 2, 1, false)).new_line);
        assert!(!book.apply(gift("g1", 3, 1, false)).new_line);

        assert_eq!(book.len(), 1);
        let line = book.last().unwrap();
        assert_eq!(line.repeat, 3);
        assert!(!line.finished);
        assert!(!line.counted);
    }

    #[test]
    fn diamonds_counted_once_when_streak_finishes() {
        let mut book = GiftBook::default();
        assert_eq!(book.apply(gift("g1", 1, 5, false)).diamonds, 0);
        assert_eq!(book.apply(gift("g1", 4, 5, false)).diamonds, 0);
        assert_eq!(book.apply(gift("g1", 4, 5, true)).diamonds, 20);
        // A duplicated finish event must not count twice.
        assert_eq!(book.apply(gift("g1", 4, 5, true)).diamonds, 0);
    }

    #[test]
    fn distinct_streaks_stay_separate() {
        let mut book = GiftBook::default();
        book.apply(gift("g1", 1, 1, true));
        book.apply(gift("g2", 1, 1, true));
        assert_eq!(book.len(), 2);
    }

    #[test]
    fn capacity_evicts_oldest() {
        let mut book = GiftBook::new(2);
        book.apply(gift("g1", 1, 1, true));
        book.apply(gift("g2", 1, 1, true));
        book.apply(gift("g3", 1, 1, true));
        assert_eq!(book.len(), 2);
        let ids: Vec<_> = book.iter().map(|l| l.streak_id.as_str()).collect();
        assert_eq!(ids, vec!["g2", "g3"]);
    }

    #[test]
    fn non_combo_gift_counts_immediately() {
        let mut book = GiftBook::default();
        let outcome = book.apply(gift("solo", 1, 100, true));
        assert!(outcome.new_line);
        assert_eq!(outcome.diamonds, 100);
    }

    #[test]
    fn repeat_is_clamped_to_at_least_one() {
        let mut book = GiftBook::default();
        book.apply(gift("g1", 0, 3, true));
        assert_eq!(book.last().unwrap().repeat, 1);
        assert_eq!(book.last().unwrap().diamonds(), 3);
    }
}
