//! Exact 1:1 `clPermitColumnExpansion` (`SLUS_202.28` `0x0013a750`, `Collision/cl_main.c:3668-3675`
//! & `sh2pc.exe` `FUN_00525160` (`0x00525160`), `sh2pc_00520000.c:2959-2966`) per-room collision column expansion gate.
//!
//! Called from `PlayerUpdateStatus` (`SLUS_202.28` `0x0021c050`, `Chacter/m3_play_common.c:127-139`):
//! when `clPermitColumnExpansion()` returns `0` for the current `RoomNameJms()` room index,
//! `DAT_003c7f44` is set to `2`, forcing `PlayerSetColumn_SetTarget` (`0x00107d40` / `sh2pc.exe`
//! `0x0052f110`) to override weapon attack/aim radii back to the base locomotion column radius
//! (`override_to_base = true`) so narrow rooms and hallways do not snag James's expanded weapon column.

/// Exact 213-byte retail PC `clPermColExpFlg` lookup table dumped verbatim from `sh2pc.exe`
/// (`0x008ba0f0`, file offset `0x4ba0f0`, read by `FUN_00525160` at `sh2pc_00520000.c:2965`).
///
/// Indexed by `RoomNameJms()` (`0..213`): `1` permits weapon column expansion, `0` clamps to base radius.
///
/// ### Prototype (`SLUS_202.28`) vs. Retail PC (`sh2pc.exe`) Drift
/// Compared to `SLUS_202.28` `clPermColExpFlg` (`0x002a9880`, 210 bytes):
/// - Retail PC disables expansion (`1 -> 0`) in rooms `102`, `105`, `187`.
/// - Retail PC enables expansion (`0 -> 1`) in rooms `192`, `194`, `196`, `197`, `199..=209`,
///   and appends 3 Born From a Wish rooms (`210..=212`, all `1`).
pub const CL_PERM_COL_EXP_FLG_PC: [u8; 213] = [
    1, 0, 1, 1, 1, 0, 1, 0, 1, 1, 0, 0, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    1, 1, 0, 0, 1, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 1, 0, 1, 1, 1, 1, 1, 0, 0, 1, 0, 1, 1, 1, 0, 0,
    0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 1, 1, 1, 1, 1, 0, 1, 0, 0, 1, 1, 1, 1, 0, 0, 1, 0, 0,
    1, 0, 1, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 1, 1, 1, 0, 1, 0, 1, 0, 1, 0, 0, 0, 1, 0, 0, 1, 1, 1, 0, 0, 0, 1,
    1, 1, 0, 1, 0, 0, 0, 1, 1, 0, 1, 0, 1, 1, 0, 0, 1, 1, 1, 1, 1, 1, 0, 0, 1, 1, 1, 0, 0, 0, 0, 0,
    1, 0, 1, 0, 1, 1, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
];

/// Exact 210-byte PS2 Jul 13, 2001 prototype `clPermColExpFlg` lookup table dumped verbatim from
/// `SLUS_202.28` (`0x002a9880`, file offset `0x1a9f80`, read by `clPermitColumnExpansion` `0x0013a750`).
pub const CL_PERM_COL_EXP_FLG_PS2_PROTO: [u8; 210] = [
    1, 0, 1, 1, 1, 0, 1, 0, 1, 1, 0, 0, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    1, 1, 0, 0, 1, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 1, 0, 1, 1, 1, 1, 1, 0, 0, 1, 0, 1, 1, 1, 0, 0,
    0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 1, 1, 1, 1, 1, 0, 1, 0, 0, 1, 1, 1, 1, 0, 0, 1, 0, 0,
    1, 0, 1, 1, 0, 1, 1, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 1, 1, 1, 0, 1, 0, 1, 0, 1, 0, 0, 0, 1, 0, 0, 1, 1, 1, 0, 0, 0, 1,
    1, 1, 0, 1, 0, 0, 0, 1, 1, 0, 1, 0, 1, 1, 0, 0, 1, 1, 1, 1, 1, 1, 0, 0, 1, 1, 1, 1, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

/// Exact 1:1 `clPermitColumnExpansion` (`sh2pc.exe` `FUN_00525160` `0x00525160` / `SLUS_202.28` `0x0013a750`):
/// returns `true` if `room_id` (`RoomNameJms()`) permits weapon collision column expansion.
///
/// Out-of-range room IDs (`>= 213`) conservatively return `false` (no expansion).
#[inline]
#[must_use]
pub const fn cl_permit_column_expansion(room_id: usize) -> bool {
    if room_id < CL_PERM_COL_EXP_FLG_PC.len() {
        CL_PERM_COL_EXP_FLG_PC[room_id] != 0
    } else {
        false
    }
}

/// PS2 prototype variant of `clPermitColumnExpansion` (`SLUS_202.28` `0x0013a750` / `0x002a9880`).
#[inline]
#[must_use]
pub const fn cl_permit_column_expansion_ps2_proto(room_id: usize) -> bool {
    if room_id < CL_PERM_COL_EXP_FLG_PS2_PROTO.len() {
        CL_PERM_COL_EXP_FLG_PS2_PROTO[room_id] != 0
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cl_permit_column_expansion_matches_binary_tables() {
        // Room 0 (Observation Deck / outdoor) permits expansion; Room 1 (Restroom er01) denies it.
        assert!(cl_permit_column_expansion(0));
        assert!(!cl_permit_column_expansion(1));
        assert!(cl_permit_column_expansion(2));

        // Documented SLUS_202.28 -> sh2pc.exe drift points:
        assert!(cl_permit_column_expansion_ps2_proto(102));
        assert!(!cl_permit_column_expansion(102));
        assert!(cl_permit_column_expansion_ps2_proto(187));
        assert!(!cl_permit_column_expansion(187));
        assert!(!cl_permit_column_expansion_ps2_proto(192));
        assert!(cl_permit_column_expansion(192));

        // Born From a Wish extra entries (210..=212) and out-of-bounds safety:
        assert!(cl_permit_column_expansion(210));
        assert!(cl_permit_column_expansion(212));
        assert!(!cl_permit_column_expansion(213));
    }

    #[test]
    fn step_for_room_clamps_er01_and_expands_ob01() {
        use super::super::{PlayerColumnAction, PlayerColumnState, JAMES_MOVE_RADIUS};
        use glam::Vec3;

        let pos = Vec3::ZERO;
        let action = PlayerColumnAction::Aim { weapon_id: 3 }; // Chainsaw: 0.65 * 500 = 325.0 mm

        // Room 0 (`ob01` / outdoor) permits expansion: radius grows above base 175.0 mm.
        let mut st_ob01 = PlayerColumnState::new(pos, false);
        for _ in 0..40 {
            st_ob01.step_for_room(pos, 0.0, action, 0, false);
        }
        assert!((st_ob01.move_col.radius - 325.0).abs() < 1e-4);

        // Room 1 (`er01` restroom) denies expansion (`clPermColExpFlg[1] == 0`): stays at base 175.0 mm.
        let mut st_er01 = PlayerColumnState::new(pos, false);
        for _ in 0..40 {
            st_er01.step_for_room(pos, 0.0, action, 1, false);
        }
        assert!((st_er01.move_col.radius - JAMES_MOVE_RADIUS).abs() < 1e-4);
    }
}
