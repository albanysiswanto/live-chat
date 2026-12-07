//! Username normalisation shared by every platform adapter.

use crate::error::CoreError;

/// Normalise a user supplied handle into the canonical form used by adapters.
///
/// The function trims whitespace, drops a leading `@` (TikTok style) and
/// rejects empty handles as well as handles containing characters that can
/// never appear in a TikTok unique id.
///
/// ```
/// # use live_chat_core::normalize_username;
/// assert_eq!(normalize_username("  @SomeUser ").unwrap(), "someuser");
/// assert!(normalize_username("@").is_err());
/// ```
pub fn normalize_username(raw: &str) -> Result<String, CoreError> {
    let trimmed = raw.trim();
    let without_at = trimmed.strip_prefix('@').unwrap_or(trimmed);
    let lowered = without_at.trim().to_ascii_lowercase();

    if lowered.is_empty() {
        return Err(CoreError::InvalidUsername(raw.to_owned()));
    }
    if !lowered
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
    {
        return Err(CoreError::InvalidUsername(raw.to_owned()));
    }
    Ok(lowered)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_at_sign_and_whitespace() {
        assert_eq!(normalize_username("  @Streamer ").unwrap(), "streamer");
    }

    #[test]
    fn keeps_underscores_and_dots() {
        assert_eq!(normalize_username("a_b.c1").unwrap(), "a_b.c1");
    }

    #[test]
    fn lowercases_input() {
        assert_eq!(normalize_username("@ABC").unwrap(), "abc");
    }

    #[test]
    fn rejects_empty() {
        assert!(normalize_username("").is_err());
        assert!(normalize_username("   ").is_err());
        assert!(normalize_username("@").is_err());
    }

    #[test]
    fn rejects_illegal_characters() {
        assert!(normalize_username("bad name").is_err());
        assert!(normalize_username("bad/name").is_err());
        assert!(normalize_username("emoji😀").is_err());
    }
}
