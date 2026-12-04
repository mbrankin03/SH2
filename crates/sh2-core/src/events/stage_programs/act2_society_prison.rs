//! Act 2 Historical Society, Delusion & Toluca Prison (`Stages 28..=33`) `ev_prog` table & bespoke coroutine handlers.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

use super::{StaticItemGetSpec, StaticProgSpec};

/// Binary-verified `sh2pc.exe` `ev_prog` descriptors for Act 2 Historical Society, Delusion & Toluca Prison (`Stages 28..=33`).
pub const ACT2_SOCIETY_PRISON_SPECS: &[StaticProgSpec] = &[
    StaticProgSpec {
        stage: 28,
        prog_no: 1,
        va: 0x00587a30,
        msg_id: Some(2),
        locks_player: true,
        cutaway_pic: Some("dls_p_sankaku"),
        ..StaticProgSpec::BASE
    },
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
    StaticProgSpec {
        stage: 29,
        prog_no: 1,
        va: 0x00587750,
        demo_no: Some(53),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 30,
        prog_no: 1,
        va: 0x00585e70,
        demo_no: Some(54),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 30,
        prog_no: 2,
        va: 0x00585f90,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 30,
        prog_no: 3,
        va: 0x00586040,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 30,
        prog_no: 4,
        va: 0x005872a0,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 30,
        prog_no: 5,
        va: 0x005869e0,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 30,
        prog_no: 6,
        va: 0x00586b70,
        demo_no: Some(55),
        msg_id: Some(4),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 30,
        prog_no: 7,
        va: 0x00586d70,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 31,
        prog_no: 1,
        va: 0x00584df0,
        demo_no: Some(56),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 31,
        prog_no: 2,
        va: 0x00585180,
        msg_id: Some(8),
        locks_player: true,
        cutaway_pic: Some("map_prisonmap03"),
        is_map_get: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 31,
        prog_no: 3,
        va: 0x00585190,
        msg_id: Some(9),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 60,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 31,
        prog_no: 4,
        va: 0x005851a0,
        msg_id: Some(10),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 61,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 31,
        prog_no: 5,
        va: 0x005851b0,
        msg_id: Some(11),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 8,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 31,
        prog_no: 6,
        va: 0x005851c0,
        msg_id: Some(12),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 63,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 31,
        prog_no: 7,
        va: 0x005851d0,
        msg_id: Some(1),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 31,
        prog_no: 8,
        va: 0x005853f0,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 31,
        prog_no: 9,
        va: 0x00585b30,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 31,
        prog_no: 10,
        va: 0x00585780,
        demo_no: Some(57),
        msg_id: Some(3),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 32,
        prog_no: 1,
        va: 0x00584320,
        msg_id: Some(2),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 59,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 32,
        prog_no: 2,
        va: 0x00584350,
        msg_id: Some(7),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 64,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 32,
        prog_no: 3,
        va: 0x00584360,
        msg_id: Some(6),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 62,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 32,
        prog_no: 4,
        va: 0x005847b0,
        msg_id: Some(0),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 32,
        prog_no: 5,
        va: 0x005845c0,
        msg_id: Some(11),
        locks_player: true,
        cutaway_pic: Some("dls_p_flingwoman"),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 32,
        prog_no: 6,
        va: 0x005845d0,
        msg_id: Some(10),
        locks_player: true,
        cutaway_pic: Some("dls_p_436"),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 32,
        prog_no: 7,
        va: 0x005845e0,
        msg_id: Some(9),
        locks_player: true,
        cutaway_pic: Some("dls_p_fireman"),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 33,
        prog_no: 1,
        va: 0x00583a90,
        demo_no: Some(58),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 33,
        prog_no: 2,
        va: 0x00583be0,
        demo_no: Some(59),
        msg_id: Some(1),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 33,
        prog_no: 3,
        va: 0x00583de0,
        demo_no: Some(60),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 33,
        prog_no: 4,
        va: 0x00583f30,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 33,
        prog_no: 5,
        va: 0x00583fe0,
        demo_no: Some(61),
        msg_id: Some(2),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
];

use crate::cutaway::CutawayOverlayEngine;
use crate::inventory::InventoryManager;

use super::super::{EventFlags, ProgContext, PuzzleState};
use super::{puzzles_act2, ProgTickOut};

/// Bespoke interactive handlers for Act 2 Society, Delusion & Toluca Prison (`Stages 28..=33`).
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
        // Stage 30 #4: Delusion 3 Roach Room 3x3 Keypad (`sh2pc.exe` `0x005872a0` / `0x00586910`)
        (30, 4) => {
            puzzles_act2::tick_roach_keypad(p, down, flags, puzzle, out);
            true
        }
        // Stage 32 #4: Toluca Prison Yard 3-Tablet Gallows (`sh2pc.exe` `0x005847b0`)
        (32, 4) => {
            puzzles_act2::tick_prison_gallows(p, down, flags, inventory, overlay, out);
            true
        }
        _ => false,
    }
}
