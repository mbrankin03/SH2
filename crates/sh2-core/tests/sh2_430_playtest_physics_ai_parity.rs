//! Deterministic golden-vector and retail `.cld`/`.map` live-pipeline parity tests for `SH2-430`:
//! 1. Notes 6, 25, 28 (`ap34`, `rr13`, `ru49`): James's `CollisionColumn` in `CombatArena`
//!    (`PlayerSetColumn_SetTarget` `SLUS_202.28` `0x00107d40` / `sh2pc.exe` `0x0052f110`:
//!    `y in [pos.y - 50.0, pos.y - 850.0]`, radius `175.0` mm) clears overhead lintel
//!    `ap34.cld` `wld[26]/[27]` and ceiling fixtures `rr13.cld` `col[4]` & `ru49.cld` `col[1]`.
//! 2. Note 13 (`ps66` Labyrinth Elevator): Stage 34 `tick_stage_runtime` runs the full
//!    `flag(312)` -> `0x4653`/`0x4654` -> `2.0 s` wait -> `flag(313)` -> auto-descent (without
//!    calling `start_labyrinth_elevator_descent()`) -> `b_ell.mdl` fixed at `Y = 0` with bone
//!    vibration -> `ps67..=ps69` shaft translations with `±3 mm` shake -> `-45600.0 mm` arrival
//!    -> `flag(314)` + `flag(29)` (when `flag(28)` set) + stop `0x4654` + `can_quicksave = true`
//!    -> gate opens past `292.5 mm` -> `flag(315)`.
//! 3. Notes 17-18 (`ru21` Burning Staircase): `sim_core` and `CombatArena` agree on `wld[8]`
//!    (`Z = -77454.5 - 175.0 = -77629.5`, zero 25 mm/frame ping-pong), and `0x3e` fire-wall
//!    `HurtRecoilState` (`sh2pc.exe` `FUN_005594b0` `0x005594b0`) locks forward stick input,
//!    moves `0.0` on entry, slides `-10.0 mm/tick` for 10 ticks @ 60 Hz (`-100.0 mm` total),
//!    then `0.0` thereafter.
//! 4. Note 7 (`ap92` Creeper Wall-Running): live `AiSubsystem::update_filtered_with_collision`
//!    triggers `enTYUCheckWall` (`SLUS_202.28` `0x001675f0`) pushback (`<= 100650.0 mm`) and
//!    outward yaw turnaround against `ap92.cld` `wld[2]` (`X = 100750.0`), and keeps the Creeper
//!    inside `wld[8]..=wld[2]` across 180 ticks.

use std::f32::consts::FRAC_PI_2;
use std::path::PathBuf;

use glam::Vec3;
use sh2_assets::formats::cld::parse_cld;
use sh2_assets::AssetPathResolver;
use sh2_core::ai::creatures::creeper::{CreeperController, TyuState};
use sh2_core::ai::{ActiveEnemy, AiSubsystem, EnemyActor};
use sh2_core::campaign::stage_runtime::tick_stage_runtime;
use sh2_core::campaign::CampaignEffects;
use sh2_core::collision::{
    CollisionWorld, JAMES_MOVE_RADIUS, PLAYER_MOVE_COL_Y_BOTTOM_OFFSET,
    PLAYER_MOVE_COL_Y_TOP_OFFSET,
};
use sh2_core::combat::{
    CombatArena, HurtRecoilState, FIRE_WALL_RECOIL_DURATION_SECS, FIRE_WALL_RECOIL_SPEED_MM_S,
};
use sh2_core::events::stagemdl::{
    StageModelKind, StageModelManager, FLAG_LABYRINTH_ELEVATOR_ARRIVAL_COND,
    FLAG_LABYRINTH_ELEVATOR_ARRIVAL_DONE, FLAG_LABYRINTH_ELEVATOR_CLOSE,
    FLAG_LABYRINTH_ELEVATOR_CLOSED_READY, FLAG_LABYRINTH_ELEVATOR_OPEN,
    FLAG_LABYRINTH_ELEVATOR_OPENED, LABYRINTH_ELEVATOR_BOTTOM_Y_MM, LABYRINTH_ELEVATOR_GATE_POS_MM,
    LABYRINTH_ELEVATOR_GATE_TRAVEL_MM, LABYRINTH_SHAFT_ROOM_IDS, SE_LABYRINTH_ELEVATOR_LOOP,
    SE_LABYRINTH_ELEVATOR_STOP, SE_LABYRINTH_GATE_CLOSE, SE_LABYRINTH_GATE_OPEN,
};
use sh2_core::events::stageparts::StagePartsState;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

fn resolve_bg_cld(rel: &str) -> Option<PathBuf> {
    let resolver = AssetPathResolver::resolve();
    let p = resolver.data_dir.join(rel);
    p.exists().then_some(p)
}

fn load_cld_world(rel: &str) -> Option<CollisionWorld> {
    let path = resolve_bg_cld(rel)?;
    let bytes = std::fs::read(path).ok()?;
    let cld = parse_cld(&bytes).ok()?;
    Some(CollisionWorld::from_cld(&cld))
}

#[test]
fn sh2_430_player_move_col_clears_ap34_lintel_and_rr13_ru49_ceiling_fixtures() {
    assert_eq!(PLAYER_MOVE_COL_Y_BOTTOM_OFFSET, -50.0);
    assert_eq!(PLAYER_MOVE_COL_Y_TOP_OFFSET, -850.0);
    assert_eq!(JAMES_MOVE_RADIUS, 175.0);

    let ai_default = AiSubsystem::default();
    assert_eq!(ai_default.player_radius_mm, JAMES_MOVE_RADIUS);

    // Note 6: `ap34.cld` doorway lintel `wld[26]/[27]` at `X = -21275..-21100`, `Y = -1200..-1000`.
    if let Some(ap34) = load_cld_world("bg/ap/ap34.cld") {
        let mut arena = CombatArena::new();
        assert_eq!(arena.ai.player_radius_mm, JAMES_MOVE_RADIUS);
        let mut pos = Vec3::new(-21_474.947, -5.0, 59_574.957);
        for _ in 0..30 {
            pos.x += 20.0;
            arena.player_position = pos;
            arena.resolve_character_separations_with_collision(Some(&ap34));
            assert!(
                (arena.player_position.x - pos.x).abs() < 1e-3,
                "ap34 lintel must not block James at x={} (pushed to {})",
                pos.x,
                arena.player_position.x
            );
            pos = arena.player_position;
        }
        assert!(
            pos.x > -20_900.0,
            "James must walk cleanly past ap34 lintel"
        );
    }

    // Note 25: `rr13.cld` ceiling fixture `col[4]` at `(-20000, -55000)`, `r = 100`, `y_bot = -1480`.
    if let Some(rr13) = load_cld_world("bg/rr/rr13.cld") {
        let mut arena = CombatArena::new();
        for x in (-20_300..=-19_700).step_by(50) {
            let p = Vec3::new(x as f32, -5.0, -55_000.0);
            arena.player_position = p;
            arena.resolve_character_separations_with_collision(Some(&rr13));
            assert!(
                (arena.player_position.x - p.x).abs() < 1e-3
                    && (arena.player_position.z - p.z).abs() < 1e-3,
                "rr13 col[4] ceiling fixture must not push James at {p:?}, got {:?}",
                arena.player_position
            );
        }
    }

    // Note 28: `ru49.cld` ceiling fixture `col[1]` at `(101007.5, -20010)`, `r = 110`, `y_bot = -1400`.
    if let Some(ru49) = load_cld_world("bg/ru/ru49.cld") {
        let mut arena = CombatArena::new();
        for x in (100_650..=101_350).step_by(50) {
            let p = Vec3::new(x as f32, 0.0, -20_010.0);
            arena.player_position = p;
            arena.resolve_character_separations_with_collision(Some(&ru49));
            assert!(
                (arena.player_position.x - p.x).abs() < 1e-3
                    && (arena.player_position.z - p.z).abs() < 1e-3,
                "ru49 col[1] ceiling fixture must not push James at {p:?}, got {:?}",
                arena.player_position
            );
        }
    }
}

#[test]
fn sh2_430_ps66_labyrinth_elevator_full_stage34_auto_descent_scroll_and_flags() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 34;
    sim.scenario.flags.set(FLAG_LABYRINTH_ELEVATOR_CLOSE, true);
    sim.scenario
        .flags
        .set(FLAG_LABYRINTH_ELEVATOR_ARRIVAL_COND, true);

    let mut parts = StagePartsState::default();
    let mut models = StageModelManager::new();
    let mut effects = CampaignEffects::default();

    let mut saw_gate_close_se = false;
    let mut saw_loop_spawn_se = false;
    let mut saw_flag_313 = false;
    let mut saw_flag_314 = false;
    let mut saw_flag_29 = false;
    let mut saw_flag_315 = false;
    let mut saw_loop_stop_se = false;
    let mut saw_arrived_se = false;
    let mut saw_gate_open_se = false;
    let mut saw_quicksave_lock = false;
    let mut saw_shaft_scroll_and_shake = false;
    let mut saw_gate_bone_jitter = false;
    let mut min_cabin_y = 0.0_f32;
    let mut max_abs_shake_x = 0.0_f32;

    // Step at authentic 60 Hz WITHOUT calling `start_labyrinth_elevator_descent()`.
    let dt = 1.0 / 60.0;
    for _tick in 0..7_200 {
        effects.stage_positional_sounds.clear();
        effects.adxt_looping_se_starts.clear();
        effects.adxt_looping_se_volumes.clear();
        effects.stop_sound_effects.clear();
        effects.room_translations.clear();
        tick_stage_runtime(
            &mut sim,
            &mut parts,
            &mut models,
            34,
            66,
            dt,
            false,
            &[],
            &[],
            &mut effects,
        );

        for &(se_id, vol) in &effects.adxt_looping_se_starts {
            if se_id as u16 == SE_LABYRINTH_ELEVATOR_LOOP {
                assert_eq!(vol, 0.0, "0x4654 must spawn silently (0x00582f40)");
                saw_loop_spawn_se = true;
            }
        }
        for cue in &effects.stage_positional_sounds {
            match cue.se_id as u16 {
                SE_LABYRINTH_GATE_CLOSE => saw_gate_close_se = true,
                SE_LABYRINTH_ELEVATOR_LOOP => {
                    panic!("0x4654 must direct-route via adxt_looping_se_starts (0x00582f40)")
                }
                SE_LABYRINTH_ELEVATOR_STOP => saw_arrived_se = true,
                SE_LABYRINTH_GATE_OPEN => saw_gate_open_se = true,
                _ => {}
            }
        }
        if effects
            .stop_sound_effects
            .contains(&u32::from(SE_LABYRINTH_ELEVATOR_LOOP))
        {
            saw_loop_stop_se = true;
        }
        if !sim.scenario.can_quicksave {
            saw_quicksave_lock = true;
        }
        if sim.scenario.flags.get(FLAG_LABYRINTH_ELEVATOR_CLOSED_READY) {
            saw_flag_313 = true;
        }
        if sim.scenario.flags.get(FLAG_LABYRINTH_ELEVATOR_OPEN) {
            saw_flag_314 = true;
        }
        if sim.scenario.flags.get(FLAG_LABYRINTH_ELEVATOR_ARRIVAL_DONE) {
            saw_flag_29 = true;
        }
        if sim.scenario.flags.get(FLAG_LABYRINTH_ELEVATOR_OPENED) {
            saw_flag_315 = true;
        }

        // `b_ell.mdl` must always stay fixed at `Y = 0` (`LABYRINTH_ELEVATOR_GATE_POS_MM`).
        let gate = effects
            .active_stage_models
            .iter()
            .find(|m| m.kind == StageModelKind::LabyrinthElevatorGate)
            .expect("b_ell.mdl instance must exist in Stage 34");
        assert_eq!(gate.position_mm, LABYRINTH_ELEVATOR_GATE_POS_MM);
        if models.labyrinth_elevator.descending && gate.bone_overrides[0].translation_mm[0] != 0.0 {
            saw_gate_bone_jitter = true;
        }

        if !effects.room_translations.is_empty() {
            let ids: Vec<u16> = effects
                .room_translations
                .iter()
                .map(|t| t.room_id)
                .collect();
            assert_eq!(ids, LABYRINTH_SHAFT_ROOM_IDS);
            let off = effects.room_translations[0].offset_mm;
            assert!(
                off[0].abs() <= 3.0 && off[2].abs() <= 3.0,
                "shaft shake must stay in [-3, +3] mm (0x00583334), got {off:?}"
            );
            assert!(
                off[1] >= LABYRINTH_ELEVATOR_BOTTOM_Y_MM,
                "cabin_y must clamp at -45600.0 mm, got {}",
                off[1]
            );
            min_cabin_y = min_cabin_y.min(off[1]);
            max_abs_shake_x = max_abs_shake_x.max(off[0].abs());
            if off[1] < -10_000.0 && off[0].abs() > 0.0 {
                saw_shaft_scroll_and_shake = true;
            }
        }

        if saw_flag_315
            && models.labyrinth_elevator.gate_offset_mm >= LABYRINTH_ELEVATOR_GATE_TRAVEL_MM
        {
            break;
        }
    }

    assert!(saw_gate_close_se, "must emit 0x4653 on gate close");
    assert!(saw_loop_spawn_se, "must spawn 0x4654 at volume 0.0");
    assert!(saw_flag_313, "must raise flag(313) after 2.0 s closed wait");
    assert!(saw_quicksave_lock, "must lock can_quicksave during descent");
    assert!(
        saw_shaft_scroll_and_shake,
        "must scroll ps67..=ps69 with non-zero ±3 mm horizontal shake (max_abs_x={max_abs_shake_x})"
    );
    assert!(
        saw_gate_bone_jitter,
        "b_ell.mdl gate bones must vibrate while closed & descending"
    );
    assert!(
        (min_cabin_y - LABYRINTH_ELEVATOR_BOTTOM_Y_MM).abs() < 1e-3,
        "expected clamp at -45600.0 mm, got {min_cabin_y}"
    );
    assert!(saw_flag_314, "must raise flag(314) upon arrival");
    assert!(
        saw_flag_29,
        "must raise flag(29) when flag(28) was set on arrival"
    );
    assert!(saw_loop_stop_se, "must stop 0x4654 on arrival");
    assert!(saw_arrived_se, "must emit 0x4656 on arrival");
    assert!(saw_gate_open_se, "must emit 0x4655 when reopening");
    assert!(saw_flag_315, "must raise flag(315) past 292.5 mm open");
    assert!(
        sim.scenario.can_quicksave,
        "must restore can_quicksave after arrival"
    );
}

#[test]
fn sh2_430_ru21_unified_radius_no_ping_pong_and_smooth_hurt_recoil() {
    // 1. Golden vector for `FUN_005594b0` (`0x005594b0`) `0x3e` fire-wall recoil.
    assert_eq!(FIRE_WALL_RECOIL_SPEED_MM_S, 600.0);
    assert!((FIRE_WALL_RECOIL_DURATION_SECS - (5.0 / 30.0)).abs() < 1e-6);
    let mut recoil = HurtRecoilState::from_attack_vector(Vec3::new(0.0, 0.0, -250.0), 0x3e)
        .expect("0x3e must construct HurtRecoilState");
    assert_eq!(recoil.dir_xz, Vec3::NEG_Z);
    let mut total = 0.0_f32;
    for tick in 0..30 {
        let d = recoil.step(1.0 / 60.0);
        if tick < 10 {
            assert!(
                (d.z - (-10.0)).abs() < 1e-3,
                "tick {tick} must slide -10.0 mm, got {}",
                d.z
            );
        } else {
            assert_eq!(d.z, 0.0, "tick {tick} must have zero recoil velocity");
        }
        total += d.z;
    }
    assert!((total - (-100.0)).abs() < 1e-2);

    // 2. Retail `ru21.cld`: `sim_core` and `CombatArena` separation agree on `wld[8]`,
    //    and `hurt_movement_locked` ignores forward `+Z` stick input during smooth recoil.
    let Some(ru21) = load_cld_world("bg/ru/ru21.cld") else {
        return;
    };
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.collision = ru21.clone();
    sim.scenario.player_position = Vec3::new(-100_079.2, -608.0, -77_629.5);
    let mut arena = CombatArena::new();
    arena.ai.player_radius_mm = sim.player_column.move_col.radius;
    assert_eq!(arena.ai.player_radius_mm, JAMES_MOVE_RADIUS);

    // Verify `CombatArena` separation agrees with `sim_core` at `Z = -77629.5` (no 25 mm bounce).
    arena.player_position = sim.scenario.player_position;
    arena.resolve_character_separations_with_collision(Some(&ru21));
    assert!(
        (arena.player_position.z - sim.scenario.player_position.z).abs() < 1.0,
        "sim_core ({}) and CombatArena ({}) must agree against ru21 wld[8]",
        sim.scenario.player_position.z,
        arena.player_position.z
    );

    // Trigger `hurt_movement_locked` with `0x3e` recoil while holding forward stick (`left_stick_y = 1.0`).
    sim.hurt_movement_locked = true;
    sim.hurt_recoil = HurtRecoilState::from_attack_vector(Vec3::new(0.0, 0.0, -250.0), 0x3e);
    sim.input.state.left_stick_y = 1.0;
    let start_z = sim.scenario.player_position.z;
    for tick in 0..30 {
        sim.tick();
        if tick == 0 {
            assert!(
                (sim.scenario.player_position.z - (start_z - 10.0)).abs() < 0.5,
                "tick 0 must recoil ~-10 mm smoothly (got {})",
                sim.scenario.player_position.z - start_z
            );
        }
        assert!(
            sim.scenario.player_position.z <= start_z + 0.5,
            "forward stick must remain locked during Hurt (tick {tick}, z={})",
            sim.scenario.player_position.z
        );
    }
    assert!(
        (sim.scenario.player_position.z - (start_z - 100.0)).abs() < 1.0,
        "expected ~-100 mm total recoil on ru21.cld, got {}",
        sim.scenario.player_position.z - start_z
    );
}

#[test]
fn sh2_430_ap92_creeper_live_pipeline_wall_avoidance_and_turnaround() {
    let Some(ap92) = load_cld_world("bg/ap/ap92.cld") else {
        return;
    };

    // 1. Direct `enTYUCheckWall` (`0x001675f0`) head-on hit at `wld[2]` (`X = 100750.0`) +
    //    real post-turnaround departure (verifies strictly one-sided `clCheckSubLineToPlane`
    //    `0x001315e0` never re-pins the Creeper via the rear tail of its `±500 mm` ray).
    let mut ai = AiSubsystem::default();
    let mut head_on = CreeperController::new(1, Vec3::new(100_680.0, -10.0, -64_800.0), FRAC_PI_2);
    head_on.sub_state = 1;
    ai.enemies
        .push(EnemyActor::new(ActiveEnemy::Creeper(head_on)));

    let far_player = Vec3::new(100_200.0, -10.0, -72_000.0);
    let mut saw_turnaround = false;
    let mut turnaround_tick: Option<usize> = None;
    let mut post_turn_min_x = f32::MAX;

    for tick in 0..180 {
        ai.update_filtered_with_collision(
            far_player,
            0.0,
            false,
            false,
            false,
            None,
            Some(&ap92),
            1.0 / 60.0,
        );
        let ActiveEnemy::Creeper(ref c) = ai.enemies[0].controller else {
            panic!("expected Creeper controller");
        };
        assert_eq!(c.state, TyuState::Straight);
        if c.yaw < -0.5 {
            saw_turnaround = true;
            if turnaround_tick.is_none() {
                turnaround_tick = Some(tick);
            }
        }
        if turnaround_tick.is_some() {
            post_turn_min_x = post_turn_min_x.min(c.position.x);
        }
        assert!(
            c.position.x <= 100_660.0 && c.position.x >= 99_740.0,
            "Creeper must not penetrate ap92 wld[2]/wld[8] walls (x={})",
            c.position.x
        );
    }
    assert!(
        saw_turnaround,
        "enTYUCheckWall must turn Creeper away from ap92 wld[2]"
    );
    assert!(
        post_turn_min_x < 100_100.0,
        "Creeper must actually depart away from wld[2] after turnaround instead of re-pinning at 100650.0 (post_turn_min_x={post_turn_min_x}, turn_tick={turnaround_tick:?})"
    );

    // 2. Verify mid-corridor `enSetPath` approach (`X = 100450.0`, `yaw = +PI/2`) smoothly steers
    //    parallel down the corridor without penetrating `wld[2]` or stalling.
    let mut ai_mid = AiSubsystem::default();
    let mut mid = CreeperController::new(2, Vec3::new(100_450.0, -10.0, -64_800.0), FRAC_PI_2);
    mid.sub_state = 1;
    ai_mid
        .enemies
        .push(EnemyActor::new(ActiveEnemy::Creeper(mid)));
    let start_z = -64_800.0_f32;
    for _ in 0..180 {
        ai_mid.update_filtered_with_collision(
            far_player,
            0.0,
            false,
            false,
            false,
            None,
            Some(&ap92),
            1.0 / 60.0,
        );
        let ActiveEnemy::Creeper(ref c) = ai_mid.enemies[0].controller else {
            panic!("expected Creeper controller");
        };
        assert!(c.position.x <= 100_660.0 && c.position.x >= 99_740.0);
    }
    let ActiveEnemy::Creeper(ref c_end) = ai_mid.enemies[0].controller else {
        unreachable!()
    };
    assert!(
        (c_end.position.z - start_z).abs() > 1_000.0,
        "mid-corridor Creeper must continue travelling along corridor (end_z={})",
        c_end.position.z
    );

    // 3. Direct back-face rejection proof on `ap92.cld` `wld[2]` (`X = 100750.0`).
    assert!(
        ap92.check_hit_eyes_only_wall(
            Vec3::new(100_150.0, -60.0, -64_800.0),
            Vec3::new(101_150.0, -60.0, -64_800.0),
        )
        .is_some(),
        "front-face (+X) ray into wld[2] must hit"
    );
    assert!(
        ap92.check_hit_eyes_only_wall(
            Vec3::new(101_150.0, -60.0, -64_800.0),
            Vec3::new(100_150.0, -60.0, -64_800.0),
        )
        .is_none(),
        "back-face (-X) ray leaving wld[2] must be rejected (SLUS 0x001315e0)"
    );
}

#[test]
fn sh2_430_hurt_recoil_lifecycle_resets_on_grab_struggle_and_session_resets() {
    use sh2_core::combat::attack_list::WeaponGrip;
    use sh2_core::combat::{CombatController, CombatMode};

    // 1. `apply_grab` clears stale `hurt_recoil`.
    let mut player = CombatController::new(false, false);
    player.arm_hurt_recoil(Vec3::new(0.0, 0.0, -250.0), 0x3e);
    assert!(player.hurt_recoil.is_some());
    player.apply_grab(1.0);
    assert_eq!(player.mode, CombatMode::Held);
    assert!(player.hurt_recoil.is_none());

    // 2. `process_struggle_inputs` (`Held -> Hurt`) clears stale `hurt_recoil`.
    player.arm_hurt_recoil(Vec3::new(0.0, 0.0, -250.0), 0x3e);
    player.process_struggle_inputs(10, 0.2, false);
    assert_eq!(player.mode, CombatMode::Hurt);
    assert!(player.hurt_recoil.is_none());

    // 3. `CombatArena::reset_for_session` clears stale `player.hurt_recoil`.
    let mut arena = CombatArena::new();
    arena
        .player
        .arm_hurt_recoil(Vec3::new(0.0, 0.0, -250.0), 0x3e);
    arena.reset_for_session(100.0, 100.0, WeaponGrip::None);
    assert!(arena.player.hurt_recoil.is_none());

    // 4. `SimulationCore::reset_for_title_menu` clears `hurt_movement_locked` & `hurt_recoil`.
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.hurt_movement_locked = true;
    sim.hurt_recoil = HurtRecoilState::from_attack_vector(Vec3::new(0.0, 0.0, -250.0), 0x3e);
    sim.reset_for_title_menu();
    assert!(!sim.hurt_movement_locked);
    assert!(sim.hurt_recoil.is_none());
}
