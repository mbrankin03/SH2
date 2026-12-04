//! Act 1 Town East & Town West (`Stages 5, 14`) `ev_prog` table.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

use super::super::{StaticItemGetSpec, StaticItemUseSpec, StaticProgSpec};

/// Binary-verified `sh2pc.exe` `ev_prog` descriptors for Act 1 Town East & Town West (`Stages 5, 14`).
pub const TOWN_SPECS: &[StaticProgSpec] = &[
    StaticProgSpec {
        stage: 5,
        prog_no: 1,
        va: 0x0059d0d0,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 5,
        prog_no: 2,
        va: 0x0059d0e0,
        msg_id: Some(32),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 5,
        prog_no: 3,
        va: 0x0059d320,
        demo_no: Some(42),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 5,
        prog_no: 4,
        va: 0x0059d720,
        msg_id: Some(30),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 5,
        prog_no: 5,
        va: 0x0059d850,
        demo_no: Some(6),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 5,
        prog_no: 6,
        va: 0x0059da00,
        demo_no: Some(7),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 5,
        prog_no: 7,
        va: 0x0059db70,
        demo_no: Some(8),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 5,
        prog_no: 8,
        va: 0x0059dc80,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 5,
        prog_no: 9,
        va: 0x0059dcd0,
        flags_set: &[1511],
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 5,
        prog_no: 10,
        va: 0x0059dcf0,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 5,
        prog_no: 11,
        va: 0x0059dd10,
        msg_id: Some(20),
        flags_set: &[1496, 1497],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 1,
        va: 0x00591de0,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 2,
        va: 0x00591f90,
        msg_id: Some(95),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 3,
        va: 0x00592260,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 4,
        va: 0x00592550,
        msg_id: Some(90),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 5,
        va: 0x00594680,
        demo_no: Some(20),
        flags_set: &[659],
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 6,
        va: 0x00592660,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 7,
        va: 0x00592710,
        demo_no: Some(21),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 8,
        va: 0x00592ac0,
        demo_no: Some(23),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 9,
        va: 0x00592c30,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 10,
        va: 0x00592c70,
        demo_no: Some(24),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 11,
        va: 0x00592e00,
        demo_no: Some(27),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 12,
        va: 0x00592f30,
        demo_no: Some(28),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 13,
        va: 0x00593130,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 14,
        va: 0x00593160,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 15,
        va: 0x00593170,
        demo_no: Some(52),
        msg_id: Some(1),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 16,
        va: 0x005933a0,
        msg_id: Some(75),
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: 40,
            se_id: 19009,
            lock_player: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 17,
        va: 0x005948c0,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 18,
        va: 0x005935f0,
        msg_id: Some(2),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 19,
        va: 0x00593630,
        demo_no: Some(32),
        flags_set: &[660],
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 20,
        va: 0x00593770,
        msg_id: Some(71),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 14,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 21,
        va: 0x005937b0,
        msg_id: Some(11),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 22,
        va: 0x005939d0,
        msg_id: Some(77),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 25,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 23,
        va: 0x005939e0,
        demo_no: Some(92),
        enable_flashlight: Some(false),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 24,
        va: 0x00594610,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 14,
        prog_no: 25,
        va: 0x005952e0,
        ..StaticProgSpec::BASE
    },
];
