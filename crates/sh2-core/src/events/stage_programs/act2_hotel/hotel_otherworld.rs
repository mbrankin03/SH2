//! Act 2 Lakeview Hotel Otherworld (`Stages 43..=47`) `ev_prog` table.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

use super::super::{StaticItemGetSpec, StaticItemUseSpec, StaticProgSpec};

/// Binary-verified `sh2pc.exe` `ev_prog` descriptors for Act 2 Lakeview Hotel Otherworld (`Stages 43..=47`).
pub const HOTEL_OTHERWORLD_SPECS: &[StaticProgSpec] = &[
    StaticProgSpec {
        stage: 43,
        prog_no: 1,
        va: 0x00577620,
        se_ids: &[0x4a43],
        flags_set: &[478],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 43,
        prog_no: 2,
        va: 0x00577420,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 44,
        prog_no: 1,
        va: 0x00575e80,
        demo_no: Some(84),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 44,
        prog_no: 2,
        va: 0x00576030,
        demo_no: Some(85),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 44,
        prog_no: 3,
        va: 0x005761a0,
        msg_id: Some(43),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 44,
        prog_no: 4,
        va: 0x00576270,
        msg_id: Some(43),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 44,
        prog_no: 5,
        va: 0x005768c0,
        msg_id: Some(1),
        se_ids: &[0x44c7],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 44,
        prog_no: 6,
        va: 0x00576490,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 45,
        prog_no: 1,
        va: 0x005759b0,
        demo_no: Some(86),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 45,
        prog_no: 2,
        va: 0x00575aa0,
        msg_id: Some(2),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 75,
            and_anim: false,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 46,
        prog_no: 1,
        va: 0x00575910,
        msg_id: Some(3),
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: 25,
            se_id: 17008,
            lock_player: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 47,
        prog_no: 1,
        va: 0x00575460,
        demo_no: Some(83),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 47,
        prog_no: 2,
        va: 0x00575580,
        ..StaticProgSpec::BASE
    },
];
