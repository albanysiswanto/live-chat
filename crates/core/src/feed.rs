//! Bounded activity-feed buffer.

use std::collections::VecDeque;

use crate::model::{ChatMessage, FeedItem, Notice};

/// Default number of rows kept in memory.
pub const DEFAULT_CAPACITY: usize = 500;

/// A ring buffer that keeps only the most recent [`FeedItem`]s.
///
/// Chat lines and activity notices share one buffer so they stay in
/// chronological order. The capacity is fixed at construction time so memory
/// usage stays constant no matter how many events arrive.
#[derive(Debug, Clone)]
pub struct FeedBuffer {
    items: VecDeque<FeedItem>,
    capacity: usize,
}

impl Default for FeedBuffer {
    fn default() -> Self {
        Self::new(DEFAULT_CAPACITY)
    }
}

impl FeedBuffer {
    /// Create a buffer that holds at most `capacity` rows.
    ///
    /// A capacity of `0` is treated as `1` so the buffer always keeps the
    /// newest row.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            items: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    /// Maximum number of retained rows.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Number of retained rows.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// `true` when nothing was retained yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Append a row, dropping the oldest one when the buffer is full.
    pub fn push(&mut self, item: FeedItem) {
        if self.items.len() == self.capacity {
            self.items.pop_front();
        }
        self.items.push_back(item);
    }

    /// Append a chat line.
    pub fn push_message(&mut self, message: ChatMessage) {
        self.push(FeedItem::Message(message));
    }

    /// Append an activity notice.
    pub fn push_notice(&mut self, notice: Notice) {
        self.push(FeedItem::Notice(notice));
    }

    /// Iterate from the oldest to the newest row.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &FeedItem> {
        self.items.iter()
    }

    /// Row at `index`, counting from the oldest.
    ///
    /// Constant time, so a virtualised list can fetch only the rows it draws.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&FeedItem> {
        self.items.get(index)
    }

    /// The newest row, if any.
    #[must_use]
    pub fn last(&self) -> Option<&FeedItem> {
        self.items.back()
    }

    /// Remove every row without changing the capacity.
    pub fn clear(&mut self) {
        self.items.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{NoticeKind, User};

    fn msg(seq: u64) -> ChatMessage {
        ChatMessage::new(seq, User::default(), format!("m{seq}"))
    }

    fn notice(seq: u64) -> Notice {
        Notice::new(seq, User::default(), NoticeKind::Join)
    }

    #[test]
    fn keeps_only_the_newest_rows() {
        let mut buffer = FeedBuffer::new(3);
        for seq in 0..10 {
            buffer.push_message(msg(seq));
        }
        assert_eq!(buffer.len(), 3);
        let seqs: Vec<_> = buffer.iter().map(FeedItem::seq).collect();
        assert_eq!(seqs, vec![7, 8, 9]);
    }

    #[test]
    fn messages_and_notices_keep_their_order() {
        let mut buffer = FeedBuffer::new(10);
        buffer.push_message(msg(1));
        buffer.push_notice(notice(2));
        buffer.push_message(msg(3));

        let seqs: Vec<_> = buffer.iter().map(FeedItem::seq).collect();
        assert_eq!(seqs, vec![1, 2, 3]);
        assert!(buffer.get(0).unwrap().is_message());
        assert!(!buffer.get(1).unwrap().is_message());
    }

    #[test]
    fn capacity_zero_is_clamped_to_one() {
        let mut buffer = FeedBuffer::new(0);
        buffer.push_message(msg(1));
        buffer.push_message(msg(2));
        assert_eq!(buffer.len(), 1);
        assert_eq!(buffer.last().unwrap().seq(), 2);
    }

    #[test]
    fn clear_keeps_capacity() {
        let mut buffer = FeedBuffer::default();
        buffer.push_message(msg(1));
        buffer.clear();
        assert!(buffer.is_empty());
        assert_eq!(buffer.capacity(), DEFAULT_CAPACITY);
    }

    #[test]
    fn memory_stays_bounded() {
        let mut buffer = FeedBuffer::new(DEFAULT_CAPACITY);
        for seq in 0..5_000 {
            buffer.push_message(msg(seq));
        }
        assert_eq!(buffer.len(), DEFAULT_CAPACITY);
        assert_eq!(buffer.last().unwrap().seq(), 4_999);
    }
}
