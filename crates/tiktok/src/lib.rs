//! TikTok LIVE adapter for the live-chat reader.
//!
//! The crate implements [`ChatSource`](live_chat_core::source::ChatSource) by
//! speaking the TikTok webcast websocket protocol directly, so it does not
//! depend on any third-party TikTok library that could break or disappear.
//!
//! ```no_run
//! use live_chat_core::source::ChatSource;
//! use live_chat_tiktok::TikTokSource;
//!
//! # async fn run() {
//! let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
//! let source: Box<dyn ChatSource> = Box::new(TikTokSource::with_defaults());
//! tokio::spawn(source.run("some_streamer".to_owned(), tx));
//! while let Some(event) = rx.recv().await {
//!     println!("{event:?}");
//! }
//! # }
//! ```
//!
//! # Disclaimer
//!
//! TikTok has no public API for this. The protocol is unofficial and may change
//! at any time; the adapter is isolated in this crate so a breakage stays
//! contained.

#![forbid(unsafe_code)]
#![warn(missing_docs, missing_debug_implementations)]

pub mod client;
pub mod error;
pub mod http;
pub mod parse;
pub mod proto;

pub use client::{build_ws_url, SourceConfig, TikTokSource};
pub use error::TikTokError;
pub use http::RoomInfo;
