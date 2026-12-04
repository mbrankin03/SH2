//! Historical Society & Underground Delusion (`Stages 28..=30`) `ev_prog` table and bespoke
//! coroutine handlers (`sh2pc.exe` `0x00585e70..0x00587a40`).

use crate::events::stages_act2::{
    apply_delusion3_spiral_key_trap, apply_dry_cell_battery, ITEM_DRY_CELL_BATTERY,
    ITEM_SPIRAL_WRITING_KEY,
};
use crate::inventory::InventoryManager;

use super::super::super::{EventFlags, ProgContext, PuzzleState};
use super::super::{puzzles_act2, ProgTickOut, StaticItemGetSpec, StaticProgSpec};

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
    // Stage 30 `#2` (`0x00585f90`): Well / Spiral-writing key trap (`item 41`)
    StaticProgSpec {
        stage: 30,
        prog_no: 2,
        va: 0x00585f90,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    // Stage 30 `#3` (`0x00586040`): Dead flashlight battery / Dry Cell Battery (`item 55`)
    StaticProgSpec {
        stage: 30,
        prog_no: 3,
        va: 0x00586040,
        locks_player: true,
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
    // Stage 30 `#5` (`0x005869e0`): Brick wall / hole inspection
    StaticProgSpec {
        stage: 30,
        prog_no: 5,
        va: 0x005869e0,
        locks_player: true,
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
    // Stage 30 `#7` (`0x00586d70`): Underground well brick-wall break
    StaticProgSpec {
        stage: 30,
        prog_no: 7,
        va: 0x00586d70,
        locks_player: true,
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
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stage 30 `#2`: Spiral-writing key (`item 41`) trap (`sh2pc.exe` `0x00585f90` / `0x005872a0`).
        (30, 2) if inventory.has_item(ITEM_SPIRAL_WRITING_KEY) => {
            if apply_delusion3_spiral_key_trap(flags, inventory) {
                out.enable_flashlight = Some(false);
            }
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 30 `#3`: Dry Cell Battery (`item 55`) replacement (`sh2pc.exe` `0x00586040` / `0x00587320`).
        (30, 3) if inventory.has_item(ITEM_DRY_CELL_BATTERY) => {
            if apply_dry_cell_battery(flags, inventory) {
                out.enable_flashlight = Some(true);
            }
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 30 `#4`: Delusion 3 Roach Room 3x3 Keypad (`sh2pc.exe` `0x005872a0` / `0x00586910`).
        (30, 4) => {
            puzzles_act2::tick_roach_keypad(p, down, flags, puzzle, out);
            true
        }
        _ => false,
    }
}
