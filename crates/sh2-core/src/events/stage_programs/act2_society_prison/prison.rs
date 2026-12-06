//! Toluca Prison North, South & Basement (`Stages 31..=33`) `ev_prog` table and bespoke
//! coroutine handlers (`sh2pc.exe` `0x00583a90..0x00585b30`).

use crate::cutaway::CutawayOverlayEngine;
use crate::events::stages_act2::{
    try_open_prison_trapdoor, TrapdoorUseOutcome, FLAG_PRISON_TRAPDOOR_OPENED,
    ITEM_COMBO_TRAPDOOR_HANDLE, SE_PRISON_TRAPDOOR_OPEN,
};
use crate::inventory::InventoryManager;

use super::super::super::{EventFlags, ProgContext, PROG_KEY_A, PROG_KEY_B};
use super::super::{puzzles_act2, ProgTickOut, StaticItemGetSpec, StaticProgSpec};

/// Binary-verified `sh2pc.exe` `ev_prog` descriptors for Stages `31..=33` (`stg_prison_n`,
/// `stg_prison_s`, `stg_prison_bf`).
pub const PRISON_SPECS: &[StaticProgSpec] = &[
    // Stage 31 (`stg_prison_n` `0x008d3518`): `#1` (`0x00584df0`, `demo 56` `edi_korosu_a.dds`)
    StaticProgSpec {
        stage: 31,
        prog_no: 1,
        va: 0x00584df0,
        demo_no: Some(56),
        ..StaticProgSpec::BASE
    },
    // Stage 31 `#2` (`0x00585180`): EvSubMapGet(0x7b8d68, 8) — Toluca Prison Map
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
    // Stage 31 `#3` (`0x00585190`): EvSubItemGet(0x3c = 60, 9) — Tablet of "Gluttonous Pig"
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
    // Stage 31 `#4` (`0x005851a0`): EvSubItemGet(0x3d = 61, 10) — Tablet of "The Seductress"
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
    // Stage 31 `#5` (`0x005851b0`): EvSubItemGet(0x08 = 8, 11) — Hunting Rifle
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
    // Stage 31 `#6` (`0x005851c0`): EvSubItemGet(0x3f = 63, 12) — Lighter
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
    // Stage 31 `#7` (`0x005851d0`): Floor hatch inspection
    StaticProgSpec {
        stage: 31,
        prog_no: 7,
        va: 0x005851d0,
        msg_id: Some(1),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    // Stage 31 `#8` (`0x005853f0`): EvProgTryOpenFloor (incomplete parts / hint)
    StaticProgSpec {
        stage: 31,
        prog_no: 8,
        va: 0x005853f0,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    // Stage 31 `#9` (`0x00585b30`): EvProgSuccessOpenFloor (Wax Doll + Horseshoe + Lighter -> flag 283)
    StaticProgSpec {
        stage: 31,
        prog_no: 9,
        va: 0x00585b30,
        flags_set: &[283],
        se_ids: &[SE_PRISON_TRAPDOOR_OPEN],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    // Stage 31 `#10` (`0x00585780`, `demo 57` `jump3.dds`): Jump down trapdoor into Prison BF
    StaticProgSpec {
        stage: 31,
        prog_no: 10,
        va: 0x00585780,
        demo_no: Some(57),
        msg_id: Some(3),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    // Stage 32 (`stg_prison_s` `0x008d2738`): `#1` (`0x00584320`): Tablet of "The Oppressor" (`59`) + `flag 288`
    StaticProgSpec {
        stage: 32,
        prog_no: 1,
        va: 0x00584320,
        msg_id: Some(2),
        flags_set: &[288],
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 59,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    // Stage 32 `#2` (`0x00584350`): EvSubItemGet(0x40 = 64, 7) — Wax Doll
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
    // Stage 32 `#3` (`0x00584360`): EvSubItemGet(0x3e = 62, 6) — Horseshoe + map flag `2037`
    StaticProgSpec {
        stage: 32,
        prog_no: 3,
        va: 0x00584360,
        msg_id: Some(6),
        flags_set: &[2037],
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 62,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    // Stage 32 `#4` (`0x005847b0`): EvProgSetScaffoldPlate (3-Tablet Gallows)
    StaticProgSpec {
        stage: 32,
        prog_no: 4,
        va: 0x005847b0,
        msg_id: Some(0),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    // Stage 32 `#5..#7` (`0x005845c0..0x005845e0`): EvSubPictureMessage exhibits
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
    // Stage 33 (`stg_prison_bf` `0x008d1c48`): `#1..#5` (`0x00583a90..0x00583fe0`, demos `58..=61`)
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

/// Bespoke interactive handlers for Stages `31..=33` (`stg_prison_n`, `stg_prison_s`,
/// `stg_prison_bf`).
pub(super) fn tick_bespoke(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stage 31 `#8` (`EvProgTryOpenFloor` `0x005853f0`) & `#9` (`EvProgSuccessOpenFloor` `0x00585b30`):
        // Consumes `item 96` (Wax Doll + Horseshoe + Lighter) if present, sets `flag 283`, and plays `SE 0x4658`.
        (31, 8) | (31, 9) => {
            tick_prison_trapdoor(p, down, flags, inventory, out);
            true
        }
        // Stage 32 `#4`: Toluca Prison Yard 3-Tablet Gallows (`sh2pc.exe` `0x005847b0`).
        (32, 4) => {
            puzzles_act2::tick_prison_gallows(p, down, flags, inventory, overlay, out);
            true
        }
        _ => false,
    }
}

/// Stage 31 `#8`/`#9`: Toluca Prison North floor trapdoor (`EvProgTryOpenFloor` `0x005853f0` &
/// `EvProgSuccessOpenFloor` `0x00585b30`).
fn tick_prison_trapdoor(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    out: &mut ProgTickOut,
) {
    match p.step {
        0 => {
            p.locked = true;
            if p.prog_no == 9 || inventory.has_item(ITEM_COMBO_TRAPDOOR_HANDLE) {
                match try_open_prison_trapdoor(ITEM_COMBO_TRAPDOOR_HANDLE, flags, inventory) {
                    TrapdoorUseOutcome::Opened { se_id, .. } => {
                        out.sound_effects.push(se_id);
                    }
                    _ => {
                        // Direct `prog[9]` trigger (item already consumed by `Event_List` item-use)
                        flags.set(FLAG_PRISON_TRAPDOOR_OPENED, true);
                        out.sound_effects.push(SE_PRISON_TRAPDOOR_OPEN);
                    }
                }
                // `sh2pc.exe` `0x00585b67`: sets map flags in `0x01f7aadc |= 0xc00000` (flags 2038, 2039).
                flags.set(2038, true);
                flags.set(2039, true);
                p.locked = false;
                out.finished = true;
            } else {
                // `EvProgTryOpenFloor` (`0x00585594..0x005855be`): show hint msg (`5`, `6`, or `7`).
                let hint_msg = if flags.get(282) {
                    5
                } else if flags.get(281) {
                    6
                } else {
                    7
                };
                out.active_message_id = Some(hint_msg);
                p.step = 1;
                out.finished = false;
            }
        }
        1 => {
            if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                out.active_message_id = None;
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
