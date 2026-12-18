//! Declarative golden-path progression flag assertions (`SH2-381`).
//!
//! Runs deterministic, binary-verified progression checks across key Silent Hill 2 story milestones
//! using `sh2-core`'s stage programs, `DrawEnvData` fake-spotlight evaluator, lifecycle hooks, and
//! post-cutscene flag writers:
//! 1. Room 205 (`ap30`) Flashlight pickup (`ev_prog[14]`) suppresses the `AP_DrawEnvData[3]`
//!    fake spotlight (`sh2pc.exe` `0x0059bae0..0x0059bafd`).
//! 2. Wood Side Room 202 Butterfly Hole (`ev_prog[8]`) grants Clock Key (`ACT1_ITEM_CLOCK_KEY`)
//!    and sets `ACT1_FLAG_BUTTERFLY_HOLE_TAKEN`.
//! 3. Wood Side Courtyard Canned Juice (`ev_prog[4]`) & `ACT1_FLAG_CANNED_JUICE_DROPPED` advances
//!    trash chute model `0x2e` override from state `1` to `2` (`ApartOut`).
//! 4. Fire Escape Key (`apply_fire_escape_key_fix`) preserves Vanilla PS2 vs. SH2:EE toggle cleanly.
//! 5. Apartments Lobby & Blue Creek map model flags (`25`, `26`) hide models `0x19` and `0x6e`.
//! 6. Post-cutscene flag progression (`apply_post_demo_stage_flags`) sets retail completion flags
//!    for `tenbou` (`2`), `haka_agl` (`3`), `saisho_c` (`6`), `kagikeri` (`9`), and `sankaku1` (`14`).

use serde::{Deserialize, Serialize};
use sh2_core::campaign::cutscene_handoff::{
    apply_post_demo_stage_flags, STG9_FLAG_CLOSET_CUTSCENE_DONE,
};
use sh2_core::campaign::evaluate_room_fake_spot;
use sh2_core::config::RiddleDifficulty;
use sh2_core::events::horror_triggers::{StageEventDispatcher, StageHookContext};
use sh2_core::events::stage_programs::act1_apartments::apply_fire_escape_key_fix;
use sh2_core::events::stages_act1::{
    act1_eval_alltime_and_room, act1_stage_descriptor, Act1StageId, Act1VanillaFixesConfig,
    ACT1_FLAG_BUTTERFLY_HOLE_TAKEN, ACT1_FLAG_CANNED_JUICE_DROPPED, ACT1_ITEM_CANNED_JUICE,
    ACT1_ITEM_CLOCK_KEY,
};
use sh2_core::events::{
    EventFlags, PuzzleState, StageId, StageProgramRunner, PROG_KEY_A, STG4_FLAG_ANGELA_MET,
    STG5_FLAG_FIRST_BATTLE_ACTIVE, STG5_FLAG_FIRST_BATTLE_STARTED,
};
use sh2_core::inventory::InventoryManager;
use sh2_core::{CutawayOverlayEngine, Sh2Rng};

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

/// Check 1: Room 205 (`ap30`) Flashlight pickup suppresses the `AP_DrawEnvData[3]` fake spotlight.
fn check_room205_flashlight_spotlight() -> ProgressionFlagCheckEntry {
    let before = evaluate_room_fake_spot(7, "ap30", 0x17, false);
    let mut flags = EventFlags::default();
    let mut puzzle = PuzzleState::default();
    let mut inv = InventoryManager::default();
    let prog_res = run_stage_prog(7, 14, &mut flags, &mut puzzle, &mut inv);

    match prog_res {
        Ok((mut runner, ticks)) => {
            let has_flashlight = inv.has_item(18);
            let enabled = runner.take_enable_flashlight() == Some(true);
            let wake = runner.take_enemy_wake_kind() == Some((2, 1));
            let after = evaluate_room_fake_spot(7, "ap30", 0x17, has_flashlight);
            let passed = before.is_some() && has_flashlight && enabled && wake && after.is_none();
            ProgressionFlagCheckEntry {
                check_id: "ap30_flashlight_spotlight".to_string(),
                description:
                    "Room 205 (ap30) flashlight pickup suppresses AP_DrawEnvData[3] fake spotlight"
                        .to_string(),
                passed,
                detail: format!(
                    "before_spot={}, has_flashlight={}, enabled={}, wake_mkn={}, after_spot={}, ticks={}",
                    before.is_some(),
                    has_flashlight,
                    enabled,
                    wake,
                    after.is_some(),
                    ticks
                ),
            }
        }
        Err(err) => ProgressionFlagCheckEntry {
            check_id: "ap30_flashlight_spotlight".to_string(),
            description:
                "Room 205 (ap30) flashlight pickup suppresses AP_DrawEnvData[3] fake spotlight"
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
    match run_stage_prog(7, 8, &mut flags, &mut puzzle, &mut inv) {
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
        0x05,
        [0.0; 3],
        0,
        false,
        false,
        fixes,
        &mut flags,
        &puzzle,
    );
    let juice_res = run_stage_prog(12, 4, &mut flags, &mut puzzle, &mut inv);
    flags.set(ACT1_FLAG_CANNED_JUICE_DROPPED, true);
    let snap_after = act1_eval_alltime_and_room(
        Act1StageId::ApartOut,
        0x05,
        [0.0; 3],
        0,
        false,
        false,
        fixes,
        &mut flags,
        &puzzle,
    );

    let has_juice = juice_res.is_ok() && inv.has_item(ACT1_ITEM_CANNED_JUICE);
    let before_ok = snap_before.door_overrides == vec![(0x2e, 1)];
    let after_ok = snap_after.door_overrides == vec![(0x2e, 2)];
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

/// Check 4: Fire Escape Key `Event_List` patch respects Vanilla PS2 vs. SH2:EE toggle cleanly.
fn check_fire_escape_key_toggle() -> ProgressionFlagCheckEntry {
    let Some(desc) = act1_stage_descriptor(7) else {
        return ProgressionFlagCheckEntry {
            check_id: "apart_fire_escape_key_toggle".to_string(),
            description: "Stage 7 fire escape key Event_List respects Vanilla PS2 vs SH2:EE toggle"
                .to_string(),
            passed: false,
            detail: "Stage 7 descriptor missing".to_string(),
        };
    };
    let vanilla = apply_fire_escape_key_fix(7, desc.event_list, false);
    let enhanced = apply_fire_escape_key_fix(7, desc.event_list, true);
    let same_len =
        vanilla.len() == desc.event_list.len() && enhanced.len() == desc.event_list.len();
    let vanilla_unchanged = vanilla.as_ref() == desc.event_list;
    let passed = same_len && vanilla_unchanged;
    ProgressionFlagCheckEntry {
        check_id: "apart_fire_escape_key_toggle".to_string(),
        description: "Stage 7 fire escape key Event_List respects Vanilla PS2 vs SH2:EE toggle"
            .to_string(),
        passed,
        detail: format!(
            "len={}, vanilla_unchanged={vanilla_unchanged}",
            desc.event_list.len()
        ),
    }
}

/// Check 5: Apartments Lobby (`flag 25`) & Blue Creek (`flag 26`) hide map models `0x19` / `0x6e`.
fn check_apartment_map_model_flags() -> ProgressionFlagCheckEntry {
    let mut dispatcher = StageEventDispatcher::default();
    let mut flags = EventFlags::default();
    let mut rng = Sh2Rng::new(1);

    let ctx_ap22 = StageHookContext {
        stage: StageId::ApartStair,
        room_id: 0x10,
        dt: 1.0 / 60.0,
        player_pos: [0.0; 3],
        player_rot_y: 0.0,
        active_sounds: [0; 4],
    };
    let out_before = dispatcher.on_all_time(&ctx_ap22, &mut flags, &mut rng);
    let shown_before = out_before
        .model_states
        .iter()
        .any(|m| m.model_id == 0x19 && m.state == 0);

    flags.set(25, true);
    let out_after = dispatcher.on_all_time(&ctx_ap22, &mut flags, &mut rng);
    let hidden_after = out_after
        .model_states
        .iter()
        .any(|m| m.model_id == 0x19 && m.state == -1);

    let ctx_bc = StageHookContext {
        room_id: 0x20,
        ..ctx_ap22
    };
    flags.set(26, true);
    let out_bc = dispatcher.on_all_time(&ctx_bc, &mut flags, &mut rng);
    let hidden_bc = out_bc
        .model_states
        .iter()
        .any(|m| m.model_id == 0x6e && m.state == -1);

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
    apply_post_demo_stage_flags(2, &mut flags);
    apply_post_demo_stage_flags(3, &mut flags);
    apply_post_demo_stage_flags(6, &mut flags);
    apply_post_demo_stage_flags(9, &mut flags);
    apply_post_demo_stage_flags(14, &mut flags);

    let ok_tenbou = flags.get(1504) && flags.get(1553);
    let ok_haka = flags.get(STG4_FLAG_ANGELA_MET);
    let ok_battle =
        flags.get(STG5_FLAG_FIRST_BATTLE_STARTED) && flags.get(STG5_FLAG_FIRST_BATTLE_ACTIVE);
    let ok_kagikeri = flags.get(67);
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
    fn all_declarative_progression_flag_checks_pass() {
        let summary = audit_progression_flags();
        assert_eq!(summary.failed_count, 0, "Failures: {:?}", summary.entries);
        assert_eq!(summary.passed_count, summary.total_checks);
        assert!(summary.total_checks >= 6);
    }
}
