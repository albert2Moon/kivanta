//! Rate limiting interface.
//!
//! [`FixedWindowLimiter`] is an in-process implementation suitable for a single
//! API instance. With several replicas, provide a Redis-backed implementation of
//! [`RateLimiter`] (counters are coordination data, so Redis is appropriate there).

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

pub trait RateLimiter: Send + Sync {
    /// Counts one hit for `key`. Returns `Err(retry_after_secs)` when over the limit.
    fn check(&self, key: &str) -> Result<(), u64>;
}

pub struct FixedWindowLimiter {
    limit: u32,
    window: Duration,
    hits: Mutex<HashMap<String, (Instant, u32)>>,
}

impl FixedWindowLimiter {
    pub fn new(limit: u32, window: Duration) -> Self {
        Self {
            limit: limit.max(1),
            window,
            hits: Mutex::new(HashMap::new()),
        }
    }
}

impl RateLimiter for FixedWindowLimiter {
    fn check(&self, key: &str) -> Result<(), u64> {
        let now = Instant::now();
        let mut hits = match self.hits.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if hits.len() > 50_000 {
            hits.retain(|_, (start, _)| now.duration_since(*start) < self.window);
        }
        let entry = hits.entry(key.to_owned()).or_insert((now, 0));
        if now.duration_since(entry.0) >= self.window {
            *entry = (now, 0);
        }
        entry.1 += 1;
        if entry.1 > self.limit {
            let retry = self.window.saturating_sub(now.duration_since(entry.0));
            Err(retry.as_secs().max(1))
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_per_key() {
        let limiter = FixedWindowLimiter::new(2, Duration::from_secs(60));
        assert!(limiter.check("a").is_ok());
        assert!(limiter.check("a").is_ok());
        assert!(limiter.check("a").is_err());
        assert!(limiter.check("b").is_ok());
    }
}
