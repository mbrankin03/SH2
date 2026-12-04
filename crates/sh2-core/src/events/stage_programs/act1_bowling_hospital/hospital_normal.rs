//! Act 1 Brookhaven Hospital Normal (`Stages 18..=22`) `ev_prog` table.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

use super::super::{StaticItemGetSpec, StaticItemUseSpec, StaticProgSpec};

/// Binary-verified `sh2pc.exe` `ev_prog` descriptors for Act 1 Brookhaven Hospital Normal (`Stages 18..=22`).
pub const HOSPITAL_NORMAL_SPECS: &[StaticProgSpec] = &[
    StaticProgSpec {
        stage: 18,
        prog_no: 1,
        va: 0x00590250,
        msg_id: Some(10),
        locks_player: true,
        cutaway_pic: Some("map_hospitalmap01"),
        is_map_get: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 18,
        prog_no: 2,
        va: 0x00590260,
        msg_id: Some(4),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 18,
        prog_no: 3,
        va: 0x00590560,
        msg_id: Some(5),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 18,
        prog_no: 4,
        va: 0x005906f0,
        msg_id: Some(9),
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: 33,
            se_id: 19003,
            lock_player: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 18,
        prog_no: 5,
        va: 0x00590710,
        msg_id: Some(6),
        locks_player: true,
        cutaway_pic: Some("hsp_whiteboard"),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 18,
        prog_no: 6,
        va: 0x00590720,
        msg_id: Some(2),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 18,
        prog_no: 7,
        va: 0x005908e0,
        demo_no: Some(38),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 18,
        prog_no: 8,
        va: 0x00590a50,
        demo_no: Some(39),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 19,
        prog_no: 1,
        va: 0x0058fae0,
        msg_id: Some(16),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 36,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 19,
        prog_no: 2,
        va: 0x0058faf0,
        msg_id: Some(7),
        se_ids: &[0x4a4a],
        flags_set: &[183, 613],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 19,
        prog_no: 3,
        va: 0x0058fd80,
        msg_id: Some(4),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 19,
        prog_no: 4,
        va: 0x0058fec0,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 19,
        prog_no: 5,
        va: 0x005900d0,
        msg_id: Some(17),
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: 37,
            se_id: 19009,
            lock_player: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 19,
        prog_no: 6,
        va: 0x005900f0,
        msg_id: Some(12),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 20,
        prog_no: 1,
        va: 0x0058d610,
        demo_no: Some(34),
        flags_set: &[187],
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 20,
        prog_no: 2,
        va: 0x0058d7c0,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 20,
        prog_no: 3,
        va: 0x0058d930,
        msg_id: Some(16),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 34,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 20,
        prog_no: 4,
        va: 0x0058eec0,
        msg_id: Some(0),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 20,
        prog_no: 5,
        va: 0x0058dba0,
        msg_id: Some(11),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 20,
        prog_no: 6,
        va: 0x0058da90,
        msg_id: Some(12),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 20,
        prog_no: 7,
        va: 0x0058dcb0,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 20,
        prog_no: 8,
        va: 0x0058dee0,
        demo_no: Some(37),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 20,
        prog_no: 9,
        va: 0x0058f100,
        se_ids: &[0x4a46, 0x4a56, 0x4dbb],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 20,
        prog_no: 10,
        va: 0x0058ea00,
        msg_id: Some(6),
        se_ids: &[0x4a41, 0x4a55],
        locks_player: true,
        cutaway_pic: Some("hsp_p_hair"),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 20,
        prog_no: 11,
        va: 0x0058f910,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 20,
        prog_no: 12,
        va: 0x0058eb70,
        msg_id: Some(0),
        clears_flag_set: true,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 20,
        prog_no: 13,
        va: 0x0058ec70,
        msg_id: Some(17),
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: 37,
            se_id: 19009,
            lock_player: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 20,
        prog_no: 14,
        va: 0x0058ec90,
        demo_no: Some(36),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 21,
        prog_no: 1,
        va: 0x0058d2b0,
        se_ids: &[0x4a43, 0x4a44],
        flags_set: &[176],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 21,
        prog_no: 2,
        va: 0x0058cab0,
        msg_id: Some(6),
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: 34,
            se_id: 19025,
            lock_player: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 21,
        prog_no: 3,
        va: 0x0058cad0,
        demo_no: Some(35),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 21,
        prog_no: 4,
        va: 0x0058ccd0,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 21,
        prog_no: 5,
        va: 0x0058cd00,
        msg_id: Some(1),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 21,
        prog_no: 6,
        va: 0x0058cff0,
        msg_id: Some(4),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 22,
        prog_no: 1,
        va: 0x0058b4a0,
        demo_no: Some(40),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 22,
        prog_no: 2,
        va: 0x0058b580,
        demo_no: Some(41),
        se_ids: &[0x2716],
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 22,
        prog_no: 3,
        va: 0x0058b740,
        demo_no: Some(42),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 22,
        prog_no: 4,
        va: 0x0058b8b0,
        demo_no: Some(43),
        flags_set: &[214],
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 22,
        prog_no: 5,
        va: 0x0058c2e0,
        se_ids: &[0xeafb],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
];
