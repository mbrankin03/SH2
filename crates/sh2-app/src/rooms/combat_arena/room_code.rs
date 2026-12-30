//! Fixed-capacity stack-allocated ASCII/UTF-8 room code buffer for zero-allocation 60 Hz
//! render, shadow-volume, lighting, and atmosphere hot paths (`SH2-506`).

use std::fmt::{self, Write as _};
use std::ops::Deref;

/// Maximum byte length stored inline in [`StackRoomCode`].
///
/// Covers all retail SH2 stage/room codes (e.g. `"ob01"`, `"cb54"`, `"ps193"`, `"ap101"`) and
/// test-room identifiers with generous headroom while remaining stack-resident (`Copy`).
pub(crate) const STACK_ROOM_CODE_CAPACITY: usize = 32;

/// Stack-allocated string buffer for active room/stage codes (`SH2-506`).
///
/// Replaces per-frame `format!("{prefix}{block_no:02}")`, `.to_ascii_lowercase()`, and
/// `.to_string()` heap allocations in lighting, atmosphere, and `.kg2` shadow-volume paths.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct StackRoomCode {
    buf: [u8; STACK_ROOM_CODE_CAPACITY],
    len: u8,
}

impl Default for StackRoomCode {
    fn default() -> Self {
        Self::new()
    }
}

impl StackRoomCode {
    /// Creates an empty [`StackRoomCode`].
    #[must_use]
    pub(crate) const fn new() -> Self {
        Self {
            buf: [0; STACK_ROOM_CODE_CAPACITY],
            len: 0,
        }
    }

    /// Copies `s` onto the stack without heap allocation, truncating at a valid UTF-8
    /// character boundary if `s.len() > STACK_ROOM_CODE_CAPACITY`.
    #[must_use]
    pub(crate) fn from_str_lossy(s: &str) -> Self {
        let mut out = Self::new();
        let copy_len = clamp_utf8_boundary(s, STACK_ROOM_CODE_CAPACITY);
        out.buf[..copy_len].copy_from_slice(&s.as_bytes()[..copy_len]);
        out.len = copy_len as u8;
        out
    }

    /// Copies `s` onto the stack in ASCII lowercase without heap allocation, truncating at a
    /// valid UTF-8 character boundary if `s.len() > STACK_ROOM_CODE_CAPACITY`.
    #[must_use]
    pub(crate) fn from_str_ascii_lowercase(s: &str) -> Self {
        let mut out = Self::new();
        let copy_len = clamp_utf8_boundary(s, STACK_ROOM_CODE_CAPACITY);
        for (dst, &src) in out.buf[..copy_len]
            .iter_mut()
            .zip(&s.as_bytes()[..copy_len])
        {
            *dst = src.to_ascii_lowercase();
        }
        out.len = copy_len as u8;
        out
    }

    /// Formats an outdoor tile code as `"{prefix}{block_no:02}"` directly on the stack with
    /// zero heap allocation (e.g. `("ca", 1) -> "ca01"`, `("cb", 54) -> "cb54"`).
    #[must_use]
    pub(crate) fn from_outdoor_block(prefix: &str, block_no: u16) -> Self {
        let mut out = Self::new();
        let _ = write!(&mut out, "{prefix}{block_no:02}");
        out
    }

    /// Returns the stored room code as a `&str`.
    #[inline]
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        // Every constructor and `fmt::Write` guarantees valid UTF-8 within `..self.len`.
        std::str::from_utf8(&self.buf[..usize::from(self.len)]).unwrap_or("")
    }
}

impl fmt::Write for StackRoomCode {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let cur = usize::from(self.len);
        let remaining = STACK_ROOM_CODE_CAPACITY.saturating_sub(cur);
        let copy_len = clamp_utf8_boundary(s, remaining);
        self.buf[cur..cur + copy_len].copy_from_slice(&s.as_bytes()[..copy_len]);
        self.len = (cur + copy_len) as u8;
        Ok(())
    }
}

impl Deref for StackRoomCode {
    type Target = str;

    #[inline]
    fn deref(&self) -> &Self::Target {
        self.as_str()
    }
}

impl AsRef<str> for StackRoomCode {
    #[inline]
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for StackRoomCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for StackRoomCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

impl PartialEq<str> for StackRoomCode {
    #[inline]
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl PartialEq<&str> for StackRoomCode {
    #[inline]
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

#[inline]
fn clamp_utf8_boundary(s: &str, max_bytes: usize) -> usize {
    if s.len() <= max_bytes {
        return s.len();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    end
}

#[cfg(test)]
mod tests {
    use super::{StackRoomCode, STACK_ROOM_CODE_CAPACITY};

    #[test]
    fn sh2_506_outdoor_block_formats_prefix_and_two_digit_zero_padded_index() {
        assert_eq!(StackRoomCode::from_outdoor_block("ob", 0), "ob00");
        assert_eq!(StackRoomCode::from_outdoor_block("ca", 1), "ca01");
        assert_eq!(StackRoomCode::from_outdoor_block("cb", 9), "cb09");
        assert_eq!(StackRoomCode::from_outdoor_block("cb", 54), "cb54");
        assert_eq!(StackRoomCode::from_outdoor_block("ps", 193), "ps193");
    }

    #[test]
    fn sh2_506_indoor_ascii_lowercase_matches_std_without_heap_alloc() {
        assert_eq!(StackRoomCode::from_str_ascii_lowercase("AP06"), "ap06");
        assert_eq!(StackRoomCode::from_str_ascii_lowercase("Rr01"), "rr01");
        assert_eq!(StackRoomCode::from_str_ascii_lowercase("er01"), "er01");
        assert_eq!(StackRoomCode::from_str_ascii_lowercase(""), "");
    }

    #[test]
    fn sh2_506_from_str_lossy_preserves_case_and_truncates_utf8_safely() {
        let code = StackRoomCode::from_str_lossy("AP84");
        assert_eq!(&*code, "AP84");
        assert_eq!(code.as_ref(), "AP84");

        // Truncation at capacity must stay on a valid UTF-8 boundary.
        let long_ascii = "a".repeat(STACK_ROOM_CODE_CAPACITY + 10);
        let truncated = StackRoomCode::from_str_lossy(&long_ascii);
        assert_eq!(truncated.len(), STACK_ROOM_CODE_CAPACITY);
        assert_eq!(truncated.as_str(), &"a".repeat(STACK_ROOM_CODE_CAPACITY));

        // 31 ASCII bytes + 2-byte UTF-8 char ('é') -> must truncate to 31 bytes without panicking.
        let mut boundary_str = "x".repeat(STACK_ROOM_CODE_CAPACITY - 1);
        boundary_str.push('é');
        let boundary_code = StackRoomCode::from_str_lossy(&boundary_str);
        assert_eq!(boundary_code.len(), STACK_ROOM_CODE_CAPACITY - 1);
    }
}
