//! SH2:EE `FireEscapeKey.cpp` parity (`Patches/FireEscapeKey.cpp:23-52`, `sh2pc.exe` `0x00494F00`).
//!
//! In retail `sh2pc.exe` and `SLUS_202.28`, two Wood Side Apartments 3F `Event_List` entries
//! related to the Fire Escape Key behind the hallway bars have `requires_light` (`(cond >> 2) & 1`,
//! selector 12 in `EventListElement` `0x001a9090`) set to `1`:
//!
//! - **Stage 9 (`stg_apart_e3fe.c`) `ev_list[6]`** (`sh2pc.exe` `0x008e0a58 + 0x60`, word 1 `cond`
//!   at `+0x64` = `0x008e0abc`, vanilla `0x20340004`): Pick up Fire Escape Key (`flag 92 = 0x5c`,
//!   `ev_prog[3]` `0x005992d0`).
//! - **Stage 8 (`stg_apart_e3fw.c`) `ev_list[0]`** (`sh2pc.exe` `0x008e1290 = 0x008e0a58 + 0x838`,
//!   word 1 `cond` at `+0x04` = `0x008e1294 = 0x008e0abc + 0x7D8`, vanilla `0x20004004`): Examine
//!   Fire Escape Key behind bars (`flag 67 = 0x43`, `ev_prog[1]` `0x00599b10`, `demo_no = 9`).
//!
//! `PatchFireEscapeKey()` (`FireEscapeKey.cpp:50-51`) writes `0x00` to the low byte of `cond` on
//! both entries, clearing bit 2 (`requires_light`) so the player can examine and pick up the key
//! even when the flashlight is turned off (or not yet acquired).
//!
//! Strictly gated on `enable_sh2ee_world_fixes`: in Vanilla PS2/PC mode (`false`), both entries
//! remain 1:1 unmodified.

use std::borrow::Cow;

use crate::types::EventListEntry;

/// Stage ID (`9` = `stg_apart_e3fe.c`) containing the Fire Escape Key pickup `Event_List` entry
/// (`sh2pc.exe` `0x00494F00` -> `Stage_Data` `0x008e0df0` -> `ev_list` `0x008e0a58`).
pub const FIRE_ESCAPE_KEY_PICKUP_STAGE_ID: u8 = 9;

/// `Event_List` index (`6`, byte offset `0x60`; `cond` at `+0x64` = `0x008e0abc`) for picking up
/// the Fire Escape Key in Stage 9 (`Patches/FireEscapeKey.cpp:43,50`).
pub const FIRE_ESCAPE_KEY_PICKUP_EVENT_INDEX: usize = 6;

/// Stage ID (`8` = `stg_apart_e3fw.c`) containing the behind-bars Fire Escape Key examine
/// `Event_List` entry (`sh2pc.exe` `0x008e14d8` -> `ev_list` `0x008e1290 = 0x008e0a58 + 0x838`).
pub const FIRE_ESCAPE_KEY_EXAMINE_STAGE_ID: u8 = 8;

/// `Event_List` index (`0`, byte offset `0x00`; `cond` at `+0x04` = `0x008e1294 = 0x008e0abc + 0x7D8`)
/// for examining the Fire Escape Key behind the bars in Stage 8 (`Patches/FireEscapeKey.cpp:46,51`).
pub const FIRE_ESCAPE_KEY_EXAMINE_EVENT_INDEX: usize = 0;

/// Bitmask clearing the low byte of `EventListEntry::cond` (`UpdateMemoryAddress(..., "\x00", 1)`
/// in `Patches/FireEscapeKey.cpp:50-51`), clearing `requires_light` (`bit 2 = 0x04`).
pub const FIRE_ESCAPE_KEY_COND_CLEAR_MASK: u32 = !0x0000_00FF;

/// Applies `PatchFireEscapeKey` (`Patches/FireEscapeKey.cpp:50-51`) to a single `EventListEntry`
/// when `enable_sh2ee_world_fixes` is `true`, leaving Vanilla PS2/PC entries 1:1 untouched.
#[inline]
#[must_use]
pub const fn patch_fire_escape_key_event_entry(
    stage_id: u8,
    event_index: usize,
    mut entry: EventListEntry,
    enable_sh2ee_world_fixes: bool,
) -> EventListEntry {
    if enable_sh2ee_world_fixes
        && ((stage_id == FIRE_ESCAPE_KEY_PICKUP_STAGE_ID
            && event_index == FIRE_ESCAPE_KEY_PICKUP_EVENT_INDEX)
            || (stage_id == FIRE_ESCAPE_KEY_EXAMINE_STAGE_ID
                && event_index == FIRE_ESCAPE_KEY_EXAMINE_EVENT_INDEX))
    {
        entry.cond &= FIRE_ESCAPE_KEY_COND_CLEAR_MASK;
    }
    entry
}

/// Returns the effective `Event_List` slice for `stage_id`, applying `PatchFireEscapeKey`
/// (`Patches/FireEscapeKey.cpp:23-52`) on Stages `8` and `9` only when `enable_sh2ee_world_fixes`
/// is `true`. Zero-allocation (`Cow::Borrowed`) for Vanilla mode and all other stages.
#[must_use]
pub fn apply_fire_escape_key_fix<'a>(
    stage_id: u8,
    ev_list: &'a [EventListEntry],
    enable_sh2ee_world_fixes: bool,
) -> Cow<'a, [EventListEntry]> {
    if !enable_sh2ee_world_fixes {
        return Cow::Borrowed(ev_list);
    }
    let target_idx = match stage_id {
        FIRE_ESCAPE_KEY_PICKUP_STAGE_ID => FIRE_ESCAPE_KEY_PICKUP_EVENT_INDEX,
        FIRE_ESCAPE_KEY_EXAMINE_STAGE_ID => FIRE_ESCAPE_KEY_EXAMINE_EVENT_INDEX,
        _ => return Cow::Borrowed(ev_list),
    };
    if target_idx >= ev_list.len() {
        return Cow::Borrowed(ev_list);
    }
    let mut patched = ev_list.to_vec();
    patched[target_idx] =
        patch_fire_escape_key_event_entry(stage_id, target_idx, patched[target_idx], true);
    Cow::Owned(patched)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::stages_act1::tables_apart_e3f::{
        ACT1_APART_E3FE_EVENT_LIST, ACT1_APART_E3FE_EV_POS, ACT1_APART_E3FW_EVENT_LIST,
        ACT1_APART_E3FW_EV_POS,
    };
    use crate::events::triggers::{event_check, EventEvalInput};
    use crate::events::EventFlags;
    use crate::inventory::InventoryManager;

    #[test]
    fn fire_escape_key_patch_preserves_vanilla_and_clears_requires_light_in_sh2ee() {
        // Stage 9 (`stg_apart_e3fe`) index 6: vanilla `cond = 0x20340004` (`requires_light = true`)
        let vanilla_e3fe = apply_fire_escape_key_fix(9, ACT1_APART_E3FE_EVENT_LIST, false);
        assert!(matches!(vanilla_e3fe, Cow::Borrowed(_)));
        assert_eq!(vanilla_e3fe[6].cond, 0x2034_0004);
        assert!(vanilla_e3fe[6].requires_light());

        let sh2ee_e3fe = apply_fire_escape_key_fix(9, ACT1_APART_E3FE_EVENT_LIST, true);
        assert!(matches!(sh2ee_e3fe, Cow::Owned(_)));
        assert_eq!(sh2ee_e3fe[6].cond, 0x2034_0000);
        assert!(!sh2ee_e3fe[6].requires_light());
        // Adjacent entries stay untouched
        assert_eq!(sh2ee_e3fe[5].cond, ACT1_APART_E3FE_EVENT_LIST[5].cond);

        // Stage 8 (`stg_apart_e3fw`) index 0: vanilla `cond = 0x20004004` (`requires_light = true`)
        let vanilla_e3fw = apply_fire_escape_key_fix(8, ACT1_APART_E3FW_EVENT_LIST, false);
        assert!(matches!(vanilla_e3fw, Cow::Borrowed(_)));
        assert_eq!(vanilla_e3fw[0].cond, 0x2000_4004);
        assert!(vanilla_e3fw[0].requires_light());

        let sh2ee_e3fw = apply_fire_escape_key_fix(8, ACT1_APART_E3FW_EVENT_LIST, true);
        assert!(matches!(sh2ee_e3fw, Cow::Owned(_)));
        assert_eq!(sh2ee_e3fw[0].cond, 0x2000_4000);
        assert!(!sh2ee_e3fw[0].requires_light());

        // Unrelated stages stay borrowed even with SH2:EE enabled
        let other = apply_fire_escape_key_fix(7, ACT1_APART_E3FE_EVENT_LIST, true);
        assert!(matches!(other, Cow::Borrowed(_)));
    }

    #[test]
    fn dark_room_flashlight_off_allows_fire_escape_key_only_with_sh2ee_fix() {
        let flags = EventFlags::new();
        let inv = InventoryManager::new();

        // Decode the exact ev_pos point for Stage 9 index 6 (`offset = 0x34`, Point shape 0)
        // and Stage 8 index 0 (`offset = 0x00`, Rectangle/Area shape 4).
        let pickup_entry = ACT1_APART_E3FE_EVENT_LIST[6];
        let pickup_shape = crate::events::triggers::decode_ev_pos_shape(
            ACT1_APART_E3FE_EV_POS,
            pickup_entry.ev_pos_offset(),
            pickup_entry.shape_kind().expect("valid shape"),
        )
        .expect("decode pickup shape");
        let pickup_pos = match pickup_shape {
            crate::events::triggers::EvPosShape::Point { x, y, z } => [x, y, z],
            other => panic!("expected Point shape for Stage 9 ev_list[6], got {other:?}"),
        };

        // Stand 200 mm in front of the key facing it, in a dark room with flashlight OFF
        let input = EventEvalInput {
            player_pos: [pickup_pos[0], pickup_pos[1], pickup_pos[2] - 200.0],
            player_rot_y: 0.0, // +Z
            action_pressed: true,
            is_dark_room: true,
            flashlight_on: false,
            ..EventEvalInput::default()
        };

        // Vanilla: blocked by `requires_light` (`0x20340004`)
        let vanilla_list = apply_fire_escape_key_fix(9, ACT1_APART_E3FE_EVENT_LIST, false);
        assert_eq!(
            event_check(
                &vanilla_list,
                &[],
                ACT1_APART_E3FE_EV_POS,
                &flags,
                &inv,
                &input
            ),
            None
        );

        // SH2:EE: succeeds even with flashlight OFF (`0x20340000`)
        let sh2ee_list = apply_fire_escape_key_fix(9, ACT1_APART_E3FE_EVENT_LIST, true);
        assert_eq!(
            event_check(
                &sh2ee_list,
                &[],
                ACT1_APART_E3FE_EV_POS,
                &flags,
                &inv,
                &input
            ),
            Some(FIRE_ESCAPE_KEY_PICKUP_EVENT_INDEX)
        );

        // Stage 8 behind-bars examine (`ev_list[0]`, offset `0x00`, Polyline shape 4 — hallway bars)
        let exam_entry = ACT1_APART_E3FW_EVENT_LIST[0];
        let exam_shape = crate::events::triggers::decode_ev_pos_shape(
            ACT1_APART_E3FW_EV_POS,
            exam_entry.ev_pos_offset(),
            exam_entry.shape_kind().expect("valid shape"),
        )
        .expect("decode examine shape");
        let (exam_pos, exam_yaw) = match exam_shape {
            crate::events::triggers::EvPosShape::Polyline { y, vertices, len } => {
                assert!(len >= 2);
                let mid_x = (vertices[0][0] + vertices[1][0]) * 0.5;
                let mid_z = (vertices[0][1] + vertices[1][1]) * 0.5;
                ([mid_x - 200.0, y, mid_z], std::f32::consts::FRAC_PI_2)
            }
            other => panic!("expected Polyline shape for Stage 8 ev_list[0], got {other:?}"),
        };
        let exam_input = EventEvalInput {
            player_pos: exam_pos,
            player_rot_y: exam_yaw,
            action_pressed: true,
            is_dark_room: true,
            flashlight_on: false,
            ..EventEvalInput::default()
        };

        // Vanilla: `ev_list[0]` (`0x20004004`) is blocked by `requires_light`, so `event_check`
        // falls through to `ev_list[2]` (`0x30004000`, passive map mark `flag 0x670`).
        let vanilla_w = apply_fire_escape_key_fix(8, ACT1_APART_E3FW_EVENT_LIST, false);
        assert_eq!(
            event_check(
                &vanilla_w,
                &[],
                ACT1_APART_E3FW_EV_POS,
                &flags,
                &inv,
                &exam_input
            ),
            Some(2)
        );

        let sh2ee_w = apply_fire_escape_key_fix(8, ACT1_APART_E3FW_EVENT_LIST, true);
        assert_eq!(
            event_check(
                &sh2ee_w,
                &[],
                ACT1_APART_E3FW_EV_POS,
                &flags,
                &inv,
                &exam_input
            ),
            Some(FIRE_ESCAPE_KEY_EXAMINE_EVENT_INDEX)
        );
    }
}
