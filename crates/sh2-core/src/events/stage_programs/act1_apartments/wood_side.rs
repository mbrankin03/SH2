//! Act 1 Wood Side Apartments (`Stages 6..=9`) `ev_prog` table.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

use super::super::{StaticItemGetSpec, StaticItemUseSpec, StaticProgSpec};

/// Binary-verified `sh2pc.exe` `ev_prog` descriptors for Act 1 Wood Side Apartments (`Stages 6..=9`).
pub const WOOD_SIDE_SPECS: &[StaticProgSpec] = &[
    StaticProgSpec {
        stage: 6,
        prog_no: 1,
        va: 0x0059ca20,
        demo_no: Some(13),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 6,
        prog_no: 2,
        va: 0x0059cc00,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 6,
        prog_no: 3,
        va: 0x0059cd30,
        msg_id: Some(0),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 7,
        prog_no: 1,
        va: 0x00599d90,
        msg_id: Some(7),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 7,
        prog_no: 2,
        va: 0x00599f90,
        msg_id: Some(4),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 7,
        prog_no: 3,
        va: 0x0059bff0,
        msg_id: Some(11),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 7,
        prog_no: 4,
        va: 0x0059a4d0,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 7,
        prog_no: 5,
        va: 0x0059c2e0,
        demo_no: Some(12),
        se_ids: &[0x3e83],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 7,
        prog_no: 6,
        va: 0x0059a4e0,
        demo_no: Some(12),
        msg_id: Some(6),
        flags_set: &[77, 82],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 7,
        prog_no: 7,
        va: 0x0059a840,
        msg_id: Some(24),
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: 30,
            se_id: 19025,
            lock_player: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 7,
        prog_no: 8,
        va: 0x0059a860,
        demo_no: Some(11),
        msg_id: Some(2),
        flags_set: &[540],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 7,
        prog_no: 9,
        va: 0x0059abb0,
        demo_no: Some(11),
        msg_id: Some(3),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 7,
        prog_no: 10,
        va: 0x0059ade0,
        msg_id: Some(15),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 7,
        prog_no: 11,
        va: 0x0059b010,
        demo_no: Some(15),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 7,
        prog_no: 12,
        va: 0x0059b130,
        demo_no: Some(10),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 7,
        prog_no: 13,
        va: 0x0059b1f0,
        msg_id: Some(0),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 7,
        prog_no: 14,
        va: 0x0059b2f0,
        msg_id: Some(20),
        flags_set: &[2457],
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 18,
            and_anim: true,
        }),
        enable_flashlight: Some(true),
        enemy_wake_kind: Some((2, 1)),
        cond_flags_all: &[66, 67],
        cond_flags_set: &[68],
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 7,
        prog_no: 15,
        va: 0x0059b350,
        msg_id: Some(21),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 27,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 7,
        prog_no: 16,
        va: 0x0059b360,
        msg_id: Some(26),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 7,
        prog_no: 17,
        va: 0x0059b560,
        msg_id: Some(26),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 7,
        prog_no: 18,
        va: 0x0059b760,
        msg_id: Some(26),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 7,
        prog_no: 19,
        va: 0x0059b960,
        msg_id: Some(23),
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: 27,
            se_id: 19003,
            lock_player: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 7,
        prog_no: 20,
        va: 0x0059b980,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 8,
        prog_no: 1,
        va: 0x00599b10,
        demo_no: Some(9),
        msg_id: Some(3),
        flags_set: &[1655],
        flags_clr: &[540],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 8,
        prog_no: 2,
        va: 0x00599d60,
        msg_id: Some(0),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 4,
            and_anim: true,
        }),
        // `sh2pc.exe` `0x00599d73..0x00599d80`: if `flag(67)` (`0x1f7a9e8 & 0x08`) is set,
        // calls `FUN_00599a60` setting `flag(68)` (`0x1f7a9e8 |= 0x10`, PH behind bars in `ap50`).
        cond_flags_all: &[67],
        cond_flags_set: &[68],
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 9,
        prog_no: 1,
        va: 0x00599020,
        demo_no: Some(14),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 9,
        prog_no: 2,
        va: 0x005992c0,
        msg_id: Some(1),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 29,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 9,
        prog_no: 3,
        va: 0x005992d0,
        msg_id: Some(2),
        flags_set: &[1656],
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 30,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
];
