//! Deterministic unit tests for `f32_half_ulp`, `vc_renewal_xz_stall_radius_mm`, and
//! `Ps2CameraController::seed_trace_initial_eye` (`SH2-465`).

use crate::camera::kinematics::{
    f32_half_ulp, vc_renewal_xz_stall_radius_mm, CAM_MV_PRM_OUTDOOR,
    VC_RENEWAL_CAM_DIST_OFS_SCALED, VC_RENEWAL_CAM_POS_SCALE_MM,
};
use crate::camera::{CameraMovementType, Ps2CameraController, SIM_DT_SECS};
use glam::Vec3;

/// Exact base `vcRenewalCamData` arrival deadband (`0.1 * 500.0 = 50.0` mm, math-derived from
/// `SLUS_202.28` `0x0019c840` / `sh2pc.exe` `FUN_0051c100` `0x0051c100`).
const BASE_DEADBAND_MM: f32 = VC_RENEWAL_CAM_DIST_OFS_SCALED * VC_RENEWAL_CAM_POS_SCALE_MM;

#[test]
fn f32_half_ulp_golden_and_edge_cases() {
    assert_eq!(f32_half_ulp(0.0), 0.0);
    assert_eq!(f32_half_ulp(-0.0), 0.0);
    assert_eq!(f32_half_ulp(19_399.375), 0.000_976_562_5); // 2^-10 mm
    assert_eq!(f32_half_ulp(-19_399.375), 0.000_976_562_5);
    assert_eq!(f32_half_ulp(f32::NAN), 0.0);
    assert_eq!(f32_half_ulp(f32::INFINITY), 0.0);
    assert_eq!(f32_half_ulp(f32::NEG_INFINITY), 0.0);
    assert_eq!(f32_half_ulp(f32::MAX), 0.0);
}

#[test]
fn vc_renewal_xz_stall_radius_mm_golden_ob01_and_edge_cases() {
    let ob01_eye = Vec3::new(19_399.375, -4_570.0, -16_552.0);
    let r = vc_renewal_xz_stall_radius_mm(ob01_eye, CAM_MV_PRM_OUTDOOR.accel_xz, SIM_DT_SECS);
    assert!(
        (r - 50.013_02_f32).abs() < 1e-6,
        "expected ob01 f32 stall radius 50.013020 mm, got {r:.6} mm"
    );
    // Exact retail `ob01` Frame-0 delta (`19399.375 - 19349.36328125 = 50.01171875`) lies inside.
    assert!(19_399.375_f32 - 19_349.363_f32 <= r);

    // Zero coordinate yields exact base deadband `50.0 mm`.
    assert_eq!(
        vc_renewal_xz_stall_radius_mm(Vec3::ZERO, CAM_MV_PRM_OUTDOOR.accel_xz, SIM_DT_SECS),
        BASE_DEADBAND_MM
    );

    // Zero, negative, non-finite, or subnormal denominator falls back to exact base `50.0 mm`.
    for (accel, dt) in [
        (0.0, SIM_DT_SECS),
        (CAM_MV_PRM_OUTDOOR.accel_xz, 0.0),
        (-100.0, SIM_DT_SECS),
        (CAM_MV_PRM_OUTDOOR.accel_xz, -SIM_DT_SECS),
        (f32::NAN, SIM_DT_SECS),
        (f32::INFINITY, SIM_DT_SECS),
        (CAM_MV_PRM_OUTDOOR.accel_xz, f32::NAN),
        (CAM_MV_PRM_OUTDOOR.accel_xz, f32::INFINITY),
        (1.0e-38, 1.0), // `0.4 * 1e-38` is subnormal
    ] {
        assert_eq!(
            vc_renewal_xz_stall_radius_mm(ob01_eye, accel, dt),
            BASE_DEADBAND_MM,
            "accel={accel}, dt={dt}"
        );
    }

    // Non-finite eye X or Z returns `0.0` (never let `f32::max(NaN, finite)` mask NaN).
    for bad_eye in [
        Vec3::new(f32::NAN, 0.0, 100.0),
        Vec3::new(100.0, 0.0, f32::NAN),
        Vec3::new(f32::INFINITY, 0.0, 0.0),
        Vec3::new(0.0, 0.0, f32::NEG_INFINITY),
    ] {
        assert_eq!(
            vc_renewal_xz_stall_radius_mm(bad_eye, CAM_MV_PRM_OUTDOOR.accel_xz, SIM_DT_SECS),
            0.0,
            "bad_eye={bad_eye:?}"
        );
    }

    // `f32::MAX` stays finite (no overflow to `INFINITY`).
    let max_r = vc_renewal_xz_stall_radius_mm(
        Vec3::new(f32::MAX, 0.0, 0.0),
        CAM_MV_PRM_OUTDOOR.accel_xz,
        SIM_DT_SECS,
    );
    assert_eq!(max_r, BASE_DEADBAND_MM);
}

#[test]
fn seed_trace_initial_eye_fixed_angle_chase_and_non_finite_guards() {
    // 1. FixedAngle: updates eye, zeroes velocity, preserves `cam_tgt_pos`, shifts watch target.
    let mut ctrl = Ps2CameraController::new();
    let ideal = Vec3::new(19_349.363, -4_570.0, -16_552.0);
    let seeded = Vec3::new(19_399.375, -4_570.0, -16_552.0);
    let delta = seeded - ideal;
    let init_tgt = Vec3::new(19_349.363, -4_236.462_4, -14_580.008);
    ctrl.mv_type = CameraMovementType::FixedAngle;
    ctrl.raw_state.cam_pos = [ideal.x, ideal.y, ideal.z, 1.0];
    ctrl.raw_state.cam_tgt_pos = [ideal.x, ideal.y, ideal.z, 1.0];
    ctrl.raw_state.cam_velo = [100.0, 20.0, -50.0, 0.0];
    ctrl.raw_state.watch_tgt_pos = [init_tgt.x, init_tgt.y, init_tgt.z, 1.0];
    ctrl.ideal_eye = ideal;
    ctrl.prev_snapshot.eye = ideal;
    ctrl.curr_snapshot.eye = ideal;
    ctrl.ideal_target = init_tgt;
    ctrl.prev_snapshot.target = init_tgt;
    ctrl.curr_snapshot.target = init_tgt;

    ctrl.seed_trace_initial_eye(seeded);
    assert_eq!(ctrl.curr_snapshot.eye, seeded);
    assert_eq!(ctrl.prev_snapshot.eye, seeded);
    assert_eq!(ctrl.ideal_eye, seeded);
    assert_eq!(ctrl.raw_state.cam_pos, [seeded.x, seeded.y, seeded.z, 1.0]);
    assert_eq!(
        ctrl.raw_state.cam_mat.m[3],
        [seeded.x, seeded.y, seeded.z, 1.0]
    );
    assert_eq!(ctrl.raw_state.cam_velo, [0.0; 4]);
    assert_eq!(
        ctrl.raw_state.cam_tgt_pos,
        [ideal.x, ideal.y, ideal.z, 1.0],
        "cam_tgt_pos must remain at ideal eye"
    );
    assert_eq!(ctrl.curr_snapshot.target, init_tgt + delta);
    assert_eq!(ctrl.prev_snapshot.target, init_tgt + delta);
    assert_eq!(ctrl.ideal_target, init_tgt + delta);

    // 2. Chase: updates eye & zeroes velocity, preserves BOTH `cam_tgt_pos` and watch targets.
    let mut chase = Ps2CameraController::new();
    let chase_ideal = Vec3::new(0.0, -1_700.0, -3_000.0);
    let chase_seed = Vec3::new(50.0, -1_700.0, -3_000.0);
    let chase_tgt = Vec3::new(0.0, -1_200.0, 0.0);
    chase.mv_type = CameraMovementType::Chase;
    chase.raw_state.cam_pos = [chase_ideal.x, chase_ideal.y, chase_ideal.z, 1.0];
    chase.raw_state.cam_tgt_pos = [chase_ideal.x, chase_ideal.y, chase_ideal.z, 1.0];
    chase.raw_state.cam_velo = [42.0, 0.0, 0.0, 0.0];
    chase.raw_state.watch_tgt_pos = [chase_tgt.x, chase_tgt.y, chase_tgt.z, 1.0];
    chase.ideal_eye = chase_ideal;
    chase.prev_snapshot.eye = chase_ideal;
    chase.curr_snapshot.eye = chase_ideal;
    chase.ideal_target = chase_tgt;
    chase.prev_snapshot.target = chase_tgt;
    chase.curr_snapshot.target = chase_tgt;

    chase.seed_trace_initial_eye(chase_seed);
    assert_eq!(chase.curr_snapshot.eye, chase_seed);
    assert_eq!(chase.raw_state.cam_velo, [0.0; 4]);
    assert_eq!(
        chase.raw_state.cam_tgt_pos,
        [chase_ideal.x, chase_ideal.y, chase_ideal.z, 1.0]
    );
    assert_eq!(chase.curr_snapshot.target, chase_tgt);
    assert_eq!(
        chase.raw_state.watch_tgt_pos,
        [chase_tgt.x, chase_tgt.y, chase_tgt.z, 1.0]
    );

    // 3. Non-finite eye_mm is ignored without modifying state.
    for bad in [
        Vec3::new(f32::NAN, -1_700.0, -3_000.0),
        Vec3::new(0.0, f32::INFINITY, -3_000.0),
        Vec3::new(0.0, -1_700.0, f32::NEG_INFINITY),
    ] {
        chase.seed_trace_initial_eye(bad);
        assert_eq!(chase.curr_snapshot.eye, chase_seed);
    }
}
