//! SH2-421 — 1:1 Retail PC `DAT_0079b830` (`can_quicksave`) & `FUN_0044c630` parity tests.
//!
//! Verifies all 7 retail PC boss/sequence lock/unlock pairs, the 7 forbidden stages
//! (`27, 37, 48..=52`), `DAT_01fb8117` dying/dead latch, and `save_anywhere` Options gating.

use sh2_core::campaign::cutscene_handoff::apply_post_demo_stage_effects;
use sh2_core::campaign::stage_runtime::tick_stage_runtime;
use sh2_core::campaign::{
    can_pause_quicksave, evaluate_pause_quicksave, is_quicksave_forbidden_stage, CampaignEffects,
    QUICKSAVE_FORBIDDEN_STAGES,
};
use sh2_core::events::stagemdl::{StageModelManager, FLAG_LABYRINTH_ELEVATOR_CLOSE};
use sh2_core::events::stageparts::StagePartsState;
use sh2_core::events::PROG_KEY_A;
use sh2_core::scenario::{ScenarioKind, ScenarioState};
use sh2_core::simulation::SimulationCore;

/// Helper: run a single stage program to completion (sending `PROG_KEY_A` each tick to dismiss
/// any blocking message) and apply `take_set_can_quicksave()` to `sim.scenario.can_quicksave`.
fn run_prog_to_completion(sim: &mut SimulationCore, stage: u8, prog_no: u8) {
    let scen = &mut sim.scenario;
    scen.prog_runner.start(stage, prog_no, 0);
    for _ in 0..8 {
        let running = scen.prog_runner.tick(
            PROG_KEY_A,
            0,
            1.0 / 60.0,
            &mut scen.flags,
            &mut scen.puzzle_state,
            &mut scen.inventory_mgr,
            &mut scen.cutaway_overlay,
            scen.riddle_difficulty,
        );
        if let Some(allow) = scen.prog_runner.take_set_can_quicksave() {
            scen.can_quicksave = allow;
        }
        if !running {
            break;
        }
    }
    assert!(
        !sim.scenario.prog_runner.is_running(),
        "stage {stage} ev_prog[{prog_no}] should finish within 8 ticks"
    );
}

#[test]
fn sh2_421_default_can_quicksave_matches_retail_data_init() {
    // Retail PC `.data` `0x0079b830` (file offset `0x39b830`) initializes to `1`.
    let main_scen = ScenarioState::new(ScenarioKind::LetterFromSilentHeaven);
    let bfw_scen = ScenarioState::new(ScenarioKind::BornFromAWish);
    assert!(main_scen.can_quicksave);
    assert!(bfw_scen.can_quicksave);
}

#[test]
fn sh2_421_fun_0044c630_forbidden_stages_dying_latch_and_options_toggle() {
    // Exact 7 stages checked in `FUN_0044c630` (`0x0044c645..0x0044c665`).
    assert_eq!(QUICKSAVE_FORBIDDEN_STAGES, [27, 37, 48, 49, 50, 51, 52]);
    for stage in 1..=58u16 {
        let forbidden = QUICKSAVE_FORBIDDEN_STAGES.contains(&stage);
        assert_eq!(is_quicksave_forbidden_stage(stage), forbidden);
        // With `can_quicksave = true`, `save_anywhere = true`, alive:
        assert_eq!(can_pause_quicksave(true, stage, false, true), !forbidden);
        // With `save_anywhere = false` (strict 1:1 PS2 mode): always false.
        assert!(!can_pause_quicksave(true, stage, false, false));
        // With `can_quicksave = false` (`DAT_0079b830 == 0`): always false.
        assert!(!can_pause_quicksave(false, stage, false, true));
    }

    // `0x0044c63b`: `if (DAT_01fb8117 != 0) DAT_0079b830 = 0;`
    let mut flag = true;
    assert!(!evaluate_pause_quicksave(&mut flag, 3, true, true));
    assert!(
        !flag,
        "dying/dead player must latch DAT_0079b830 = 0 (0x0044c63b)"
    );
    // Remains locked even after `player_dying_or_dead` clears until reset (e.g. New Game / Load).
    assert!(!evaluate_pause_quicksave(&mut flag, 3, false, true));
}

#[test]
fn sh2_421_stage_44_twin_ph_lock_and_demo_85_unlock_e2e() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 44;
    assert!(sim.scenario.can_quicksave);
    assert!(evaluate_pause_quicksave(
        &mut sim.scenario.can_quicksave,
        sim.scenario.current_stage,
        false,
        true
    ));

    // Stage 44 `ev_prog[1]` (`0x00575e80`, `0x00575f7b`): Twin PH intro locks `DAT_0079b830 = 0`.
    run_prog_to_completion(&mut sim, 44, 1);
    assert!(!sim.scenario.can_quicksave);
    assert!(!evaluate_pause_quicksave(
        &mut sim.scenario.can_quicksave,
        sim.scenario.current_stage,
        false,
        true
    ));

    // Post-`demo 84` effects also enforce `can_quicksave = false`.
    let mut fx84 = CampaignEffects::default();
    sim.scenario.can_quicksave = true;
    apply_post_demo_stage_effects(84, &mut sim, &mut fx84);
    assert!(!sim.scenario.can_quicksave);

    // Stage 44 `ev_prog[2]` (`0x00576030`) requests `demo 85` but must NOT unlock until `demo 85` finishes.
    run_prog_to_completion(&mut sim, 44, 2);
    assert!(
        !sim.scenario.can_quicksave,
        "can_quicksave must remain locked until demo 85 (red_ceo) finishes"
    );

    // Post-`demo 85` effects (`0x005760e6`): restores `DAT_0079b830 = 1`.
    let mut fx85 = CampaignEffects::default();
    apply_post_demo_stage_effects(85, &mut sim, &mut fx85);
    assert!(sim.scenario.can_quicksave);
    assert!(evaluate_pause_quicksave(
        &mut sim.scenario.can_quicksave,
        sim.scenario.current_stage,
        false,
        true
    ));
}

#[test]
fn sh2_421_all_other_retail_stage_lock_unlock_pairs() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);

    // Stage 12 Blue Creek PH Boss: `ev_prog[5]` (`0x00596076`) -> `0`, `ev_prog[7]` (`0x00596365`) -> `1`.
    run_prog_to_completion(&mut sim, 12, 5);
    assert!(!sim.scenario.can_quicksave);
    run_prog_to_completion(&mut sim, 12, 7);
    assert!(sim.scenario.can_quicksave);

    // Stage 21 Hospital Roof Ambush: `ev_prog[6]` (`0x0058d0eb`) -> `0`, `ev_prog[3]` (`0x0058cb90`) -> `1`.
    run_prog_to_completion(&mut sim, 21, 6);
    assert!(!sim.scenario.can_quicksave);
    run_prog_to_completion(&mut sim, 21, 3);
    assert!(sim.scenario.can_quicksave);

    // Stage 22 Flesh Lips / Otherworld: `ev_prog[1]` (`0x0058b505`) -> `0`, `ev_prog[4]` (`0x0058b922`) -> `1`.
    run_prog_to_completion(&mut sim, 22, 1);
    assert!(!sim.scenario.can_quicksave);
    run_prog_to_completion(&mut sim, 22, 4);
    assert!(sim.scenario.can_quicksave);

    // Stage 35 Abstract Daddy Boss: `ev_prog[3]` (`0x00580c7f`) -> `0`, `ev_prog[4]` (`0x00580fae`) -> `1`.
    run_prog_to_completion(&mut sim, 35, 3);
    assert!(!sim.scenario.can_quicksave);
    run_prog_to_completion(&mut sim, 35, 4);
    assert!(sim.scenario.can_quicksave);

    // Stage 38 Toluca Lake Rowboat: `ev_prog[1]` / `demo 76` (`0x0057dbff`) -> `0`, `demo 77` (`0x0057dd27`) -> `1`.
    sim.scenario.current_stage = 38;
    run_prog_to_completion(&mut sim, 38, 1);
    assert!(!sim.scenario.can_quicksave);
    let mut fx77 = CampaignEffects::default();
    apply_post_demo_stage_effects(77, &mut sim, &mut fx77);
    assert!(sim.scenario.can_quicksave);
}

#[test]
fn sh2_421_stage_34_labyrinth_elevator_descent_locks_and_arrival_unlocks() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 34;
    let mut parts = StagePartsState::default();
    let mut models = StageModelManager::new();
    let mut effects = CampaignEffects::default();

    // Idle before descent starts (`descending == false`): must leave `can_quicksave == true` untouched.
    tick_stage_runtime(
        &mut sim,
        &mut parts,
        &mut models,
        34,
        66,
        1.0,
        false,
        &[],
        &[],
        &mut effects,
    );
    assert!(
        sim.scenario.can_quicksave,
        "Idle Labyrinth elevator before descent must not lock can_quicksave"
    );

    sim.scenario.flags.set(FLAG_LABYRINTH_ELEVATOR_CLOSE, true);
    // `flag(313)` (`0x02000000` in `DAT_01f7aa04`, `FUN_00582d60` `0x00583159`): elevator descending.
    sim.scenario.flags.set(313, true);
    models.start_labyrinth_elevator_descent();

    // Mid-descent tick (`0x00583159`): `DAT_0079b830 = 0`.
    tick_stage_runtime(
        &mut sim,
        &mut parts,
        &mut models,
        34,
        66,
        1.0,
        false,
        &[],
        &[],
        &mut effects,
    );
    assert!(
        !sim.scenario.can_quicksave,
        "Labyrinth elevator descent must lock can_quicksave (0x00583159)"
    );

    // Advance at authentic 60 Hz past `-45600.0 mm` arrival (`0x005831ba`): `DAT_0079b830 = 1`.
    for _ in 0..6_000 {
        tick_stage_runtime(
            &mut sim,
            &mut parts,
            &mut models,
            34,
            66,
            1.0 / 60.0,
            false,
            &[],
            &[],
            &mut effects,
        );
        if models.labyrinth_elevator.arrived {
            break;
        }
    }
    assert!(
        sim.scenario.can_quicksave,
        "Labyrinth elevator arrival must restore can_quicksave (0x005831ba)"
    );

    // Subsequent idle tick after arrival (`descending == false`): stays `true`.
    tick_stage_runtime(
        &mut sim,
        &mut parts,
        &mut models,
        34,
        66,
        1.0,
        false,
        &[],
        &[],
        &mut effects,
    );
    assert!(
        sim.scenario.can_quicksave,
        "Post-arrival idle Labyrinth elevator must keep can_quicksave == true"
    );
}
