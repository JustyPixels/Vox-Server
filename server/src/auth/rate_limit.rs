use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
    time::{Duration, Instant},
};

const AUTO_PRUNE_THRESHOLD: usize = 2048;
const DEFAULT_STALE_BUCKET_SECS: u64 = 3600;

#[derive(Debug)]
struct Bucket {
    hits: VecDeque<Instant>,
    last_seen: Instant,
}

#[derive(Debug, Default)]
pub struct RateLimiter {
    buckets: Mutex<HashMap<String, Bucket>>,
}

impl RateLimiter {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Checks whether `key` has exceeded `max_requests` within `window_secs`.
    /// Returns `Ok(remaining)` if allowed, or `Err(retry_after_secs)` if limited.
    pub fn check(&self, key: &str, max_requests: usize, window_secs: u64) -> Result<usize, u64> {
        let now = Instant::now();
        let window = Duration::from_secs(window_secs);
        let mut map = match self.buckets.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };

        if map.len() > AUTO_PRUNE_THRESHOLD {
            let max_age = Duration::from_secs(DEFAULT_STALE_BUCKET_SECS);
            map.retain(|_, b| now.duration_since(b.last_seen) < max_age);
        }

        let bucket = map.entry(key.to_string()).or_insert_with(|| Bucket {
            hits: VecDeque::new(),
            last_seen: now,
        });
        bucket.last_seen = now;
        while let Some(&front) = bucket.hits.front() {
            if now.duration_since(front) >= window {
                bucket.hits.pop_front();
            } else {
                break;
            }
        }

        if bucket.hits.len() >= max_requests {
            let oldest = bucket.hits.front().copied().unwrap_or(now);
            let elapsed = now.duration_since(oldest);
            let retry_after = window.saturating_sub(elapsed).as_secs().max(1);
            return Err(retry_after);
        }

        bucket.hits.push_back(now);
        Ok(max_requests.saturating_sub(bucket.hits.len()))
    }

    /// Removes buckets whose latest hit is older than `max_age_secs`, returning the removed count.
    pub fn prune_expired(&self, max_age_secs: u64) -> usize {
        let now = Instant::now();
        let max_age = Duration::from_secs(max_age_secs);
        let mut map = match self.buckets.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let before = map.len();
        map.retain(|_, b| now.duration_since(b.last_seen) < max_age);
        before.saturating_sub(map.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_sliding_window_limit() {
        let limiter = RateLimiter::new();
        assert_eq!(limiter.check("login:127.0.0.1", 2, 60), Ok(1));
        assert_eq!(limiter.check("login:127.0.0.1", 2, 60), Ok(0));
        assert!(matches!(limiter.check("login:127.0.0.1", 2, 60), Err(s) if s >= 1));
    }

    #[test]
    fn prunes_expired_buckets_without_affecting_active_keys() {
        let limiter = RateLimiter::new();
        assert_eq!(limiter.check("active:key", 5, 60), Ok(4));
        assert_eq!(limiter.prune_expired(3600), 0);
        assert_eq!(limiter.prune_expired(0), 1);
    }
}
