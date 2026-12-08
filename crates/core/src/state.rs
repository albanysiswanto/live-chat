//! Aggregation of [`SourceEvent`]s into the state the UI renders.
//!
//! [`SessionState`] is the single place where events turn into view state. It
//! is pure (no I/O, no globals) which makes it straightforward to unit test and
//! to drive from a mock [`ChatSource`](crate::ChatSource) in an integration
//! test.

use crate::feed::{FeedBuffer, DEFAULT_CAPACITY};
use crate::gift::{GiftBook, DEFAULT_CAPACITY as GIFT_CAPACITY};
use crate::model::{ChatMessage, ConnectionState, GiftEvent, Notice, NoticeKind, Stats};
use crate::source::SourceEvent;

/// Which activity notices should be recorded.
///
/// Filtering happens while the event is applied, so a disabled notice kind
/// never allocates a row in the feed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoticeFilter {
    /// Record "viewer joined" notices.
    pub join: bool,
    /// Record "viewer liked" notices.
    pub like: bool,
    /// Record "viewer shared" notices.
    pub share: bool,
}

impl Default for NoticeFilter {
    fn default() -> Self {
        Self {
            join: true,
            like: true,
            share: true,
        }
    }
}

impl NoticeFilter {
    /// `true` when `kind` should be recorded.
    #[must_use]
    pub fn allows(&self, kind: NoticeKind) -> bool {
        match kind {
            NoticeKind::Join => self.join,
            NoticeKind::Like { .. } => self.like,
            NoticeKind::Share => self.share,
        }
    }

    /// `true` when no notice kind is recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        !self.join && !self.like && !self.share
    }
}

/// Everything the UI needs to draw the activity feed, gift list and header.
#[derive(Debug, Clone)]
pub struct SessionState {
    connection: ConnectionState,
    stats: Stats,
    feed: FeedBuffer,
    gifts: GiftBook,
    notices: NoticeFilter,
    capture_chat: bool,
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
            feed: FeedBuffer::new(chat_capacity),
            gifts: GiftBook::new(gift_capacity),
            notices: NoticeFilter::default(),
            capture_chat: true,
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

    /// Retained activity feed rows (chat lines and notices, in order).
    #[must_use]
    pub fn feed(&self) -> &FeedBuffer {
        &self.feed
    }

    /// Retained gift lines.
    #[must_use]
    pub fn gifts(&self) -> &GiftBook {
        &self.gifts
    }

    /// Which notice kinds are currently recorded.
    #[must_use]
    pub fn notices(&self) -> NoticeFilter {
        self.notices
    }

    /// Replace the notice filter.
    ///
    /// Rows already in the feed are kept; only future events are filtered.
    pub fn set_notices(&mut self, filter: NoticeFilter) {
        self.notices = filter;
    }

    /// `true` while chat lines and notices are recorded.
    #[must_use]
    pub fn captures_chat(&self) -> bool {
        self.capture_chat
    }

    /// Enable or disable recording of chat lines and notices.
    ///
    /// When chat is hidden the UI calls this with `false`: incoming text is
    /// dropped instead of being retained, which keeps the feed buffer empty and
    /// avoids holding on to message strings nobody will read.
    pub fn set_capture_chat(&mut self, capture: bool) {
        self.capture_chat = capture;
    }

    /// Reset counters, feed and gifts, keeping the buffer capacities.
    ///
    /// Called when a new connection starts so that stats never leak from a
    /// previous stream.
    pub fn reset_session(&mut self) {
        self.stats.reset();
        self.feed.clear();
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
                if text.is_empty() || !self.capture_chat {
                    return;
                }
                let seq = self.take_seq();
                self.feed.push_message(ChatMessage::new(seq, user, text));
            }
            SourceEvent::Gift(gift) => self.apply_gift(*gift),
            SourceEvent::Viewers(viewers) => self.stats.set_viewers(viewers),
            SourceEvent::Likes(total) => self.stats.set_likes(total),
            SourceEvent::Join { user } => self.apply_notice(user, NoticeKind::Join),
            SourceEvent::Like { user, count } => {
                if count > 0 {
                    self.apply_notice(user, NoticeKind::Like { count });
                }
            }
            SourceEvent::Share { user } => self.apply_notice(user, NoticeKind::Share),
        }
    }

    fn take_seq(&mut self) -> u64 {
        let seq = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1);
        seq
    }

    fn apply_notice(&mut self, user: crate::model::User, kind: NoticeKind) {
        if !self.capture_chat || !self.notices.allows(kind) {
            return;
        }
        let seq = self.take_seq();
        self.feed.push_notice(Notice::new(seq, user, kind));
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
    use crate::model::{FeedItem, User};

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

    fn chat(text: &str) -> SourceEvent {
        SourceEvent::Chat {
            user: user(),
            text: text.to_owned(),
        }
    }

    #[test]
    fn chat_events_fill_the_buffer_with_increasing_seq() {
        let mut state = SessionState::new(3, 10);
        for i in 0..5 {
            state.apply(chat(&format!("hello {i}")));
        }
        assert_eq!(state.feed().len(), 3);
        let seqs: Vec<_> = state.feed().iter().map(FeedItem::seq).collect();
        assert_eq!(seqs, vec![2, 3, 4]);
    }

    #[test]
    fn empty_chat_messages_are_dropped() {
        let mut state = SessionState::default();
        state.apply(chat(""));
        assert!(state.feed().is_empty());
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
        assert!(state.feed().is_empty());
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

    #[test]
    fn join_like_and_share_become_notices() {
        let mut state = SessionState::default();
        state.apply(SourceEvent::Join { user: user() });
        state.apply(SourceEvent::Like {
            user: user(),
            count: 4,
        });
        state.apply(SourceEvent::Share { user: user() });

        assert_eq!(state.feed().len(), 3);
        let kinds: Vec<_> = state
            .feed()
            .iter()
            .map(|item| match item {
                FeedItem::Notice(notice) => notice.kind,
                FeedItem::Message(_) => panic!("expected a notice"),
            })
            .collect();
        assert_eq!(
            kinds,
            vec![
                NoticeKind::Join,
                NoticeKind::Like { count: 4 },
                NoticeKind::Share
            ]
        );
    }

    #[test]
    fn zero_like_bursts_are_ignored() {
        let mut state = SessionState::default();
        state.apply(SourceEvent::Like {
            user: user(),
            count: 0,
        });
        assert!(state.feed().is_empty());
    }

    #[test]
    fn notice_filter_drops_disabled_kinds() {
        let mut state = SessionState::default();
        state.set_notices(NoticeFilter {
            join: false,
            like: true,
            share: false,
        });

        state.apply(SourceEvent::Join { user: user() });
        state.apply(SourceEvent::Like {
            user: user(),
            count: 2,
        });
        state.apply(SourceEvent::Share { user: user() });

        assert_eq!(state.feed().len(), 1);
        assert!(matches!(
            state.feed().get(0),
            Some(FeedItem::Notice(Notice {
                kind: NoticeKind::Like { count: 2 },
                ..
            }))
        ));
    }

    #[test]
    fn notice_filter_reports_when_everything_is_off() {
        assert!(NoticeFilter::default().allows(NoticeKind::Join));
        assert!(NoticeFilter {
            join: false,
            like: false,
            share: false,
        }
        .is_empty());
    }

    #[test]
    fn disabling_chat_capture_stops_buffering() {
        let mut state = SessionState::default();
        state.set_capture_chat(false);
        state.apply(chat("hidden"));
        state.apply(SourceEvent::Join { user: user() });
        assert!(state.feed().is_empty());
        assert!(!state.captures_chat());

        // Gifts and stats keep working while chat is off.
        state.apply(gift("g1", 2, 5, true));
        state.apply(SourceEvent::Viewers(9));
        assert_eq!(state.stats().diamonds, 10);
        assert_eq!(state.stats().viewers, 9);

        state.set_capture_chat(true);
        state.apply(chat("visible"));
        assert_eq!(state.feed().len(), 1);
    }

    #[test]
    fn chat_and_notices_share_one_sequence() {
        let mut state = SessionState::default();
        state.apply(chat("a"));
        state.apply(SourceEvent::Join { user: user() });
        state.apply(chat("b"));

        let seqs: Vec<_> = state.feed().iter().map(FeedItem::seq).collect();
        assert_eq!(seqs, vec![0, 1, 2]);
    }
}
