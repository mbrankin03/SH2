//! Act 1 Trial, Restroom & Forest (`Stages 1, 2, 4`) `ev_prog` table.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

use super::super::StaticProgSpec;

/// Binary-verified `sh2pc.exe` `ev_prog` descriptors for Act 1 Trial, Restroom & Forest (`Stages 1, 2, 4`).
pub const INTRO_SPECS: &[StaticProgSpec] = &[
    StaticProgSpec {
        stage: 1,
        prog_no: 1,
        va: 0x005a2020,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 1,
        prog_no: 2,
        va: 0x005a2230,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 1,
        prog_no: 3,
        va: 0x005a2240,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 1,
        prog_no: 4,
        va: 0x005a2250,
        msg_id: Some(3),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 1,
        prog_no: 5,
        va: 0x005a2570,
        msg_id: Some(3),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 1,
        prog_no: 6,
        va: 0x005a4150,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 1,
        prog_no: 7,
        va: 0x005a2d00,
        msg_id: Some(8),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 1,
        prog_no: 8,
        va: 0x005a2e30,
        msg_id: Some(15),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 1,
        prog_no: 9,
        va: 0x005a2f50,
        msg_id: Some(14),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 1,
        prog_no: 10,
        va: 0x005a3070,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 1,
        prog_no: 11,
        va: 0x005a3290,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 1,
        prog_no: 12,
        va: 0x005a33d0,
        msg_id: Some(1),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 1,
        prog_no: 13,
        va: 0x005a36d0,
        msg_id: Some(1),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 1,
        prog_no: 14,
        va: 0x005a3870,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 1,
        prog_no: 15,
        va: 0x005a4730,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 1,
        prog_no: 16,
        va: 0x005a3cb0,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 2,
        prog_no: 1,
        va: 0x005a14a0,
        demo_no: Some(1),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 2,
        prog_no: 2,
        va: 0x005a1700,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 2,
        prog_no: 3,
        va: 0x005a1710,
        msg_id: Some(5),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 2,
        prog_no: 4,
        va: 0x005a1830,
        msg_id: Some(6),
        flags_set: &[1510],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 2,
        prog_no: 5,
        va: 0x005a1b10,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 4,
        prog_no: 1,
        va: 0x0059f2b0,
        se_ids: &[0x2743],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 4,
        prog_no: 2,
        va: 0x005a0570,
        demo_no: Some(3),
        flags_set: &[37],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 4,
        prog_no: 3,
        va: 0x0059f4a0,
        demo_no: Some(4),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 4,
        prog_no: 4,
        va: 0x0059f5c0,
        demo_no: Some(4),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 4,
        prog_no: 5,
        va: 0x0059fac0,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 4,
        prog_no: 6,
        va: 0x0059f6e0,
        demo_no: Some(90),
        se_ids: &[0xeae1],
        ending_bit: Some(0x01),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 4,
        prog_no: 7,
        va: 0x0059fb00,
        ..StaticProgSpec::BASE
    },
];
