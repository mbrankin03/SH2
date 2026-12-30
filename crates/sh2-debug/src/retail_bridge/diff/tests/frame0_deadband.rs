//! Frame-0 `vcRenewalCamData` deadband seeding tests (`SH2-465`).

use glam::Vec3;
use sh2_core::camera::CameraMovementType;
use sh2_core::scenario::ScenarioKind;
use sh2_core::SimulationCore;

use super::{
    run_headless_trace_diff, sample_header, sample_snapshot, strict_vanilla_parity_config,
    GoldenTraceFile, TraceDiffTolerances, TraceSubsystem,
};
use crate::retail_bridge::diff::replay::seed_frame0_camera_if_within_deadband;

fn synthetic_sim_at(eye: Vec3, mv_type: CameraMovementType) -> SimulationCore {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.camera.mv_type = mv_type;
    sim.camera.raw_state.cam_pos = [eye.x, eye.y, eye.z, 1.0];
    sim.camera.raw_state.cam_tgt_pos = [eye.x, eye.y, eye.z, 1.0];
    sim.camera.ideal_eye = eye;
    sim.camera.prev_snapshot.eye = eye;
    sim.camera.curr_snapshot.eye = eye;
    sim
}

#[test]
fn frame0_deadband_synthetic_seeds_within_50mm_and_rejects_beyond_51mm() {
    let ideal = Vec3::new(0.0, -1_700.0, -3_000.0);

    let mut sim_in = synthetic_sim_at(ideal, CameraMovementType::FixedAngle);
    let in_eye = ideal + Vec3::new(50.0, 0.0, 0.0);
    seed_frame0_camera_if_within_deadband(&mut sim_in, in_eye);
    assert_eq!(sim_in.camera.curr_snapshot.eye, in_eye);

    let mut sim_out = synthetic_sim_at(ideal, CameraMovementType::FixedAngle);
    seed_frame0_camera_if_within_deadband(&mut sim_out, ideal + Vec3::new(51.0, 0.0, 0.0));
    assert_eq!(sim_out.camera.curr_snapshot.eye, ideal);
}

#[test]
fn frame0_deadband_rejects_y_offset_beyond_half_ulp() {
    let ideal = Vec3::new(0.0, -1_700.0, -3_000.0);
    let mut sim = synthetic_sim_at(ideal, CameraMovementType::FixedAngle);
    seed_frame0_camera_if_within_deadband(&mut sim, ideal + Vec3::new(10.0, 1.0, 0.0));
    assert_eq!(
        sim.camera.curr_snapshot.eye, ideal,
        "Y mismatch beyond half ULP must not be masked"
    );
}

#[test]
fn frame0_deadband_rejects_self_view_camera_mode() {
    let ideal = Vec3::new(0.0, -1_700.0, -3_000.0);
    let mut sim = synthetic_sim_at(ideal, CameraMovementType::SelfView);
    seed_frame0_camera_if_within_deadband(&mut sim, ideal + Vec3::new(25.0, 0.0, 0.0));
    assert_eq!(
        sim.camera.curr_snapshot.eye, ideal,
        "SelfView (`VC_WARP_CAM_F`) must skip deadband seeding"
    );
}

#[test]
fn frame0_deadband_rejects_non_finite_retail_or_ideal_eye() {
    let ideal = Vec3::new(0.0, -1_700.0, -3_000.0);
    let mut sim = synthetic_sim_at(ideal, CameraMovementType::FixedAngle);
    for bad in [
        Vec3::new(f32::NAN, ideal.y, ideal.z),
        Vec3::new(ideal.x, ideal.y, f32::INFINITY),
        Vec3::new(ideal.x, f32::NEG_INFINITY, ideal.z),
    ] {
        seed_frame0_camera_if_within_deadband(&mut sim, bad);
        assert_eq!(sim.camera.curr_snapshot.eye, ideal);
    }

    let bad_ideal = Vec3::new(f32::NAN, ideal.y, ideal.z);
    let mut sim_bad = synthetic_sim_at(bad_ideal, CameraMovementType::FixedAngle);
    seed_frame0_camera_if_within_deadband(&mut sim_bad, ideal);
    assert!(sim_bad.camera.curr_snapshot.eye.x.is_nan());
}

fn build_ob01_idle_trace(eye_dx: f32) -> GoldenTraceFile {
    let pos = [19_349.363_f32, -69.841, -564.964];
    let yaw = -2.459_293_4_f32;
    let frames = (0..20)
        .map(|i| {
            let mut f = sample_snapshot(6573 + i, pos, yaw);
            f.stage_id = 3;
            f.room_id = 2;
            f.event_index = 4;
            f.camera.eye_mm = [pos[0] + eye_dx, -4_570.0, -16_552.0];
            f.camera.target_mm = [pos[0] + eye_dx, -4_236.462_4, -14_580.008];
            f.camera.fov = 1205.0;
            f
        })
        .collect();
    GoldenTraceFile {
        header: sample_header(false),
        frames,
    }
}

#[test]
fn frame0_deadband_seed_holds_eye_across_20_idle_ticks() {
    if !sh2_assets::AssetPathResolver::resolve()
        .data_dir
        .join("bg/ob/ob01.cam")
        .exists()
    {
        return;
    }
    let mut tol = TraceDiffTolerances::simulation_core_headless();
    tol.check_room_id = false;
    // Inside `vcRenewalCamData` (`0x0019c840` / `0x0051c100`) 50.0 mm deadband: holds < 0.01 mm.
    let report = run_headless_trace_diff(
        &build_ob01_idle_trace(50.0),
        "ob01_deadband_50mm",
        &strict_vanilla_parity_config(),
        &tol,
    )
    .expect("in-deadband replay must succeed");
    assert!(
        report.max_cam_eye_err_mm < 0.01,
        "expected seeded deadband eye to hold < 0.01 mm over 20 idle ticks, got {:.4} mm",
        report.max_cam_eye_err_mm
    );
}

#[test]
fn frame0_offset_beyond_deadband_still_triggers_camera_eye_divergence() {
    if !sh2_assets::AssetPathResolver::resolve()
        .data_dir
        .join("bg/ob/ob01.cam")
        .exists()
    {
        return;
    }
    let mut tol = TraceDiffTolerances::simulation_core_headless();
    tol.check_room_id = false;
    // Beyond deadband (`51.0 mm` > `50.013020 mm` stall radius at x=19399.375): must NOT be masked.
    let report = run_headless_trace_diff(
        &build_ob01_idle_trace(51.0),
        "ob01_beyond_deadband",
        &strict_vanilla_parity_config(),
        &tol,
    )
    .expect("beyond-deadband replay must succeed");
    let first = report
        .first_divergence
        .expect("beyond-deadband offset must diverge on Frame 0");
    assert_eq!(first.frame_idx, 6573);
    assert_eq!(first.subsystem, TraceSubsystem::CameraEye);
    assert!(
        first.delta.unwrap_or(0.0) >= 50.9,
        "expected unmasked Frame-0 CameraEye delta ~51.0 mm, got {:?}",
        first.delta
    );
}
