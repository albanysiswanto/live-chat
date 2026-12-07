//! Bounded chat history buffer.

use std::collections::VecDeque;

use crate::model::ChatMessage;

/// Default number of chat lines kept in memory.
pub const DEFAULT_CAPACITY: usize = 500;

/// A ring buffer that keeps only the most recent [`ChatMessage`]s.
///
/// The capacity is fixed at construction time so memory usage stays constant no
/// matter how many events arrive.
#[derive(Debug, Clone)]
pub struct ChatBuffer {
    messages: VecDeque<ChatMessage>,
    capacity: usize,
}

impl Default for ChatBuffer {
    fn default() -> Self {
        Self::new(DEFAULT_CAPACITY)
    }
}

impl ChatBuffer {
    /// Create a buffer that holds at most `capacity` messages.
    ///
    /// A capacity of `0` is treated as `1` so the buffer always keeps the
    /// newest line.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            messages: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    /// Maximum number of retained messages.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Number of retained messages.
    #[must_use]
    pub fn len(&self) -> usize {
        self.messages.len()
    }

    /// `true` when no message was retained yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    /// Append a message, dropping the oldest one when the buffer is full.
    pub fn push(&mut self, message: ChatMessage) {
        if self.messages.len() == self.capacity {
            self.messages.pop_front();
        }
        self.messages.push_back(message);
    }

    /// Iterate from the oldest to the newest message.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &ChatMessage> {
        self.messages.iter()
    }

    /// Message at `index`, counting from the oldest.
    ///
    /// Constant time, so a virtualised list can fetch only the rows it draws.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&ChatMessage> {
        self.messages.get(index)
    }

    /// The newest message, if any.
    #[must_use]
    pub fn last(&self) -> Option<&ChatMessage> {
        self.messages.back()
    }

    /// Remove every message without changing the capacity.
    pub fn clear(&mut self) {
        self.messages.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::User;

    fn msg(seq: u64) -> ChatMessage {
        ChatMessage::new(seq, User::default(), format!("m{seq}"))
    }

    #[test]
    fn keeps_only_the_newest_messages() {
        let mut buffer = ChatBuffer::new(3);
        for seq in 0..10 {
            buffer.push(msg(seq));
        }
        assert_eq!(buffer.len(), 3);
        let seqs: Vec<_> = buffer.iter().map(|m| m.seq).collect();
        assert_eq!(seqs, vec![7, 8, 9]);
    }

    #[test]
    fn capacity_zero_is_clamped_to_one() {
        let mut buffer = ChatBuffer::new(0);
        buffer.push(msg(1));
        buffer.push(msg(2));
        assert_eq!(buffer.len(), 1);
        assert_eq!(buffer.last().unwrap().seq, 2);
    }

    #[test]
    fn clear_keeps_capacity() {
        let mut buffer = ChatBuffer::default();
        buffer.push(msg(1));
        buffer.clear();
        assert!(buffer.is_empty());
        assert_eq!(buffer.capacity(), DEFAULT_CAPACITY);
    }

    #[test]
    fn memory_stays_bounded() {
        let mut buffer = ChatBuffer::new(DEFAULT_CAPACITY);
        for seq in 0..5_000 {
            buffer.push(msg(seq));
        }
        assert_eq!(buffer.len(), DEFAULT_CAPACITY);
        assert_eq!(buffer.last().unwrap().seq, 4_999);
    }
}
