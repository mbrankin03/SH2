//! Retail `.cam` volume tests, YXZ orientation continuity, and `SH2-169` camera execution tests.

use super::*;

#[test]
fn test_oriented_retail_cam_volumes_ap30_and_ca03() -> Result<(), Box<dyn std::error::Error>> {
    let resolver = AssetPathResolver::resolve();
    let ap30_path = resolver.data_dir.join("bg/ap/ap30.cam");
    if !ap30_path.exists() {
        return Ok(());
    }
    // `bg/ap/ap30.cam` record #5 is a 45° rotated square (`[-20000, 20800] -> [-20565.7, 20234.3] -> [-20000, 19668.6]`).
    let ap30 = parse_cam(&std::fs::read(&ap30_path)?)?;
    let sw = ap30.records[5].lim_sw;
    assert!((sw.orientation_angle_y() - FRAC_PI_4).abs() < 0.02);

    // Center of the diamond is inside; world AABB corner `(-20565.7, 20800.0)` is OUTSIDE the rotated diamond!
    let center = sw.center();
    assert!(sw.contains_point(center, 0.0));
    assert!(
        !sw.contains_point([-20_565.7, center[1], 20_800.0], 0.0),
        "AABB corner outside 45° rotated volume must NOT be contained"
    );

    // Round-trip `world_to_local_xz` -> `local_to_world_xz` on `bg/ca/ca03.cam` (18° diagonal trail).
    let ca03 = parse_cam(&std::fs::read(resolver.data_dir.join("bg/ca/ca03.cam"))?)?;
    for rec in &ca03.records {
        for area in [rec.lim_sw, rec.lim_rd] {
            let (lx, lz) = area.world_to_local_xz(area.x0, area.z0);
            let (wx, wz) = area.local_to_world_xz(lx, lz);
            assert!((wx - area.x0).abs() < 1e-2 && (wz - area.z0).abs() < 1e-2);
        }
    }
    Ok(())
}

#[test]
fn test_yxz_matrix_renewal_base_cam_ang_world_orientation_continuity() {
    // 1. Round-trip `vwRotMatrixYXZ` (0x0019edf0) <-> `vwMatrixToAngleYXZ` (0x0019ee60).
    let ang = Vec3::new(0.35, -1.1, 0.22);
    let mat = vw_rot_matrix_yxz(ang);
    let extracted = vw_matrix_to_angle_yxz(mat);
    assert!((extracted - ang).length() < 1e-5);

    // Gimbal lock ±PI/2 extraction matches `vw_calc.c:305-314`.
    let gimbal_pos = vw_matrix_to_angle_yxz(vw_rot_matrix_yxz(Vec3::new(
        std::f32::consts::FRAC_PI_2,
        0.7,
        0.0,
    )));
    assert!((gimbal_pos.x - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
    assert!((gimbal_pos.y - 0.7).abs() < 1e-5);
    assert!(gimbal_pos.z.abs() < 1e-5);

    // 2. `vcRenewalBaseCamAngAndAdjustOfsCamAng` (0x0019cfa0): changing `base_cam_ang` from
    // non-zero pitch/yaw to a new base must keep world camera orientation `R(base) * R(ofs)` exact!
    let mut base_ang = Vec3::new(0.4, 0.8, 0.0);
    let mut ofs_ang = Vec3::new(-0.25, 0.35, 0.12);
    let (before_mat, _before_ang) =
        vc_make_cam_mat_and_cam_ang_by_base_ang_and_ofs_ang(base_ang, ofs_ang);

    let new_base_ang = Vec3::new(0.55, -0.45, 0.0);
    vc_renewal_base_cam_ang_and_adjust_ofs_cam_ang(&mut base_ang, &mut ofs_ang, new_base_ang);
    assert_eq!(base_ang, new_base_ang);

    let (after_mat, _after_ang) =
        vc_make_cam_mat_and_cam_ang_by_base_ang_and_ofs_ang(base_ang, ofs_ang);
    assert!((after_mat.x_axis - before_mat.x_axis).length() < 1e-5);
    assert!((after_mat.y_axis - before_mat.y_axis).length() < 1e-5);
    assert!((after_mat.z_axis - before_mat.z_axis).length() < 1e-5);

    // 3. `vcMakeOfsCamTgtAng` (0x0019d0f0) + `vcMakeCamMatAndCamAngByBaseAngAndOfsAng` (0x0019d560):
    // Transforming a world watch vector into `base_mat^T` and composing back recovers exact world forward.
    let cam_pos = Vec3::new(100.0, -1500.0, -500.0);
    let watch_tgt = Vec3::new(900.0, -900.0, 1200.0);
    let base_mat_t = vw_rot_matrix_yxz(base_ang).transpose();
    let tgt_ofs = vc_make_ofs_cam_tgt_ang(base_mat_t, watch_tgt, cam_pos, 0.0);
    let (composed_mat, _) = vc_make_cam_mat_and_cam_ang_by_base_ang_and_ofs_ang(base_ang, tgt_ofs);
    let expected_fwd = (watch_tgt - cam_pos).normalize();
    assert!((composed_mat.z_axis - expected_fwd).length() < 1e-5);
}

#[test]
fn test_fixed_angle_warp_clamps_y_via_adj_tgt_mv_vec_y() {
    use crate::camera::Ps2CameraController;
    use sh2_assets::formats::cam::{CamFile, VC_RD_WARP_IN_F};

    // FixedAngle road with `mv_y_type = 3` (`lim_rd.max_hy = -1800.0`, `lim_rd.min_hy = -1200.0`).
    // `vcMakeIdealCamPosForFixAngCam` sets `ideal_pos.y = chara_pos.y` (floor = 50.0), so on warp
    // `vcAutoRenewalCamTgtPos` (0x00199f80) MUST still run `vcAdjTgtMvVecYByCurNearRoad` and clamp
    // `cam_tgt_pos.y` (and `cam_pos.y`) into `[-1800.0, -1200.0]` instead of snapping to `50.0`.
    let fixed_rec = RoadRecord {
        lim_sw: rect_area(-4000.0, 4000.0, -4000.0, 4000.0, 500.0, -3000.0),
        lim_rd: rect_area(-3000.0, 3000.0, -3000.0, 3000.0, -1200.0, -1800.0),
        flags: VC_RD_WARP_IN_F,
        cam_mv_type: CamMovementType::FixedAngle,
        mv_y_type: 3,
        projection: 448.0,
        params: CamMovementParams::FixedAngle(FixAngCamParam {
            ang_x: -0.2,
            ang_y: 0.0,
            ofs_hy: -200.0,
            cam2wth_dist: 2000.0,
        }),
        ..RoadRecord::default()
    };

    let mut ctrl = Ps2CameraController::new();
    ctrl.set_cam_file(Some(CamFile {
        records: vec![fixed_rec],
    }));

    // Warp via `reset_to_player` (`warp = true`, `dt = 0.0`).
    ctrl.reset_to_player(Vec3::new(0.0, 50.0, 0.0), 0.0);
    assert!(
        (ctrl.curr_snapshot.eye.y - (-1200.0)).abs() < 1e-3,
        "FixedAngle warp must clamp Y via vcAdjTgtMvVecYByCurNearRoad to -1200.0, not floor 50.0 (got {})",
        ctrl.curr_snapshot.eye.y
    );
    assert!(
        (ctrl.raw_state.cam_tgt_pos[1] - (-1200.0)).abs() < 1e-3,
        "cam_tgt_pos.y must also be clamped to -1200.0 (got {})",
        ctrl.raw_state.cam_tgt_pos[1]
    );
    assert!(ctrl.raw_state.cam_tgt_velo.iter().all(|v| v.is_finite()));
    assert!(ctrl.raw_state.cam_tgt_spd.is_finite());
}

#[test]
fn test_sh2_169_vc_exec_camera_ordering_through_door_and_projection_ramp() {
    use crate::camera::chase::vc_make_normal_watch_tgt_pos;
    use crate::camera::road_priority::{
        is_road_excluded_by_enemy_flags, signed_xz_dist_from_lim_sw,
    };
    use crate::camera::Ps2CameraController;
    use sh2_assets::formats::cam::{
        CamFile, VC_RD_MARGE_ROAD_F, VC_RD_USE_NEAR_ENEMY_F, VC_RD_USE_NO_ENEMY_F,
    };

    // 1. ThroughDoorSession routes through `vcRenewalCamData` + `vcRenewalCamMatAng` instead of teleporting.
    let mut td_ctrl = Ps2CameraController::new();
    td_ctrl.reset_to_player(Vec3::new(0.0, 0.0, 0.0), 0.0);
    let initial_eye = td_ctrl.curr_snapshot.eye;
    td_ctrl.activate_through_door(Vec3::new(0.0, 0.0, 0.0), 0.0, false);
    td_ctrl.tick(Vec3::new(0.0, 0.0, 20.0), 0.0, 0.0, 0.0);
    assert_eq!(td_ctrl.mv_type, CamMovementType::ThroughDoor);
    // Ideal eye on InitialPullback is `(0, -1137.5, -300.0)` while initial eye was `(0, -1137.5, -1000.0)`.
    // Velocity-bounded integration moves smoothly (< 100 mm in 1 tick), NOT teleporting 700 mm!
    assert!(
        (td_ctrl.curr_snapshot.eye - initial_eye).length() < 100.0,
        "ThroughDoor must integrate via vcRenewalCamData, not teleport (delta={})",
        (td_ctrl.curr_snapshot.eye - initial_eye).length()
    );

    // 2. FixedAngle `trigger_fix_ang_warp` fires `vcWarpForFixAngCam` during `tick`.
    let fix_rec = RoadRecord {
        lim_sw: rect_area(-4000.0, 4000.0, -4000.0, 4000.0, 500.0, -3000.0),
        lim_rd: rect_area(-2000.0, 2000.0, -2000.0, 2000.0, -1200.0, -1800.0),
        kind_id: 1,
        rd_dir_type: 0,
        cam_mv_type: CamMovementType::FixedAngle,
        mv_y_type: 3,
        projection: 448.0,
        params: CamMovementParams::FixedAngle(FixAngCamParam {
            ang_x: -0.2,
            ang_y: 0.0,
            ofs_hy: -200.0,
            cam2wth_dist: 2000.0,
        }),
        ..RoadRecord::default()
    };
    let mut fix_ctrl = Ps2CameraController::new();
    fix_ctrl.set_cam_file(Some(CamFile {
        records: vec![fix_rec],
    }));
    fix_ctrl.reset_to_player(Vec3::ZERO, PI);
    assert_eq!(fix_ctrl.raw_state.fix_cam_mng.exception_f, 0);
    fix_ctrl.search_button_pressed = true;
    fix_ctrl.tick(Vec3::ZERO, PI, 0.0, 0.0);
    assert_eq!(
        fix_ctrl.raw_state.fix_cam_mng.exception_f, 1,
        "FixedAngle search button facing 180 deg away must trigger vcWarpForFixAngCam"
    );

    // 3. Stage 1 (`x >= -20000`, `1.75x`) & Toluca Lake boat (`2550/5610` retail PC) in `vcMakeNormalWatchTgtPos`.
    let chase_rec = RoadRecord {
        area_size_type: AreaSizeType::Wide,
        cam_mv_type: CamMovementType::Chase,
        ofs_watch_hy: -300.0,
        ..RoadRecord::default()
    };
    let normal_tgt = vc_make_normal_watch_tgt_pos(
        &chase_rec,
        Vec3::new(0.0, -1200.0, -1000.0),
        Vec3::ZERO,
        0.0,
        0.0,
        0,
        false,
    );
    let stg1_tgt = vc_make_normal_watch_tgt_pos(
        &chase_rec,
        Vec3::new(0.0, -1200.0, -1000.0),
        Vec3::ZERO,
        0.0,
        0.0,
        1,
        false,
    );
    let boat_tgt = vc_make_normal_watch_tgt_pos(
        &chase_rec,
        Vec3::new(0.0, -1200.0, -1000.0),
        Vec3::ZERO,
        0.0,
        0.0,
        5,
        true,
    );
    // Normal Wide: cir_r=1000, min_dist=2800, cam2chr=1000 -> extra=2800 -> tgt.z = 3800
    assert!((normal_tgt.z - 3800.0).abs() < 1e-2);
    // Stage 1 (x=0 >= -20000): extra = (1750 + 4900) - 1000 = 5650; tgt.z = 5650 + 1750 = 7400
    assert!((stg1_tgt.z - 7400.0).abs() < 1e-2);
    // Boat retail: cir_r=2550, min_dist=5610 -> extra = 8160 - 1000 = 7160; tgt.z = 7160 + 2550 = 9710
    assert!((boat_tgt.z - 9710.0).abs() < 1e-2);

    // 4. Oriented `lim_sw`, `flags & 0x80` (`VC_RD_MARGE_ROAD_F`), Y-excess, and `0x40`/`0x20` enemy flags.
    let rot_sw = RoadArea {
        x0: 0.0,
        z0: 1000.0,
        x1: -1000.0,
        z1: 0.0,
        x2: 0.0,
        z2: -1000.0,
        min_hy: 500.0,
        max_hy: -500.0,
    };
    let rec_no_merge = RoadRecord {
        lim_sw: rot_sw,
        flags: 0,
        ..RoadRecord::default()
    };
    let rec_merge = RoadRecord {
        lim_sw: rot_sw,
        flags: VC_RD_MARGE_ROAD_F,
        ..RoadRecord::default()
    };
    assert_eq!(signed_xz_dist_from_lim_sw(&rec_no_merge, Vec3::ZERO), 0.0);
    assert!(signed_xz_dist_from_lim_sw(&rec_merge, Vec3::ZERO) < -500.0);
    assert!(signed_xz_dist_from_lim_sw(&rec_no_merge, Vec3::new(-1000.0, 0.0, 1000.0)) > 0.0);
    assert!(
        (signed_xz_dist_from_lim_sw(&rec_no_merge, Vec3::new(0.0, -700.0, 0.0)) - 200.0).abs()
            < 1e-3
    );
    assert!(is_road_excluded_by_enemy_flags(
        VC_RD_USE_NEAR_ENEMY_F,
        false
    ));
    assert!(!is_road_excluded_by_enemy_flags(
        VC_RD_USE_NEAR_ENEMY_F,
        true
    ));
    assert!(is_road_excluded_by_enemy_flags(VC_RD_USE_NO_ENEMY_F, true));
    assert!(!is_road_excluded_by_enemy_flags(
        VC_RD_USE_NO_ENEMY_F,
        false
    ));

    // 5. `vcChangeProjectionValue` ramping on smooth road switch (`proj_sec > 0.0`).
    let r0 = RoadRecord {
        lim_sw: rect_area(-2000.0, 0.0, -1000.0, 1000.0, 500.0, -500.0),
        lim_rd: rect_area(-2000.0, 0.0, -1000.0, 1000.0, -1000.0, -1500.0),
        projection: 448.0,
        proj_sec: 0.0,
        ..RoadRecord::default()
    };
    let r1 = RoadRecord {
        lim_sw: rect_area(0.0, 2000.0, -1000.0, 1000.0, 500.0, -500.0),
        lim_rd: rect_area(0.0, 2000.0, -1000.0, 1000.0, -1000.0, -1500.0),
        projection: 800.0,
        proj_sec: 1.0,
        ..RoadRecord::default()
    };
    let mut proj_ctrl = Ps2CameraController::new();
    proj_ctrl.set_cam_file(Some(CamFile {
        records: vec![r0, r1],
    }));
    proj_ctrl.reset_to_player(Vec3::new(-500.0, 0.0, 0.0), 0.0);
    assert!((proj_ctrl.projection_ramp.current_scr_z - 448.0).abs() < 1e-3);
    proj_ctrl.tick(Vec3::new(600.0, 0.0, 0.0), 0.5, 0.0, 0.0);
    assert_eq!(proj_ctrl.active_road_index, Some(1));
    assert!(
        proj_ctrl.projection_ramp.current_scr_z > 448.0
            && proj_ctrl.projection_ramp.current_scr_z < 500.0,
        "projection must ramp smoothly on smooth switch (got {})",
        proj_ctrl.projection_ramp.current_scr_z
    );
    for _ in 0..60 {
        proj_ctrl.tick(Vec3::new(600.0, 0.0, 0.0), 0.5, 0.0, 0.0);
    }
    assert!((proj_ctrl.projection_ramp.current_scr_z - 800.0).abs() < 1e-2);
}

#[test]
fn test_sh2_169_classic_yaw_classic_only_and_scripted_fov_256() {
    use crate::config::{AppConfig, CameraCyclePreset, EnhancedPreset, GameplayCameraMode};
    use crate::event_camera::ScriptedCameraShot;
    use crate::input::ControlScheme;
    use crate::scenario::ScenarioKind;
    use crate::simulation::SimulationCore;
    use crate::types::EventCamSetData;

    // 1. ClassicPs2Rail 2D AnalogDirectional camera_yaw uses `(target - eye)`, not `eye.x.atan2(eye.z)`.
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.collision = crate::collision::CollisionWorld::new();
    sim.input
        .set_control_scheme(ControlScheme::AnalogDirectional);
    sim.snap_player_transform(Vec3::new(5000.0, 0.0, 0.0), 0.0);
    sim.camera.curr_snapshot.eye = Vec3::new(5000.0, -1200.0, -1000.0);
    sim.camera.curr_snapshot.target = Vec3::new(5000.0, -1200.0, 0.0);
    sim.camera.prev_snapshot = sim.camera.curr_snapshot;
    sim.input.state.left_stick_x = 0.0;
    sim.input.state.left_stick_y = 1.0;
    let (loc_in, is_tank) = sim.prepare_locomotion_for_camera();
    assert!(!is_tank);
    assert!(
        loc_in.camera_yaw.abs() < 1e-4,
        "ClassicPs2Rail camera_yaw must be 0.0 (+Z facing), not origin azimuth (got {})",
        loc_in.camera_yaw
    );

    // 2. `EnhancedPreset::Ps2Authentic` locks `R3` via `CameraCyclePreset::ClassicOnly`.
    let mut cfg = AppConfig::default();
    cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert_eq!(
        cfg.controls.camera_cycle_preset,
        CameraCyclePreset::ClassicOnly
    );
    sim.apply_control_options(&cfg.controls);
    sim.input.press_camera_mode_cycle();
    sim.tick();
    assert_eq!(sim.active_camera_mode(), GameplayCameraMode::ClassicPs2Rail);

    // 3. `ScriptedCameraShot::from_event_cam_set_data` uses retail `256.0` half-height.
    let ev_cam = EventCamSetData {
        fov: 90.0,
        ..EventCamSetData::default()
    };
    let shot = ScriptedCameraShot::from_event_cam_set_data(&ev_cam);
    assert!((shot.projection_scr_z.unwrap() - 256.0).abs() < 1e-3);
}

#[test]
fn vc_ret_max_tgt_mv_xz_len_retail_floors_and_boat_override() {
    use crate::camera::chase::vc_ret_max_tgt_mv_xz_len;

    let dt = 1.0 / 60.0;

    // Indoor floor: 1200.0 mm/s (`sh2pc.exe` `0x006c86f0` / `SLUS_202.28` `0x0019a2d0`),
    // checked before `on_boat` (`!BgIsOut() && stage != 5`).
    let indoor = vc_ret_max_tgt_mv_xz_len(0.0, 0.0, 2400.0, false, false, dt);
    assert!((indoor - 1200.0 * dt).abs() < 1e-4);
    let indoor_boat = vc_ret_max_tgt_mv_xz_len(0.0, 0.0, 4500.0, false, true, dt);
    assert!((indoor_boat - 1200.0 * dt).abs() < 1e-4);

    // Outdoor normal floor: retail `sh2pc.exe` `1980.0` mm/s (`0x006c86ec`, `0x44f78000`).
    let outdoor = vc_ret_max_tgt_mv_xz_len(0.0, 0.0, 3375.0, true, false, dt);
    assert!((outdoor - 1980.0 * dt).abs() < 1e-4);

    // Outdoor on-boat floor: retail `sh2pc.exe` `2244.0002` mm/s (`0x006c86e8`, `0x450c4001`).
    let boat_floor = f32::from_bits(0x450c_4001);
    let on_boat = vc_ret_max_tgt_mv_xz_len(0.0, 0.0, 4500.0, true, true, dt);
    assert!((on_boat - boat_floor * dt).abs() < 1e-4);
    assert!(
        on_boat > outdoor,
        "retail sh2pc.exe boat floor (2244.0002) exceeds outdoor floor (1980.0)"
    );

    // Dynamic speed above floor clamps at `max_spd_xz` (`sh2pc.exe` `0x0051b003..0x0051b024`).
    let dyn_unclamped = vc_ret_max_tgt_mv_xz_len(2000.0, 10.0, 4500.0, true, true, dt);
    assert!((dyn_unclamped - 2580.0 * dt).abs() < 1e-4);
    let dyn_clamped = vc_ret_max_tgt_mv_xz_len(4000.0, 100.0, 4500.0, true, true, dt);
    assert!((dyn_clamped - 4500.0 * dt).abs() < 1e-4);

    // Early return when `dyn_spd < floor_spd` (`sh2pc.exe` `0x0051afda..0x0051b000`).
    let early_ret = vc_ret_max_tgt_mv_xz_len(0.0, 0.0, 1000.0, true, false, dt);
    assert!((early_ret - 1980.0 * dt).abs() < 1e-4);
}
