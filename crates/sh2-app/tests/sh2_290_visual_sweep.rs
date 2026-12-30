//! Calibration / mutation self-tests and fast headless GPU integration tests for the
//! autonomous 214-room visual, luminance & `16x16`-tile oscillation flicker sweep (`SH2-290`).

#![cfg(feature = "dev-tools")]

use std::path::PathBuf;

use sh2_app::stage_sweep::{
    build_four_frame_contact_strip, compute_luminance_and_void, compute_tile_oscillation,
    compute_tile_oscillation_with_reprojection, enumerate_retail_sweep_catalog, evaluate_anomalies,
    render_amplified_magenta_heatmap, rgba_to_luma_bt601, save_rgba_png, AnomalyFlag,
    CatalogFilter, HeadlessRoomHarness, RotationReprojection, ScreenRect, SpatialInvariants,
    SweepThresholds, VisualSweepMode, SWEEP_FRAME_COUNT, SWEEP_HEIGHT, SWEEP_WIDTH, TILE_SIZE,
};
use sh2_assets::AssetPathResolver;

/// Generates a deterministic clean smooth-panning synthetic RGBA8 frame sequence (`640x352`).
///
/// Simulates a slow horizontal camera pan across a softly lit architectural gradient with wall
/// seams so monotonic camera motion produces **zero** false-positive oscillation flags.
fn make_clean_panning_sequence(num_frames: usize) -> Vec<Vec<u8>> {
    let w = SWEEP_WIDTH as usize;
    let h = SWEEP_HEIGHT as usize;
    let mut frames = Vec::with_capacity(num_frames);
    for t in 0..num_frames {
        let mut rgba = vec![0u8; w * h * 4];
        let pan = t as f32 * 0.75;
        for y in 0..h {
            for x in 0..w {
                let u = (x as f32 + pan) / w as f32;
                let v = y as f32 / h as f32;
                let wall = 70.0 + 50.0 * (u * std::f32::consts::TAU).sin().abs();
                let shade = 0.7 + 0.3 * (1.0 - v);
                let val = (wall * shade).clamp(20.0, 200.0) as u8;
                let o = (y * w + x) * 4;
                rgba[o] = val;
                rgba[o + 1] = val.saturating_sub(6);
                rgba[o + 2] = val.saturating_sub(12);
                rgba[o + 3] = 255;
            }
        }
        frames.push(rgba);
    }
    frames
}

fn clean_spatial() -> SpatialInvariants {
    SpatialInvariants {
        player_floor_delta_mm: Some(0.0),
        camera_wall_occluded: false,
        matrices_finite: true,
    }
}

#[test]
fn calibration_clean_panning_room_has_zero_false_positives() {
    let thresholds = SweepThresholds::default();
    let frames = make_clean_panning_sequence(SWEEP_FRAME_COUNT);
    let lumas: Vec<Vec<f32>> = frames.iter().map(|f| rgba_to_luma_bt601(f)).collect();

    let osc = compute_tile_oscillation(&lumas, SWEEP_WIDTH, SWEEP_HEIGHT, None, &thresholds);
    let luma = compute_luminance_and_void(&frames[0], [0, 0, 0], thresholds.clear_color_tolerance);
    let flags = evaluate_anomalies(&luma, &osc, &clean_spatial(), &thresholds);

    assert!(
        flags.is_empty(),
        "Clean smooth-panning room must have 0% false positives, got {flags:?} (max_tile_score={:.2})",
        osc.max_tile_score
    );
    assert!(
        osc.max_tile_score < 2.0,
        "Expected near-zero oscillation on clean pan, got {:.2}",
        osc.max_tile_score
    );
}

#[test]
fn calibration_detects_single_frame_16x16_tile_dropout() {
    let thresholds = SweepThresholds::default();
    let mut frames = make_clean_panning_sequence(SWEEP_FRAME_COUNT);

    // Inject a 1-frame blackout dropout strictly inside tile (12, 7) on frame 6.
    let target_tx = 12u32;
    let target_ty = 7u32;
    for y in (target_ty * TILE_SIZE)..((target_ty + 1) * TILE_SIZE) {
        for x in (target_tx * TILE_SIZE)..((target_tx + 1) * TILE_SIZE) {
            let o = ((y * SWEEP_WIDTH + x) as usize) * 4;
            frames[6][o] = 0;
            frames[6][o + 1] = 0;
            frames[6][o + 2] = 0;
        }
    }

    let lumas: Vec<Vec<f32>> = frames.iter().map(|f| rgba_to_luma_bt601(f)).collect();
    let osc = compute_tile_oscillation(&lumas, SWEEP_WIDTH, SWEEP_HEIGHT, None, &thresholds);
    let luma = compute_luminance_and_void(&frames[0], [0, 0, 0], thresholds.clear_color_tolerance);
    let flags = evaluate_anomalies(&luma, &osc, &clean_spatial(), &thresholds);

    assert!(
        flags.contains(&AnomalyFlag::FlickerOscillation),
        "1-frame 16x16 tile dropout must be detected (score={:.2})",
        osc.max_tile_score
    );
    assert_eq!(
        osc.max_tile_coords,
        (target_tx, target_ty),
        "Worst tile coordinates must pinpoint the exact dropped tile"
    );
}

#[test]
fn calibration_detects_alternating_z_fighting_strip_and_emits_proof_heatmap() {
    let thresholds = SweepThresholds::default();
    let mut frames = make_clean_panning_sequence(SWEEP_FRAME_COUNT);

    // Inject a thin 3px-wide alternating Z-fighting railing strip across tile (20, 10).
    let tx = 20u32;
    let ty = 10u32;
    for (t, frame) in frames.iter_mut().enumerate() {
        let bright = if t % 2 == 0 { 220u8 } else { 20u8 };
        for y in (ty * TILE_SIZE)..((ty + 1) * TILE_SIZE) {
            for x in (tx * TILE_SIZE + 4)..(tx * TILE_SIZE + 7) {
                let o = ((y * SWEEP_WIDTH + x) as usize) * 4;
                frame[o] = bright;
                frame[o + 1] = bright;
                frame[o + 2] = bright;
            }
        }
    }

    let lumas: Vec<Vec<f32>> = frames.iter().map(|f| rgba_to_luma_bt601(f)).collect();
    let osc = compute_tile_oscillation(&lumas, SWEEP_WIDTH, SWEEP_HEIGHT, None, &thresholds);
    let luma = compute_luminance_and_void(&frames[0], [0, 0, 0], thresholds.clear_color_tolerance);
    let flags = evaluate_anomalies(&luma, &osc, &clean_spatial(), &thresholds);

    assert!(
        flags.contains(&AnomalyFlag::FlickerOscillation),
        "Thin 3px alternating Z-fighting strip must NOT be diluted (score={:.2})",
        osc.max_tile_score
    );
    assert_eq!(osc.max_tile_coords, (tx, ty));

    // Also verify contact strip and amplified magenta heatmap helpers.
    let (sw, sh, strip) = build_four_frame_contact_strip(&frames, SWEEP_WIDTH, SWEEP_HEIGHT);
    assert_eq!((sw, sh), (SWEEP_WIDTH * 4, SWEEP_HEIGHT));
    assert_eq!(strip.len(), (sw * sh * 4) as usize);

    let heatmap = render_amplified_magenta_heatmap(
        &frames[osc.worst_frame_idx],
        &osc.per_pixel_osc_map,
        SWEEP_WIDTH,
        SWEEP_HEIGHT,
        osc.max_tile_coords,
    );
    assert_eq!(heatmap.len(), (SWEEP_WIDTH * SWEEP_HEIGHT * 4) as usize);

    if let Some(dir) = std::env::var_os("SH2_290_PROOF_DIR").map(PathBuf::from) {
        save_rgba_png(
            &dir.join("sh2_290_mutation_zfight_heatmap.png"),
            SWEEP_WIDTH,
            SWEEP_HEIGHT,
            &heatmap,
        )
        .expect("save mutation proof heatmap");
    }
}

#[test]
fn calibration_detects_mirror_dropout_pitch_black_blown_out_and_void_rooms() {
    let thresholds = SweepThresholds::default();

    // 1. Mirror-region dropout (alternating 64x64 mirror patch every other frame).
    let mut mirror_frames = make_clean_panning_sequence(SWEEP_FRAME_COUNT);
    for (t, frame) in mirror_frames.iter_mut().enumerate() {
        if t % 2 == 1 {
            for y in 64..128u32 {
                for x in 128..192u32 {
                    let o = ((y * SWEEP_WIDTH + x) as usize) * 4;
                    frame[o] = 5;
                    frame[o + 1] = 5;
                    frame[o + 2] = 5;
                }
            }
        }
    }
    let mirror_lumas: Vec<Vec<f32>> = mirror_frames
        .iter()
        .map(|f| rgba_to_luma_bt601(f))
        .collect();
    let mirror_osc =
        compute_tile_oscillation(&mirror_lumas, SWEEP_WIDTH, SWEEP_HEIGHT, None, &thresholds);
    assert!(
        mirror_osc.max_tile_score > thresholds.max_tile_oscillation,
        "Mirror dropout must trigger oscillation flag (score={:.2})",
        mirror_osc.max_tile_score
    );

    // 2. Pitch-black room.
    let black_frame = vec![0u8; (SWEEP_WIDTH * SWEEP_HEIGHT * 4) as usize];
    let black_luma =
        compute_luminance_and_void(&black_frame, [10, 20, 30], thresholds.clear_color_tolerance);
    let black_flags = evaluate_anomalies(&black_luma, &mirror_osc, &clean_spatial(), &thresholds);
    assert!(black_flags.contains(&AnomalyFlag::PitchBlack));

    // 3. Blown-out whiteout room.
    let white_frame = vec![255u8; (SWEEP_WIDTH * SWEEP_HEIGHT * 4) as usize];
    let white_luma =
        compute_luminance_and_void(&white_frame, [0, 0, 0], thresholds.clear_color_tolerance);
    let white_flags = evaluate_anomalies(&white_luma, &mirror_osc, &clean_spatial(), &thresholds);
    assert!(white_flags.contains(&AnomalyFlag::BlownOut));

    // 4. Clear-color void room (missing map).
    let clear = [110u8, 120, 130];
    let mut void_frame = vec![0u8; (SWEEP_WIDTH * SWEEP_HEIGHT * 4) as usize];
    for px in void_frame.as_chunks_mut::<4>().0 {
        px[0] = clear[0];
        px[1] = clear[1];
        px[2] = clear[2];
        px[3] = 255;
    }
    let void_luma =
        compute_luminance_and_void(&void_frame, clear, thresholds.clear_color_tolerance);
    let void_flags = evaluate_anomalies(&void_luma, &mirror_osc, &clean_spatial(), &thresholds);
    assert!(void_flags.contains(&AnomalyFlag::VoidClearColor));
}

#[test]
fn calibration_player_capsule_aabb_mask_excludes_only_masked_region() {
    let thresholds = SweepThresholds::default();
    let mut frames = make_clean_panning_sequence(SWEEP_FRAME_COUNT);

    // Flicker strictly inside player capsule AABB [288..351, 144..239].
    let player_mask = ScreenRect {
        min_x: 288,
        min_y: 144,
        max_x: 351,
        max_y: 239,
    };
    for (t, frame) in frames.iter_mut().enumerate() {
        let v = if t % 2 == 0 { 220u8 } else { 15u8 };
        for y in 160..224u32 {
            for x in 304..336u32 {
                let o = ((y * SWEEP_WIDTH + x) as usize) * 4;
                frame[o] = v;
                frame[o + 1] = v;
                frame[o + 2] = v;
            }
        }
    }

    let lumas: Vec<Vec<f32>> = frames.iter().map(|f| rgba_to_luma_bt601(f)).collect();
    let masked = compute_tile_oscillation(
        &lumas,
        SWEEP_WIDTH,
        SWEEP_HEIGHT,
        Some(player_mask),
        &thresholds,
    );
    let unmasked = compute_tile_oscillation(&lumas, SWEEP_WIDTH, SWEEP_HEIGHT, None, &thresholds);

    assert!(
        masked.max_tile_score <= thresholds.max_tile_oscillation,
        "Oscillation strictly inside player AABB mask must be ignored (score={:.2})",
        masked.max_tile_score
    );
    assert!(
        unmasked.max_tile_score > thresholds.max_tile_oscillation,
        "Unmasked oscillation must be caught (score={:.2})",
        unmasked.max_tile_score
    );
}

#[test]
fn calibration_rotation_reprojection_rejects_clean_yaw_pan_and_catches_injected_flicker() {
    let thresholds = SweepThresholds::default();
    let vfov = 50.0f32.to_radians();
    let aspect = SWEEP_WIDTH as f32 / SWEEP_HEIGHT as f32;
    let proj = sh2_renderer::perspective_rh_reverse_z(vfov, aspect, 25.0, 120_000.0);
    let inv_proj = proj.inverse();
    let yaw_step = 0.5f32.to_radians();

    let view_for_t = |t: usize| -> glam::Mat4 {
        let yaw = (t as f32) * yaw_step;
        let fwd = glam::Vec3::new(yaw.sin(), 0.0, yaw.cos());
        glam::Mat4::look_at_rh(glam::Vec3::ZERO, fwd * 2_000.0, glam::Vec3::NEG_Y)
    };
    let reproj = RotationReprojection::from_views(
        proj,
        inv_proj,
        view_for_t(0),
        view_for_t(1),
        view_for_t(2),
    );

    // Synthesize a static high-frequency world panorama sampled along each rotating camera ray.
    let mut clean_lumas = Vec::with_capacity(SWEEP_FRAME_COUNT);
    for t in 0..SWEEP_FRAME_COUNT {
        let inv_vp = (proj * view_for_t(t)).inverse();
        let mut frame = vec![0.0f32; (SWEEP_WIDTH * SWEEP_HEIGHT) as usize];
        for y in 0..SWEEP_HEIGHT {
            let ndc_y = 1.0 - ((y as f32 + 0.5) / SWEEP_HEIGHT as f32) * 2.0;
            for x in 0..SWEEP_WIDTH {
                let ndc_x = ((x as f32 + 0.5) / SWEEP_WIDTH as f32) * 2.0 - 1.0;
                let world = inv_vp * glam::Vec4::new(ndc_x, ndc_y, 0.5, 1.0);
                let dir = (world.truncate() / world.w).normalize();
                let az = dir.x.atan2(dir.z);
                let el = dir.y.asin();
                let pattern = 110.0 + 60.0 * (az * 40.0).sin() * (el * 24.0).cos();
                frame[(y * SWEEP_WIDTH + x) as usize] = pattern;
            }
        }
        clean_lumas.push(frame);
    }

    let clean_osc = compute_tile_oscillation_with_reprojection(
        &clean_lumas,
        SWEEP_WIDTH,
        SWEEP_HEIGHT,
        Some(reproj),
        None,
        &thresholds,
    );
    assert!(
        clean_osc.max_tile_score <= thresholds.max_tile_oscillation,
        "Exact RotationReprojection + 3x3 low-pass must produce 0% FP on clean yaw pan (score={:.2})",
        clean_osc.max_tile_score
    );

    // Inject a 1-frame 16x16 dropout under the same yaw rotation -> must still be 100% detected.
    let mut dropped = clean_lumas.clone();
    for y in (8 * TILE_SIZE)..(9 * TILE_SIZE) {
        for x in (18 * TILE_SIZE)..(19 * TILE_SIZE) {
            dropped[6][(y * SWEEP_WIDTH + x) as usize] = 0.0;
        }
    }
    let dropped_osc = compute_tile_oscillation_with_reprojection(
        &dropped,
        SWEEP_WIDTH,
        SWEEP_HEIGHT,
        Some(reproj),
        None,
        &thresholds,
    );
    assert!(
        dropped_osc.max_tile_score > thresholds.max_tile_oscillation,
        "1-frame 16x16 dropout under yaw rotation must be 100% detected (score={:.2})",
        dropped_osc.max_tile_score
    );
}

#[test]
fn headless_gpu_three_representative_rooms_both_modes() {
    let require_retail = std::env::var("SH2_REQUIRE_RETAIL").as_deref() == Ok("1");
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/er/er01.map").exists() {
        if require_retail {
            panic!(
                "SH2_REQUIRE_RETAIL=1 but retail assets missing under {}",
                resolver.data_dir.display()
            );
        }
        return;
    }

    let Some(mut harness) = HeadlessRoomHarness::new(resolver.clone()) else {
        if require_retail {
            panic!("SH2_REQUIRE_RETAIL=1 but no headless wgpu GPU adapter available");
        }
        return;
    };

    let targets = enumerate_retail_sweep_catalog(
        &resolver,
        &CatalogFilter {
            include_rooms: vec!["er01".into(), "ob01".into(), "ap22".into()],
            max_rooms: None,
        },
    );
    assert_eq!(
        targets.len(),
        3,
        "Expected er01, ob01, and ap22 in filtered retail catalog"
    );

    let thresholds = SweepThresholds::default();
    let (entries, frames_rendered) = harness.sweep_targets(
        &targets,
        &[VisualSweepMode::VanillaPs2, VisualSweepMode::Enhanced],
        8,
        &thresholds,
        None,
        None,
        false,
    );
    assert_eq!(entries.len(), 6);
    assert_eq!(frames_rendered, 48);

    for e in &entries {
        assert!(
            e.spatial.matrices_finite,
            "Non-finite matrix in {} ({:?})",
            e.room_id, e.mode
        );
        assert!(
            !e.anomalies.contains(&AnomalyFlag::PitchBlack),
            "Unexpected pitch-black frame in {} ({:?}): p95={:.1}",
            e.room_id,
            e.mode,
            e.luminance.p95
        );
        assert!(
            !e.anomalies.contains(&AnomalyFlag::VoidClearColor),
            "Unexpected void frame in {} ({:?}): void={:.1}%",
            e.room_id,
            e.mode,
            e.luminance.clear_void_ratio * 100.0
        );
        assert!(
            e.passed,
            "Expected {} ({:?}) to pass visual sweep, got anomalies={:?} (max_osc={:.2})",
            e.room_id, e.mode, e.anomalies, e.max_tile_oscillation
        );
    }
}

#[test]
fn retail_ma85_sweep_spawn_avoids_camera_inside_wall() {
    use sh2_app::stage_sweep::{
        MICRO_PAN_DEG_PER_TICK, MICRO_WALK_MM_PER_TICK, SWEEP_MIN_WALL_CLEARANCE_MM,
        SWEEP_NEAR_WALL_PROBE_MM,
    };
    let require_retail = std::env::var("SH2_REQUIRE_RETAIL").as_deref() == Ok("1");
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.is_dir() {
        if require_retail {
            panic!(
                "SH2_REQUIRE_RETAIL=1 but retail assets missing under {}",
                resolver.data_dir.display()
            );
        }
        return;
    }
    let cld = sh2_assets::parse_cld(
        &std::fs::read(resolver.data_dir.join("bg2/ma/ma85.cld")).expect("read bg2/ma/ma85.cld"),
    )
    .expect("parse bg2/ma/ma85.cld");
    let cam = sh2_assets::formats::cam::parse_cam(
        &std::fs::read(resolver.data_dir.join("bg2/ma/ma85.cam")).expect("read bg2/ma/ma85.cam"),
    )
    .expect("parse bg2/ma/ma85.cam");

    let (pos, yaw) =
        sh2_app::stage_sweep::catalog::derive_safe_spawn_from_cld_with_cam(&cld, Some(&cam))
            .expect("ma85 must resolve a safe spawn");
    let filter = sh2_core::collision::raycast::RaycastFilter::default();
    let base_fwd = glam::Vec3::new(yaw.sin(), 0.0, yaw.cos());
    let eye_h = sh2_app::stage_sweep::catalog::SWEEP_EYE_HEIGHT_MM;
    for t in 0..SWEEP_FRAME_COUNT {
        let frame_yaw = yaw + (t as f32) * MICRO_PAN_DEG_PER_TICK.to_radians();
        let walk_mm = (t as f32) * MICRO_WALK_MM_PER_TICK;
        let eye = glam::Vec3::new(
            pos[0] + base_fwd.x * walk_mm,
            pos[1] - eye_h,
            pos[2] + base_fwd.z * walk_mm,
        );
        let fwd = glam::Vec3::new(frame_yaw.sin(), 0.0, frame_yaw.cos());
        let clamped = sh2_core::collision::raycast::clamp_camera_ray(
            eye,
            eye + fwd * SWEEP_NEAR_WALL_PROBE_MM,
            cld.walls.iter(),
            &filter,
        );
        let clearance = (clamped - eye).length();
        assert!(
            clearance >= SWEEP_MIN_WALL_CLEARANCE_MM,
            "ma85 sweep frame {t} hit wall (clearance={clearance:.1} mm, pos={pos:?}, yaw={frame_yaw:.3})"
        );
    }

    // Verify canonical Stage 57 entry lands inside `bg2/ma/ma65.cam` with >=150 mm clearance.
    let (entry_pos, entry_yaw) = sh2_core::campaign::resolve_canonical_stage_entry_pose(57);
    let ma65_cam = sh2_assets::formats::cam::parse_cam(
        &std::fs::read(resolver.data_dir.join("bg2/ma/ma65.cam")).expect("read ma65.cam"),
    )
    .expect("parse ma65.cam");
    let ma65_cld = sh2_assets::parse_cld(
        &std::fs::read(resolver.data_dir.join("bg2/ma/ma65.cld")).expect("read ma65.cld"),
    )
    .expect("parse ma65.cld");
    assert!(
        ma65_cam.records.iter().any(|r| r
            .lim_sw
            .xz_sum_dist_from_lim_area(entry_pos[0], entry_pos[2], false)
            .0
            <= 0.0),
        "Stage 57 canonical entry pose {entry_pos:?} must fall inside bg2/ma/ma65.cam"
    );
    let entry_eye = glam::Vec3::new(entry_pos[0], entry_pos[1] - eye_h, entry_pos[2]);
    let entry_fwd = glam::Vec3::new(entry_yaw.sin(), 0.0, entry_yaw.cos());
    let entry_clamped = sh2_core::collision::raycast::clamp_camera_ray(
        entry_eye,
        entry_eye + entry_fwd * SWEEP_NEAR_WALL_PROBE_MM,
        ma65_cld.walls.iter(),
        &filter,
    );
    assert!((entry_clamped - entry_eye).length() >= SWEEP_MIN_WALL_CLEARANCE_MM);

    // Verify the live `STAGE_WISH_BF` door transition into `ma85` (`event_list[11]`: Move,
    // `dest_ev_pos_offset = 0xb4`, `dest_shape = DoorLineNegX`) via `event_result_move_position`.
    let ev = &sh2_core::events::stages_act2::STAGE_WISH_BF.event_list[11];
    let dest_off = ev.dest_ev_pos_offset();
    let dest_shape = ev.dest_shape_kind().expect("ev[11] dest shape");
    assert_eq!(dest_off, 0xb4);
    assert_eq!(
        dest_shape,
        sh2_core::types::EventDestShapeKind::DoorLineNegX
    );
    let (ma85_door_pos, ma85_door_yaw) = sh2_core::events::triggers::event_result_move_position(
        sh2_core::events::stages_act2::STAGE_WISH_BF.pos_list,
        dest_off,
        dest_shape,
        0.0,
    )
    .expect("decode STAGE_WISH_BF ev[11] move destination");
    assert!(
        cam.records.iter().any(|r| r
            .lim_sw
            .xz_sum_dist_from_lim_area(ma85_door_pos[0], ma85_door_pos[2], false)
            .0
            <= 0.0),
        "ma85 door destination {ma85_door_pos:?} must fall inside bg2/ma/ma85.cam"
    );
    assert!(cld.floors.iter().any(|tri| tri
        .sample_height(ma85_door_pos[0], ma85_door_pos[2])
        .is_some()));
    let door_eye = glam::Vec3::new(ma85_door_pos[0], ma85_door_pos[1] - eye_h, ma85_door_pos[2]);
    let door_fwd = glam::Vec3::new(ma85_door_yaw.sin(), 0.0, ma85_door_yaw.cos());
    let door_clamped = sh2_core::collision::raycast::clamp_camera_ray(
        door_eye,
        door_eye + door_fwd * SWEEP_NEAR_WALL_PROBE_MM,
        cld.walls.iter(),
        &filter,
    );
    assert!(
        (door_clamped - door_eye).length() >= SWEEP_MIN_WALL_CLEARANCE_MM,
        "ma85 door destination {ma85_door_pos:?} yaw={ma85_door_yaw:.3} must have >= {SWEEP_MIN_WALL_CLEARANCE_MM} mm forward clearance"
    );
}
