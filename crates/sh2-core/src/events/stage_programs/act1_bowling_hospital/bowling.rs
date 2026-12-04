//! Act 1 Bowling & Heaven's Night (`Stages 15..=17`) `ev_prog` table.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

use super::super::StaticProgSpec;

/// Binary-verified `sh2pc.exe` `ev_prog` descriptors for Act 1 Bowling & Heaven's Night (`Stages 15..=17`).
pub const BOWLING_SPECS: &[StaticProgSpec] = &[
    StaticProgSpec {
        stage: 15,
        prog_no: 1,
        va: 0x00591690,
        demo_no: Some(25),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 15,
        prog_no: 2,
        va: 0x00591870,
        demo_no: Some(26),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 15,
        prog_no: 3,
        va: 0x00591a40,
        demo_no: Some(26),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 16,
        prog_no: 1,
        va: 0x00590d40,
        demo_no: Some(29),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 16,
        prog_no: 2,
        va: 0x00590ea0,
        demo_no: Some(30),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 16,
        prog_no: 3,
        va: 0x00590ff0,
        demo_no: Some(31),
        ..StaticProgSpec::BASE
    },
];
