//! Main Scenario Ending Stages (`Stages 48..=52`) `ev_prog` table & bespoke coroutine handlers.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

use super::StaticProgSpec;

/// Binary-verified `sh2pc.exe` `ev_prog` descriptors for Main Scenario Ending Stages (`Stages 48..=52`).
pub const ENDINGS_SPECS: &[StaticProgSpec] = &[
    // Stages 48..=51 `#1` (`sh2pc.exe` `0x0043fd37`, `0x00440af8`, `0x0043e9c7`, `0x0057473b`):
    // each sets `flag(531)` (`0x01f7aa20 |= 0x00080000`) to switch `end/bgm_002.adx` (Page 42)
    // from silent situation `14` to active battle situation `4` (`EvBgmControl`).
    StaticProgSpec {
        stage: 48,
        prog_no: 1,
        va: 0x0043fc70,
        demo_no: Some(88),
        flags_set: &[531],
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
        flags_set: &[531],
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
        flags_set: &[531],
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
        flags_set: &[531],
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
use crate::campaign::{ScriptedEnemyDespawn, ScriptedEnemySpawn};

/// Retail Dog Ending `DramaDemo` number (`sh2pc.exe` `0x00574496`: `push $0x8c5fa4; call 0x4a2110`,
/// `*(u32*)0x008c5fa4 == 0x62` = `98`).
pub const DOG_ENDING_DEMO_NO: u32 = 0x62;

/// Lakeview Hotel Roof (`ru73`) Mary/Maria Final Boss Phase 1 spawn (`sh2pc.exe` `stage_end_recovery`
/// `ev_prog[1]` `0x0043fc70`, `CharaWorkCreate` `0x0048f890`, vector `0x007b1388`).
pub const MARY_PHASE1_SPAWN_POS_MM: [f32; 3] = [57_098.6, -16_920.695, 57_825.5];
/// Lakeview Hotel Roof (`ru73`) Mary/Maria Final Boss Phase 2 floor execution spawn (`sub_type = 0x0d`,
/// `sh2pc.exe` `stage_end_recovery` `ev_prog[2]` `0x0043ff63`, vector VA `0x007b1420` =
/// `[57098.6015625, -16005.0, 57825.5, 0.0]`).
pub const MARY_PHASE2_SPAWN_POS_MM: [f32; 3] = [57_098.6, -16_005.0, 57_825.5];

/// Bespoke handlers for Main Scenario Ending Stages (`Stages 48..=52`).
///
/// Stages `48..=51` (`Leave`, `Maria`, `In Water`, `Rebirth`) emit the pre-boss intro demos
/// (`88, 91, 94, 96`) + Phase 1 Mary Boss spawn (`0x0206`, `sub_type = 0`), and mid-fight fall
/// demo (`87`) + Phase 1 despawn + Phase 2 floor Mary spawn (`0x0206`, `sub_type = 0x0d`).
pub(super) fn tick_bespoke(
    p: &mut ProgContext,
    _down: u32,
    flags: &mut EventFlags,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stages 48..=51 `#1`: Pre-boss intro demo + `flag(531)` (`0x01f7aa20 |= 0x00080000`,
        // `sh2pc.exe` `0x0043fd37`/`0x00440af8`/`0x0043e9c7`/`0x0057473b`) + Phase 1 Mary Boss.
        (48..=51, 1) => {
            p.locked = true;
            flags.set(531, true);
            out.requested_demo = Some(match p.stage {
                48 => 88,
                49 => 91,
                50 => 94,
                _ => 96,
            });
            out.scripted_enemy_spawns.push(ScriptedEnemySpawn {
                kind: 0x0206,
                id: 0x11,
                position_mm: MARY_PHASE1_SPAWN_POS_MM,
                yaw_rad: 0.0,
                sub_type: 0,
            });
            p.locked = false;
            out.finished = true;
            true
        }
        // Stages 48..=51 `#2`: Phase 1 defeat fall (`demo 87`) -> despawn Phase 1, spawn Phase 2 floor Mary (`0x0d`).
        (48..=51, 2) => {
            p.locked = true;
            out.scripted_enemy_despawns.push(ScriptedEnemyDespawn {
                kind: 0x0206,
                id: 0x11,
            });
            out.requested_demo = Some(87);
            out.scripted_enemy_spawns.push(ScriptedEnemySpawn {
                kind: 0x0206,
                id: 0x11,
                position_mm: MARY_PHASE2_SPAWN_POS_MM,
                yaw_rad: 0.0,
                sub_type: 0x0d,
            });
            p.locked = false;
            out.finished = true;
            true
        }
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
