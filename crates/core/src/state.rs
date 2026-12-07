//! Aggregation of [`SourceEvent`]s into the state the UI renders.
//!
//! [`SessionState`] is the single place where events turn into view state. It
//! is pure (no I/O, no globals) which makes it straightforward to unit test and
//! to drive from a mock [`ChatSource`](crate::ChatSource) in an integration
//! test.

use crate::buffer::{ChatBuffer, DEFAULT_CAPACITY};
use crate::gift::{GiftBook, DEFAULT_CAPACITY as GIFT_CAPACITY};
use crate::model::{ChatMessage, ConnectionState, GiftEvent, Stats};
use crate::source::SourceEvent;

/// Everything the UI needs to draw the chat, gift and header sections.
#[derive(Debug, Clone)]
pub struct SessionState {
    connection: ConnectionState,
    stats: Stats,
    chat: ChatBuffer,
    gifts: GiftBook,
    next_seq: u64,
}

impl Default for SessionState {
    fn default() -> Self {
        Self::new(DEFAULT_CAPACITY, GIFT_CAPACITY)
    }
}

impl SessionState {
    /// Create a state with explicit buffer sizes.
    #[must_use]
    pub fn new(chat_capacity: usize, gift_capacity: usize) -> Self {
        Self {
            connection: ConnectionState::Idle,
            stats: Stats::default(),
            chat: ChatBuffer::new(chat_capacity),
            gifts: GiftBook::new(gift_capacity),
            next_seq: 0,
        }
    }

    /// Current connection state.
    #[must_use]
    pub fn connection(&self) -> &ConnectionState {
        &self.connection
    }

    /// Current counters.
    #[must_use]
    pub fn stats(&self) -> Stats {
        self.stats
    }

    /// Retained chat messages.
    #[must_use]
    pub fn chat(&self) -> &ChatBuffer {
        &self.chat
    }

    /// Retained gift lines.
    #[must_use]
    pub fn gifts(&self) -> &GiftBook {
        &self.gifts
    }

    /// Reset counters, chat and gifts, keeping the buffer capacities.
    ///
    /// Called when a new connection starts so that stats never leak from a
    /// previous stream.
    pub fn reset_session(&mut self) {
        self.stats.reset();
        self.chat.clear();
        self.gifts.clear();
        self.next_seq = 0;
    }

    /// Apply one event to the state.
    ///
    /// This never fails: unknown or malformed events are simply ignored, which
    /// keeps the UI alive when the platform changes its protocol.
    pub fn apply(&mut self, event: SourceEvent) {
        match event {
            SourceEvent::Connection(state) => {
                if matches!(state, ConnectionState::Connecting) {
                    self.reset_session();
                }
                self.connection = state;
            }
            SourceEvent::Chat { user, text } => {
                if text.is_empty() {
                    return;
                }
                let seq = self.next_seq;
                self.next_seq = self.next_seq.wrapping_add(1);
                self.chat.push(ChatMessage::new(seq, user, text));
            }
            SourceEvent::Gift(gift) => self.apply_gift(*gift),
            SourceEvent::Viewers(viewers) => self.stats.set_viewers(viewers),
            SourceEvent::Likes(total) => self.stats.set_likes(total),
        }
    }

    fn apply_gift(&mut self, gift: GiftEvent) {
        let applied = self.gifts.apply(gift);
        if applied.diamonds > 0 {
            self.stats.add_diamonds(applied.diamonds);
        }
    }

    /// Drain every event currently available on `rx` without blocking.
    ///
    /// Returns the number of applied events so the caller can decide whether a
    /// repaint is needed.
    pub fn drain(&mut self, rx: &mut crate::source::EventReceiver) -> usize {
        let mut applied = 0;
        while let Ok(event) = rx.try_recv() {
            self.apply(event);
            applied += 1;
        }
        applied
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::User;

    fn user() -> User {
        User::new(
            "1",
            "Nick",
            "handle",
            Some("https://example.test/a.jpg".into()),
        )
    }

    fn gift(streak: &str, repeat: u32, cost: u32, finished: bool) -> SourceEvent {
        SourceEvent::Gift(Box::new(GiftEvent {
            streak_id: streak.to_owned(),
            user: user(),
            gift_id: "5655".to_owned(),
            gift_name: "Rose".to_owned(),
            repeat,
            diamond_cost: cost,
            streak_finished: finished,
        }))
    }

    #[test]
    fn chat_events_fill_the_buffer_with_increasing_seq() {
        let mut state = SessionState::new(3, 10);
        for i in 0..5 {
            state.apply(SourceEvent::Chat {
                user: user(),
                text: format!("hello {i}"),
            });
        }
        assert_eq!(state.chat().len(), 3);
        let seqs: Vec<_> = state.chat().iter().map(|m| m.seq).collect();
        assert_eq!(seqs, vec![2, 3, 4]);
    }

    #[test]
    fn empty_chat_messages_are_dropped() {
        let mut state = SessionState::default();
        state.apply(SourceEvent::Chat {
            user: user(),
            text: String::new(),
        });
        assert!(state.chat().is_empty());
    }

    #[test]
    fn stats_accumulate() {
        let mut state = SessionState::default();
        state.apply(SourceEvent::Viewers(120));
        state.apply(SourceEvent::Likes(500));
        state.apply(SourceEvent::Likes(450));
        state.apply(gift("g1", 3, 2, true));

        let stats = state.stats();
        assert_eq!(stats.viewers, 120);
        assert_eq!(stats.peak_viewers, 120);
        assert_eq!(stats.likes, 500);
        assert_eq!(stats.diamonds, 6);
    }

    #[test]
    fn diamonds_are_counted_when_the_streak_ends() {
        let mut state = SessionState::default();
        state.apply(gift("g1", 1, 10, false));
        assert_eq!(state.stats().diamonds, 0);
        state.apply(gift("g1", 5, 10, false));
        assert_eq!(state.stats().diamonds, 0);
        state.apply(gift("g1", 5, 10, true));
        assert_eq!(state.stats().diamonds, 50);
        state.apply(gift("g1", 5, 10, true));
        assert_eq!(state.stats().diamonds, 50);
        assert_eq!(state.gifts().len(), 1);
    }

    #[test]
    fn reconnect_keeps_state_until_connecting() {
        let mut state = SessionState::default();
        state.apply(SourceEvent::Connection(ConnectionState::Live));
        state.apply(SourceEvent::Likes(10));
        state.apply(SourceEvent::Connection(ConnectionState::Reconnecting {
            attempt: 1,
            delay_secs: 1,
        }));
        assert_eq!(state.stats().likes, 10);

        state.apply(SourceEvent::Connection(ConnectionState::Connecting));
        assert_eq!(state.stats().likes, 0);
        assert!(state.chat().is_empty());
        assert!(state.gifts().is_empty());
    }

    #[test]
    fn drain_applies_queued_events() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        tx.send(SourceEvent::Viewers(7)).unwrap();
        tx.send(SourceEvent::Likes(3)).unwrap();

        let mut state = SessionState::default();
        assert_eq!(state.drain(&mut rx), 2);
        assert_eq!(state.stats().viewers, 7);
        assert_eq!(state.stats().likes, 3);
        assert_eq!(state.drain(&mut rx), 0);
    }
}
