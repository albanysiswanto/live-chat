//! The [`ChatSource`] abstraction implemented by every platform adapter.
//!
//! Adapters run in their own Tokio task and push [`SourceEvent`]s into an
//! unbounded channel. The UI thread only ever reads from the channel, so a slow
//! frame can never stall the network task and a parsing bug can never take the
//! window down.

use async_trait::async_trait;
use tokio::sync::mpsc;

use crate::model::{ConnectionState, GiftEvent, User};

/// Sending half of the event channel handed to a [`ChatSource`].
pub type EventSender = mpsc::UnboundedSender<SourceEvent>;

/// Receiving half of the event channel owned by the UI.
pub type EventReceiver = mpsc::UnboundedReceiver<SourceEvent>;

/// Everything a platform adapter can report to the application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceEvent {
    /// The connection state changed.
    Connection(ConnectionState),
    /// A chat message was posted.
    Chat {
        /// Author of the message.
        user: User,
        /// Message body.
        text: String,
    },
    /// A gift was sent (possibly as an update of an ongoing streak).
    Gift(Box<GiftEvent>),
    /// The room reported a new viewer count.
    Viewers(u64),
    /// The room reported a new *total* like count.
    Likes(u64),
    /// A viewer entered the room.
    Join {
        /// The viewer that joined.
        user: User,
    },
    /// A viewer sent likes.
    Like {
        /// The viewer that liked.
        user: User,
        /// Likes sent in this burst.
        count: u64,
    },
    /// A viewer shared the stream.
    Share {
        /// The viewer that shared.
        user: User,
    },
}

/// A live event source for one platform.
///
/// Implementations must be resilient: a malformed payload is reported through
/// [`CoreError::Protocol`] internally and must never panic.
#[async_trait]
pub trait ChatSource: Send + Sync {
    /// Human readable adapter name, shown in the UI.
    fn name(&self) -> &'static str;

    /// Connect to `username` and stream events until the sender is dropped or
    /// the connection is permanently lost.
    ///
    /// Implementations own their reconnect loop: they are expected to emit
    /// [`SourceEvent::Connection`] transitions and to back off exponentially
    /// between attempts.
    async fn run(self: Box<Self>, username: String, tx: EventSender);
}

/// Helper that forwards an event and stops as soon as the receiver is gone.
///
/// Returns `false` when the UI side hung up, which tells the adapter to stop.
pub fn emit(tx: &EventSender, event: SourceEvent) -> bool {
    tx.send(event).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emit_reports_closed_channel() {
        let (tx, rx) = mpsc::unbounded_channel();
        assert!(emit(&tx, SourceEvent::Viewers(1)));
        drop(rx);
        assert!(!emit(&tx, SourceEvent::Viewers(2)));
    }
}
