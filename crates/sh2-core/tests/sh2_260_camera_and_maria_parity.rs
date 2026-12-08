//! Deterministic golden-vector and retail-asset parity tests for `SH2-260`:
//! 1. Historical Society stairwell (`ps09`, Stage 28): `.cld` floor normal slowdown
//!    (`PlayerUpdatePosition3D` `0x0011c340`) & retail `sh2pc.exe` unscaled-Y braking
//!    (`FUN_0051c100` `0x0051c100`).
//! 2. Lakeview Hotel 3F (`rr63`, Stage 42): `RoadType::Event` (`vcRetRoadUsePriority`
//!    `0x00197a10` / `0x0051a500`) & `.mes` dialogue hold (`EventExecMessage` `0x001a9cc0`)
//!    yielding `FirstPerson` / `OverTheShoulder` and cleanly re-seeding on exit.
//! 3. West South Vale / Heaven's Night Alley (`cc50`): Maria `.cld` LOS direct steering,
//!    stale trail pruning, obstructed breadcrumb fallback, and `500.0` (`SH2_WORLD_UNIT_SCALE`)
//!    speed integration (`mar_sub_walk` `0x002253b0` / `mar_sub_run` `0x00225540`).
//! 4. `cc50.cam` `[4]` `FixedAngle` -> `[1]` `Chase` non-warp azimuth seeding without snap-flip
//!    + `vcGetUseWatchAndCamMvParam` (`0x0019c4b0` / `0x0051bf00`) `chara_mv_spd` golden vector.

use std::path::PathBuf;

use glam::Vec3;
use sh2_assets::formats::cam::{parse_cam, CamMovementType, RoadType};
use sh2_assets::formats::cld::{parse_cld, FloorTriangle, WallSegment};
use sh2_core::ai::maria::{
    BreadcrumbPoint, MariaCompanionController, MARIA_RUN_SPEED_PARAM, MARIA_WALK_SPEED_PARAM,
};
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::camera::kinematics::{
    vc_get_use_watch_and_cam_mv_param, vc_renewal_cam_data, CAM_MV_PRM_NRML, WATCH_MV_PRM_NRML,
};
use sh2_core::camera::Ps2CameraController;
use sh2_core::collision::CollisionWorld;
use sh2_core::event_camera::{ScriptCameraController, ScriptCameraMode, ScriptTransitionKind};
use sh2_core::locomotion::SH2_WORLD_UNIT_SCALE;
use sh2_core::modern_camera::{ExternalCameraHandoff, GameplayCameraMode};
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

fn retail_bg_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/bg")
        .join(rel)
}

#[test]
fn sh2_260_ps09_stairwell_floor_normal_slowdown_and_retail_unscaled_y_tracking() {
    // 1. Golden-vector check on `vc_renewal_cam_data` (`SLUS_202.28` `vcRenewalCamData`
    //    `0x0019c840`, `view/vc_main.c:3421-3424`, `SH2-273`):
    //    `/ 500.0` Y scaling brakes smoothly inside 333 mm (`200 mm -> lim = 600 mm/s`,
    //    preventing `ob01` Slot #1 bounce) while allowing full `accel_y` acceleration at
    //    `>= 333 mm` (`500 mm -> lim = 1500 >= max_spd_y = 1000 mm/s`) for `ps09` stairwells.
    let mut cam_pos = Vec3::new(0.0, 1000.0, 0.0);
    let cam_tgt_far = Vec3::new(0.0, 1500.0, 0.0);
    let mut cam_velo = Vec3::new(0.0, 600.0, 0.0);
    let mut mv_ang_y = 0.0;
    let dt = 1.0 / 60.0;
    vc_renewal_cam_data(
        &mut cam_pos,
        cam_tgt_far,
        &mut cam_velo,
        &mut mv_ang_y,
        &CAM_MV_PRM_NRML,
        false,
        dt,
    );
    assert!(
        cam_velo.y > 600.0,
        "SLUS_202.28 vcRenewalCamData must accelerate at full accel_y at 500 mm delta (got velo.y={})",
        cam_velo.y
    );
    let mut cam_pos_near = Vec3::new(0.0, 1000.0, 0.0);
    let cam_tgt_near = Vec3::new(0.0, 1200.0, 0.0);
    let mut cam_velo_near = Vec3::new(0.0, 800.0, 0.0);
    vc_renewal_cam_data(
        &mut cam_pos_near,
        cam_tgt_near,
        &mut cam_velo_near,
        &mut mv_ang_y,
        &CAM_MV_PRM_NRML,
        false,
        dt,
    );
    assert!(
        (cam_velo_near.y - 600.0).abs() < 1e-3,
        "SLUS_202.28 vcRenewalCamData / 500.0 must brake Y to 600.0 mm/s at 200 mm delta (got velo.y={})",
        cam_velo_near.y
    );

    // 2. Retail `ps09.cld` + `ps09.cam` stairwell descent check (`Stage 28`).
    let cld_path = retail_bg_path("ps/ps09.cld");
    let cam_path = retail_bg_path("ps/ps09.cam");
    if !cld_path.exists() || !cam_path.exists() {
        return;
    }
    let cld_bytes = std::fs::read(&cld_path).expect("read ps09.cld");
    let cld = parse_cld(&cld_bytes).expect("parse ps09.cld");
    let cam_bytes = std::fs::read(&cam_path).expect("read ps09.cam");
    let cam = parse_cam(&cam_bytes).expect("parse ps09.cam");

    let world = CollisionWorld::from_cld(&cld);
    // Mid-stairwell sample near the playtest report coordinate (`X = -11520, Z = 93774.7`).
    let sample = world
        .sample_floor_surface(-11520.0, 93774.7, 13109.3, 2500.0, 2500.0)
        .expect("ps09 stairwell floor triangle must exist");
    assert!(
        sample.normal.z.abs() > 0.45 && sample.normal.y < -0.80,
        "ps09 ~30.2-degree stairwell normal expected |nz|>0.45, ny<-0.80, got {:?}",
        sample.normal
    );

    // Verify `SimulationCore::tick()` wires `active_floor_normal` into `LocomotionInput`,
    // reducing horizontal run speed on the 30.2° stairwell by `cos(nz)^2` (~0.768x).
    let mut sim_slope = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim_slope.collision = world;
    sim_slope.camera.set_cam_file(Some(cam));
    sim_slope.camera.stage_id = 28;
    sim_slope.camera.active_room_id = Some("ps09".to_string());
    let start_pos = Vec3::new(-11520.0, sample.height_y, 93774.7);
    sim_slope.snap_player_transform(start_pos, std::f32::consts::PI);
    sim_slope.reset_cameras_to_player(start_pos, std::f32::consts::PI);

    // Run down the stairwell (toward -Z, where Y increases) for 4 seconds (240 ticks).
    for _ in 0..240 {
        sim_slope
            .input
            .set_host_keyboard_state(0.0, 1.0, 0.0, 0.0, true, false);
        sim_slope.tick();
    }
    assert!(
        sim_slope.active_floor_normal.z.abs() > 0.40,
        "SimulationCore must cache sloped active_floor_normal during stairwell descent, got {:?}",
        sim_slope.active_floor_normal
    );
    let vertical_lag_mm =
        (sim_slope.scenario.player_position.y - sim_slope.camera.curr_snapshot.eye.y).abs();
    // Before SH2-260, vertical lag grew to 3350-3450 mm; with floor normal slowdown + retail
    // unscaled Y tracking, camera eye stays within normal stairwell framing (~1.5-2.6 m).
    assert!(
        vertical_lag_mm < 2800.0,
        "ps09 stairwell camera lagged too far vertically ({vertical_lag_mm:.1} mm; player_y={:.1}, cam_y={:.1})",
        sim_slope.scenario.player_position.y,
        sim_slope.camera.curr_snapshot.eye.y
    );
}

#[test]
fn sh2_260_rr63_event_road_and_dialogue_hold_yield_fps_and_ots_cleanly() {
    // 1. Verify retail `ap/ap30.cam` (`[4]` = `RoadType::Effect` + `VC_RD_WARP_IN_F`,
    //    `[5]` = `RoadType::Event`) yields `FirstPerson` & `OverTheShoulder` to
    //    `ScriptedEventLocked` and cleanly re-seeds on exit (`vcRetRoadUsePriority` `0x00197a10`).
    let ap30_path = retail_bg_path("ap/ap30.cam");
    if !ap30_path.exists() {
        return;
    }
    let ap30_bytes = std::fs::read(&ap30_path).expect("read ap30.cam");
    let ap30_cam = parse_cam(&ap30_bytes).expect("parse ap30.cam");
    assert!(
        ap30_cam.records.len() > 5
            && ap30_cam.records[4].rd_type == RoadType::Effect
            && ap30_cam.records[5].rd_type == RoadType::Event,
        "ap30.cam must have [4]=Effect (warp-in) and [5]=Event"
    );

    let event_center = ap30_cam.records[5].lim_sw.center();
    let event_pos = Vec3::new(event_center[0], 0.0, event_center[2]);
    let effect_center = ap30_cam.records[4].lim_sw.center();
    let effect_pos = Vec3::new(effect_center[0], 0.0, effect_center[2]);
    let normal_center = ap30_cam.records[1].lim_sw.center();
    let normal_pos = Vec3::new(normal_center[0], 0.0, normal_center[2]);

    for mode in [
        GameplayCameraMode::FirstPerson,
        GameplayCameraMode::OverTheShoulder,
    ] {
        let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
        sim.camera.set_cam_file(Some(ap30_cam.clone()));
        sim.camera.stage_id = 10;
        sim.camera.active_room_id = Some("ap30".to_string());
        sim.snap_player_transform(normal_pos, 0.4);
        sim.reset_cameras_to_player(normal_pos, 0.4);
        sim.set_camera_mode(mode);
        for _ in 0..30 {
            sim.tick();
        }
        assert!(
            matches!(
                sim.modern_camera.handoff,
                ExternalCameraHandoff::GameplayActive
            ),
            "mode {mode:?} should be GameplayActive on normal Road"
        );

        // Step into `ap30.cam #5` (`RoadType::Event`): FPS/OTS must yield to `ScriptedEventLocked`.
        sim.snap_player_transform(event_pos, 0.4);
        sim.tick();
        assert_eq!(sim.camera.active_road_index, Some(5));
        assert!(
            matches!(
                sim.modern_camera.handoff,
                ExternalCameraHandoff::ScriptedEventLocked { .. }
            ),
            "mode {mode:?} must yield to ScriptedEventLocked inside RoadType::Event"
        );
        let active_snap = sim.active_camera_snapshot(1.0);
        assert!(
            active_snap.eye.distance(sim.camera.curr_snapshot.eye) < 1.0,
            "mode {mode:?} active eye must match authored RoadType::Event eye"
        );

        // Step into `ap30.cam #4` (`RoadType::Effect` with `VC_RD_WARP_IN_F`): must stay locked.
        sim.snap_player_transform(effect_pos, 0.4);
        sim.tick();
        assert!(
            matches!(
                sim.modern_camera.handoff,
                ExternalCameraHandoff::ScriptedEventLocked { .. }
            ),
            "mode {mode:?} must yield to ScriptedEventLocked inside warp RoadType::Effect"
        );

        // Step back onto normal `Road`: handoff must release and re-seed modern camera cleanly.
        let exit_yaw = 1.25;
        sim.snap_player_transform(normal_pos, exit_yaw);
        sim.tick();
        assert!(
            !matches!(
                sim.modern_camera.handoff,
                ExternalCameraHandoff::ScriptedEventLocked { .. }
            ),
            "mode {mode:?} must release ScriptedEventLocked after leaving RoadType::Event/Effect"
        );
        if mode == GameplayCameraMode::FirstPerson {
            assert!(
                (sim.modern_camera.first_person.look_yaw - exit_yaw).abs() < 0.05,
                "FirstPerson look_yaw must re-seed cleanly to player yaw on exit"
            );
        } else {
            assert!(
                (sim.modern_camera.ots.orbit_yaw - exit_yaw).abs() < 0.05,
                "OverTheShoulder orbit_yaw must re-seed cleanly to player yaw on exit"
            );
        }
    }

    // 2. Verify retail `rr/rr63.cam` + `ScriptCameraController` dialogue hold (`EventExecMessage`
    //    `0x001a9cc0`) locks and releases cleanly.
    let rr63_path = retail_bg_path("rr/rr63.cam");
    if !rr63_path.exists() {
        return;
    }
    let rr63_bytes = std::fs::read(&rr63_path).expect("read rr63.cam");
    let rr63_cam = parse_cam(&rr63_bytes).expect("parse rr63.cam");
    let rr63_pos = Vec3::new(61021.0, -937.0, -17261.0);
    let mut script_cam = ScriptCameraController::new();
    let mut ps2_cam = Ps2CameraController::new();
    ps2_cam.set_cam_file(Some(rr63_cam));
    ps2_cam.reset_to_player(rr63_pos, 0.0);
    script_cam.begin_mes_dialogue_camera(42, &mut ps2_cam, None);
    assert!(script_cam.is_overriding());
    assert!(matches!(
        script_cam.mode,
        ScriptCameraMode::DialogueHold { message_id: 42, .. }
    ));
    script_cam.return_pre_auto_cam_work(ScriptTransitionKind::WarpCut, &mut ps2_cam, rr63_pos, 0.0);
    assert!(!script_cam.is_overriding());
}

#[test]
fn sh2_260_maria_los_direct_steering_trail_pruning_and_500_speed_scale() {
    let mut maria = MariaCompanionController::new(DifficultyLevel::Normal);
    maria.spawn(Vec3::new(0.0, 0.0, 0.0), 0.0);
    // Inject stale breadcrumbs BEHIND Maria (negative Z) while James is AHEAD (positive Z).
    maria.trail.push_back(BreadcrumbPoint {
        position: Vec3::new(0.0, 0.0, -3000.0),
        yaw: 0.0,
    });
    maria.trail.push_back(BreadcrumbPoint {
        position: Vec3::new(0.0, 0.0, -2000.0),
        yaw: 0.0,
    });

    // Empty unobstructed `.cld` world: LOS is clear -> Maria must prune stale trail and move +Z.
    let open_world = CollisionWorld::new();
    let james_pos = Vec3::new(0.0, 0.0, 3000.0);
    let dt = 1.0 / 60.0;
    for _ in 0..30 {
        maria.update_with_collision(james_pos, 0.0, &[], Some(&open_world), dt);
    }
    assert!(maria.has_los_to_james);
    assert!(
        maria.trail.is_empty(),
        "stale breadcrumbs must be pruned while LOS is clear"
    );
    assert!(
        maria.position.z > 0.0,
        "Maria must steer directly toward James (+Z), not backward to stale trail (z={})",
        maria.position.z
    );
    // Speed scale check: max run speed is `MARIA_RUN_SPEED_PARAM * SH2_WORLD_UNIT_SCALE` = `1750 mm/s`
    // (30 ticks = 0.5 s -> <= 875 mm, never the old 1750 mm bug from `* 1000.0`).
    let max_possible_run_dist = MARIA_RUN_SPEED_PARAM * SH2_WORLD_UNIT_SCALE * (30.0 * dt) + 1.0;
    assert!(
        maria.position.z <= max_possible_run_dist,
        "Maria run distance {:.1} mm exceeded 1:1 PS2 500.0 scale bound {:.1} mm",
        maria.position.z,
        max_possible_run_dist
    );

    // Walk speed scale check (`MARIA_WALK_SPEED_PARAM * 500.0 = 700 mm/s`).
    let mut maria_walk = MariaCompanionController::new(DifficultyLevel::Normal);
    maria_walk.spawn(Vec3::ZERO, 0.0);
    let walk_target = Vec3::new(0.0, 0.0, 1500.0);
    for _ in 0..30 {
        maria_walk.update_with_collision(walk_target, 0.0, &[], Some(&open_world), dt);
    }
    let max_possible_walk_dist = MARIA_WALK_SPEED_PARAM * SH2_WORLD_UNIT_SCALE * (30.0 * dt) + 1.0;
    assert!(
        maria_walk.position.z > 50.0 && maria_walk.position.z <= max_possible_walk_dist,
        "Maria walk distance {:.1} mm must respect 1:1 500.0 scale (max {:.1} mm)",
        maria_walk.position.z,
        max_possible_walk_dist
    );

    // Obstructed `.cld` wall between Maria and James -> `has_los_to_james == false`, uses trail.
    let mut walled = CollisionWorld::new();
    walled.add_extra_wall(WallSegment {
        start: [-2000.0, 500.0],
        end: [2000.0, 500.0],
        y_top: -2500.0,
        y_bottom: 500.0,
        group: 0,
        material: 0,
    });
    walled.floors.push(FloorTriangle::new(
        [
            [-5000.0, 0.0, -5000.0],
            [5000.0, 0.0, -5000.0],
            [0.0, 0.0, 5000.0],
        ],
        0,
    ));
    let mut maria_blocked = MariaCompanionController::new(DifficultyLevel::Normal);
    maria_blocked.spawn(Vec3::new(0.0, 0.0, 0.0), 0.0);
    // Seed a doorway waypoint around the wall at X = 2500, Z = 0.
    maria_blocked.trail.push_back(BreadcrumbPoint {
        position: Vec3::new(2500.0, 0.0, 0.0),
        yaw: 0.0,
    });
    maria_blocked.update_with_collision(Vec3::new(0.0, 0.0, 2500.0), 0.0, &[], Some(&walled), dt);
    assert!(
        !maria_blocked.has_los_to_james,
        "wall between Maria and James must clear has_los_to_james"
    );
    assert!(
        maria_blocked.position.x > 0.0,
        "when LOS is blocked, Maria must steer toward breadcrumb waypoint (+X), got {:?}",
        maria_blocked.position
    );
}

#[test]
fn sh2_260_cc50_fixed_angle_to_chase_no_snap_and_chara_mv_spd_golden_vector() {
    // 1. Golden vector for `vcGetUseWatchAndCamMvParam` (`SLUS_202.28` `0x0019c4b0` /
    //    `sh2pc.exe` `FUN_0051bf00` `0x0051bf00`): `chara_mv_spd` (mm/s) clamped to `[0.0, 2.0]`.
    let (w0, _) = vc_get_use_watch_and_cam_mv_param(0.0, 0.0, false, 1, false, 0.0, None, None);
    let (w_mid, _) = vc_get_use_watch_and_cam_mv_param(0.0, 0.0, false, 1, false, 1.25, None, None);
    let (w_run, _) =
        vc_get_use_watch_and_cam_mv_param(0.0, 0.0, false, 1, false, 2400.0, None, None);
    assert!((w0.ang_accel_y - WATCH_MV_PRM_NRML.ang_accel_y).abs() < 1e-6);
    assert!((w_mid.ang_accel_y - (WATCH_MV_PRM_NRML.ang_accel_y + 1.25)).abs() < 1e-6);
    assert!((w_run.ang_accel_y - (WATCH_MV_PRM_NRML.ang_accel_y + 2.0)).abs() < 1e-6);

    // 2. Retail `cc50.cam` `[4]` (`FixedAngle`) -> `[1]` (`Chase`) alley-exit transition.
    let cam_path = retail_bg_path("cc/cc50.cam");
    if !cam_path.exists() {
        return;
    }
    let cam_bytes = std::fs::read(&cam_path).expect("read cc50.cam");
    let cam = parse_cam(&cam_bytes).expect("parse cc50.cam");
    assert!(
        cam.records.len() > 4
            && cam.records[4].cam_mv_type == CamMovementType::FixedAngle
            && cam.records[1].cam_mv_type == CamMovementType::Chase,
        "cc50.cam must have [4]=FixedAngle and [1]=Chase"
    );

    let mut ctrl = Ps2CameraController::new();
    ctrl.set_cam_file(Some(cam));
    ctrl.stage_id = 7;
    ctrl.active_room_id = Some("cc50".to_string());

    // Start inside Heaven's Night alley (`[4]` `FixedAngle`, X < -98750) and plant stale
    // `cam_chara2ideal_ang_y` / `old_cam_excl_area_r` values as would accumulate before `FixedAngle`.
    let alley_start = Vec3::new(-99500.0, 0.0, -7000.0);
    ctrl.reset_to_player(alley_start, std::f32::consts::FRAC_PI_2);
    ctrl.raw_state.cam_chara2ideal_ang_y = -std::f32::consts::PI;
    ctrl.raw_state.old_cam_excl_area_r = 2500.0;

    let mut pos = alley_start;
    let mut saw_fixed_angle = false;
    let mut transitioned_to_chase = false;
    let mut max_single_tick_yaw_jump = 0.0_f32;
    let mut prev_fwd = (ctrl.curr_snapshot.target - ctrl.curr_snapshot.eye).normalize_or(Vec3::Z);

    for _ in 0..120 {
        pos.x += 25.0; // Walk +X out of alley across `X = -98750` into `[1]` (`Chase`)
        ctrl.tick(pos, std::f32::consts::FRAC_PI_2, 0.0, 0.0);
        let cur_fwd = (ctrl.curr_snapshot.target - ctrl.curr_snapshot.eye).normalize_or(Vec3::Z);
        if ctrl.mv_type == CamMovementType::FixedAngle {
            saw_fixed_angle = true;
        } else if saw_fixed_angle && ctrl.mv_type == CamMovementType::Chase {
            let dot = prev_fwd.dot(cur_fwd).clamp(-1.0, 1.0);
            let angle_jump = dot.acos();
            max_single_tick_yaw_jump = max_single_tick_yaw_jump.max(angle_jump);
            if !transitioned_to_chase {
                transitioned_to_chase = true;
            }
        }
        prev_fwd = cur_fwd;
    }

    assert!(
        saw_fixed_angle,
        "walk must begin in cc50.cam [4] FixedAngle"
    );
    assert!(
        transitioned_to_chase,
        "walk must cross X = -98750 into cc50.cam [1] Chase"
    );
    assert!(
        max_single_tick_yaw_jump < 0.35,
        "FixedAngle -> Chase alley exit must not snap-flip (max single-tick angle jump = {:.3} rad)",
        max_single_tick_yaw_jump
    );
}
