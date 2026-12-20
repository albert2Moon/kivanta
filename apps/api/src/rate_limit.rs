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

/// Per-organisation API limit whose size comes from each organisation's plan
/// (`api_rate_per_minute`). In-process: one count per API instance. The plan's
/// limit is cached for a minute so a request costs no extra query.
pub struct PlanRateLimiter {
    window: Duration,
    hits: Mutex<HashMap<uuid::Uuid, (Instant, u32)>>,
    limits: Mutex<HashMap<uuid::Uuid, (Instant, Option<u32>)>>,
}

impl Default for PlanRateLimiter {
    fn default() -> Self {
        Self {
            window: Duration::from_secs(60),
            hits: Mutex::new(HashMap::new()),
            limits: Mutex::new(HashMap::new()),
        }
    }
}

impl PlanRateLimiter {
    /// The cached per-minute limit, if still fresh.
    pub fn cached_limit(&self, org: uuid::Uuid) -> Option<Option<u32>> {
        let limits = self.limits.lock().unwrap_or_else(|p| p.into_inner());
        limits
            .get(&org)
            .filter(|(at, _)| at.elapsed() < self.window)
            .map(|(_, l)| *l)
    }

    pub fn remember_limit(&self, org: uuid::Uuid, limit: Option<u32>) {
        let mut limits = self.limits.lock().unwrap_or_else(|p| p.into_inner());
        if limits.len() > 50_000 {
            limits.clear();
        }
        limits.insert(org, (Instant::now(), limit));
    }

    /// Counts one request. `Err(retry_after_secs)` when over `limit` (`None`: no limit).
    pub fn check(&self, org: uuid::Uuid, limit: Option<u32>) -> Result<(), u64> {
        let Some(limit) = limit else { return Ok(()) };
        let now = Instant::now();
        let mut hits = self.hits.lock().unwrap_or_else(|p| p.into_inner());
        if hits.len() > 50_000 {
            hits.retain(|_, (start, _)| now.duration_since(*start) < self.window);
        }
        let entry = hits.entry(org).or_insert((now, 0));
        if now.duration_since(entry.0) >= self.window {
            *entry = (now, 0);
        }
        entry.1 += 1;
        if entry.1 > limit.max(1) {
            Err(self
                .window
                .saturating_sub(now.duration_since(entry.0))
                .as_secs()
                .max(1))
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_limiter_counts_per_organisation() {
        let l = PlanRateLimiter::default();
        let (a, b) = (uuid::Uuid::now_v7(), uuid::Uuid::now_v7());
        for _ in 0..3 {
            assert!(l.check(a, Some(3)).is_ok());
        }
        assert!(l.check(a, Some(3)).is_err());
        assert!(
            l.check(b, Some(3)).is_ok(),
            "another organisation has its own count"
        );
        assert!(l.check(a, None).is_ok(), "no limit");
    }

    #[test]
    fn limits_per_key() {
        let limiter = FixedWindowLimiter::new(2, Duration::from_secs(60));
        assert!(limiter.check("a").is_ok());
        assert!(limiter.check("a").is_ok());
        assert!(limiter.check("a").is_err());
        assert!(limiter.check("b").is_ok());
    }
}
