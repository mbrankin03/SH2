//! Regression tests for `SH2-484`: pure-rotation sweep stimulus invariance (`MICRO_WALK_MM_PER_TICK == 0.0`),
//! intact Z-fighting / dropout detection under pure yaw pan, and mode-scoped flicker allowlist isolation.

#![cfg(feature = "dev-tools")]

use glam::{Mat4, Vec3, Vec4};
use sh2_app::stage_sweep::allowlist::{
    filter_allowlisted_anomalies_for_mode, is_anomaly_allowlisted_for_mode,
};
use sh2_app::stage_sweep::{
    compute_tile_oscillation_with_reprojection, AnomalyFlag, RotationReprojection, SweepThresholds,
    VisualSweepMode, MICRO_PAN_DEG_PER_TICK, MICRO_WALK_MM_PER_TICK, SWEEP_FRAME_COUNT,
    SWEEP_HEIGHT, SWEEP_WIDTH, TILE_SIZE,
};

#[test]
fn pure_rotation_sweep_preserves_z_fighting_and_dropout_detection() {
    assert_eq!(
        MICRO_WALK_MM_PER_TICK, 0.0,
        "Sweep stimulus must be pure rotation to match RotationReprojection::from_views"
    );

    let thresholds = SweepThresholds::default();
    let vfov = 50.0f32.to_radians();
    let aspect = SWEEP_WIDTH as f32 / SWEEP_HEIGHT as f32;
    let proj = sh2_renderer::perspective_rh_reverse_z(vfov, aspect, 25.0, 120_000.0);
    let inv_proj = proj.inverse();
    let yaw_step = MICRO_PAN_DEG_PER_TICK.to_radians();

    let view_for_t = |t: usize| -> Mat4 {
        let yaw = (t as f32) * yaw_step;
        let fwd = Vec3::new(yaw.sin(), 0.0, yaw.cos());
        Mat4::look_at_rh(Vec3::ZERO, fwd * 2_000.0, Vec3::NEG_Y)
    };
    let reproj = RotationReprojection::from_views(
        proj,
        inv_proj,
        view_for_t(0),
        view_for_t(1),
        view_for_t(2),
    );

    let mut clean_lumas = Vec::with_capacity(SWEEP_FRAME_COUNT);
    for t in 0..SWEEP_FRAME_COUNT {
        let inv_vp = (proj * view_for_t(t)).inverse();
        let mut frame = vec![0.0f32; (SWEEP_WIDTH * SWEEP_HEIGHT) as usize];
        for y in 0..SWEEP_HEIGHT {
            let ndc_y = 1.0 - ((y as f32 + 0.5) / SWEEP_HEIGHT as f32) * 2.0;
            for x in 0..SWEEP_WIDTH {
                let ndc_x = ((x as f32 + 0.5) / SWEEP_WIDTH as f32) * 2.0 - 1.0;
                let world = inv_vp * Vec4::new(ndc_x, ndc_y, 0.5, 1.0);
                let dir = (world.truncate() / world.w).normalize();
                frame[(y * SWEEP_WIDTH + x) as usize] =
                    96.0 + 48.0 * (dir.x.atan2(dir.z) * 18.0).sin();
            }
        }
        clean_lumas.push(frame);
    }

    // 1. Clean pure-rotation pan has zero false positives.
    let clean = compute_tile_oscillation_with_reprojection(
        &clean_lumas,
        SWEEP_WIDTH,
        SWEEP_HEIGHT,
        Some(reproj),
        None,
        &thresholds,
    );
    assert!(clean.max_tile_score <= thresholds.max_tile_oscillation);

    // 2. Thin 3px alternating Z-fighting strip under pure yaw pan is 100% caught.
    let mut zfight = clean_lumas.clone();
    let tx = 14u32;
    let ty = 9u32;
    for (t, frame) in zfight.iter_mut().enumerate() {
        let val = if t % 2 == 0 { 230.0 } else { 15.0 };
        for y in (ty * TILE_SIZE)..((ty + 1) * TILE_SIZE) {
            for x in (tx * TILE_SIZE + 5)..(tx * TILE_SIZE + 8) {
                frame[(y * SWEEP_WIDTH + x) as usize] = val;
            }
        }
    }
    let zf_res = compute_tile_oscillation_with_reprojection(
        &zfight,
        SWEEP_WIDTH,
        SWEEP_HEIGHT,
        Some(reproj),
        None,
        &thresholds,
    );
    assert!(
        zf_res.max_tile_score > thresholds.max_tile_oscillation,
        "3px alternating Z-fighting strip must still trigger under pure yaw pan (got {:.2})",
        zf_res.max_tile_score
    );
    assert_eq!(zf_res.max_tile_coords, (tx, ty));

    // 3. Single-frame 16x16 blackout dropout under pure yaw pan is 100% caught.
    let mut dropped = clean_lumas;
    let tx_d = 18u32;
    let ty_d = 8u32;
    for y in (ty_d * TILE_SIZE)..((ty_d + 1) * TILE_SIZE) {
        for x in (tx_d * TILE_SIZE)..((tx_d + 1) * TILE_SIZE) {
            dropped[6][(y * SWEEP_WIDTH + x) as usize] = 0.0;
        }
    }
    let drop_res = compute_tile_oscillation_with_reprojection(
        &dropped,
        SWEEP_WIDTH,
        SWEEP_HEIGHT,
        Some(reproj),
        None,
        &thresholds,
    );
    assert!(
        drop_res.max_tile_score > thresholds.max_tile_oscillation,
        "1-frame 16x16 dropout must still trigger under pure yaw pan (got {:.2})",
        drop_res.max_tile_score
    );
    assert_eq!(drop_res.max_tile_coords, (tx_d, ty_d));
}

#[test]
fn mode_scoped_flicker_allowlist_keeps_unaffected_modes_strictly_armed() {
    let f = AnomalyFlag::FlickerOscillation;
    let v = VisualSweepMode::VanillaPs2;
    let e = VisualSweepMode::Enhanced;

    // Enhanced-only aliasing exceptions keep VanillaPs2 strictly armed.
    for room in ["qp05", "rr91"] {
        assert!(!is_anomaly_allowlisted_for_mode(room, v, f));
        assert!(is_anomaly_allowlisted_for_mode(room, e, f));
    }
    // Vanilla-only 1-mip / no-AA aliasing exceptions keep Enhanced strictly armed.
    for room in ["ps113", "th09"] {
        assert!(is_anomaly_allowlisted_for_mode(room, v, f));
        assert!(!is_anomaly_allowlisted_for_mode(room, e, f));
    }
    // Both-mode MXL=0 / 512-mip-cap exceptions.
    for room in ["ps21", "rr75", "hp101", "ps135"] {
        assert!(is_anomaly_allowlisted_for_mode(room, v, f));
        assert!(is_anomaly_allowlisted_for_mode(room, e, f));
    }
    // Resolved parallax rooms must NOT be allowlisted in either mode.
    for room in ["ma13", "ps109", "rr25", "rr41", "rr49", "er01"] {
        assert!(!is_anomaly_allowlisted_for_mode(room, v, f));
        assert!(!is_anomaly_allowlisted_for_mode(room, e, f));
    }

    // Non-flicker flags (e.g. CameraInsideWall, BlownOut) are never suppressed.
    let (fails, allowed) =
        filter_allowlisted_anomalies_for_mode("rr91", e, &[f, AnomalyFlag::CameraInsideWall]);
    assert_eq!(fails, vec![AnomalyFlag::CameraInsideWall]);
    assert_eq!(allowed, vec![f]);
}
