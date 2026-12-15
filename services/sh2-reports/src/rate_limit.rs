//! In-memory sliding-window rate limiter (`SH2-313`).
//!
//! Client IP strings are kept strictly in RAM for 60 seconds and are **never** written to disk
//! or SQLite.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Thread-safe sliding-window rate limiter keyed by arbitrary string (token prefix or IP).
pub struct SlidingWindowLimiter {
    max_per_window: u32,
    window: Duration,
    buckets: Mutex<HashMap<String, VecDeque<Instant>>>,
}

impl SlidingWindowLimiter {
    /// Creates a new limiter allowing up to `max_per_window` requests per `window`.
    #[must_use]
    pub fn new(max_per_window: u32, window: Duration) -> Self {
        Self {
            max_per_window,
            window,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Returns `true` if the request is allowed, or `false` if rate-limited (`429`).
    pub fn allow(&self, key: &str) -> bool {
        let now = Instant::now();
        let cutoff = now.checked_sub(self.window).unwrap_or(now);

        let mut map = self.buckets.lock().expect("rate limiter mutex poisoned");

        // Opportunistically prune stale entries if the map grows large.
        if map.len() > 2048 {
            map.retain(|_, q| q.back().is_some_and(|&ts| ts > cutoff));
        }

        let queue = map.entry(key.to_string()).or_default();
        while queue.front().is_some_and(|&ts| ts <= cutoff) {
            queue.pop_front();
        }
        if queue.len() >= self.max_per_window as usize {
            return false;
        }
        queue.push_back(now);
        true
    }
}
