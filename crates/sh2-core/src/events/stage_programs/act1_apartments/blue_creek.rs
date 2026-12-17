//! Act 1 Blue Creek Apartments (`Stages 10..=13`) `ev_prog` table.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

use super::super::{StaticItemGetSpec, StaticItemUseSpec, StaticProgSpec};

/// Binary-verified `sh2pc.exe` `ev_prog` descriptors for Act 1 Blue Creek Apartments (`Stages 10..=13`).
pub const BLUE_CREEK_SPECS: &[StaticProgSpec] = &[
    StaticProgSpec {
        stage: 10,
        prog_no: 1,
        va: 0x005986a0,
        msg_id: Some(3),
        flags_set: &[609],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 10,
        prog_no: 2,
        va: 0x00598a60,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 10,
        prog_no: 3,
        va: 0x00597fb0,
        demo_no: Some(18),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 10,
        prog_no: 4,
        va: 0x005982d0,
        msg_id: Some(8),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 52,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 10,
        prog_no: 5,
        va: 0x005982e0,
        msg_id: Some(10),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 76,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 10,
        prog_no: 6,
        va: 0x005982f0,
        msg_id: Some(9),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 31,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 10,
        prog_no: 7,
        va: 0x00598300,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 11,
        prog_no: 1,
        va: 0x00596a40,
        msg_id: Some(0),
        se_ids: &[0x4a3c],
        flags_set: &[1698],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 11,
        prog_no: 2,
        va: 0x00596bb0,
        msg_id: Some(9),
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: 31,
            se_id: 19025,
            lock_player: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 11,
        prog_no: 3,
        va: 0x00596bd0,
        msg_id: Some(8),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 32,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 11,
        prog_no: 4,
        va: 0x00596be0,
        msg_id: Some(10),
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: 32,
            se_id: 19025,
            lock_player: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 11,
        prog_no: 5,
        va: 0x00597540,
        demo_no: Some(17),
        msg_id: Some(2),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 11,
        prog_no: 6,
        va: 0x005977d0,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 11,
        prog_no: 7,
        va: 0x00597930,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 12,
        prog_no: 1,
        va: 0x00596000,
        msg_id: Some(4),
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: 29,
            se_id: 19025,
            lock_player: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 12,
        prog_no: 2,
        va: 0x00596020,
        msg_id: Some(2),
        locks_player: true,
        cutaway_pic: Some("map_apartmape1f"),
        is_map_get: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 12,
        prog_no: 3,
        va: 0x00596030,
        msg_id: Some(3),
        locks_player: true,
        cutaway_pic: Some("map_apartmapw"),
        is_map_get: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 12,
        prog_no: 4,
        va: 0x00596040,
        msg_id: Some(1),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 49,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 12,
        prog_no: 5,
        va: 0x00596050,
        demo_no: Some(19),
        se_ids: &[0xeae3],
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 12,
        prog_no: 6,
        va: 0x005962f0,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 12,
        prog_no: 7,
        va: 0x00596310,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 13,
        prog_no: 1,
        va: 0x00595800,
        msg_id: Some(5),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 50,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 13,
        prog_no: 2,
        va: 0x00595810,
        msg_id: Some(0),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 13,
        prog_no: 3,
        va: 0x00595bb0,
        msg_id: Some(1),
        locks_player: true,
        cutaway_pic: Some("apt_p_dust_out"),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 13,
        prog_no: 4,
        va: 0x00595bc0,
        demo_no: Some(16),
        msg_id: Some(4),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 13,
        prog_no: 5,
        va: 0x00595d80,
        demo_no: Some(16),
        ..StaticProgSpec::BASE
    },
];
