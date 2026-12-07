//! Exponential backoff with jitter for reconnect loops.

use std::time::Duration;

/// Truncated exponential backoff with a small amount of jitter.
///
/// The delay doubles on every attempt, is capped at
/// [`Backoff::max_delay`], and gets up to 20% random jitter so a fleet of
/// clients does not reconnect in lockstep.
#[derive(Debug, Clone)]
pub struct Backoff {
    base: Duration,
    max_delay: Duration,
    attempt: u32,
}

impl Default for Backoff {
    fn default() -> Self {
        Self::new(Duration::from_secs(1), Duration::from_secs(60))
    }
}

impl Backoff {
    /// Create a backoff with the given base delay and cap.
    #[must_use]
    pub fn new(base: Duration, max_delay: Duration) -> Self {
        Self {
            base: base.max(Duration::from_millis(100)),
            max_delay: max_delay.max(base),
            attempt: 0,
        }
    }

    /// Number of delays produced so far.
    #[must_use]
    pub fn attempt(&self) -> u32 {
        self.attempt
    }

    /// Deterministic delay for the current attempt, without jitter.
    #[must_use]
    pub fn delay(&self) -> Duration {
        let factor = 2u32.saturating_pow(self.attempt.min(16));
        self.base.saturating_mul(factor).min(self.max_delay)
    }

    /// Advance the backoff and return the delay to wait for this attempt.
    ///
    /// The returned value includes jitter in the range `[delay, delay * 1.2]`.
    pub fn next_delay(&mut self) -> Duration {
        let base = self.delay();
        self.attempt = self.attempt.saturating_add(1);
        let jitter_max = (base.as_millis() as u64) / 5;
        let jitter = if jitter_max == 0 {
            0
        } else {
            pseudo_random() % jitter_max
        };
        base + Duration::from_millis(jitter)
    }

    /// Reset the attempt counter after a successful connection.
    pub fn reset(&mut self) {
        self.attempt = 0;
    }
}

/// Cheap jitter source: mixes the current time so we do not pull in a RNG
/// dependency just for this.
fn pseudo_random() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64)
        .unwrap_or(0);
    nanos
        .wrapping_mul(6_364_136_223_846_793_005)
        .rotate_left(17)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delays_double() {
        let mut backoff = Backoff::new(Duration::from_secs(1), Duration::from_secs(60));
        assert_eq!(backoff.delay(), Duration::from_secs(1));
        backoff.next_delay();
        assert_eq!(backoff.delay(), Duration::from_secs(2));
        backoff.next_delay();
        assert_eq!(backoff.delay(), Duration::from_secs(4));
    }

    #[test]
    fn delay_is_capped() {
        let mut backoff = Backoff::new(Duration::from_secs(1), Duration::from_secs(5));
        for _ in 0..10 {
            backoff.next_delay();
        }
        assert_eq!(backoff.delay(), Duration::from_secs(5));
    }

    #[test]
    fn jitter_stays_within_bounds() {
        let mut backoff = Backoff::new(Duration::from_secs(1), Duration::from_secs(60));
        for _ in 0..8 {
            let base = backoff.delay();
            let delay = backoff.next_delay();
            assert!(delay >= base, "{delay:?} < {base:?}");
            assert!(delay <= base + base / 5 + Duration::from_millis(1));
        }
    }

    #[test]
    fn reset_restarts_from_base() {
        let mut backoff = Backoff::new(Duration::from_secs(1), Duration::from_secs(60));
        backoff.next_delay();
        backoff.next_delay();
        backoff.reset();
        assert_eq!(backoff.attempt(), 0);
        assert_eq!(backoff.delay(), Duration::from_secs(1));
    }
}
