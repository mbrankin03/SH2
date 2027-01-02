use glam::Vec3;

use crate::config::ControlOptions;
use crate::input::ControlScheme;
use crate::modern_camera::{GameplayCameraMode, OtsShoulderSide, PlayerMeshVisibility};
use crate::scenario::ScenarioKind;
use crate::simulation::SimulationCore;

#[test]
fn test_sh2_93_simulation_r3_ots_fps_flashlight_and_visibility() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    assert_eq!(sim.active_camera_mode(), GameplayCameraMode::ClassicPs2Rail);
    assert_eq!(sim.player_mesh_visibility(), PlayerMeshVisibility::FullBody);

    sim.input.press_camera_mode_cycle();
    sim.input.accumulate_mouse_look(0.25, -0.10);
    sim.input.state.ready_weapon_pressed = true;
    sim.tick();
    assert_eq!(
        sim.active_camera_mode(),
        GameplayCameraMode::OverTheShoulder
    );
    for _ in 0..20 {
        sim.tick();
    }
    let (_fl_orig, fl_dir) = sim.interpolated_flashlight_ray(1.0);
    let (_aim_orig, aim_dir) = sim.active_aim_ray();
    let (sy, cy) = sim.scenario.player_yaw.sin_cos();
    let james_fwd = Vec3::new(sy, 0.0, cy);
    assert!(
        fl_dir.dot(james_fwd) > 0.99,
        "SH2-359: OTS flashlight must follow James's chest facing ({james_fwd:?}), got {fl_dir:?}"
    );
    assert!(aim_dir.is_finite());
    assert!(sim.active_view_matrix(0.5).is_finite());

    sim.input.press_camera_mode_cycle();
    for _ in 0..22 {
        sim.tick();
    }
    assert_eq!(sim.active_camera_mode(), GameplayCameraMode::FirstPerson);
    let (_fp_fl_orig, fp_fl_dir) = sim.interpolated_flashlight_ray(1.0);
    let (_fp_aim_orig, fp_aim_dir) = sim.active_aim_ray();
    assert!((fp_fl_dir - fp_aim_dir).length() < 1e-3);
    assert_eq!(
        sim.player_mesh_visibility(),
        PlayerMeshVisibility::HideHeadOnly
    );
    assert!((sim.active_near_clip(1.0) - 8.0).abs() < 1e-3);

    sim.input.press_camera_mode_cycle();
    for _ in 0..22 {
        sim.tick();
    }
    assert_eq!(sim.active_camera_mode(), GameplayCameraMode::ClassicPs2Rail);
    assert_eq!(sim.player_mesh_visibility(), PlayerMeshVisibility::FullBody);
}

#[test]
fn test_sh2_93_locomotion_directions_in_2d_ots_and_first_person() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.collision = crate::collision::CollisionWorld::new();
    sim.input
        .set_control_scheme(ControlScheme::AnalogDirectional);

    // 1. 2D OverTheShoulder at yaw = 0.0: +stick_y -> +Z, -stick_y -> -Z
    sim.snap_player_transform(Vec3::ZERO, 0.0);
    sim.modern_camera.active_mode = GameplayCameraMode::OverTheShoulder;
    sim.modern_camera.reset_to_player(
        sim.scenario.character,
        Vec3::ZERO,
        0.0,
        &sim.camera.curr_snapshot,
    );

    sim.input.state.left_stick_x = 0.0;
    sim.input.state.left_stick_y = 1.0;
    sim.tick();
    assert!(
        sim.last_locomotion.delta_position.z > 0.0,
        "2D OTS stick_y = +1.0 at yaw 0 must move +Z, got {:?}",
        sim.last_locomotion.delta_position
    );

    sim.snap_player_transform(Vec3::ZERO, std::f32::consts::PI);
    sim.modern_camera.ots.orbit_yaw = 0.0;
    sim.input.state.left_stick_y = -1.0;
    for _ in 0..5 {
        sim.tick();
    }
    assert!(
        sim.last_locomotion.delta_position.z < 0.0,
        "2D OTS stick_y = -1.0 at orbit_yaw 0 must move -Z, got {:?}",
        sim.last_locomotion.delta_position
    );

    // 2. FirstPerson at yaw = 0.0: +stick_y -> +Z, -stick_y -> -Z (backpedal), +stick_x -> +X (strafe), preserving player_yaw == 0.0
    sim.locomotion = crate::locomotion::PlayerLocomotionController::new();
    sim.snap_player_transform(Vec3::ZERO, 0.0);
    sim.modern_camera.active_mode = GameplayCameraMode::FirstPerson;
    sim.modern_camera.reset_to_player(
        sim.scenario.character,
        Vec3::ZERO,
        0.0,
        &sim.camera.curr_snapshot,
    );

    sim.input.state.left_stick_x = 0.0;
    sim.input.state.left_stick_y = 1.0;
    sim.tick();
    assert!(sim.last_locomotion.delta_position.z > 0.0);
    assert!(sim.scenario.player_yaw.abs() < 1e-4);

    sim.input.state.left_stick_x = 0.0;
    sim.input.state.left_stick_y = -1.0;
    for _ in 0..4 {
        sim.tick();
    }
    assert!(
        sim.last_locomotion.delta_position.z < 0.0,
        "FirstPerson stick_y = -1.0 must backpedal along -Z without fighting look_yaw, got {:?}",
        sim.last_locomotion.delta_position
    );
    assert!(sim.scenario.player_yaw.abs() < 1e-4);

    sim.input.state.left_stick_y = 0.0;
    sim.input.state.left_stick_x = 1.0;
    for _ in 0..4 {
        sim.tick();
    }
    assert!(
        sim.last_locomotion.delta_position.x > 0.0,
        "FirstPerson stick_x = +1.0 must strafe right (+X), got {:?}",
        sim.last_locomotion.delta_position
    );
    assert!(sim.scenario.player_yaw.abs() < 1e-4);
}

#[test]
fn test_sh2_93_host_wasd_mouse_ijkl_and_options_across_all_three_modes() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.collision = crate::collision::CollisionWorld::new();
    // Default ControlOptions has `tank_controls = true`
    sim.apply_control_options(&ControlOptions::default());
    assert_eq!(sim.input.config.scheme, ControlScheme::Tank);

    // 1. ClassicPs2Rail + Tank: 'A' (`move_x = -1`) turns left; 'W' (`move_y = +1`) walks along player_yaw
    sim.snap_player_transform(Vec3::ZERO, 0.0);
    sim.reset_cameras_to_player(Vec3::ZERO, 0.0);
    sim.input
        .set_host_keyboard_state(-1.0, 0.0, 0.0, 0.0, false, false);
    sim.tick();
    assert!(sim.scenario.player_yaw < 0.0);

    // 2. Press 'V' -> OverTheShoulder: even with `tank_controls = true`, WASD moves relative to `ots.orbit_yaw`
    // and continuous mouse motion (`accumulate_mouse_motion_dots`) steers mid-walk!
    sim.snap_player_transform(Vec3::ZERO, 0.0);
    sim.input.press_camera_mode_cycle();
    sim.input
        .set_host_keyboard_state(0.0, 0.0, 0.0, 0.0, false, false);
    sim.tick();
    assert_eq!(
        sim.active_camera_mode(),
        GameplayCameraMode::OverTheShoulder
    );

    // Orbit OTS camera +90 deg (+X) via mouse motion dots while James still faces +Z (0.0)
    sim.accumulate_mouse_motion_dots(
        std::f32::consts::FRAC_PI_2 / super::MOUSE_LOOK_RAD_PER_DOT,
        0.0,
    );
    sim.tick();
    assert!((sim.modern_camera.ots.orbit_yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-2);

    // Hold 'W' (`move_y = +1.0`): James must turn and walk toward +X (OTS look direction)!
    sim.input
        .set_host_keyboard_state(0.0, 1.0, 0.0, 0.0, true, false);
    for _ in 0..12 {
        sim.tick();
    }
    assert!(
        sim.scenario.player_position.x > 50.0,
        "OTS 'W' at orbit_yaw=+PI/2 must move +X, got {:?}",
        sim.scenario.player_position
    );

    // Press 'X' (`press_shoulder_swap`) -> Left Shoulder
    sim.input.press_shoulder_swap();
    sim.tick();
    assert_eq!(sim.modern_camera.ots.shoulder_side, OtsShoulderSide::Left);

    // 3. Press 'V' -> FirstPerson (inherits `ots.orbit_yaw == +PI/2` East!):
    //    At look_yaw = +PI/2, diagonal W+D (`+3*PI/4`) moves (+X, -Z), while IJKL (`look_x=1, look_y=0.5`) pans right & pitches up!
    sim.snap_player_transform(Vec3::ZERO, 0.0);
    sim.input.press_camera_mode_cycle();
    sim.input
        .set_host_keyboard_state(1.0, 1.0, 1.0, 0.5, false, false);
    for _ in 0..8 {
        sim.tick();
    }
    assert_eq!(sim.active_camera_mode(), GameplayCameraMode::FirstPerson);
    assert!(
        sim.scenario.player_position.x > 5.0 && sim.scenario.player_position.z < -5.0,
        "FPS W+D from inherited orbit_yaw=+PI/2 must move (+X, -Z), got {:?}",
        sim.scenario.player_position
    );
    assert!(sim.modern_camera.first_person.look_yaw > std::f32::consts::FRAC_PI_2 + 0.05);
    assert!(sim.modern_camera.first_person.look_pitch < 0.0);

    // Let the 18-tick OTS -> FirstPerson crossfade settle, then verify listener yaw/pitch matches FirstPerson look
    sim.input
        .set_host_keyboard_state(0.0, 0.0, 0.0, 0.0, false, false);
    for _ in 0..12 {
        sim.tick();
    }
    let (fp_yaw, fp_pitch) = sim.active_listener_yaw_pitch(1.0);
    assert!((fp_yaw - sim.modern_camera.first_person.look_yaw).abs() < 1e-2);
    assert!((fp_pitch - sim.modern_camera.first_person.look_pitch).abs() < 1e-2);
}

#[test]
fn test_sh2_84_active_listener_yaw_pitch_matches_vb_wvs_matrix_and_modern_modes() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    // Fixed rail camera looking along +Z while James walks toward the camera (player_yaw = PI)
    sim.snap_player_transform(Vec3::ZERO, std::f32::consts::PI);
    sim.camera.curr_snapshot.eye = Vec3::new(0.0, -900.0, -2500.0);
    sim.camera.curr_snapshot.target = Vec3::new(0.0, -900.0, 0.0);
    sim.camera.prev_snapshot = sim.camera.curr_snapshot;

    let (rail_yaw, rail_pitch) = sim.active_listener_yaw_pitch(1.0);
    assert!(
        rail_yaw.abs() < 1e-4,
        "SeCallPosDirection (0x00192990) must follow active camera view (+Z -> yaw 0), got {rail_yaw}"
    );
    assert!(rail_pitch.abs() < 1e-4);

    // OverTheShoulder orbited +90 deg (+X) and pitched down +0.30 rad
    sim.modern_camera.active_mode = GameplayCameraMode::OverTheShoulder;
    sim.modern_camera.reset_to_player(
        sim.scenario.character,
        Vec3::ZERO,
        0.0,
        &sim.camera.curr_snapshot,
    );
    sim.modern_camera.ots.orbit_yaw = std::f32::consts::FRAC_PI_2;
    sim.modern_camera.ots.orbit_pitch = 0.30;
    sim.tick();
    let (ots_yaw, ots_pitch) = sim.active_listener_yaw_pitch(1.0);
    assert!((ots_yaw - std::f32::consts::FRAC_PI_2).abs() < 0.05);
    assert!((ots_pitch - 0.30).abs() < 0.05);
}

#[test]
fn test_sh2_65_handoff_player_after_cutscene_grounds_dds_root_offset_to_cld_floor() {
    use sh2_assets::formats::cld::FloorTriangle;

    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    // Opening Restroom (`er01.cld`) walkable floor quad at Y = 0.0 around (-19110.6, 19765.3)
    sim.collision.floors.push(FloorTriangle::new(
        [
            [-21000.0, 0.0, 18000.0],
            [-17000.0, 0.0, 18000.0],
            [-17000.0, 0.0, 22000.0],
        ],
        0,
    ));
    sim.collision.floors.push(FloorTriangle::new(
        [
            [-21000.0, 0.0, 18000.0],
            [-17000.0, 0.0, 22000.0],
            [-21000.0, 0.0, 22000.0],
        ],
        0,
    ));

    // `first_toilet.dds` `hhh_jms_pos` ends with a root-bone vertical offset Y = -543.2 (> max_step_down 350.0)
    sim.handoff_player_after_cutscene(Vec3::new(-19110.6, -543.2, 19765.3), 3.0);
    assert!(
        sim.scenario.player_position.y.abs() < 1e-4,
        "handoff_player_after_cutscene must ground Y=-543.2 onto floor Y=0.0, got {:?}",
        sim.scenario.player_position
    );
    assert!((sim.prev_player_position.y).abs() < 1e-4);
    assert!((sim.scenario.player_yaw - 3.0).abs() < 1e-4);
}

#[test]
fn test_sh2_359_ots_flashlight_follows_james_facing_not_camera_when_turned_opposite() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let ap30_pos = Vec3::new(-20_102.752, 0.0, 21_400.773);
    let james_yaw = 49.852_737_f32.to_radians();
    let james_fwd = Vec3::new(james_yaw.sin(), 0.0, james_yaw.cos());
    sim.snap_player_transform(ap30_pos, james_yaw);

    // Activate Over-the-Shoulder and orbit camera 180° opposite James (camera looks toward wall behind him)
    sim.modern_camera.active_mode = GameplayCameraMode::OverTheShoulder;
    sim.modern_camera.reset_to_player(
        sim.scenario.character,
        ap30_pos,
        james_yaw + std::f32::consts::PI,
        &sim.camera.curr_snapshot,
    );

    for _ in 0..30 {
        sim.tick();
    }

    let (_, ray_dir) = sim.interpolated_flashlight_ray(1.0);
    let frame = sim.modern_camera.curr_frame;
    assert!(
        ray_dir.dot(james_fwd) > 0.98,
        "OTS flashlight must shine along James's chest facing ({james_fwd:?}), got {ray_dir:?}"
    );
    assert!(
        ray_dir.dot(frame.aim_dir) < -0.90,
        "OTS flashlight must NOT shine backward along opposite OTS camera aim_dir ({:?}), got {ray_dir:?}",
        frame.aim_dir
    );
    assert!(
        (frame.flashlight_dir - james_fwd).length() < 1e-4,
        "ModernCameraFrame::flashlight_dir in OTS must match James's facing"
    );

    // First-Person mode locks player_yaw to look_yaw and couples flashlight pitch/yaw to aim_dir
    sim.modern_camera.active_mode = GameplayCameraMode::FirstPerson;
    sim.modern_camera.reset_to_player(
        sim.scenario.character,
        ap30_pos,
        james_yaw,
        &sim.camera.curr_snapshot,
    );
    sim.modern_camera.first_person.look_pitch = -0.25;
    for _ in 0..5 {
        sim.tick();
    }
    let (_, fp_dir) = sim.interpolated_flashlight_ray(1.0);
    let fp_frame = sim.modern_camera.curr_frame;
    assert!(
        fp_dir.dot(fp_frame.aim_dir) > 0.99,
        "First-Person flashlight must follow camera aim_dir ({:?}), got {fp_dir:?}",
        fp_frame.aim_dir
    );
}

#[test]
fn sh2_527_returning_to_classic_rail_avoids_radial_to_planar_fog_pop() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_room = "ca12".to_string();
    sim.scenario.player_position = Vec3::new(11_190.589, 1_590.229_2, -23_599.842);
    sim.camera.curr_snapshot.eye = Vec3::new(12_470.0, -297.3, -24_550.6);
    sim.camera.prev_snapshot.eye = sim.camera.curr_snapshot.eye;

    // Enter First-Person mode: radial distance is active to prevent free-look yaw fog pumping.
    sim.modern_camera.set_mode_smooth(
        GameplayCameraMode::FirstPerson,
        &sim.camera.curr_snapshot,
        sim.scenario.character,
        sim.scenario.player_position,
        sim.scenario.player_yaw,
    );
    sim.tick();
    let fp_comp = sim.evaluate_modern_camera_fog_compensation(1.0, 1.0 / 60.0, false, true);
    assert!(
        fp_comp.use_radial_distance,
        "FirstPerson must keep radial fog distance active"
    );

    // Switch back to ClassicPs2Rail: while transitioning (not yet Settled), use_radial_distance
    // must already be false so off-axis landmarks (ca12 stone gate) do not pop ~30-40% clearer
    // on the frame ModeTransitionState settles (`SH2-527`, `123338` -> `123345`).
    sim.modern_camera.set_mode_smooth(
        GameplayCameraMode::ClassicPs2Rail,
        &sim.camera.curr_snapshot,
        sim.scenario.character,
        sim.scenario.player_position,
        sim.scenario.player_yaw,
    );
    sim.tick();
    assert!(
        !matches!(
            sim.modern_camera.transition,
            crate::modern_camera::ModeTransitionState::Settled
        ),
        "test must exercise mid-transition ClassicPs2Rail state"
    );
    let mid_comp = sim.evaluate_modern_camera_fog_compensation(1.0, 1.0 / 60.0, false, true);
    assert!(
        !mid_comp.use_radial_distance,
        "returning to ClassicPs2Rail must use planar view_z (no radial->planar pop on settle)"
    );
}
