//! Act 1 Brookhaven Hospital Otherworld (`Stages 22..=27`) `ev_prog` table.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

use super::super::{StaticItemGetSpec, StaticItemUseSpec, StaticProgSpec};

/// Binary-verified `sh2pc.exe` `ev_prog` descriptors for Act 1 Brookhaven Hospital Otherworld (`Stages 22..=27`).
pub const HOSPITAL_OTHERWORLD_SPECS: &[StaticProgSpec] = &[
    StaticProgSpec {
        stage: 22,
        prog_no: 1,
        va: 0x0058b4a0,
        demo_no: Some(40),
        // `sh2pc.exe` `0x0058b505`: `DAT_0079b830 = 0` when Laura locks James in Exam Room 3.
        set_can_quicksave: Some(false),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 22,
        prog_no: 2,
        va: 0x0058b580,
        demo_no: Some(41),
        se_ids: &[0x2716],
        flags_set: &[521],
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
        // `sh2pc.exe` `0x0058b922`: `DAT_0079b830 = 1` after Otherworld transition Part 2 (`demo 43`).
        set_can_quicksave: Some(true),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 22,
        prog_no: 5,
        va: 0x0058c2e0,
        se_ids: &[0xeafb, 0x4a49],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 23,
        prog_no: 1,
        va: 0x0058ad80,
        demo_no: Some(50),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 23,
        prog_no: 2,
        va: 0x0058ae70,
        msg_id: Some(1),
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: 39,
            se_id: 19009,
            lock_player: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 23,
        prog_no: 3,
        va: 0x0058ae90,
        msg_id: Some(3),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 23,
        prog_no: 4,
        va: 0x0058b490,
        msg_id: Some(4),
        locks_player: true,
        cutaway_pic: Some("hsp_p_musiuminfo"),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 24,
        prog_no: 1,
        va: 0x0058a6d0,
        demo_no: Some(47),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 24,
        prog_no: 2,
        va: 0x0058aa50,
        demo_no: Some(47),
        msg_id: Some(2),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 24,
        prog_no: 3,
        va: 0x0058ad00,
        msg_id: Some(3),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 55,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 24,
        prog_no: 4,
        va: 0x0058ad10,
        msg_id: Some(4),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 38,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 25,
        prog_no: 1,
        va: 0x0058a090,
        msg_id: Some(5),
        se_ids: &[0x4a51],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 25,
        prog_no: 2,
        va: 0x005895c0,
        msg_id: Some(0),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 25,
        prog_no: 3,
        va: 0x0058a510,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 25,
        prog_no: 4,
        va: 0x00589da0,
        msg_id: Some(6),
        locks_player: true,
        cutaway_pic: Some("hsp_p_quiz"),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 26,
        prog_no: 1,
        va: 0x00587fd0,
        demo_no: Some(45),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 26,
        prog_no: 2,
        va: 0x00588220,
        demo_no: Some(44),
        msg_id: Some(2),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 26,
        prog_no: 3,
        va: 0x005883f0,
        msg_id: Some(5),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 56,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 26,
        prog_no: 4,
        va: 0x00588400,
        msg_id: Some(6),
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: 38,
            se_id: 19003,
            lock_player: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 26,
        prog_no: 5,
        va: 0x00588c90,
        se_ids: &[0x4a43, 0x4a44, 0xeacb],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 26,
        prog_no: 6,
        va: 0x00588880,
        msg_id: Some(4),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 27,
        prog_no: 1,
        va: 0x00587be0,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 27,
        prog_no: 2,
        va: 0x00587c10,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 27,
        prog_no: 3,
        va: 0x00587c50,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 27,
        prog_no: 4,
        va: 0x00587ca0,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 27,
        prog_no: 5,
        va: 0x00587d00,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 27,
        prog_no: 6,
        va: 0x00587d40,
        demo_no: Some(48),
        flags_set: &[522],
        ..StaticProgSpec::BASE
    },
];
