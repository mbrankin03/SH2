//! Live end-to-end tests for Boss Tour `[Home]` instant defeat / transition (`SH2-451`).
//!
//! Exercises `trigger_boss_tour_instant_defeat` -> live `AiSubsystem::update` (real skeletal clip
//! completion, retreat/escape/suicide movement, and timers) -> `consume_boss_events()` ->
//! `apply_boss_events()` -> `ev_prog` across ALL 7 Boss Tour stops (including Mary Phase 1 ->
//! Phase 2 -> Ending), plus strict `QaTourPlaylistKind::Bosses` gating.

use glam::Vec3;
use sh2_core::ai::creatures::pyramid_head::RedState;
use sh2_core::ai::creatures::twin_pyramid_head::OniState;
use sh2_core::ai::{ActiveEnemy, AiBossEvents, AiSubsystem};
use sh2_core::config::RiddleDifficulty;
use sh2_core::effects::{StairwellWaterDrainState, WATER_30_DRAIN_MAX_OFFSET_MM};
use sh2_core::events::stage_programs::endings::MARY_PHASE2_SPAWN_POS_MM;
use sh2_core::events::EventFlags;
use sh2_core::inventory::InventoryManager;
use sh2_core::scenario::{ScenarioKind, ScenarioState};
use sh2_debug::{QaTourPlaylistKind, QaTourSession};

use crate::qa_tour_hud::boss_status::{
    compute_boss_tour_status_line, fast_forward_boss_tour_timer, trigger_boss_tour_instant_defeat,
};

fn setup_boss_stop(stop_idx: usize) -> (QaTourSession, ScenarioState, AiSubsystem) {
    let mut session = QaTourSession::new(QaTourPlaylistKind::Bosses);
    session.jump(stop_idx).expect("valid boss tour stop index");
    let stop = session.current();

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
    (session, scenario, ai)
}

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

fn step_ai_until(
    ai: &mut AiSubsystem,
    scenario: &mut ScenarioState,
    player_pos: Vec3,
    player_yaw: f32,
    max_ticks: usize,
    predicate: impl Fn(&ScenarioState, &AiBossEvents) -> bool,
) -> AiBossEvents {
    let dt = 1.0 / 60.0;
    let mut acc = AiBossEvents::default();
    for _ in 0..max_ticks {
        ai.update(player_pos, player_yaw, true, false, false, dt);
        let ev = ai.consume_boss_events();
        scenario.apply_boss_events(&ev);
        acc.ph_battle_end_started |= ev.ph_battle_end_started;
        acc.ph_battle_end_complete |= ev.ph_battle_end_complete;
        acc.flesh_lips_battle_cleared |= ev.flesh_lips_battle_cleared;
        acc.abstract_daddy_defeated |= ev.abstract_daddy_defeated;
        acc.eddie_room1_escaped |= ev.eddie_room1_escaped;
        acc.eddie_room2_dead |= ev.eddie_room2_dead;
        acc.twin_ph_suicide_ready |= ev.twin_ph_suicide_ready;
        acc.mary_phase1_cleared |= ev.mary_phase1_cleared;
        acc.mary_ending_triggered |= ev.mary_ending_triggered;
        if predicate(scenario, &acc) {
            return acc;
        }
    }
    acc
}

#[test]
fn non_boss_tours_ignore_home_insert_and_boss_status_line() {
    let scenario = ScenarioState::new(ScenarioKind::LetterFromSilentHeaven);
    let mut ai = AiSubsystem::default();
    for sp in QaTourPlaylistKind::Bosses.stops()[0].scripted_boss_spawns {
        ai.apply_scripted_enemy_spawn(sp);
    }
    for kind in [
        QaTourPlaylistKind::Campaign,
        QaTourPlaylistKind::Town,
        QaTourPlaylistKind::Cutscenes,
        QaTourPlaylistKind::Hotel,
    ] {
        let session = QaTourSession::new(kind);
        assert!(compute_boss_tour_status_line(&session, &scenario, &ai).is_none());
        assert!(!fast_forward_boss_tour_timer(&session, &mut ai));
        assert!(!trigger_boss_tour_instant_defeat(&session, &mut ai));
    }
}

#[test]
fn sh2_451_home_hotkey_drives_real_live_handoff_across_all_seven_boss_stops() {
    // Stop 1: Pyramid Head Stairwell (`ap88`, Stage 12)
    let (s1, mut sc1, mut ai1) = setup_boss_stop(0);
    assert!(trigger_boss_tour_instant_defeat(&s1, &mut ai1));
    let james_back = Vec3::new(99_800.0, -1_705.0, -101_000.0);
    let ev1_start = step_ai_until(&mut ai1, &mut sc1, james_back, 0.0, 10, |sc, _| {
        sc.has_flag(144)
    });
    assert!(ev1_start.ph_battle_end_started);
    assert!(sc1.has_flag(144));
    assert!(matches!(
        &ai1.enemies[0].controller,
        ActiveEnemy::PyramidHead(p) if p.state == RedState::Leave
    ));
    // Pressing [Home] again while already in `Leave` must NOT disrupt PH's retreat.
    assert!(!trigger_boss_tour_instant_defeat(&s1, &mut ai1));
    let (_, _, _) = run_stage_prog(&mut sc1, 12, 6, Some(145));
    assert!(sc1.has_flag(145));
    let ev1_done = step_ai_until(&mut ai1, &mut sc1, james_back, 0.0, 3_000, |sc, _| {
        sc.has_flag(146)
    });
    assert!(ev1_done.ph_battle_end_complete);
    assert!(sc1.has_flag(146));
    let (_, _, d1) = run_stage_prog(&mut sc1, 12, 7, None);
    assert_eq!(d1[0].kind, 0x0208);
    assert_eq!(d1[0].id, 8);
    assert!(sc1.has_flag(147));
    let mut drain = StairwellWaterDrainState::default();
    let (y_off, finished) = drain.step(12.0, sc1.has_flag(147), false);
    assert!(finished);
    assert_eq!(y_off, WATER_30_DRAIN_MAX_OFFSET_MM);

    // Stop 2: Flesh Lips (`hp37`, Stage 22)
    let (s2, mut sc2, mut ai2) = setup_boss_stop(1);
    let (pos2, yaw2) = s2.current().resolve_spawn_pose();
    assert!(trigger_boss_tour_instant_defeat(&s2, &mut ai2));
    assert_eq!(
        compute_boss_tour_status_line(&s2, &sc2, &ai2).as_deref(),
        Some("FLESH LIPS DEFEATED - HANDOFF ACTIVE")
    );
    let ev2 = step_ai_until(&mut ai2, &mut sc2, Vec3::from(pos2), yaw2, 600, |sc, _| {
        sc.has_flag(210)
    });
    assert!(ev2.flesh_lips_battle_cleared);
    assert!(sc2.has_flag(210));
    let (demo2_3, _, d2) = run_stage_prog(&mut sc2, 22, 3, Some(211));
    assert_eq!(demo2_3, Some(42));
    assert_eq!(d2.len(), 3);
    let (demo2_4, _, _) = run_stage_prog(&mut sc2, 22, 4, Some(212));
    assert_eq!(demo2_4, Some(43));
    assert!(sc2.has_flag(214));
    assert_eq!(
        compute_boss_tour_status_line(&s2, &sc2, &ai2).as_deref(),
        Some("BOSS CLEARED")
    );
    sc2.current_room = "hp170".to_string();
    assert_eq!(
        compute_boss_tour_status_line(&s2, &sc2, &ai2).as_deref(),
        Some("BOSS CLEARED (hp170 - PgDn for Next Stop)")
    );

    // Stop 3: Abstract Daddy (`ps97`, Stage 35)
    let (s3, mut sc3, mut ai3) = setup_boss_stop(2);
    let (pos3, yaw3) = s3.current().resolve_spawn_pose();
    assert!(trigger_boss_tour_instant_defeat(&s3, &mut ai3));
    assert_eq!(
        compute_boss_tour_status_line(&s3, &sc3, &ai3).as_deref(),
        Some("ABSTRACT DADDY DEFEATED - HANDOFF ACTIVE")
    );
    // `LastMove` plays at authentic `0.125x` boss-death slow-motion blur (`en_pap.c:830`).
    let ev3 = step_ai_until(
        &mut ai3,
        &mut sc3,
        Vec3::from(pos3),
        yaw3,
        1_500,
        |sc, _| sc.has_flag(334),
    );
    assert!(ev3.abstract_daddy_defeated);
    assert!(sc3.has_flag(334));
    let (demo3, _, d3) = run_stage_prog(&mut sc3, 35, 4, Some(335));
    assert_eq!(demo3, Some(68));
    assert_eq!(d3[0].id, 0x0d);
    assert!(sc3.has_flag(335));

    // Stop 4: Eddie Phase 1 (`ps189`, Stage 37)
    let (s4, mut sc4, mut ai4) = setup_boss_stop(3);
    let (pos4, yaw4) = s4.current().resolve_spawn_pose();
    assert!(trigger_boss_tour_instant_defeat(&s4, &mut ai4));
    assert_eq!(
        compute_boss_tour_status_line(&s4, &sc4, &ai4).as_deref(),
        Some("EDDIE P1 ESCAPING - HANDOFF ACTIVE")
    );
    let ev4 = step_ai_until(&mut ai4, &mut sc4, Vec3::from(pos4), yaw4, 900, |sc, _| {
        sc.has_flag(373)
    });
    assert!(ev4.eddie_room1_escaped);
    assert!(sc4.has_flag(373));
    let (demo4, _, d4) = run_stage_prog(&mut sc4, 37, 2, Some(376));
    assert_eq!(demo4, Some(73));
    assert_eq!(d4[0].id, 0x0e);
    assert!(sc4.has_flag(376));

    // Stop 5: Eddie Phase 2 (`ps193`, Stage 37)
    let (s5, mut sc5, mut ai5) = setup_boss_stop(4);
    let (pos5, yaw5) = s5.current().resolve_spawn_pose();
    assert!(trigger_boss_tour_instant_defeat(&s5, &mut ai5));
    assert_eq!(
        compute_boss_tour_status_line(&s5, &sc5, &ai5).as_deref(),
        Some("EDDIE P2 DEFEATED - HANDOFF ACTIVE")
    );
    let ev5 = step_ai_until(&mut ai5, &mut sc5, Vec3::from(pos5), yaw5, 600, |sc, _| {
        sc.has_flag(374)
    });
    assert!(ev5.eddie_room2_dead);
    assert!(sc5.has_flag(374));
    let (demo5, _, d5) = run_stage_prog(&mut sc5, 37, 4, Some(378));
    assert_eq!(demo5, Some(75));
    assert_eq!(d5[0].id, 0x0e);
    assert!(sc5.has_flag(378));
    assert!(sc5.has_flag(626));

    // Stop 6: Twin Pyramid Heads (`ru25`, Stage 44)
    let (s6, mut sc6, mut ai6) = setup_boss_stop(5);
    let (pos6, yaw6) = s6.current().resolve_spawn_pose();
    assert!(trigger_boss_tour_instant_defeat(&s6, &mut ai6));
    let ev6 = step_ai_until(
        &mut ai6,
        &mut sc6,
        Vec3::from(pos6),
        yaw6,
        2_400,
        |sc, _| sc.has_flag(483),
    );
    assert!(matches!(
        &ai6.enemies[0].controller,
        ActiveEnemy::TwinPyramidHead(t) if t.state == OniState::Suicide
    ));
    assert!(ev6.twin_ph_suicide_ready);
    assert!(sc6.has_flag(483));
    let (demo6, _, d6) = run_stage_prog(&mut sc6, 44, 2, Some(484));
    assert_eq!(demo6, Some(85));
    assert_eq!(d6.len(), 2);
    assert!(sc6.has_flag(484));

    // Stop 7: Mary / Maria Final Boss (`ru73`, Stage 48) — Phase 1 -> Phase 2 -> Ending
    let (s7, mut sc7, mut ai7) = setup_boss_stop(6);
    let (pos7, yaw7) = s7.current().resolve_spawn_pose();
    assert!(trigger_boss_tour_instant_defeat(&s7, &mut ai7));
    assert_eq!(
        compute_boss_tour_status_line(&s7, &sc7, &ai7).as_deref(),
        Some("MARY P1 DEFEATED - DEMO 87 HANDOFF")
    );
    let ev7_p1 = step_ai_until(&mut ai7, &mut sc7, Vec3::from(pos7), yaw7, 120, |sc, _| {
        sc.has_flag(506)
    });
    assert!(ev7_p1.mary_phase1_cleared);
    assert!(sc7.has_flag(506));
    let (demo7, spawns7, _) = run_stage_prog(&mut sc7, 48, 2, Some(507));
    assert_eq!(demo7, Some(87));
    assert_eq!(spawns7[0].sub_type, 0x0d);
    assert_eq!(spawns7[0].position_mm, MARY_PHASE2_SPAWN_POS_MM);
    assert!(sc7.has_flag(507));

    // Spawn Phase 2 Mary and press [Home] a second time -> 120-tick fadeout -> `flag(508)`.
    ai7.clear_enemies();
    ai7.apply_scripted_enemy_spawn(&spawns7[0]);
    assert_eq!(
        compute_boss_tour_status_line(&s7, &sc7, &ai7).as_deref(),
        Some("MARY P2 FLOOR EXECUTION ([Home] Defeat)")
    );
    assert!(trigger_boss_tour_instant_defeat(&s7, &mut ai7));
    assert_eq!(
        compute_boss_tour_status_line(&s7, &sc7, &ai7).as_deref(),
        Some("MARY P2 FINISHED - ENDING HANDOFF")
    );
    let ev7_p2 = step_ai_until(&mut ai7, &mut sc7, Vec3::from(pos7), yaw7, 180, |sc, _| {
        sc.has_flag(508)
    });
    assert!(ev7_p2.mary_ending_triggered);
    assert!(sc7.has_flag(508));
    assert_eq!(
        compute_boss_tour_status_line(&s7, &sc7, &ai7).as_deref(),
        Some("BOSS CLEARED")
    );
}
