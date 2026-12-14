//! Main Scenario Ending Stages (`Stages 48..=52`) `ev_prog` table & bespoke coroutine handlers.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

use super::StaticProgSpec;

/// Binary-verified `sh2pc.exe` `ev_prog` descriptors for Main Scenario Ending Stages (`Stages 48..=52`).
pub const ENDINGS_SPECS: &[StaticProgSpec] = &[
    StaticProgSpec {
        stage: 48,
        prog_no: 1,
        va: 0x0043fc70,
        demo_no: Some(88),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 48,
        prog_no: 2,
        va: 0x0043ff00,
        demo_no: Some(87),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 48,
        prog_no: 3,
        va: 0x00440050,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 48,
        prog_no: 4,
        va: 0x00440070,
        demo_no: Some(89),
        enable_flashlight: Some(false),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 49,
        prog_no: 1,
        va: 0x00440ac0,
        demo_no: Some(91),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 49,
        prog_no: 2,
        va: 0x00440d80,
        demo_no: Some(87),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 50,
        prog_no: 1,
        va: 0x0043e900,
        demo_no: Some(94),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 50,
        prog_no: 2,
        va: 0x0043eba0,
        demo_no: Some(87),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 50,
        prog_no: 3,
        va: 0x0043ecf0,
        ..StaticProgSpec::BASE
    },
    // Stage 50 #4 (`sh2pc.exe` `0x0043ed20`): In Water ending sequence (`data/demo/jisatsu_e/end_suicide_e.dds`
    // at `0x007d1238`, `demo_no = 95`, `SE 0xeab2`, `ending_bit = 0x04`); verified NOT a `.tex` cutaway.
    StaticProgSpec {
        stage: 50,
        prog_no: 4,
        va: 0x0043ed20,
        demo_no: Some(95),
        se_ids: &[0xeab2],
        ending_bit: Some(0x04),
        enable_flashlight: Some(false),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 51,
        prog_no: 1,
        va: 0x00574690,
        demo_no: Some(96),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 51,
        prog_no: 2,
        va: 0x00574930,
        demo_no: Some(87),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 52,
        prog_no: 1,
        va: 0x00574430,
        demo_no: Some(98),
        ending_bit: Some(0x10),
        enable_flashlight: Some(false),
        ..StaticProgSpec::BASE
    },
];

use super::super::{EventFlags, ProgContext};
use super::ProgTickOut;

/// Retail Dog Ending `DramaDemo` number (`sh2pc.exe` `0x00574496`: `push $0x8c5fa4; call 0x4a2110`,
/// `*(u32*)0x008c5fa4 == 0x62` = `98`).
pub const DOG_ENDING_DEMO_NO: u32 = 0x62;

/// Bespoke handlers for Main Scenario Ending Stages (`Stages 48..=52`).
///
/// Stages `48..=51` (`Leave`, `Maria`, `In Water`, `Rebirth`) run directly through [`ENDINGS_SPECS`]
/// so pre-boss and ending `DramaDemo` cutscenes (`87, 88, 89, 91, 94, 95, 96`) and SFX (`0xeab2`)
/// are preserved 1:1; only terminal ending coroutines (`Stage 50 #4` `0x0043f244` -> `0x04` and
/// `Stage 52 #1` `0x005745ba` -> `0x10`) emit `triggered_ending`.
pub(super) fn tick_bespoke(
    p: &mut ProgContext,
    _down: u32,
    _flags: &mut EventFlags,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stage 52 #1 (`stage_end_dog` / Dog Ending lever coroutine, `sh2pc.exe` `0x00574430..0x005745c9`):
        // Step 0 (`0x57447b`): lock player, request Dog Room cutscene `demo_no = 98` (`0x62`),
        // record `ClearData::ENDING_DOG` (`0x10`, `0x005745ba: push $0x10; call 0x48d330`).
        (52, 1) => {
            p.locked = true;
            out.requested_demo = Some(DOG_ENDING_DEMO_NO);
            out.triggered_ending = Some(0x10);
            p.locked = false;
            out.finished = true;
            true
        }
        _ => false,
    }
}
