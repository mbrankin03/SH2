//! Deterministic Layer 3 parity tests for modern-camera depth-fog compensation (`SH2-339`).

use glam::Vec3;

use super::camera_compensation::{
    compensate_fog_bounds_for_modern_camera, compute_modern_camera_fog_shift_mm,
    eval_ps2_hyperbolic_depth_fog, modern_camera_min_near_mm,
    should_bypass_fog_compensation_for_dark_fog, ModernCameraFogCompensation,
    ModernCameraFogDamper, MODERN_CAMERA_FPS_HAND_CLEARANCE_MM, MODERN_CAMERA_HEAD_ANCHOR_Y_MM,
    MODERN_CAMERA_JAMES_BODY_CLEARANCE_MM, MODERN_CAMERA_RAIL_DAMPER_TAU_SECS,
};

#[test]
fn classic_ps2_rail_zero_shift_is_bit_identical() {
    for &(near, far) in &[
        (3000.0_f32, 5500.0_f32),
        (3000.0, 16000.0),
        (1500.0, 4500.0),
        (400.0, 3000.0),
    ] {
        let (adj_n, adj_f) = compensate_fog_bounds_for_modern_camera(near, far, 0.0, 950.0);
        assert_eq!(adj_n.to_bits(), near.to_bits());
        assert_eq!(adj_f.to_bits(), far.to_bits());

        // Negative delta_d (camera further than rail) also preserves exact bit-identity.
        let (neg_n, neg_f) = compensate_fog_bounds_for_modern_camera(near, far, -500.0, 950.0);
        assert_eq!(neg_n.to_bits(), near.to_bits());
        assert_eq!(neg_f.to_bits(), far.to_bits());
    }
    assert_eq!(
        ModernCameraFogCompensation::NONE,
        ModernCameraFogCompensation {
            delta_d_mm: 0.0,
            min_near_mm: 0.0,
            use_radial_distance: false,
        }
    );
}

#[test]
fn ca12_playtest_golden_vector_parity_across_rail_ots_fps() {
    // Exact playtest telemetry from `/home/matthewb/dev/SH2/reports/2026-12-15/` (`ca12`, zone 7):
    // `fog_near = 3000.0 mm`, `fog_far = 5500.0 mm` (`sh2gfw_Set_DepthFog` `0x00175df0`).
    let fog_near = 3000.0_f32;
    let fog_far = 5500.0_f32;

    let rail_player = Vec3::new(15472.347, 1316.0399, -25806.848);
    let rail_eye = Vec3::new(17500.0, 245.45952, -26000.0);
    let rail_head = rail_player + Vec3::new(0.0, MODERN_CAMERA_HEAD_ANCHOR_Y_MM, 0.0);
    let d_rail = (rail_eye - rail_head).length();

    let ots_player = Vec3::new(15179.709, 1316.04, -25796.23);
    let ots_eye = Vec3::new(15593.492, 483.3534, -25829.049);
    let ots_head = ots_player + Vec3::new(0.0, MODERN_CAMERA_HEAD_ANCHOR_Y_MM, 0.0);
    let d_ots = (ots_eye - ots_head).length();

    let fps_player = Vec3::new(15241.203, 1316.04, -25628.037);
    let fps_eye = Vec3::new(15191.793, 481.30057, -25593.049);
    let fps_head = fps_player + Vec3::new(0.0, MODERN_CAMERA_HEAD_ANCHOR_Y_MM, 0.0);
    let d_fps = (fps_eye - fps_head).length();

    let (ots_near, ots_far) = compensate_fog_bounds_for_modern_camera(
        fog_near,
        fog_far,
        d_rail - d_ots,
        modern_camera_min_near_mm(d_ots),
    );
    let (fps_near, fps_far) = compensate_fog_bounds_for_modern_camera(
        fog_near,
        fog_far,
        d_rail - d_fps,
        modern_camera_min_near_mm(d_fps),
    );

    // Exact world-space onset (0% fog) and saturation (100% fog) parity within ±2% (actually 0.0%!).
    for &world_dist_beyond_head in &[fog_near - d_rail, fog_far - d_rail] {
        let f_rail = eval_ps2_hyperbolic_depth_fog(
            d_rail + world_dist_beyond_head,
            fog_near,
            fog_far,
            0.0,
            1.0,
        );
        let f_ots = eval_ps2_hyperbolic_depth_fog(
            d_ots + world_dist_beyond_head,
            ots_near,
            ots_far,
            0.0,
            1.0,
        );
        let f_fps = eval_ps2_hyperbolic_depth_fog(
            d_fps + world_dist_beyond_head,
            fps_near,
            fps_far,
            0.0,
            1.0,
        );
        assert!(
            (f_ots - f_rail).abs() <= 0.02,
            "ca12 OTS mismatch at L={world_dist_beyond_head}: rail={f_rail}, ots={f_ots}"
        );
        assert!(
            (f_fps - f_rail).abs() <= 0.02,
            "ca12 FPS mismatch at L={world_dist_beyond_head}: rail={f_rail}, fps={f_fps}"
        );
    }

    // Verify fence landmark at L = 2500 mm beyond James:
    // Uncompensated OTS/FPS would be 0.0% fog vs 75.4% in Rail; compensated stays atmospheric (>= 75%).
    let fence_l = 2500.0_f32;
    let f_rail_fence = eval_ps2_hyperbolic_depth_fog(d_rail + fence_l, fog_near, fog_far, 0.0, 1.0);
    let f_ots_uncomp = eval_ps2_hyperbolic_depth_fog(d_ots + fence_l, fog_near, fog_far, 0.0, 1.0);
    let f_ots_comp = eval_ps2_hyperbolic_depth_fog(d_ots + fence_l, ots_near, ots_far, 0.0, 1.0);
    let f_fps_comp = eval_ps2_hyperbolic_depth_fog(d_fps + fence_l, fps_near, fps_far, 0.0, 1.0);
    assert!(f_rail_fence > 0.70 && f_ots_uncomp < 0.01);
    assert!(f_ots_comp > 0.70 && f_fps_comp > 0.70);
}

#[test]
fn ob01_and_dark_indoor_room_golden_vector_parity() {
    // Observation Deck `ob01`: `fog_near = 3000 mm`, `fog_far = 16000 mm`.
    let d_rail = 2400.0_f32;
    let d_ots = 655.0_f32;
    let d_fps = 50.0_f32;
    let (ob_ots_n, ob_ots_f) = compensate_fog_bounds_for_modern_camera(
        3000.0,
        16000.0,
        d_rail - d_ots,
        modern_camera_min_near_mm(d_ots),
    );
    let (ob_fps_n, ob_fps_f) = compensate_fog_bounds_for_modern_camera(
        3000.0,
        16000.0,
        d_rail - d_fps,
        modern_camera_min_near_mm(d_fps),
    );
    for &l in &[3000.0 - d_rail, 16000.0 - d_rail] {
        let fr = eval_ps2_hyperbolic_depth_fog(d_rail + l, 3000.0, 16000.0, 0.0, 1.0);
        let fo = eval_ps2_hyperbolic_depth_fog(d_ots + l, ob_ots_n, ob_ots_f, 0.0, 1.0);
        let ff = eval_ps2_hyperbolic_depth_fog(d_fps + l, ob_fps_n, ob_fps_f, 0.0, 1.0);
        assert!((fo - fr).abs() <= 0.02);
        assert!((ff - fr).abs() <= 0.02);
    }

    // Dark indoor room (`fog_near = 1500 mm`, `fog_far = 4500 mm`, `d_rail = 1800 mm`):
    // OTS `min_near = 955 mm` clamps `adj_near` to `955 mm` (`actual_shift = 545 mm`),
    // preserving exact span `3000 mm` (`adj_far = 3955 mm`).
    let (in_ots_n, in_ots_f) = compensate_fog_bounds_for_modern_camera(
        1500.0,
        4500.0,
        1800.0 - d_ots,
        modern_camera_min_near_mm(d_ots),
    );
    assert!((in_ots_n - (d_ots + MODERN_CAMERA_JAMES_BODY_CLEARANCE_MM)).abs() < 1e-3);
    assert!((in_ots_f - (4500.0 - (1500.0 - in_ots_n))).abs() < 1e-3);

    // Ultra-tight indoor room (`fog_near = 500 mm < min_near = 955 mm`):
    // Must NEVER push `adj_near` outward past vanilla `500 mm`!
    let (tight_n, tight_f) = compensate_fog_bounds_for_modern_camera(
        500.0,
        3500.0,
        1200.0,
        modern_camera_min_near_mm(d_ots),
    );
    assert_eq!(tight_n, 500.0);
    assert_eq!(tight_f, 3500.0);
}

#[test]
fn james_body_in_ots_and_hands_in_fps_remain_at_zero_fog() {
    // OTS Hip (`d_active = 655 mm`): James's torso/weapon extends up to `655 + 300 = 955 mm`.
    let d_ots_hip = 655.0_f32;
    let (ots_n, ots_f) = compensate_fog_bounds_for_modern_camera(
        3000.0,
        5500.0,
        2400.0,
        modern_camera_min_near_mm(d_ots_hip),
    );
    assert!(ots_n >= d_ots_hip + MODERN_CAMERA_JAMES_BODY_CLEARANCE_MM);
    assert_eq!(
        eval_ps2_hyperbolic_depth_fog(
            d_ots_hip + MODERN_CAMERA_JAMES_BODY_CLEARANCE_MM,
            ots_n,
            ots_f,
            0.0,
            1.0
        ),
        0.0
    );

    // FPS (`d_active = 40 mm`): James's outstretched hands/weapon at `450 mm` remain at 0% fog.
    let d_fps = 40.0_f32;
    let (fps_n, fps_f) = compensate_fog_bounds_for_modern_camera(
        3000.0,
        5500.0,
        2800.0,
        modern_camera_min_near_mm(d_fps),
    );
    assert!(fps_n >= MODERN_CAMERA_FPS_HAND_CLEARANCE_MM);
    assert_eq!(
        eval_ps2_hyperbolic_depth_fog(MODERN_CAMERA_FPS_HAND_CLEARANCE_MM, fps_n, fps_f, 0.0, 1.0),
        0.0
    );
}

#[test]
fn wide_fov_radial_vs_planar_fog_parity() {
    // At 100 deg vertical FOV and 16:9 aspect, the horizontal half-FOV is ~64.7 deg
    // (`tan(hx) = tan(50 deg) * 16/9`, `cos(theta_corner) ≈ 0.42`).
    let half_fov_y = 50.0_f32.to_radians();
    let aspect = 16.0_f32 / 9.0;
    let tan_hx = half_fov_y.tan() * aspect;
    let tan_hy = half_fov_y.tan();
    let corner_ray = Vec3::new(tan_hx, tan_hy, 1.0).normalize();
    let r = 3500.0_f32; // Landmark at constant Euclidean distance `3500 mm` from eye
    let planar_z_center = r;
    let planar_z_corner = r * corner_ray.z; // Shrinks to ~1470 mm!

    let fog_near = 1200.0_f32;
    let fog_far = 3700.0_f32;
    let f_center = eval_ps2_hyperbolic_depth_fog(planar_z_center, fog_near, fog_far, 0.0, 1.0);
    let f_corner_planar =
        eval_ps2_hyperbolic_depth_fog(planar_z_corner, fog_near, fog_far, 0.0, 1.0);
    let f_corner_radial = eval_ps2_hyperbolic_depth_fog(r, fog_near, fog_far, 0.0, 1.0);

    // Planar view_z drops peripheral fog dramatically (> 45% error), while radial matches center identically!
    assert!(f_center - f_corner_planar > 0.45);
    assert!((f_corner_radial - f_center).abs() < 1e-6);
}

#[test]
fn rail_damper_smooths_cam_cuts_and_snaps_on_room_change_or_teleport() {
    let mut damper = ModernCameraFogDamper::new(MODERN_CAMERA_RAIL_DAMPER_TAU_SECS);
    let player = Vec3::new(1000.0, 0.0, 1000.0);
    let head = player + Vec3::new(0.0, MODERN_CAMERA_HEAD_ANCHOR_Y_MM, 0.0);

    // Initial sample snaps immediately to `d_rail = 2000 mm`.
    let d0 = damper.step(
        "ca12",
        player,
        head + Vec3::new(2000.0, 0.0, 0.0),
        1.0 / 60.0,
    );
    assert!((d0 - 2000.0).abs() < 1e-3);

    // Abrupt `.cam` slot cut to `d_rail = 3500 mm`: single 60 Hz frame moves only ~3.3% (no pulse!).
    let d1 = damper.step(
        "ca12",
        player,
        head + Vec3::new(3500.0, 0.0, 0.0),
        1.0 / 60.0,
    );
    assert!(d1 > 2000.0 && d1 < 2080.0, "expected smooth step, got {d1}");

    // After 1.5s (3 * tau), settles to > 94% of target `3500 mm`.
    let mut d = d1;
    for _ in 0..90 {
        d = damper.step(
            "ca12",
            player,
            head + Vec3::new(3500.0, 0.0, 0.0),
            1.0 / 60.0,
        );
    }
    assert!(d > 3410.0 && d <= 3500.0, "expected ~95% settled, got {d}");

    // Room change snaps immediately to the new room's baseline (`1400 mm`).
    let d_new_room = damper.step(
        "ap22",
        player,
        head + Vec3::new(1400.0, 0.0, 0.0),
        1.0 / 60.0,
    );
    assert!((d_new_room - 1400.0).abs() < 1e-3);

    // Large teleport (> 5000 mm) within the same room also snaps immediately (`2600 mm`).
    let far_player = player + Vec3::new(8000.0, 0.0, 0.0);
    let far_head = far_player + Vec3::new(0.0, MODERN_CAMERA_HEAD_ANCHOR_Y_MM, 0.0);
    let d_tele = damper.step(
        "ap22",
        far_player,
        far_head + Vec3::new(2600.0, 0.0, 0.0),
        1.0 / 60.0,
    );
    assert!((d_tele - 2600.0).abs() < 1e-3);
}

#[test]
fn sh2_429_cb03_fps_depth_shift_preserves_exact_ps2_hyperbolic_curve() {
    // Live retail `cb03` (Notes 1–3): `fog_near = 3000 mm`, `fog_far = 5500 mm`.
    // In FPS (`d_rail_xz = 2755.3 mm`, `d_fps_xz = 53.2 mm`, `delta_d = 2702.1 mm`, `min_near = 450 mm`),
    // linearly shifting `(3000, 5500) -> (450, 2950)` warped `FA/z + FB` (`far/near` `1.83x -> 6.56x`),
    // inflating `z=1000 mm` fog from `34.1% -> 64.9%` and `z=2000 mm` from `74.9% -> 91.5%`.
    let fog_near = 3000.0_f32;
    let fog_far = 5500.0_f32;
    let shift = compute_modern_camera_fog_shift_mm(fog_near, 2702.1, 450.0);
    assert!((shift - 2550.0).abs() < 1e-3);
    assert_eq!(
        compute_modern_camera_fog_shift_mm(fog_near, 0.0, 450.0).to_bits(),
        0.0_f32.to_bits()
    );

    let (lin_n, lin_f) = compensate_fog_bounds_for_modern_camera(fog_near, fog_far, 2702.1, 450.0);
    assert!((lin_n - 450.0).abs() < 1e-3);
    assert!((lin_f - 2950.0).abs() < 1e-3);

    // Confirm old linear shift warped `z=1000` and `z=2000` heavily, while `dist + shift` matches
    // the exact PS2 Rail hyperbolic curve with 0.00% error across the entire span.
    let f_rail_1k = eval_ps2_hyperbolic_depth_fog(1000.0 + shift, fog_near, fog_far, 0.0, 1.0);
    let f_lin_1k = eval_ps2_hyperbolic_depth_fog(1000.0, lin_n, lin_f, 0.0, 1.0);
    assert!((f_rail_1k - 0.341).abs() < 0.01 && f_lin_1k - f_rail_1k > 0.25);

    let f_rail_2k = eval_ps2_hyperbolic_depth_fog(2000.0 + shift, fog_near, fog_far, 0.0, 1.0);
    let f_lin_2k = eval_ps2_hyperbolic_depth_fog(2000.0, lin_n, lin_f, 0.0, 1.0);
    assert!((f_rail_2k - 0.749).abs() < 0.01 && f_lin_2k - f_rail_2k > 0.15);

    // Verify against raw `sh2gfw_Set_DepthFog` (`0x00175df0`) `FA / (z + shift) + FB` across
    // `[450, 2950]` mm while ensuring the effective `(fog_near, fog_far)` ratio stays `5500/3000`.
    let d_fps = 53.2_f32;
    let d_rail_clamped = d_fps + shift; // 2603.2 mm (capped to protect hands at 450 mm)
    let span = fog_far - fog_near;
    let fa = -(fog_far * fog_near) / span;
    let fb = fog_far / span;
    for &z in &[450.0_f32, 1000.0, 1500.0, 2000.0, 2950.0] {
        let world_beyond_fps = z - d_fps;
        let f_shifted = eval_ps2_hyperbolic_depth_fog(z + shift, fog_near, fog_far, 0.0, 1.0);
        let f_raw_eq = (fa / (d_rail_clamped + world_beyond_fps) + fb).clamp(0.0, 1.0);
        assert!((f_shifted - f_raw_eq).abs() < 1e-6);
    }
    assert_eq!(
        eval_ps2_hyperbolic_depth_fog(450.0 + shift, fog_near, fog_far, 0.0, 1.0),
        0.0
    );
}

#[test]
fn sh2_425_dark_indoor_black_fog_bypasses_modern_camera_shift() {
    // `rr25` / `ap*` / `hp*` / `ps*` / nighttime `cb*` & `cd*` (Flag 251): `SLUS_202.28`
    // `SetupDrawEnvData` (`0x00251370`, `GFW/sh2_DrawEnvData.c:386-390`, prototype `fog_far = 8000`
    // at `373-378`, `DAT_002ad7e8 = 7500` clip default at `412-419`) and retail `sh2pc.exe`
    // (`0x0047bef7..0x0047bf05`, `clearcolor` at `0x0047bf34..0x0047bf49`) default to
    // `FOGCOL = (0, 0, 0)`, `fog_near = 3000`, `fog_far = 7500`, and `outdoor_layers_enabled = false`.
    // Shifting inward by `2550 mm` collapses black fog over James's `6000 mm` flashlight beam
    // (`95.7%` black at `4500 mm`), so bypass to `NONE`.
    assert!(should_bypass_fog_compensation_for_dark_fog(
        false,
        [0.0, 0.0, 0.0]
    ));
    // Daytime misty outdoor rooms (`ca12`, `cb03`, `ob01`) keep full SH2-339/SH2-429 compensation.
    let grey = 70.0 / 255.0;
    assert!(!should_bypass_fog_compensation_for_dark_fog(
        true,
        [grey, grey, grey]
    ));
    // Colored indoor fog (e.g. `ru*` / `ma*`) and outdoor black fog (if mist layers active) are preserved.
    assert!(!should_bypass_fog_compensation_for_dark_fog(
        false,
        [0.1, 0.05, 0.05]
    ));
    assert!(!should_bypass_fog_compensation_for_dark_fog(
        true,
        [0.0, 0.0, 0.0]
    ));
}
