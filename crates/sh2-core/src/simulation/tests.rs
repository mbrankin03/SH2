use super::*;
use crate::events::StageTransitionCommand;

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

    // 3. Engage Run (`is_running = true`) -> transitions to Run 1 with Mode 10 gait phase sync
    sim.input.state.is_running = true;
    sim.tick();
    assert_eq!(sim.animation.state(), AnimationStateKind::Run);
    assert!(sim.animation.is_gait_phase_synced_blend());
    assert!((sim.animation.effective_fps() - 22.5).abs() < 1e-3);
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

    // 1. Initial spawn in James's scenario (`er01`) automatically loads `sh2e/bg/er/er01.cam`
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    assert_eq!(sim.scenario.current_room, "er01");
    assert_eq!(sim.camera.active_room_id.as_deref(), Some("er01"));
    assert!(sim.camera.cam_file.is_some());
    if resolver
        .sh2e_dir
        .as_ref()
        .is_some_and(|d| d.join("bg/er/er01.cam").exists())
    {
        assert_eq!(
            sim.camera.active_cam_source,
            Some(CamSourceKind::Sh2eeOverride)
        );
    }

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
