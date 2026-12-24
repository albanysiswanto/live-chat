//! egui front-end for the TikTok live-chat reader.
//!
//! The crate is deliberately free of any TikTok dependency: the host
//! application injects a [`SourceFactory`] that knows how to build a
//! [`live_chat_core::ChatSource`]. That keeps the UI testable with scripted
//! sources and makes adding another platform a matter of writing a new adapter.

#![forbid(unsafe_code)]
#![warn(missing_docs, missing_debug_implementations)]

pub mod app;
pub mod avatar;
pub mod connection;
pub mod demo;
pub mod fonts;
pub mod glyphs;
pub(crate) mod keyboard;
pub mod theme;
pub mod widgets;

pub use app::LiveChatApp;
pub use avatar::AvatarCache;
pub use connection::{ConnectionController, SourceFactory};
pub use demo::DemoSource;
