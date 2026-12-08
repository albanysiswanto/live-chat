//! Domain models shared by the UI, the adapters and the aggregation logic.

use std::fmt;

/// A person taking part in a live session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct User {
    /// Platform specific, stable identifier of the user.
    pub id: String,
    /// Display name shown next to the message.
    pub nickname: String,
    /// Handle (unique id) of the user, without the leading `@`.
    pub unique_id: String,
    /// URL of the profile picture, if the platform provided one.
    pub avatar_url: Option<String>,
}

impl User {
    /// Build a user from the fields an adapter usually has available.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        nickname: impl Into<String>,
        unique_id: impl Into<String>,
        avatar_url: Option<String>,
    ) -> Self {
        Self {
            id: id.into(),
            nickname: nickname.into(),
            unique_id: unique_id.into(),
            avatar_url,
        }
    }

    /// Best label to show in the UI: the nickname, falling back to the handle.
    #[must_use]
    pub fn display_name(&self) -> &str {
        if self.nickname.is_empty() {
            &self.unique_id
        } else {
            &self.nickname
        }
    }
}

/// A single chat line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    /// Monotonically increasing identifier assigned by the aggregator.
    pub seq: u64,
    /// Author of the message.
    pub user: User,
    /// Message body.
    pub text: String,
}

impl ChatMessage {
    /// Create a message with an explicit sequence number.
    #[must_use]
    pub fn new(seq: u64, user: User, text: impl Into<String>) -> Self {
        Self {
            seq,
            user,
            text: text.into(),
        }
    }
}

/// A gift that was sent in the room.
///
/// A gift may be sent as a *streak*: the viewer keeps tapping and the platform
/// reports an increasing `repeat_count` until the streak ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GiftEvent {
    /// Identifier grouping all updates of the same streak.
    pub streak_id: String,
    /// Sender.
    pub user: User,
    /// Gift identifier.
    pub gift_id: String,
    /// Human readable gift name.
    pub gift_name: String,
    /// Number of times the gift was repeated in this streak.
    pub repeat: u32,
    /// Diamonds a single copy of the gift costs.
    pub diamond_cost: u32,
    /// `true` when the platform reported the end of the streak.
    pub streak_finished: bool,
}

impl GiftEvent {
    /// Diamonds earned by this streak update.
    #[must_use]
    pub fn diamonds(&self) -> u64 {
        u64::from(self.repeat) * u64::from(self.diamond_cost)
    }
}

/// The kind of room activity a [`Notice`] describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    /// A viewer entered the room.
    Join,
    /// A viewer sent likes.
    Like {
        /// Likes sent by this viewer in the current burst.
        count: u64,
    },
    /// A viewer shared the stream.
    Share,
}

impl NoticeKind {
    /// Short verb shown in the activity feed.
    #[must_use]
    pub fn verb(&self) -> &'static str {
        match self {
            Self::Join => "joined",
            Self::Like { .. } => "liked",
            Self::Share => "shared",
        }
    }

    /// Glyph shown before the verb in the activity feed.
    ///
    /// These must exist in egui's proportional font family
    /// (Ubuntu-Light → NotoEmoji → emoji-icon-font); a glyph outside all three
    /// renders as an invisible tofu box. `live-chat-ui` has a test that proves
    /// every icon here is covered.
    #[must_use]
    pub fn icon(&self) -> &'static str {
        match self {
            Self::Join => "👋",
            Self::Like { .. } => "❤",
            Self::Share => "🔗",
        }
    }

    /// `true` when the notice is a like burst.
    #[must_use]
    pub fn is_like(&self) -> bool {
        matches!(self, Self::Like { .. })
    }
}

/// A lightweight room activity line (join, like or share).
///
/// Notices are deliberately small: they carry no message body and are dropped
/// first when the feed is full.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// Monotonically increasing identifier assigned by the aggregator.
    pub seq: u64,
    /// Who triggered the notice.
    pub user: User,
    /// What happened.
    pub kind: NoticeKind,
}

impl Notice {
    /// Create a notice with an explicit sequence number.
    #[must_use]
    pub fn new(seq: u64, user: User, kind: NoticeKind) -> Self {
        Self { seq, user, kind }
    }
}

/// One row of the activity feed.
///
/// Chat lines and activity notices share a single buffer so they keep their
/// real chronological order, which is what a viewer expects to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedItem {
    /// A chat line.
    Message(ChatMessage),
    /// A join, like or share notice.
    Notice(Notice),
}

impl FeedItem {
    /// Sequence number used for ordering.
    #[must_use]
    pub fn seq(&self) -> u64 {
        match self {
            Self::Message(message) => message.seq,
            Self::Notice(notice) => notice.seq,
        }
    }

    /// Author of the row.
    #[must_use]
    pub fn user(&self) -> &User {
        match self {
            Self::Message(message) => &message.user,
            Self::Notice(notice) => &notice.user,
        }
    }

    /// `true` when the row is a chat line.
    #[must_use]
    pub fn is_message(&self) -> bool {
        matches!(self, Self::Message(_))
    }
}

/// Connection state surfaced to the user.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ConnectionState {
    /// Nothing is connected yet.
    #[default]
    Idle,
    /// A connection attempt is in flight.
    Connecting,
    /// The room is connected and events are flowing.
    Live,
    /// The user is not streaming right now.
    Offline,
    /// The connection dropped and a retry is scheduled.
    Reconnecting {
        /// 1-based attempt counter.
        attempt: u32,
        /// Seconds until the next attempt.
        delay_secs: u64,
    },
    /// A fatal error happened; the user has to act.
    Error(String),
}

impl ConnectionState {
    /// Short label suitable for a status pill.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Idle => "Idle".to_owned(),
            Self::Connecting => "Connecting…".to_owned(),
            Self::Live => "Live".to_owned(),
            Self::Offline => "Offline".to_owned(),
            Self::Reconnecting {
                attempt,
                delay_secs,
            } => {
                format!("Reconnecting (try {attempt}, {delay_secs}s)")
            }
            Self::Error(msg) => format!("Error: {msg}"),
        }
    }

    /// `true` while the state should be rendered as a warning.
    #[must_use]
    pub fn is_problem(&self) -> bool {
        matches!(
            self,
            Self::Offline | Self::Reconnecting { .. } | Self::Error(_)
        )
    }
}

impl fmt::Display for ConnectionState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label())
    }
}

/// Aggregated counters for the current session.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    /// Viewers currently watching the stream.
    pub viewers: u64,
    /// Highest viewer count observed during the session.
    pub peak_viewers: u64,
    /// Total likes accumulated during the session.
    pub likes: u64,
    /// Diamonds earned through gifts during the session.
    pub diamonds: u64,
}

impl Stats {
    /// Reset every counter, as required when a new connection starts.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Record a new viewer count, keeping track of the peak.
    pub fn set_viewers(&mut self, viewers: u64) {
        self.viewers = viewers;
        self.peak_viewers = self.peak_viewers.max(viewers);
    }

    /// Record the total like count reported by the platform.
    ///
    /// Platforms occasionally report a total that is lower than the previously
    /// observed one (for example when the counter is sharded). The counter only
    /// ever moves forward so the displayed value stays monotonic.
    pub fn set_likes(&mut self, total: u64) {
        self.likes = self.likes.max(total);
    }

    /// Add diamonds to the session total.
    pub fn add_diamonds(&mut self, diamonds: u64) {
        self.diamonds = self.diamonds.saturating_add(diamonds);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_name_falls_back_to_unique_id() {
        let user = User::new("1", "", "handle", None);
        assert_eq!(user.display_name(), "handle");
    }

    #[test]
    fn display_name_prefers_nickname() {
        let user = User::new("1", "Nick", "handle", None);
        assert_eq!(user.display_name(), "Nick");
    }

    #[test]
    fn stats_track_peak_viewers() {
        let mut stats = Stats::default();
        stats.set_viewers(10);
        stats.set_viewers(4);
        assert_eq!(stats.viewers, 4);
        assert_eq!(stats.peak_viewers, 10);
    }

    #[test]
    fn likes_never_go_backwards() {
        let mut stats = Stats::default();
        stats.set_likes(100);
        stats.set_likes(40);
        assert_eq!(stats.likes, 100);
    }

    #[test]
    fn gift_diamonds_multiply_repeat() {
        let gift = GiftEvent {
            streak_id: "s".into(),
            user: User::default(),
            gift_id: "1".into(),
            gift_name: "Rose".into(),
            repeat: 5,
            diamond_cost: 1,
            streak_finished: true,
        };
        assert_eq!(gift.diamonds(), 5);
    }

    #[test]
    fn notice_kinds_describe_themselves() {
        assert_eq!(NoticeKind::Join.verb(), "joined");
        assert_eq!(NoticeKind::Share.verb(), "shared");
        assert_eq!(NoticeKind::Like { count: 3 }.verb(), "liked");
        assert!(NoticeKind::Like { count: 3 }.is_like());
        assert!(!NoticeKind::Join.is_like());
        assert_eq!(NoticeKind::Join.icon(), "👋");
        assert_eq!(NoticeKind::Like { count: 1 }.icon(), "❤");
        assert_eq!(NoticeKind::Share.icon(), "🔗");
    }

    #[test]
    fn feed_items_expose_their_sequence_and_author() {
        let user = User::new("1", "Nick", "nick", None);
        let message = FeedItem::Message(ChatMessage::new(7, user.clone(), "hi"));
        let notice = FeedItem::Notice(Notice::new(8, user.clone(), NoticeKind::Join));

        assert_eq!(message.seq(), 7);
        assert_eq!(notice.seq(), 8);
        assert_eq!(message.user(), &user);
        assert_eq!(notice.user(), &user);
        assert!(message.is_message());
        assert!(!notice.is_message());
    }

    #[test]
    fn connection_state_labels() {
        assert_eq!(ConnectionState::Live.label(), "Live");
        assert!(ConnectionState::Offline.is_problem());
        assert!(!ConnectionState::Live.is_problem());
        assert_eq!(
            ConnectionState::Reconnecting {
                attempt: 2,
                delay_secs: 4
            }
            .label(),
            "Reconnecting (try 2, 4s)"
        );
    }
}
