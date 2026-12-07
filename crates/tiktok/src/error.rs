//! Errors produced by the TikTok adapter.

use live_chat_core::error::CoreError;
use thiserror::Error;

/// Failure modes of the TikTok adapter.
#[derive(Debug, Error)]
pub enum TikTokError {
    /// A network request failed.
    #[error("network error: {0}")]
    Network(String),

    /// The user does not exist.
    #[error("user not found: {0}")]
    UserNotFound(String),

    /// The user exists but is not streaming.
    #[error("user is not live: {0}")]
    NotLive(String),

    /// The server answered with an unexpected payload.
    #[error("protocol error: {0}")]
    Protocol(String),

    /// The websocket was closed by the server.
    #[error("connection closed: {0}")]
    Closed(String),
}

impl From<TikTokError> for CoreError {
    fn from(value: TikTokError) -> Self {
        match value {
            TikTokError::Network(msg) => CoreError::Network(msg),
            TikTokError::UserNotFound(user) => CoreError::UserNotFound(user),
            TikTokError::NotLive(user) => CoreError::NotLive(user),
            TikTokError::Protocol(msg) => CoreError::Protocol(msg),
            TikTokError::Closed(msg) => CoreError::Network(msg),
        }
    }
}

impl From<reqwest::Error> for TikTokError {
    fn from(value: reqwest::Error) -> Self {
        TikTokError::Network(value.to_string())
    }
}

impl From<tokio_tungstenite::tungstenite::Error> for TikTokError {
    fn from(value: tokio_tungstenite::tungstenite::Error) -> Self {
        TikTokError::Network(value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_to_core_errors() {
        assert!(matches!(
            CoreError::from(TikTokError::NotLive("a".into())),
            CoreError::NotLive(_)
        ));
        assert!(matches!(
            CoreError::from(TikTokError::UserNotFound("a".into())),
            CoreError::UserNotFound(_)
        ));
        assert!(matches!(
            CoreError::from(TikTokError::Protocol("a".into())),
            CoreError::Protocol(_)
        ));
        assert!(matches!(
            CoreError::from(TikTokError::Closed("a".into())),
            CoreError::Network(_)
        ));
    }
}
