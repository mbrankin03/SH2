//! Born from a Wish Sub-Scenario (`Stages 53..=58`) `ev_prog` table & bespoke coroutine handlers.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

use super::super::{StaticItemGetSpec, StaticItemUseSpec, StaticProgSpec};

/// Binary-verified `sh2pc.exe` `ev_prog` descriptors for Born from a Wish Sub-Scenario (`Stages 53..=58`).
pub const BFW_SPECS: &[StaticProgSpec] = &[
    StaticProgSpec {
        stage: 53,
        prog_no: 1,
        va: 0x00573ef0,
        demo_no: Some(99),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 53,
        prog_no: 2,
        va: 0x005743c0,
        msg_id: Some(12),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 17,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 54,
        prog_no: 1,
        va: 0x00573890,
        demo_no: Some(105),
        ending_bit: Some(0x40),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 55,
        prog_no: 1,
        va: 0x00571ae0,
        msg_id: Some(72),
        locks_player: true,
        cutaway_pic: Some("add_mapboldwin"),
        is_map_get: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 55,
        prog_no: 2,
        va: 0x00571af0,
        msg_id: Some(74),
        flags_set: &[674],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 55,
        prog_no: 3,
        va: 0x00571cd0,
        msg_id: Some(75),
        flags_set: &[675],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 55,
        prog_no: 4,
        va: 0x00571d60,
        msg_id: Some(81),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 80,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 55,
        prog_no: 5,
        va: 0x00571d70,
        msg_id: Some(82),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 81,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 55,
        prog_no: 6,
        va: 0x00572d40,
        msg_id: Some(91),
        se_ids: &[0x4291],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 55,
        prog_no: 7,
        va: 0x00572420,
        msg_id: Some(80),
        se_ids: &[0x428f],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 55,
        prog_no: 8,
        va: 0x00572630,
        demo_no: Some(102),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 55,
        prog_no: 9,
        va: 0x00572750,
        demo_no: Some(103),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 55,
        prog_no: 10,
        va: 0x00572830,
        demo_no: Some(104),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 56,
        prog_no: 1,
        va: 0x00570f50,
        demo_no: Some(100),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 56,
        prog_no: 2,
        va: 0x00571050,
        demo_no: Some(101),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 56,
        prog_no: 3,
        va: 0x00571120,
        msg_id: Some(32),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 79,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 56,
        prog_no: 4,
        va: 0x00571130,
        msg_id: Some(33),
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: 82,
            se_id: 19003,
            lock_player: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 56,
        prog_no: 5,
        va: 0x00571150,
        msg_id: Some(34),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 83,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 56,
        prog_no: 6,
        va: 0x00571160,
        se_ids: &[0x4293],
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 56,
        prog_no: 7,
        va: 0x005711a0,
        msg_id: Some(36),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 56,
        prog_no: 8,
        va: 0x00571410,
        msg_id: Some(38),
        se_ids: &[0x428f],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 56,
        prog_no: 9,
        va: 0x00571620,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 56,
        prog_no: 10,
        va: 0x00571640,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 56,
        prog_no: 11,
        va: 0x00571690,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 56,
        prog_no: 12,
        va: 0x005716b0,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 56,
        prog_no: 13,
        va: 0x005716d0,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 57,
        prog_no: 1,
        va: 0x00570da0,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 58,
        prog_no: 1,
        va: 0x00570c70,
        msg_id: Some(4),
        locks_player: true,
        cutaway_pic: Some("map_apartmapw"),
        is_map_get: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 58,
        prog_no: 2,
        va: 0x00570c80,
        msg_id: Some(3),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 58,
        prog_no: 3,
        va: 0x00570d20,
        msg_id: Some(5),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 85,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
];
