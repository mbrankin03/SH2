//! Declarative golden-path progression flag assertions (`SH2-381`).
//!
//! Runs deterministic, binary-verified progression checks across key Silent Hill 2 story milestones
//! using `sh2-core`'s stage programs, `DrawEnvData` fake-spotlight evaluator, `sh2-app`'s live
//! clustered-light builder, lifecycle hooks, and post-cutscene flag writers:
//! 1. Room 205 (`ap30`) Flashlight pickup (`ev_prog[14]`) suppresses BOTH `evaluate_room_fake_spot`
//!    AND `sh2-app`'s live `build_clustered_light_inputs` BG spotlight (`stg_apart_e2f`, `SH2-374`).
//! 2. Wood Side Room 202 Butterfly Hole (`ev_prog[8]`) grants Clock Key (`ACT1_ITEM_CLOCK_KEY`)
//!    and sets `ACT1_FLAG_BUTTERFLY_HOLE_TAKEN`.
//! 3. Wood Side Courtyard Canned Juice (`ev_prog[4]`) & `ACT1_FLAG_CANNED_JUICE_DROPPED` advances
//!    trash chute model `0x2e` override from state `1` to `2` (`ApartOut`).
//! 4. Fire Escape Key (`apply_fire_escape_key_fix`) on `FIRE_ESCAPE_KEY_EXAMINE_STAGE_ID` (Stage 8)
//!    and `FIRE_ESCAPE_KEY_PICKUP_STAGE_ID` (Stage 9) preserves Vanilla PS2 untouched and mutates
//!    `cond` via `FIRE_ESCAPE_KEY_COND_CLEAR_MASK` in SH2:EE mode.
//! 5. Apartments Lobby (`flag 25`) & Blue Creek (`flag 26`) hide map models `0x19` and `0x6e`.
//! 6. Post-cutscene flag progression (`apply_post_demo_stage_flags`) sets retail completion flags
//!    for `tenbou`, `haka_agl`, `saisho_c`, `kagikeri`, and `sankaku1`.

use serde::{Deserialize, Serialize};
use sh2_core::campaign::cutscene_handoff::{
    apply_post_demo_stage_flags, STG9_FLAG_CLOSET_CUTSCENE_DONE, TENBOU_POST_FLAG_A,
    TENBOU_POST_FLAG_B,
};
use sh2_core::campaign::evaluate_room_fake_spot;
use sh2_core::config::RiddleDifficulty;
use sh2_core::cutscene::{CS_APT_RPT_CLOSET_DEMO_NO, CS_OB_VIEW_NEIGHBORHOOD_DEMO_NO};
use sh2_core::events::horror_triggers::{StageEventDispatcher, StageHookContext};
use sh2_core::events::stage_programs::act1_apartments::{
    apply_fire_escape_key_fix, FIRE_ESCAPE_KEY_COND_CLEAR_MASK,
    FIRE_ESCAPE_KEY_EXAMINE_EVENT_INDEX, FIRE_ESCAPE_KEY_EXAMINE_STAGE_ID,
    FIRE_ESCAPE_KEY_PICKUP_EVENT_INDEX, FIRE_ESCAPE_KEY_PICKUP_STAGE_ID,
};
use sh2_core::events::stages_act1::{
    act1_eval_alltime_and_room, act1_stage_descriptor, Act1StageId, Act1VanillaFixesConfig,
    ACT1_FLAG_BUTTERFLY_HOLE_TAKEN, ACT1_FLAG_CANNED_JUICE_DROPPED, ACT1_ITEM_CANNED_JUICE,
    ACT1_ITEM_CLOCK_KEY,
};
use sh2_core::events::{
    EventFlags, PuzzleState, StageId, StageProgramRunner, PROG_KEY_A, STG4_ANGELA_GRAVE_DEMO_NO,
    STG4_FLAG_ANGELA_MET, STG5_FIRST_BATTLE_DEMO_NO, STG5_FLAG_FIRST_BATTLE_ACTIVE,
    STG5_FLAG_FIRST_BATTLE_STARTED,
};
use sh2_core::inventory::InventoryManager;
use sh2_core::lighting::{is_bg_spot_active_for_room, lookup_draw_env};
use sh2_core::{CutawayOverlayEngine, Sh2Rng};
use sh2_renderer::light::{ClusterLightKind, SpotlightUniforms};

use crate::rooms::combat_arena::camera_wiring::clustered_lights::build_clustered_light_inputs;

/// Retail Room `0x17` (`ap30`, Wood Side Room 205) numeric room ID (`stg_apart_e2f.c`, `sh2-core` `stages_act1`).
const ROOM_APART_E2F_ROOM205_ID: u16 = 0x17;
/// Retail Stage 7 (`stg_apart_e2f.c`) `ev_prog[14]`: Room 205 Flashlight pickup (`sh2-core` `stages_act1`).
const STG7_PROG_FLASHLIGHT_PICKUP: u8 = 14;
/// Retail Stage 7 (`stg_apart_e2f.c`) `ev_prog[8]`: Room 202 Butterfly Hole (`sh2-core` `stages_act1`).
const STG7_PROG_BUTTERFLY_HOLE: u8 = 8;
/// Retail Stage 12 (`stg_apart_stair.c`) `ev_prog[4]`: Canned Juice pickup (`sh2-core` `stages_act1`).
const STG12_PROG_CANNED_JUICE: u8 = 4;
/// Retail `ITEM_CATALOG` ID for the Pocket Flashlight (`sh2pc.exe` `0x01f7a7e0 & 0x40000`).
const ITEM_ID_FLASHLIGHT: u8 = 18;
/// Retail Stage 7 `ev_prog[14]` `FUN_004a8be0(2, 1)` Mannequin wake `(kind, wake_flag)` pair.
const MKN_WAKE_KIND_PAIR: (u8, u8) = (2, 1);
/// Retail Stage 13 (`stg_apart_out.c`) courtyard numeric room ID (`0x05`, `sh2-core` `stages_act1`).
const ROOM_APART_OUT_COURTYARD_ID: u8 = 0x05;
/// Retail `ApartOut` trash chute map model ID (`0x2e`, `sh2pc.exe` `stg_apart_out.c`).
const MODEL_APART_OUT_TRASH_CHUTE: u8 = 0x2e;
/// Retail `ApartStair` lobby numeric room ID (`0x10`, `ap22`) and map model ID (`0x19`, flag `25`).
const ROOM_APART_LOBBY_ID: u8 = 0x10;
const MODEL_APART_LOBBY_DOOR: u8 = 0x19;
const FLAG_APART_LOBBY_MODEL_HIDE: usize = 25;
/// Retail `ApartStair` Blue Creek numeric room ID (`0x20`) and map model ID (`0x6e`, flag `26`).
const ROOM_BLUE_CREEK_STAIR_ID: u8 = 0x20;
const MODEL_BLUE_CREEK_DOOR: u8 = 0x6e;
const FLAG_BLUE_CREEK_MODEL_HIDE: usize = 26;
/// Retail Stage 8 (`stg_apart_e3fw.c`) `kagikeri` `demo_no` (`9`) & completion flag (`67`, `sh2-core` `stages_act1`).
const DEMO_NO_KAGIKERI: u32 = 9;
const FLAG_KAGIKERI_DONE: usize = 67;

/// Result record for a single declarative progression flag assertion.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressionFlagCheckEntry {
    /// Stable machine-readable check identifier.
    pub check_id: String,
    /// Human-readable description of the story/flag invariant verified.
    pub description: String,
    /// `true` when the progression invariant passed cleanly.
    pub passed: bool,
    /// Diagnostic detail or failure reason.
    pub detail: String,
}

/// Aggregate summary of declarative progression flag assertions.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressionFlagSummary {
    /// Total progression flag checks executed.
    pub total_checks: usize,
    /// Checks passing.
    pub passed_count: usize,
    /// Checks failing.
    pub failed_count: usize,
    /// Per-check records.
    pub entries: Vec<ProgressionFlagCheckEntry>,
}

/// Helper to execute a stage `ev_prog` coroutine to completion within 300 ticks.
fn run_stage_prog(
    stage: u8,
    prog_no: u8,
    flags: &mut EventFlags,
    puzzle: &mut PuzzleState,
    inv: &mut InventoryManager,
) -> Result<(StageProgramRunner, usize), String> {
    let mut runner = StageProgramRunner::default();
    let mut overlay = CutawayOverlayEngine::default();
    runner.start(stage, prog_no, 0);
    for tick in 0..300 {
        let still_running = runner.tick(
            PROG_KEY_A,
            0,
            1.0 / 60.0,
            flags,
            puzzle,
            inv,
            &mut overlay,
            RiddleDifficulty::Normal,
        );
        if !still_running {
            return Ok((runner, tick + 1));
        }
    }
    Err(format!(
        "Stage {stage} ev_prog[{prog_no}] did not finish within 300 ticks"
    ))
}

/// Check 1: Room 205 (`ap30`) Flashlight pickup suppresses BOTH `evaluate_room_fake_spot` AND
/// `sh2-app`'s live `build_clustered_light_inputs` BG spotlight (`stg_apart_e2f`, `SH2-374`).
fn check_room205_flashlight_spotlight() -> ProgressionFlagCheckEntry {
    let stage_id = u16::from(Act1StageId::ApartE2f as u8);
    let before = evaluate_room_fake_spot(stage_id, "ap30", ROOM_APART_E2F_ROOM205_ID, false);
    let mut flags = EventFlags::default();
    let mut puzzle = PuzzleState::default();
    let mut inv = InventoryManager::default();
    let prog_res = run_stage_prog(
        Act1StageId::ApartE2f as u8,
        STG7_PROG_FLASHLIGHT_PICKUP,
        &mut flags,
        &mut puzzle,
        &mut inv,
    );

    match prog_res {
        Ok((mut runner, ticks)) => {
            let has_flashlight = inv.has_item(ITEM_ID_FLASHLIGHT);
            let enabled = runner.take_enable_flashlight() == Some(true);
            let wake = runner.take_enemy_wake_kind() == Some(MKN_WAKE_KIND_PAIR);
            let after_core =
                evaluate_room_fake_spot(stage_id, "ap30", ROOM_APART_E2F_ROOM205_ID, has_flashlight);

            // Exercise the live `sh2-app` clustered light builder with `AP_DrawEnvData[3]` (`ap30`)
            // both BEFORE pickup (`has_flashlight = false`, active) and AFTER pickup with player
            // flashlight turned off (`has_active_spotlight_cone = false`, suppressed, `SH2-374`).
            let ap30_env = lookup_draw_env("AP", 30);
            let before_clustered_spot = build_clustered_light_inputs(
                &SpotlightUniforms::default(),
                ap30_env,
                None,
                false,
                false,
                is_bg_spot_active_for_room("ap30", false),
                1.0,
                false,
            )
            .iter()
            .any(|l| matches!(l.kind, ClusterLightKind::Spot));
            let clustered_lights = build_clustered_light_inputs(
                &SpotlightUniforms::default(),
                ap30_env,
                None,
                false,
                false,
                is_bg_spot_active_for_room("ap30", has_flashlight),
                1.0,
                false,
            );
            let clustered_bg_spot_active = clustered_lights
                .iter()
                .any(|l| matches!(l.kind, ClusterLightKind::Spot));
            let clustered_suppressed = before_clustered_spot && !clustered_bg_spot_active;

            let passed = before.is_some()
                && has_flashlight
                && enabled
                && wake
                && after_core.is_none()
                && clustered_suppressed;
            ProgressionFlagCheckEntry {
                check_id: "ap30_flashlight_spotlight".to_string(),
                description:
                    "Room 205 (ap30) flashlight pickup suppresses AP_DrawEnvData[3] fake spotlight (core + clustered_lights)"
                        .to_string(),
                passed,
                detail: format!(
                    "before_spot={}, has_flashlight={}, enabled={}, wake_mkn={}, after_core_spot={}, clustered_bg_spot_active={}, ticks={}",
                    before.is_some(),
                    has_flashlight,
                    enabled,
                    wake,
                    after_core.is_some(),
                    clustered_bg_spot_active,
                    ticks
                ),
            }
        }
        Err(err) => ProgressionFlagCheckEntry {
            check_id: "ap30_flashlight_spotlight".to_string(),
            description:
                "Room 205 (ap30) flashlight pickup suppresses AP_DrawEnvData[3] fake spotlight (core + clustered_lights)"
                    .to_string(),
            passed: false,
            detail: err,
        },
    }
}

/// Check 2: Wood Side Room 202 Butterfly Hole (`ev_prog[8]`) grants Clock Key & sets flag.
fn check_clock_key_progression() -> ProgressionFlagCheckEntry {
    let mut flags = EventFlags::default();
    let mut puzzle = PuzzleState::default();
    let mut inv = InventoryManager::default();
    match run_stage_prog(
        Act1StageId::ApartE2f as u8,
        STG7_PROG_BUTTERFLY_HOLE,
        &mut flags,
        &mut puzzle,
        &mut inv,
    ) {
        Ok((_, ticks)) => {
            let has_key = inv.has_item(ACT1_ITEM_CLOCK_KEY);
            let flag_set = flags.get(ACT1_FLAG_BUTTERFLY_HOLE_TAKEN);
            let passed = has_key && flag_set;
            ProgressionFlagCheckEntry {
                check_id: "apart_clock_key_progression".to_string(),
                description:
                    "Stage 7 ev_prog[8] (Butterfly Hole) grants Clock Key & sets completion flag"
                        .to_string(),
                passed,
                detail: format!(
                    "has_clock_key={has_key}, flag({ACT1_FLAG_BUTTERFLY_HOLE_TAKEN})={flag_set}, ticks={ticks}"
                ),
            }
        }
        Err(err) => ProgressionFlagCheckEntry {
            check_id: "apart_clock_key_progression".to_string(),
            description:
                "Stage 7 ev_prog[8] (Butterfly Hole) grants Clock Key & sets completion flag"
                    .to_string(),
            passed: false,
            detail: err,
        },
    }
}

/// Check 3: Canned Juice pickup (`ev_prog[4]`) + drop flag advances `ApartOut` trash chute `0x2e`.
fn check_courtyard_trash_chute_progression() -> ProgressionFlagCheckEntry {
    let mut flags = EventFlags::default();
    let mut puzzle = PuzzleState::default();
    let mut inv = InventoryManager::default();
    let fixes = Act1VanillaFixesConfig::default();

    let snap_before = act1_eval_alltime_and_room(
        Act1StageId::ApartOut,
        ROOM_APART_OUT_COURTYARD_ID,
        [0.0; 3],
        0,
        false,
        false,
        fixes,
        &mut flags,
        &puzzle,
    );
    let juice_res = run_stage_prog(
        Act1StageId::ApartStair as u8,
        STG12_PROG_CANNED_JUICE,
        &mut flags,
        &mut puzzle,
        &mut inv,
    );
    flags.set(ACT1_FLAG_CANNED_JUICE_DROPPED, true);
    let snap_after = act1_eval_alltime_and_room(
        Act1StageId::ApartOut,
        ROOM_APART_OUT_COURTYARD_ID,
        [0.0; 3],
        0,
        false,
        false,
        fixes,
        &mut flags,
        &puzzle,
    );

    let has_juice = juice_res.is_ok() && inv.has_item(ACT1_ITEM_CANNED_JUICE);
    let before_ok = snap_before.door_overrides == vec![(MODEL_APART_OUT_TRASH_CHUTE, 1)];
    let after_ok = snap_after.door_overrides == vec![(MODEL_APART_OUT_TRASH_CHUTE, 2)];
    let passed = has_juice && before_ok && after_ok;
    ProgressionFlagCheckEntry {
        check_id: "apart_courtyard_trash_chute".to_string(),
        description:
            "Stage 12 Canned Juice + drop flag advances ApartOut trash chute 0x2e (state 1 -> 2)"
                .to_string(),
        passed,
        detail: format!(
            "has_juice={has_juice}, before={:?}, after={:?}",
            snap_before.door_overrides, snap_after.door_overrides
        ),
    }
}

/// Check 4: Fire Escape Key `Event_List` patch on Stages 8 & 9 respects Vanilla PS2 vs. SH2:EE toggle.
fn check_fire_escape_key_toggle() -> ProgressionFlagCheckEntry {
    let targets = [
        (
            FIRE_ESCAPE_KEY_EXAMINE_STAGE_ID,
            FIRE_ESCAPE_KEY_EXAMINE_EVENT_INDEX,
        ),
        (
            FIRE_ESCAPE_KEY_PICKUP_STAGE_ID,
            FIRE_ESCAPE_KEY_PICKUP_EVENT_INDEX,
        ),
    ];

    let mut all_ok = true;
    let mut parts = Vec::new();
    for (stage_id, ev_idx) in targets {
        let Some(desc) = act1_stage_descriptor(stage_id) else {
            all_ok = false;
            parts.push(format!("stg{stage_id}=missing"));
            continue;
        };
        let vanilla = apply_fire_escape_key_fix(stage_id, desc.event_list, false);
        let enhanced = apply_fire_escape_key_fix(stage_id, desc.event_list, true);
        let vanilla_unchanged = vanilla.as_ref() == desc.event_list;
        let enhanced_differs = enhanced.as_ref() != vanilla.as_ref();
        let cond_cleared = enhanced.get(ev_idx).is_some_and(|e| {
            e.cond == (desc.event_list[ev_idx].cond & FIRE_ESCAPE_KEY_COND_CLEAR_MASK)
        });
        let stage_ok = vanilla_unchanged && enhanced_differs && cond_cleared;
        if !stage_ok {
            all_ok = false;
        }
        parts.push(format!(
            "stg{stage_id}[ev{ev_idx}]:vanilla_ok={vanilla_unchanged},differs={enhanced_differs},cond_cleared={cond_cleared}"
        ));
    }

    ProgressionFlagCheckEntry {
        check_id: "apart_fire_escape_key_toggle".to_string(),
        description:
            "Stages 8 & 9 fire escape key Event_List respects Vanilla PS2 vs SH2:EE toggle"
                .to_string(),
        passed: all_ok,
        detail: parts.join("; "),
    }
}

/// Check 5: Apartments Lobby (`flag 25`) & Blue Creek (`flag 26`) hide map models `0x19` / `0x6e`.
fn check_apartment_map_model_flags() -> ProgressionFlagCheckEntry {
    let mut dispatcher = StageEventDispatcher::default();
    let mut flags = EventFlags::default();
    let mut rng = Sh2Rng::new(1);

    let ctx_ap22 = StageHookContext {
        stage: StageId::ApartStair,
        room_id: ROOM_APART_LOBBY_ID,
        dt: 1.0 / 60.0,
        player_pos: [0.0; 3],
        player_rot_y: 0.0,
        active_sounds: [0; 4],
    };
    let out_before = dispatcher.on_all_time(&ctx_ap22, &mut flags, &mut rng);
    let shown_before = out_before
        .model_states
        .iter()
        .any(|m| m.model_id == MODEL_APART_LOBBY_DOOR && m.state == 0);

    flags.set(FLAG_APART_LOBBY_MODEL_HIDE, true);
    let out_after = dispatcher.on_all_time(&ctx_ap22, &mut flags, &mut rng);
    let hidden_after = out_after
        .model_states
        .iter()
        .any(|m| m.model_id == MODEL_APART_LOBBY_DOOR && m.state == -1);

    let ctx_bc = StageHookContext {
        room_id: ROOM_BLUE_CREEK_STAIR_ID,
        ..ctx_ap22
    };
    flags.set(FLAG_BLUE_CREEK_MODEL_HIDE, true);
    let out_bc = dispatcher.on_all_time(&ctx_bc, &mut flags, &mut rng);
    let hidden_bc = out_bc
        .model_states
        .iter()
        .any(|m| m.model_id == MODEL_BLUE_CREEK_DOOR && m.state == -1);

    let passed = shown_before && hidden_after && hidden_bc;
    ProgressionFlagCheckEntry {
        check_id: "apart_map_model_flags".to_string(),
        description: "Flags 25/26 hide Apartments Lobby (0x19) and Blue Creek (0x6e) map models"
            .to_string(),
        passed,
        detail: format!(
            "ap22_shown_before={shown_before}, ap22_hidden_after={hidden_after}, bc_hidden={hidden_bc}"
        ),
    }
}

/// Check 6: Post-cutscene story flags (`tenbou`, `haka_agl`, `saisho_c`, `kagikeri`, `sankaku1`).
fn check_post_cutscene_story_flags() -> ProgressionFlagCheckEntry {
    let mut flags = EventFlags::default();
    apply_post_demo_stage_flags(u32::from(CS_OB_VIEW_NEIGHBORHOOD_DEMO_NO), &mut flags);
    apply_post_demo_stage_flags(STG4_ANGELA_GRAVE_DEMO_NO, &mut flags);
    apply_post_demo_stage_flags(STG5_FIRST_BATTLE_DEMO_NO, &mut flags);
    apply_post_demo_stage_flags(DEMO_NO_KAGIKERI, &mut flags);
    apply_post_demo_stage_flags(u32::from(CS_APT_RPT_CLOSET_DEMO_NO), &mut flags);

    let ok_tenbou = flags.get(TENBOU_POST_FLAG_A) && flags.get(TENBOU_POST_FLAG_B);
    let ok_haka = flags.get(STG4_FLAG_ANGELA_MET);
    let ok_battle =
        flags.get(STG5_FLAG_FIRST_BATTLE_STARTED) && flags.get(STG5_FLAG_FIRST_BATTLE_ACTIVE);
    let ok_kagikeri = flags.get(FLAG_KAGIKERI_DONE);
    let ok_sankaku = flags.get(STG9_FLAG_CLOSET_CUTSCENE_DONE);
    let passed = ok_tenbou && ok_haka && ok_battle && ok_kagikeri && ok_sankaku;

    ProgressionFlagCheckEntry {
        check_id: "post_cutscene_story_flags".to_string(),
        description:
            "Post-cutscene hooks set retail story flags (tenbou, haka_agl, saisho_c, kagikeri, sankaku1)"
                .to_string(),
        passed,
        detail: format!(
            "tenbou={ok_tenbou}, haka_agl={ok_haka}, saisho_c={ok_battle}, kagikeri={ok_kagikeri}, sankaku1={ok_sankaku}"
        ),
    }
}

/// Executes all declarative golden-path progression flag assertions.
#[must_use]
pub fn audit_progression_flags() -> ProgressionFlagSummary {
    let entries = vec![
        check_room205_flashlight_spotlight(),
        check_clock_key_progression(),
        check_courtyard_trash_chute_progression(),
        check_fire_escape_key_toggle(),
        check_apartment_map_model_flags(),
        check_post_cutscene_story_flags(),
    ];
    let passed_count = entries.iter().filter(|e| e.passed).count();
    let failed_count = entries.len().saturating_sub(passed_count);
    ProgressionFlagSummary {
        total_checks: entries.len(),
        passed_count,
        failed_count,
        entries,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declarative_progression_flag_checks_all_pass_including_sh2_374() {
        let summary = audit_progression_flags();
        assert_eq!(summary.total_checks, 6);
        assert_eq!(summary.passed_count, 6);
        for entry in &summary.entries {
            assert!(
                entry.passed,
                "Progression flag check '{}' failed: {}",
                entry.check_id, entry.detail
            );
        }
    }
}
