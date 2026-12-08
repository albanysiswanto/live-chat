//! Domain layer for the live-chat reader.
//!
//! This crate is deliberately free of any UI or platform dependency. It owns:
//!
//! * the domain [model](crate::model) (`ChatMessage`, `Gift`, `Stats`, ...),
//! * the [aggregation](crate::state) logic that turns a stream of
//!   [`SourceEvent`]s into a [`SessionState`],
//! * the [`ChatSource`] trait that every platform adapter implements.
//!
//! Because the crate knows nothing about TikTok or egui it can be unit tested
//! without a network connection or a windowing system.

#![forbid(unsafe_code)]
#![warn(missing_docs, missing_debug_implementations)]

pub mod backoff;
pub mod error;
pub mod feed;
pub mod gift;
pub mod model;
pub mod source;
pub mod state;
pub mod username;

pub use backoff::Backoff;
pub use error::CoreError;
pub use feed::FeedBuffer;
pub use gift::{GiftBook, GiftLine};
pub use model::{
    ChatMessage, ConnectionState, FeedItem, GiftEvent, Notice, NoticeKind, Stats, User,
};
pub use source::{ChatSource, SourceEvent};
pub use state::{NoticeFilter, SessionState};
pub use username::normalize_username;
