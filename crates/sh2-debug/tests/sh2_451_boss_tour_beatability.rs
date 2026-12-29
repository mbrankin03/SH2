//! End-to-end automated beatability verification for all 7 Boss Tour stops (`SH2-451`).
//!
//! Drives live `EnemyActor::receive_hit_with_overflow_and_rng` -> `update` ->
//! `AiSubsystem::consume_boss_events()` -> `ScenarioState::apply_boss_events()` -> `ev_prog`
//! dispatch, verifying spawn IDs, `sub_type` values, anti-retrigger `EventFlags`, Stage 37
//! connecting doors (`0x0429`, `0x0438`) before defeat flags, `StairwellWaterDrainState`, and Mary
//! Phase 2 retail Y coordinate (`sh2pc.exe` VA `0x007b1420` = `-16005.0`).

use glam::Vec3;
use sh2_core::ai::creatures::abstract_daddy::PapState;
use sh2_core::ai::creatures::eddie::EdbState;
use sh2_core::ai::creatures::flesh_lips::IkeState;
use sh2_core::ai::creatures::mary::BosState;
use sh2_core::ai::creatures::pyramid_head::RedState;
use sh2_core::ai::creatures::twin_pyramid_head::OniState;
use sh2_core::ai::sensory::{DifficultyLevel, PerceivableTarget, RoomLighting};
use sh2_core::ai::{ActiveEnemy, AiSubsystem};
use sh2_core::campaign::evaluate_stage_model_props;
use sh2_core::combat::attack_list::get_attack_spec;
use sh2_core::config::RiddleDifficulty;
use sh2_core::effects::{StairwellWaterDrainState, WATER_30_DRAIN_MAX_OFFSET_MM};
use sh2_core::events::stage_programs::endings::MARY_PHASE2_SPAWN_POS_MM;
use sh2_core::events::EventFlags;
use sh2_core::inventory::InventoryManager;
use sh2_core::scenario::{ScenarioKind, ScenarioState};
use sh2_debug::STOPS_BOSSES;

fn run_stage_prog(
    scenario: &mut ScenarioState,
    stage: u16,
    prog_no: u8,
    completion_flag: Option<u16>,
) -> (
    Option<u32>,
    Vec<sh2_core::campaign::ScriptedEnemySpawn>,
    Vec<sh2_core::campaign::ScriptedEnemyDespawn>,
) {
    let mut inv = InventoryManager::new();
    scenario
        .prog_runner
        .start(stage as u8, prog_no, completion_flag.unwrap_or(0));
    let mut req_demo = None;
    let mut spawns = Vec::new();
    let mut despawns = Vec::new();
    for _ in 0..8 {
        if !scenario.prog_runner.is_running() {
            break;
        }
        let mut flags = scenario.flags.clone();
        let mut puzzle = scenario.puzzle_state;
        let mut overlay = scenario.cutaway_overlay.clone();
        scenario.prog_runner.tick(
            0,
            0,
            1.0 / 60.0,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            RiddleDifficulty::Normal,
        );
        scenario.flags = flags;
        scenario.puzzle_state = puzzle;
        scenario.cutaway_overlay = overlay;
        if let Some(d) = scenario.prog_runner.take_requested_demo() {
            req_demo = Some(d);
        }
        spawns.extend(scenario.prog_runner.scripted_enemy_spawns().iter().copied());
        despawns.extend(
            scenario
                .prog_runner
                .scripted_enemy_despawns()
                .iter()
                .copied(),
        );
    }
    (req_demo, spawns, despawns)
}

fn setup_stop(idx: usize) -> (ScenarioState, AiSubsystem) {
    let stop = &STOPS_BOSSES[idx];
    let mut scenario = ScenarioState::new(ScenarioKind::LetterFromSilentHeaven);
    scenario.flags = EventFlags::default();
    scenario.reset_transient_runtime();
    for &f in stop.pre_set_flags {
        scenario.flags.set(f, true);
    }
    scenario.current_stage = stop.stage_id;
    let mut ai = AiSubsystem::default();
    for sp in stop.scripted_boss_spawns {
        ai.apply_scripted_enemy_spawn(sp);
    }
    (scenario, ai)
}

fn rifle_hit_until_zero_hp(ai: &mut AiSubsystem, idx: usize) {
    let rifle = get_attack_spec(6).expect("hunting rifle attack spec");
    for _ in 0..80 {
        if ai.enemies[idx].controller.health() <= 0.0 {
            break;
        }
        ai.enemies[idx].stats_mut().reset_multi_hit_if_idle();
        ai.enemies[idx].receive_hit_with_overflow_and_rng(
            rifle,
            [0.0, 1.0],
            DifficultyLevel::Normal,
            0.5,
        );
    }
    assert!(
        ai.enemies[idx].controller.health() <= 0.0,
        "boss at idx {idx} must reach <= 0 HP under live rifle hits"
    );
}

#[test]
fn sh2_451_all_seven_boss_tour_stops_are_beatable_and_progress_cleanly() {
    assert_eq!(STOPS_BOSSES.len(), 7);
    let dt = 1.0 / 60.0;
    let dummy_target = PerceivableTarget::new(Vec3::ZERO, 0.0, false, false);

    // Stop 1: Pyramid Head Stairwell (`ap88`, Stage 12)
    let (mut sc1, mut ai1) = setup_stop(0);
    assert_eq!(STOPS_BOSSES[0].id, "boss-ph-stairwell");
    assert_eq!(STOPS_BOSSES[0].scripted_boss_spawns[0].id, 8);
    assert!(
        sc1.has_flag(143),
        "flag(143) must block door [0] demo 19 re-trigger"
    );
    if let ActiveEnemy::PyramidHead(p) = &mut ai1.enemies[0].controller {
        p.stairwell_timer_ticks = 1.0;
        p.position = Vec3::new(99_800.0, -1_705.0, -99_500.0);
    }
    let target_back =
        PerceivableTarget::new(Vec3::new(99_800.0, -1_705.0, -99_600.0), 0.0, false, false);
    ai1.enemies[0].controller.update(
        &target_back,
        RoomLighting::NightLightOff,
        DifficultyLevel::Normal,
        dt,
    );
    ai1.enemies[0].controller.update(
        &target_back,
        RoomLighting::NightLightOff,
        DifficultyLevel::Normal,
        dt,
    );
    assert!(matches!(
        &ai1.enemies[0].controller,
        ActiveEnemy::PyramidHead(p) if p.state == RedState::Leave
    ));
    let ev1_start = ai1.consume_boss_events();
    assert!(ev1_start.ph_battle_end_started);
    sc1.apply_boss_events(&ev1_start);
    assert!(sc1.has_flag(144));
    let (_, _, _) = run_stage_prog(&mut sc1, 12, 6, Some(145));
    assert!(sc1.has_flag(145));
    if let ActiveEnemy::PyramidHead(p) = &mut ai1.enemies[0].controller {
        p.sub_state = 9;
        p.position = sh2_core::ai::creatures::pyramid_head::RED_AP_BATTLE_END_POINTS[5];
    }
    ai1.enemies[0].controller.update(
        &target_back,
        RoomLighting::NightLightOff,
        DifficultyLevel::Normal,
        dt,
    );
    let ev1_done = ai1.consume_boss_events();
    assert!(ev1_done.ph_battle_end_complete);
    sc1.apply_boss_events(&ev1_done);
    assert!(sc1.has_flag(146));
    let (_, _, d1) = run_stage_prog(&mut sc1, 12, 7, None);
    assert_eq!(d1[0].kind, 0x0208);
    assert_eq!(d1[0].id, 8, "ev_prog[7] must despawn PH id=8");
    assert!(sc1.has_flag(147));
    let mut drain = StairwellWaterDrainState::default();
    let (y_off, finished) = drain.step(12.0, sc1.has_flag(147), false);
    assert!(finished);
    assert_eq!(y_off, WATER_30_DRAIN_MAX_OFFSET_MM);

    // Stop 2: Flesh Lips (`hp37`, Stage 22) — live hits through `boss_damage` -> `consume_boss_events`
    let (mut sc2, mut ai2) = setup_stop(1);
    assert_eq!(STOPS_BOSSES[1].id, "boss-flesh-lips");
    for f in [207, 208, 209, 521] {
        assert!(sc2.has_flag(f), "Flesh Lips must pre-set flag({f})");
    }
    let lips_count = ai2.enemies.len();
    assert!(lips_count >= 1);
    for i in 0..lips_count {
        if let ActiveEnemy::FleshLips(f) = &mut ai2.enemies[i].controller {
            f.state = IkeState::Chase;
            f.sub_state = 0;
        }
        rifle_hit_until_zero_hp(&mut ai2, i);
        if let ActiveEnemy::FleshLips(f) = &mut ai2.enemies[i].controller {
            f.position = Vec3::new(-140_600.0, 0.0, -20_000.0);
            f.anim_finished = true;
            f.state = IkeState::Dead;
            f.sub_state = if i + 1 == lips_count { 2 } else { 1 };
        }
    }
    let mut ev2 = sh2_core::ai::AiBossEvents::default();
    for _ in 0..30 {
        for enemy in ai2.enemies.iter_mut().take(lips_count) {
            if let ActiveEnemy::FleshLips(f) = &mut enemy.controller {
                f.anim_finished = true;
            }
            enemy.controller.update(
                &dummy_target,
                RoomLighting::NightLightOff,
                DifficultyLevel::Normal,
                dt,
            );
        }
        let step_ev = ai2.consume_boss_events();
        ev2.flesh_lips_battle_cleared |= step_ev.flesh_lips_battle_cleared;
        if ev2.flesh_lips_battle_cleared {
            break;
        }
    }
    assert!(ev2.flesh_lips_battle_cleared);
    sc2.apply_boss_events(&ev2);
    assert!(sc2.has_flag(210));
    let (demo2_3, _, _) = run_stage_prog(&mut sc2, 22, 3, Some(211));
    assert_eq!(demo2_3, Some(42));
    let (demo2_4, _, _) = run_stage_prog(&mut sc2, 22, 4, Some(212));
    assert_eq!(demo2_4, Some(43));
    assert!(sc2.has_flag(214));

    // Stop 3: Abstract Daddy (`ps97`, Stage 35) — live lethal hit -> `LastMove` -> `consume_boss_events`
    let (mut sc3, mut ai3) = setup_stop(2);
    assert_eq!(STOPS_BOSSES[2].id, "boss-abstract-daddy");
    assert_eq!(STOPS_BOSSES[2].scripted_boss_spawns[0].id, 0x0d);
    assert_eq!(STOPS_BOSSES[2].scripted_boss_spawns[0].sub_type, 6);
    for f in [633, 332, 333] {
        assert!(sc3.has_flag(f), "Abstract Daddy must pre-set flag({f})");
    }
    if let ActiveEnemy::AbstractDaddy(p) = &mut ai3.enemies[0].controller {
        p.state = PapState::Chase;
    }
    rifle_hit_until_zero_hp(&mut ai3, 0);
    if let ActiveEnemy::AbstractDaddy(p) = &mut ai3.enemies[0].controller {
        p.state = PapState::LastMove;
        p.anim_finished = true;
    }
    ai3.enemies[0].controller.update(
        &dummy_target,
        RoomLighting::NightLightOff,
        DifficultyLevel::Normal,
        dt,
    );
    let ev3 = ai3.consume_boss_events();
    assert!(ev3.abstract_daddy_defeated);
    sc3.apply_boss_events(&ev3);
    assert!(sc3.has_flag(334));
    let (demo3, _, d3) = run_stage_prog(&mut sc3, 35, 4, Some(335));
    assert_eq!(demo3, Some(68));
    assert_eq!(d3[0].id, 0x0d);

    // Stop 4: Eddie Phase 1 (`ps189`, Stage 37) — verify retail `id=0x0e` & door `0x0429` before win flag
    let (mut sc4, mut ai4) = setup_stop(3);
    assert_eq!(STOPS_BOSSES[3].id, "boss-eddie-1");
    assert_eq!(STOPS_BOSSES[3].scripted_boss_spawns[0].id, 0x0e);
    assert!(sc4.has_flag(375));
    assert!(!sc4.has_flag(376), "Eddie P1 must NOT pre-set flag(376)");
    assert!(
        evaluate_stage_model_props(37, &sc4.flags)
            .iter()
            .any(|p| p.kind == 0x0429),
        "door 0x0429 (b_d06.mdl) must remain visible in Stage 37 before flag(376)"
    );
    assert!(matches!(
        &ai4.enemies[0].controller,
        ActiveEnemy::Eddie(e) if e.phase == 0 && e.id == 0x0e
    ));
    rifle_hit_until_zero_hp(&mut ai4, 0);
    if let ActiveEnemy::Eddie(e) = &mut ai4.enemies[0].controller {
        e.state = EdbState::Escape2;
        e.sub_state = 0;
        e.position = sh2_core::ai::creatures::eddie::tables::EDB_ROOM1_DOOR_POS
            + Vec3::new(0.0, 0.0, -200.0);
        e.yaw = 0.0;
    }
    let mut ev4 = sh2_core::ai::AiBossEvents::default();
    for _ in 0..10 {
        ai4.enemies[0].controller.update(
            &dummy_target,
            RoomLighting::NightLightOff,
            DifficultyLevel::Normal,
            dt,
        );
        let step_ev = ai4.consume_boss_events();
        ev4.eddie_room1_escaped |= step_ev.eddie_room1_escaped;
        if ev4.eddie_room1_escaped {
            break;
        }
    }
    assert!(ev4.eddie_room1_escaped);
    sc4.apply_boss_events(&ev4);
    assert!(sc4.has_flag(373));
    let (demo4, _, d4) = run_stage_prog(&mut sc4, 37, 2, Some(376));
    assert_eq!(demo4, Some(73));
    assert_eq!(d4[0].id, 0x0e);

    // Stop 5: Eddie Phase 2 (`ps193`, Stage 37) — verify retail `id=0x0e`, door `0x0438`, live kill
    let (mut sc5, mut ai5) = setup_stop(4);
    assert_eq!(STOPS_BOSSES[4].id, "boss-eddie-2");
    assert_eq!(STOPS_BOSSES[4].scripted_boss_spawns[0].id, 0x0e);
    assert_eq!(STOPS_BOSSES[4].scripted_boss_spawns[0].sub_type, 6);
    assert!(sc5.has_flag(375));
    assert!(sc5.has_flag(376));
    assert!(sc5.has_flag(377));
    assert!(!sc5.has_flag(378), "Eddie P2 must NOT pre-set flag(378)");
    assert!(
        evaluate_stage_model_props(37, &sc5.flags)
            .iter()
            .any(|p| p.kind == 0x0438),
        "door 0x0438 (b_d10.mdl) must remain visible in Stage 37 before flag(378)"
    );
    assert!(matches!(
        &ai5.enemies[0].controller,
        ActiveEnemy::Eddie(e) if e.phase == 1 && e.id == 0x0e
    ));
    rifle_hit_until_zero_hp(&mut ai5, 0);
    if let ActiveEnemy::Eddie(e) = &mut ai5.enemies[0].controller {
        e.state = EdbState::Dead;
        e.sub_state = 0;
    }
    let mut ev5 = sh2_core::ai::AiBossEvents::default();
    for _ in 0..100 {
        ai5.enemies[0].controller.update(
            &dummy_target,
            RoomLighting::NightLightOff,
            DifficultyLevel::Normal,
            dt,
        );
        let step_ev = ai5.consume_boss_events();
        ev5.eddie_room2_dead |= step_ev.eddie_room2_dead;
        if ev5.eddie_room2_dead {
            break;
        }
    }
    assert!(ev5.eddie_room2_dead);
    sc5.apply_boss_events(&ev5);
    assert!(sc5.has_flag(374));
    let (demo5, _, d5) = run_stage_prog(&mut sc5, 37, 4, Some(378));
    assert_eq!(demo5, Some(75));
    assert_eq!(d5[0].id, 0x0e);
    assert!(sc5.has_flag(626));

    // Stop 6: Twin Pyramid Heads (`ru25`, Stage 44)
    let (mut sc6, mut ai6) = setup_stop(5);
    assert_eq!(STOPS_BOSSES[5].id, "boss-twin-ph");
    assert_eq!(ai6.enemies.len(), 2);
    assert_eq!(STOPS_BOSSES[5].scripted_boss_spawns[0].id, 0x0f);
    assert_eq!(STOPS_BOSSES[5].scripted_boss_spawns[1].id, 0x10);
    for enemy in ai6.enemies.iter_mut().take(2) {
        if let ActiveEnemy::TwinPyramidHead(t) = &mut enemy.controller {
            let (goal_pos, goal_yaw) =
                sh2_core::ai::creatures::twin_pyramid_head::ONI_SUICIDE_POINTS[t.twin_idx];
            t.survival_timer_sec = 0.01;
            t.position = goal_pos;
            t.yaw = goal_yaw;
        }
    }
    let mut ev6 = sh2_core::ai::AiBossEvents::default();
    for _ in 0..10 {
        ai6.update_filtered(dummy_target.position, 0.0, false, false, false, None, dt);
        let step_ev = ai6.consume_boss_events();
        ev6.twin_ph_suicide_ready |= step_ev.twin_ph_suicide_ready;
        if ev6.twin_ph_suicide_ready {
            break;
        }
    }
    assert!(matches!(
        &ai6.enemies[0].controller,
        ActiveEnemy::TwinPyramidHead(t) if t.state == OniState::Suicide
    ));
    assert!(ev6.twin_ph_suicide_ready);
    sc6.apply_boss_events(&ev6);
    assert!(sc6.has_flag(483));
    let (demo6, _, d6) = run_stage_prog(&mut sc6, 44, 2, Some(484));
    assert_eq!(demo6, Some(85));
    assert_eq!(d6.len(), 2);

    // Stop 7: Mary / Maria Final Boss (`ru73`, Stage 48) — live P1 + P2 hits -> `consume_boss_events`
    let (mut sc7, mut ai7) = setup_stop(6);
    assert_eq!(STOPS_BOSSES[6].id, "boss-mary-maria");
    for f in [503, 504, 505, 531] {
        assert!(sc7.has_flag(f), "Mary Boss must pre-set flag({f})");
    }
    if let ActiveEnemy::MaryBoss(m) = &mut ai7.enemies[0].controller {
        m.state = BosState::Approach;
    }
    rifle_hit_until_zero_hp(&mut ai7, 0);
    if let ActiveEnemy::MaryBoss(m) = &mut ai7.enemies[0].controller {
        m.state = BosState::Dead;
        m.sub_state = 0;
    }
    let mut ev7_p1 = sh2_core::ai::AiBossEvents::default();
    for _ in 0..70 {
        ai7.enemies[0].controller.update(
            &dummy_target,
            RoomLighting::NightLightOff,
            DifficultyLevel::Normal,
            dt,
        );
        let step_ev = ai7.consume_boss_events();
        ev7_p1.mary_phase1_cleared |= step_ev.mary_phase1_cleared;
        if ev7_p1.mary_phase1_cleared {
            break;
        }
    }
    assert!(ev7_p1.mary_phase1_cleared);
    sc7.apply_boss_events(&ev7_p1);
    assert!(sc7.has_flag(506));
    let (demo7, s7, _) = run_stage_prog(&mut sc7, 48, 2, Some(507));
    assert_eq!(demo7, Some(87));
    assert_eq!(s7[0].sub_type, 0x0d);
    assert_eq!(
        s7[0].position_mm, MARY_PHASE2_SPAWN_POS_MM,
        "Phase 2 spawn must match retail VA 0x007b1420"
    );
    assert_eq!(MARY_PHASE2_SPAWN_POS_MM[1], -16_005.0);

    // Spawn Mary Phase 2 (`sub_type = 0x0d`) and drive one live hit -> 120-tick fadeout -> `flag(508)`.
    ai7.clear_enemies();
    ai7.apply_scripted_enemy_spawn(&s7[0]);
    let rifle = get_attack_spec(6).expect("hunting rifle attack spec");
    ai7.enemies[0].receive_hit_with_overflow_and_rng(
        rifle,
        [0.0, 1.0],
        DifficultyLevel::Normal,
        0.5,
    );
    let mut ev7_p2 = sh2_core::ai::AiBossEvents::default();
    for _ in 0..130 {
        ai7.enemies[0].controller.update(
            &dummy_target,
            RoomLighting::NightLightOff,
            DifficultyLevel::Normal,
            dt,
        );
        let step_ev = ai7.consume_boss_events();
        ev7_p2.mary_ending_triggered |= step_ev.mary_ending_triggered;
        if ev7_p2.mary_ending_triggered {
            break;
        }
    }
    assert!(ev7_p2.mary_ending_triggered);
    sc7.apply_boss_events(&ev7_p2);
    assert!(sc7.has_flag(508));
}
