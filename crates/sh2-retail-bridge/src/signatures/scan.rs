//! Low-level `.text` signature scanning helpers for [`crate::pe::PeImage`].

use crate::pe::PeImage;
use crate::{BridgeError, Result};

const SEARCH_WINDOW: u32 = 0x2000;

pub(super) fn find_by_hints(
    pe: &PeImage,
    symbol: &'static str,
    hints: &[u32],
    pattern: &[u8],
) -> Result<u32> {
    for &hint in hints {
        if let Some(va) = pe.find_unique_near_va(hint, SEARCH_WINDOW, pattern) {
            return Ok(va);
        }
    }
    Err(BridgeError::SignatureNotFound {
        symbol,
        reason: format!("pattern not uniquely matched near hints {:08X?}", hints),
    })
}

pub(super) fn read_u32_at_delta(
    pe: &PeImage,
    symbol: &'static str,
    base_va: u32,
    delta: i32,
) -> Result<u32> {
    let target_va = base_va.wrapping_add(delta as u32);
    pe.read_u32_va(target_va)
        .ok_or_else(|| BridgeError::SignatureNotFound {
            symbol,
            reason: format!("unmapped target VA 0x{target_va:08X}"),
        })
}

pub(super) fn resolve_ptr(
    pe: &PeImage,
    symbol: &'static str,
    hints: &[u32],
    pattern: &[u8],
    delta: i32,
) -> Result<u32> {
    let va = find_by_hints(pe, symbol, hints, pattern)?;
    read_u32_at_delta(pe, symbol, va, delta)
}

pub(super) fn resolve_ptr_with_prefix(
    pe: &PeImage,
    symbol: &'static str,
    hints: &[u32],
    pattern: &[u8],
    delta: i32,
    prefix: &[u8],
) -> Result<u32> {
    let va = find_by_hints(pe, symbol, hints, pattern)?;
    let check_va = va.wrapping_add(delta as u32);
    let actual =
        pe.read_bytes_va(check_va, prefix.len())
            .ok_or_else(|| BridgeError::SignatureNotFound {
                symbol,
                reason: format!("unmapped prefix VA 0x{check_va:08X}"),
            })?;
    if actual != prefix {
        return Err(BridgeError::SignatureNotFound {
            symbol,
            reason: format!(
                "prefix mismatch at 0x{check_va:08X}: expected {prefix:02X?}, got {actual:02X?}"
            ),
        });
    }
    read_u32_at_delta(pe, symbol, check_va, prefix.len() as i32)
}
