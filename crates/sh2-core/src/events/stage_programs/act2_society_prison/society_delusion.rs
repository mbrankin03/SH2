//! Historical Society & Underground Delusion (`Stages 28..=30`) `ev_prog` table and bespoke
//! coroutine handlers (`sh2pc.exe` `0x00585e70..0x00587a40`).

use std::f32::consts::FRAC_PI_2;

use crate::cutaway::CutawayOverlayEngine;
use crate::events::stages_act2::{
    FLAG_DELUSION3_BUG_DOOR_LOCKED, FLAG_DELUSION3_SPIRAL_KEY_USED, FLAG_FLASHLIGHT_BATTERY_DEAD,
    ITEM_DRY_CELL_BATTERY, ITEM_SPIRAL_WRITING_KEY,
};
use crate::inventory::InventoryManager;

use super::super::super::{EventFlags, ProgContext, PuzzleState, PROG_KEY_A, PROG_KEY_B};
use super::super::{
    puzzles_act2, ProgTickOut, StaticItemGetSpec, StaticItemUseSpec, StaticProgSpec,
};

/// Stage 30 `#2` (`sh2pc.exe` `0x00585f90` / `0x008d4298`): Brick-wall break James teleport pose.
pub const DELUSION3_WALL_BREAK_POSE: ([f32; 3], f32) = ([-50_000.0, 0.0, -29_250.0], 0.0);

/// Stage 30 `#5` (`sh2pc.exe` `0x005869e0` / `0x008d42c8`, yaw `0x3fc90fdb` = `+PI/2`):
/// Spiral-writing key floor grate unlock James teleport pose.
pub const DELUSION3_GRATE_UNLOCK_POSE: ([f32; 3], f32) = ([-59_625.0, 0.0, -10_050.0], FRAC_PI_2);

/// Binary-verified `sh2pc.exe` `ev_prog` descriptors for Stages `28..=30` (`stg_society`,
/// `stg_delusion_2`, `stg_delusion_3`).
pub const SOCIETY_DELUSION_SPECS: &[StaticProgSpec] = &[
    // Stage 28 (`stg_society` `0x008d4950`): Pyramid Head painting ("Misty day, remains of the Judgment")
    StaticProgSpec {
        stage: 28,
        prog_no: 1,
        va: 0x00587a30,
        msg_id: Some(2),
        locks_player: true,
        cutaway_pic: Some("dls_p_sankaku"),
        ..StaticProgSpec::BASE
    },
    // Stage 28 `#2` (`0x00587a40`): EvSubItemGet(0x4d = 77, 7) — Obsidian Goblet (Rebirth)
    StaticProgSpec {
        stage: 28,
        prog_no: 2,
        va: 0x00587a40,
        msg_id: Some(7),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 77,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    // Stage 29 (`stg_delusion_2` `0x008d4648`): `#1` (`0x00587750`, `demo 53` `jump1.dds`)
    StaticProgSpec {
        stage: 29,
        prog_no: 1,
        va: 0x00587750,
        demo_no: Some(53),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    // Stage 30 (`stg_delusion_3` `0x008d4208`): `#1` (`0x00585e70`, `demo 54` `ido.dds`)
    StaticProgSpec {
        stage: 30,
        prog_no: 1,
        va: 0x00585e70,
        demo_no: Some(54),
        ..StaticProgSpec::BASE
    },
    // Stage 30 `#2` (`0x00585f90`): Brick-wall break -> SE `0x497f`, `flag 268`, teleport `0x008d4298`
    StaticProgSpec {
        stage: 30,
        prog_no: 2,
        va: 0x00585f90,
        se_ids: &[0x497f],
        flags_set: &[268],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    // Stage 30 `#3` (`0x00586040`): EvSubItemGet(0x29 = 41, 5) Spiral-writing key + lock door (`269`)
    // & kill flashlight battery (`272`, `0x01f7aa00 |= 0x12000`)
    StaticProgSpec {
        stage: 30,
        prog_no: 3,
        va: 0x00586040,
        msg_id: Some(5),
        flags_set: &[269, 272],
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: ITEM_SPIRAL_WRITING_KEY,
            and_anim: true,
        }),
        enable_flashlight: Some(false),
        ..StaticProgSpec::BASE
    },
    // Stage 30 `#4` (`0x005872a0`): Roach Room 3x3 Keypad (`EvProgCocRoomLock`)
    StaticProgSpec {
        stage: 30,
        prog_no: 4,
        va: 0x005872a0,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    // Stage 30 `#5` (`0x005869e0`): Use Spiral-writing key (`41`) on floor grate -> SE `0x2b39`, `0x2b36`,
    // `flag 271` (`0x01f7aa00 |= 0x8000`), teleport `0x008d42c8`
    StaticProgSpec {
        stage: 30,
        prog_no: 5,
        va: 0x005869e0,
        msg_id: Some(6),
        se_ids: &[0x2b39, 0x2b36],
        flags_set: &[271],
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: ITEM_SPIRAL_WRITING_KEY,
            se_id: 0x2b39,
            lock_player: true,
        }),
        ..StaticProgSpec::BASE
    },
    // Stage 30 `#6` (`0x00586b70`, `demo 55` `jump2.dds`): Jump down into Toluca Prison
    StaticProgSpec {
        stage: 30,
        prog_no: 6,
        va: 0x00586b70,
        demo_no: Some(55),
        msg_id: Some(4),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    // Stage 30 `#7` (`0x00586d70`): Dry Cell Battery (`0x37 = 55`) replacement -> SE `0x4278`,
    // `EvSubItemUse0(55, 7)`, clears `flag 272` (`0x01f7aa00 &= ~0x10000`), restores flashlight
    StaticProgSpec {
        stage: 30,
        prog_no: 7,
        va: 0x00586d70,
        msg_id: Some(7),
        se_ids: &[0x4278],
        flags_clr: &[272],
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: ITEM_DRY_CELL_BATTERY,
            se_id: 0,
            lock_player: true,
        }),
        enable_flashlight: Some(true),
        ..StaticProgSpec::BASE
    },
];

/// Bespoke interactive handlers for Stages `28..=30` (`stg_society`, `stg_delusion_2`,
/// `stg_delusion_3`).
pub(super) fn tick_bespoke(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    puzzle: &mut PuzzleState,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stage 30 `#2` (`0x00585f90`): Brick-wall break -> SE `0x497f`, `flag 268`, teleport `0x008d4298`.
        (30, 2) => {
            out.sound_effects.push(0x497f);
            flags.set(268, true);
            out.player_teleport = Some(DELUSION3_WALL_BREAK_POSE);
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 30 `#3` (`0x00586040`): Spiral-writing key (`41`) pickup + lock door (`269`) &
        // kill flashlight battery (`272`, `0x01f7aa00 |= 0x12000`).
        (30, 3) => {
            tick_delusion3_spiral_key_pickup(p, down, flags, inventory, out);
            true
        }
        // Stage 30 `#4`: Delusion 3 Roach Room 3x3 Keypad (`sh2pc.exe` `0x005872a0` / `0x00586910`).
        (30, 4) => {
            puzzles_act2::tick_roach_keypad(p, down, flags, puzzle, overlay, out);
            true
        }
        // Stage 30 `#5` (`0x005869e0`): Use Spiral-writing key (`41`) on floor grate -> SE `0x2b39`,
        // `0x2b36`, `flag 271`, teleport `0x008d42c8`.
        (30, 5) => {
            tick_delusion3_grate_unlock(p, down, flags, inventory, out);
            true
        }
        // Stage 30 `#7` (`0x00586d70`): Dry Cell Battery (`55`) replacement -> SE `0x4278`,
        // `EvSubItemUse0(55, 7)`, clear `flag 272`, restore flashlight.
        (30, 7) => {
            tick_delusion3_battery_replace(p, down, flags, inventory, out);
            true
        }
        _ => false,
    }
}

fn tick_delusion3_spiral_key_pickup(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    out: &mut ProgTickOut,
) {
    match p.step {
        0 => {
            p.locked = true;
            inventory.item_get_now(ITEM_SPIRAL_WRITING_KEY);
            out.active_message_id = Some(5);
            p.step = 1;
            out.finished = false;
        }
        1 => {
            if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                out.active_message_id = None;
                flags.set(FLAG_DELUSION3_BUG_DOOR_LOCKED, true);
                flags.set(FLAG_FLASHLIGHT_BATTERY_DEAD, true);
                out.enable_flashlight = Some(false);
                p.locked = false;
                out.finished = true;
            } else {
                out.finished = false;
            }
        }
        _ => {
            p.locked = false;
            out.finished = true;
        }
    }
}

fn tick_delusion3_grate_unlock(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    out: &mut ProgTickOut,
) {
    match p.step {
        0 => {
            p.locked = true;
            if inventory.has_item(ITEM_SPIRAL_WRITING_KEY) {
                inventory.item_lose(ITEM_SPIRAL_WRITING_KEY);
            }
            out.sound_effects.push(0x2b39);
            out.active_message_id = Some(6);
            p.step = 1;
            out.finished = false;
        }
        1 => {
            if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                out.active_message_id = None;
                out.sound_effects.push(0x2b36);
                flags.set(FLAG_DELUSION3_SPIRAL_KEY_USED, true);
                out.player_teleport = Some(DELUSION3_GRATE_UNLOCK_POSE);
                p.locked = false;
                out.finished = true;
            } else {
                out.finished = false;
            }
        }
        _ => {
            p.locked = false;
            out.finished = true;
        }
    }
}

fn tick_delusion3_battery_replace(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    out: &mut ProgTickOut,
) {
    match p.step {
        0 => {
            p.locked = true;
            out.sound_effects.push(0x4278);
            if inventory.has_item(ITEM_DRY_CELL_BATTERY) {
                inventory.item_lose(ITEM_DRY_CELL_BATTERY);
            }
            out.active_message_id = Some(7);
            p.step = 1;
            out.finished = false;
        }
        1 => {
            if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                out.active_message_id = None;
                flags.set(FLAG_FLASHLIGHT_BATTERY_DEAD, false);
                out.enable_flashlight = Some(true);
                p.locked = false;
                out.finished = true;
            } else {
                out.finished = false;
            }
        }
        _ => {
            p.locked = false;
            out.finished = true;
        }
    }
}
