//! Thread-safe in-memory log ring buffer for bug and crash reports (`SH2-43`).
//!
//! Captures the most recent engine log lines (audio triggers, warnings, missing assets, stage
//! transitions) in bounded memory so both interactive playtest reports and unhandled panic
//! dumps automatically include recent diagnostic context.

use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

/// Default capacity of the global in-memory log ring buffer (200 lines; exceeds the 100-line
/// minimum specified in `SH2-43`).
pub const LOG_RING_BUFFER_CAPACITY: usize = 200;

/// Maximum UTF-8 byte length kept for a single log line before truncation.
const MAX_LOG_LINE_BYTES: usize = 1024;

/// Bounded FIFO ring buffer of recent log lines.
#[derive(Debug, Clone)]
pub struct LogRingBuffer {
    capacity: usize,
    lines: VecDeque<String>,
}

impl LogRingBuffer {
    /// Creates an empty ring buffer holding at most `capacity` lines (clamped to at least 1).
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            capacity: cap,
            lines: VecDeque::with_capacity(cap),
        }
    }

    /// Appends a single log line, evicting the oldest line when full.
    pub fn push(&mut self, line: impl Into<String>) {
        let mut text = line.into();
        if text.len() > MAX_LOG_LINE_BYTES {
            let mut end = MAX_LOG_LINE_BYTES;
            while end > 0 && !text.is_char_boundary(end) {
                end -= 1;
            }
            text.truncate(end);
            text.push_str("...");
        }
        if self.lines.len() >= self.capacity {
            self.lines.pop_front();
        }
        self.lines.push_back(text);
    }

    /// Returns up to `max_lines` of the most recent log entries in chronological order.
    #[must_use]
    pub fn recent(&self, max_lines: usize) -> Vec<String> {
        if max_lines == 0 || self.lines.is_empty() {
            return Vec::new();
        }
        let skip = self.lines.len().saturating_sub(max_lines);
        self.lines.iter().skip(skip).cloned().collect()
    }

    /// Number of lines currently stored in the ring buffer.
    #[must_use]
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// Returns `true` if no lines have been recorded yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Removes all stored log lines.
    pub fn clear(&mut self) {
        self.lines.clear();
    }
}

impl Default for LogRingBuffer {
    fn default() -> Self {
        Self::new(LOG_RING_BUFFER_CAPACITY)
    }
}

static GLOBAL_LOG_RING: OnceLock<Mutex<LogRingBuffer>> = OnceLock::new();

fn global_ring() -> &'static Mutex<LogRingBuffer> {
    GLOBAL_LOG_RING.get_or_init(|| Mutex::new(LogRingBuffer::default()))
}

/// Records a formatted log line into the process-wide diagnostic ring buffer.
///
/// Safe to call from any thread; gracefully recovers if the mutex was poisoned by a panic.
pub fn record_log_line(line: impl Into<String>) {
    let mut guard = match global_ring().lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.push(line);
}

/// Snapshots up to `max_lines` of the most recent log lines from the process-wide ring buffer.
#[must_use]
pub fn recent_log_lines(max_lines: usize) -> Vec<String> {
    let guard = match global_ring().lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.recent(max_lines)
}

/// Non-blocking variant of [`recent_log_lines`] for use inside `std::panic::set_hook`.
///
/// Uses `try_lock()` so panicking while the same thread already holds the ring-buffer mutex
/// returns an empty vector instead of self-deadlocking.
#[must_use]
pub fn try_recent_log_lines(max_lines: usize) -> Vec<String> {
    match global_ring().try_lock() {
        Ok(guard) => guard.recent(max_lines),
        Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner().recent(max_lines),
        Err(std::sync::TryLockError::WouldBlock) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_buffer_evicts_oldest_when_over_capacity() {
        let mut ring = LogRingBuffer::new(3);
        assert!(ring.is_empty());
        ring.push("line-1");
        ring.push("line-2");
        ring.push("line-3");
        ring.push("line-4");

        assert_eq!(ring.len(), 3);
        assert_eq!(ring.recent(10), vec!["line-2", "line-3", "line-4"]);
        assert_eq!(ring.recent(2), vec!["line-3", "line-4"]);
        assert!(ring.recent(0).is_empty());
    }

    #[test]
    fn ring_buffer_truncates_oversized_utf8_lines_safely() {
        let mut ring = LogRingBuffer::new(2);
        let huge = "é".repeat(800); // 1600 bytes, multi-byte UTF-8
        ring.push(huge);
        let lines = ring.recent(1);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].ends_with("..."));
        assert!(lines[0].len() <= MAX_LOG_LINE_BYTES + 3);
    }
}
