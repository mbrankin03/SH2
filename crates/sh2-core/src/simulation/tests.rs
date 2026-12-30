use super::*;
use crate::events::StageTransitionCommand;
use std::time::Duration;

#[test]
fn test_simulation_core_dual_scenarios() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    assert_eq!(
        sim.scenario.character,
        crate::scenario::PlayableCharacter::James
    );

    // Advance 1/30 second -> 2 ticks at 60 Hz
    let ticks = sim.update(Duration::from_millis(34));
    assert!(ticks >= 2);
    assert_eq!(sim.tick_counter, ticks as u64);

    // Switch to Maria's Born from a Wish
    sim.select_scenario(ScenarioKind::BornFromAWish);
    assert_eq!(
        sim.scenario.character,
        crate::scenario::PlayableCharacter::Maria
    );
    assert_eq!(sim.scenario.current_stage, 53);
}

#[test]
fn test_sh2_26_simulation_locomotion_animation_sync() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);

    // 1. Half analog stick tilt walking (`stick_y = 0.595` -> after 0x52e110 deadzone filter `/ 0.79`, ~0.75 tilt)
    sim.input.state.left_stick_y = 0.395; // ~0.5 tilt after `/ 0.79`
    sim.tick();
    assert_eq!(sim.animation.state(), AnimationStateKind::Walk);
    let half_rate = sim.animation.effective_fps();

    // 2. Full analog stick tilt walking (`stick_y = 1.0` -> `1.0` tilt, `750.0` units/s)
    // PS2 fixed-point walk speed: 512 + 896 * ty (960 @ ty=0.5 -> 14.0625 fps; 1408 @ ty=1.0 -> 20.625 fps)
    sim.input.state.left_stick_y = 1.0;
    sim.tick();
    assert_eq!(sim.animation.state(), AnimationStateKind::Walk);
    let full_rate = sim.animation.effective_fps();
    assert!((half_rate - 14.0625).abs() < 1e-2);
    assert!((full_rate - 20.625).abs() < 1e-3);

    // Step 15 ticks in Walk to build up non-zero stride phase
    for _ in 0..15 {
        sim.tick();
    }
    let walk_rel_phase = sim.animation.relative_frame_offset();
    assert!(walk_rel_phase > 2.0);

    // 3. Engage Run (`is_running = true`) from Walk -> transitions directly to Run2 (`DAT_006cf690[9] = 0x000dbe01`) with Mode 10 gait phase sync
    sim.input.state.is_running = true;
    sim.tick();
    assert_eq!(sim.animation.state(), AnimationStateKind::Run2);
    assert!(sim.animation.is_gait_phase_synced_blend());
    assert!((sim.animation.effective_fps() - 26.25).abs() < 1e-3);
    // Relative frame offset advances smoothly from `walk_rel_phase` rather than resetting to 0.0
    assert!(sim.animation.relative_frame_offset() > walk_rel_phase);

    // 4. Accelerate through Run 1 -> Run 2 (26.25 fps) -> Run 3 (30.0 fps)
    for _ in 0..90 {
        sim.tick();
    }
    assert!(matches!(
        sim.animation.state(),
        AnimationStateKind::Run2 | AnimationStateKind::Run3
    ));
    if sim.animation.state() == AnimationStateKind::Run3 {
        assert!((sim.animation.effective_fps() - 30.0).abs() < 1e-3);
    }
}

#[test]
fn test_sh2_50_automated_room_cam_switching_and_door_transitions() {
    use sh2_assets::formats::cam::CamSourceKind;

    let resolver = sh2_assets::AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/er/er01.cam").exists() {
        return;
    }

    // 1. Initial spawn in James's scenario (`er01`) loads retail `data/bg/er/er01.cam` (`SH2-273`)
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    assert_eq!(sim.scenario.current_room, "er01");
    assert_eq!(sim.camera.active_room_id.as_deref(), Some("er01"));
    assert!(sim.camera.cam_file.is_some());
    assert_eq!(
        sim.camera.active_cam_source,
        Some(CamSourceKind::VanillaRetail)
    );

    // 2. Door transition into Observation Deck (`ob01` via `EventExecMove` stage transition)
    let ob_req = StageTransitionCommand {
        dest_stage: 3, // Observation Deck (`ob01`)
        stage_change_mode: 0,
        is_connected_stage: true,
        observation_mode: false,
        dest_pos: [-18000.0, 0.0, 20000.0],
        dest_rot_y: 1.57,
    };
    assert!(sim.apply_stage_transition(&ob_req, None, true));
    assert_eq!(sim.scenario.current_stage, 3);
    assert_eq!(sim.scenario.current_room, "ob01");
    assert_eq!(sim.camera.active_room_id.as_deref(), Some("ob01"));
    assert_eq!(
        sim.camera.curr_snapshot.eye, sim.camera.prev_snapshot.eye,
        "camera.reset_to_player() must snap prev_snapshot == curr_snapshot on room transition"
    );

    // 3. Direct room transition within an area (`ap01` -> `rr21` -> Maria `ma61`)
    assert!(sim.transition_to_room("ap01", Vec3::new(0.0, 0.0, 0.0), 0.0, true));
    assert_eq!(sim.camera.active_room_id.as_deref(), Some("ap01"));

    assert!(sim.transition_to_room("rr21", Vec3::new(-100850.0, 0.0, -59400.0), 2.0, true));
    assert_eq!(sim.camera.active_room_id.as_deref(), Some("rr21"));
    assert_eq!(
        sim.camera.active_cam_source,
        Some(CamSourceKind::VanillaRetail)
    );
    assert_eq!(sim.camera.curr_snapshot.eye, sim.camera.prev_snapshot.eye);

    // 4. Maria's Born From a Wish Baldwin Mansion (`bg2/ma/ma61.cam` with SH2:EE override)
    assert!(sim.transition_to_room("ma61", Vec3::new(0.0, 0.0, 0.0), 0.0, true));
    assert_eq!(sim.camera.active_room_id.as_deref(), Some("ma61"));
    if resolver
        .sh2e_dir
        .as_ref()
        .is_some_and(|d| d.join("bg2/ma/ma61.cam").exists())
    {
        assert_eq!(
            sim.camera.active_cam_source,
            Some(CamSourceKind::Sh2eeOverride)
        );
    }
}

#[test]
fn test_sh2_222_james_tired_breath_triggers_once_per_loop_wrap() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    // Lock animation into `Tired` (`TIRED_1`: frames 281..=300, 20 frames @ 15 fps = 1.333 s / 80 ticks).
    sim.animation_locked = true;
    sim.animation
        .transition_to(AnimationStateKind::Tired, sim.locomotion_clips.tired);

    // Run 240 ticks (4.0 seconds = 3 full 1.333s loops of `TIRED_1`).
    let mut breath_count = 0usize;
    for _ in 0..240 {
        sim.tick();
        if sim.tired_breath_triggered_since_last_poll {
            sim.tired_breath_triggered_since_last_poll = false;
            breath_count += 1;
        }
    }
    assert_eq!(
        breath_count, 3,
        "SE 0x2B09 must fire exactly once per TIRED_1 loop wrap (at rel_frame >= 1)"
    );
}

#[test]
fn test_sh2_277_reset_for_title_menu_clears_dead_state_footsteps_and_inputs() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.health = 0.0;
    sim.footstep_triggered_since_last_poll = true;
    sim.blood_footstep_triggered = true;
    sim.tired_breath_triggered_since_last_poll = true;
    sim.flashlight_toggled_since_last_poll = Some(true);
    sim.animation_locked = true;
    sim.cam_event_road_locked = true;
    sim.input
        .set_host_gamepad_state(crate::input::GamepadSnapshot {
            connected: true,
            raw_left_stick_y: 1.0,
            action_triggered: true,
            action_pressed: true,
            ..Default::default()
        });
    sim.update(Duration::from_millis(500));

    sim.reset_for_title_menu();

    assert_eq!(sim.scenario.health, sim.scenario.max_health);
    assert!(!sim.footstep_triggered_since_last_poll);
    assert!(!sim.blood_footstep_triggered);
    assert!(!sim.tired_breath_triggered_since_last_poll);
    assert!(sim.flashlight_toggled_since_last_poll.is_none());
    assert!(!sim.animation_locked);
    assert!(!sim.cam_event_road_locked);
    assert_eq!(sim.locomotion.speed_mps, 0.0);
    assert_eq!(sim.input.state.left_stick_x, 0.0);
    assert_eq!(sim.input.state.left_stick_y, 0.0);
    assert!(!sim.input.state.action_triggered);
    assert!(!sim.input.state.action_pressed);

    // Subsequent ticks without new input must remain completely idle with zero footsteps.
    sim.update(Duration::from_millis(500));
    assert!(!sim.footstep_triggered_since_last_poll);
    assert!(!sim.blood_footstep_triggered);
}

#[test]
fn test_sh2_310_demo_event_zeroes_stamina_exits_tired_and_suppresses_exhaustion_sfx() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    // Simulate James arriving at a cutscene trigger (e.g. `cb54`) while exhausted in `Tired`.
    sim.locomotion.stamina_frames = 550.0;
    sim.locomotion.still_duration = 4.5;
    sim.locomotion.state = LocomotionState::Tired;
    sim.animation
        .transition_to(AnimationStateKind::Tired, sim.locomotion_clips.tired);

    // Sanity check: during normal gameplay, `TIRED_1` triggers `SE_JAMES_TIRED_BREATH` (`0x2B09`).
    let mut fired_before = false;
    for _ in 0..40 {
        sim.tick();
        if sim.tired_breath_triggered_since_last_poll {
            sim.tired_breath_triggered_since_last_poll = false;
            fired_before = true;
            break;
        }
    }
    assert!(
        fired_before,
        "Exhausted gameplay James must trigger SE 0x2B09 before cutscene entry"
    );

    // Enter demo-event mode (`SCNowDemoEventSwitch(sc, 1)` `0x0011e730` / `FUN_00538990`).
    sim.tired_breath_triggered_since_last_poll = true;
    sim.set_demo_event_active(true);
    assert!(sim.demo_event_active);
    assert_eq!(sim.locomotion.stamina_frames, 0.0);
    assert_eq!(sim.locomotion.still_duration, 0.0);
    assert_eq!(sim.locomotion.state, LocomotionState::Stand);
    assert_eq!(sim.animation.state(), AnimationStateKind::Idle);
    assert!(!sim.tired_breath_triggered_since_last_poll);

    // Step 5 seconds (300 ticks) of active cutscene: `PlayerFunction` (`0x0010ede0`) skips
    // locomotion/animation/`PlayerCheckSound` and keeps fatigue + idle timer zeroed.
    sim.locomotion.stamina_frames = 400.0;
    sim.locomotion.still_duration = 2.0;
    for tick in 0..300 {
        sim.tick();
        assert_eq!(
            sim.locomotion.stamina_frames, 0.0,
            "stamina_frames must stay zeroed during demo event (tick {tick})"
        );
        assert_eq!(
            sim.locomotion.still_duration, 0.0,
            "still_duration must stay zeroed during demo event (tick {tick})"
        );
        assert!(
            !sim.tired_breath_triggered_since_last_poll,
            "SE 0x2B09 must never trigger during demo event (tick {tick})"
        );
    }

    // Exit demo-event mode (`SCNowDemoEventSwitch(sc, 0)` + `sh2pc.exe` `FUN_0053b4a0`):
    // gameplay resumes cleanly in `Stand` without lingering exhaustion breathing.
    sim.set_demo_event_active(false);
    assert!(!sim.demo_event_active);
    for tick in 0..120 {
        sim.tick();
        assert_eq!(sim.locomotion.state, LocomotionState::Stand);
        assert!(
            !sim.tired_breath_triggered_since_last_poll,
            "No stale exhaustion SFX after cutscene exit (tick {tick})"
        );
    }
}

#[test]
fn test_sh2_310_clear_event_anim_preserves_demo_event_active() {
    // `clear_event_anim()` maps to `SCNowPlayableEventSwitch` (bit `0x4000`, `0x0011e770`)
    // and must NOT clear `demo_event_active` (`SCNowDemoEventSwitch` bit `0x2000`, `0x0011e730`).
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.start_event_anim(0x4e21);
    sim.set_demo_event_active(true);
    assert!(sim.demo_event_active);
    assert!(sim.animation_locked);

    sim.clear_event_anim();

    assert!(
        sim.demo_event_active,
        "clear_event_anim() must not clear SCNowDemoEventSwitch (0x2000) demo_event_active"
    );
    assert!(!sim.animation_locked);
}

#[test]
fn test_sh2_491_ps2_camera_ticks_before_player_movement() {
    use sh2_assets::formats::cam::{
        AreaSizeType, CamFile, CamMovementParams, CamMovementType, FixAngCamParam, RoadArea,
        RoadRecord,
    };

    // Synthetic `ob01` FixedAngle road matching `SLUS_202.28` `draw_main` (`0x0019feb0`) ->
    // `sh2gfw_test_shcamera_main` (`0x00174290`) BEFORE `PlayerFunction` (`0x0010ede0`), and
    // retail `sh2pc.exe` `FUN_00476b40` -> `FUN_0047cba0` (`FUN_005193a0`) BEFORE `FUN_0050b590`
    // (`FUN_00538c40`).
    let rec = RoadRecord {
        lim_sw: RoadArea {
            x0: 3_500.0,
            z0: -15_500.0,
            x1: 3_500.0,
            z1: 0.0,
            x2: 28_500.0,
            z2: 0.0,
            min_hy: 0.0,
            max_hy: -4_000.0,
        },
        lim_rd: RoadArea {
            x0: 3_500.0,
            z0: -16_856.0,
            x1: 3_500.0,
            z1: -16_248.0,
            x2: 28_500.0,
            z2: -16_248.0,
            min_hy: -804.0,
            max_hy: -4_570.0,
        },
        flags: 0,
        mv_y_type: 2,
        area_size_type: AreaSizeType::Outdoor,
        rd_dir_type: 1,
        cam_mv_type: CamMovementType::FixedAngle,
        params: CamMovementParams::FixedAngle(FixAngCamParam {
            ang_x: -0.168,
            ang_y: 0.0,
            ofs_hy: 0.0,
            cam2wth_dist: 2_000.0,
        }),
        ..RoadRecord::default()
    };

    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.input.config.stick_deadzone = 0.0;
    sim.camera.set_cam_file_with_metadata(
        Some(CamFile { records: vec![rec] }),
        Some("ob01".into()),
        None,
    );
    let start_pos = Vec3::new(19_349.363, -69.840_96, -564.963_6);
    let start_yaw = -2.459_293_4_f32;
    sim.snap_player_transform(start_pos, start_yaw);
    sim.camera.reset_to_player(start_pos, start_yaw);
    sim.camera
        .seed_trace_initial_eye(Vec3::new(19_399.375, -4_570.0, -16_552.0));

    // Digital forward press (mirrors `retail_trace.jsonl` frame `#6602`).
    sim.input
        .set_host_gamepad_state(crate::input::GamepadSnapshot {
            connected: true,
            raw_left_stick_y: 1.0,
            dpad_held_mask: crate::events::PROG_KEY_UP,
            ..Default::default()
        });

    // Tick 1: camera evaluates against `start_pos` (`dx = -50.012 mm`, within `f32` stall
    // radius) so `eye.x` stays at `19399.375` while James moves forward to `~19345.99`.
    sim.tick();
    assert!(
        sim.scenario.player_position.x < 19_347.0,
        "player must move on tick 1, got x={}",
        sim.scenario.player_position.x
    );
    assert_eq!(
        sim.camera.curr_snapshot.eye.x, 19_399.375,
        "tick-1 camera must read start-of-tick player_pos before PlayerFunction moves James"
    );

    // Tick 2: camera now sees tick 1's end position (`~19345.99`, `dx ~ -53.38 mm`) and begins moving.
    sim.tick();
    assert!(
        sim.camera.curr_snapshot.eye.x < 19_399.375,
        "tick-2 camera must begin tracking tick-1 end position, got eye.x={}",
        sim.camera.curr_snapshot.eye.x
    );
    assert!(
        (sim.camera.curr_snapshot.eye.x - 19_399.121).abs() < 0.05,
        "tick-2 single-step eye.x should move ~-0.254 mm (lim ~15.22 mm/s), got {}",
        sim.camera.curr_snapshot.eye.x
    );
}

mod sh2_287_column_wiring_tests {
    use super::*;
    use crate::combat::{CombatMode, WeaponGrip};

    #[test]
    fn simulation_core_steps_player_column_gated_by_room_expansion() {
        let mut sim = SimulationCore::default();
        // Restroom (`er01`, `glb_crd = 6`, cell `0x1d0`) -> `RoomNameJms == 1` (`clPermColExpFlg[1] == 0`):
        // aiming Hunting Rifle (weapon_id 3, 325mm target) stays clamped at base 175.0 mm.
        sim.scenario.current_room = "er01".to_string();
        sim.scenario.player_position = Vec3::new(-19500.0, 0.0, 19500.0);
        for _ in 0..40 {
            sim.step_player_column_for_combat(CombatMode::Ready, WeaponGrip::HuntingRifle, false);
        }
        assert!(
            (sim.collision_config.radius - crate::collision::JAMES_MOVE_RADIUS).abs() < 1e-4,
            "er01 should clamp column to 175.0 mm, got {}",
            sim.collision_config.radius
        );

        // Observation Deck (`ob01`, `glb_crd = 5`) -> `RoomNameJms == 2` (`clPermColExpFlg[2] == 1`):
        // aiming Hunting Rifle expands `collision_config.radius` to 325.0 mm.
        sim.scenario.current_room = "ob01".to_string();
        sim.scenario.player_position = Vec3::new(0.0, 0.0, 0.0);
        for _ in 0..40 {
            sim.step_player_column_for_combat(CombatMode::Ready, WeaponGrip::HuntingRifle, false);
        }
        assert!(
            (sim.collision_config.radius - 325.0).abs() < 1e-4,
            "ob01 should expand column to 325.0 mm, got {}",
            sim.collision_config.radius
        );
    }
}
