//! Error types for the domain layer.

use thiserror::Error;

/// Errors produced by the domain layer or by a [`ChatSource`](crate::ChatSource).
#[derive(Debug, Error)]
pub enum CoreError {
    /// The supplied username is empty or otherwise unusable.
    #[error("invalid username: {0}")]
    InvalidUsername(String),

    /// The requested user does not exist on the platform.
    #[error("user not found: {0}")]
    UserNotFound(String),

    /// The user exists but is not currently streaming.
    #[error("user is not live: {0}")]
    NotLive(String),

    /// A network operation failed.
    #[error("network error: {0}")]
    Network(String),

    /// A message coming from the platform could not be decoded.
    #[error("protocol error: {0}")]
    Protocol(String),

    /// The adapter is shut down and can no longer deliver events.
    #[error("source closed")]
    Closed,
}

/// Convenience alias used across the workspace.
pub type Result<T> = std::result::Result<T, CoreError>;
