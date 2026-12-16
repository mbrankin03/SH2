//! Deterministic golden-vector tests for the `Effect2` Impact Queue Blood System (`SH2-79`).

use glam::Vec3;

use super::*;
use crate::config::BloodColor;

#[test]
fn subtractive_blood_colors_match_sh2pc_tables() {
    assert_eq!(
        BLOOD_COLOR_SUBTRACTIVE_RGB_GS[BloodColor::Normal as usize],
        [40.0, 255.0, 230.0]
    );
    assert_eq!(
        BLOOD_COLOR_SUBTRACTIVE_RGB_GS[BloodColor::Green as usize],
        [180.0, 4.0, 150.0]
    );
    assert_eq!(
        BLOOD_COLOR_SUBTRACTIVE_RGB_GS[BloodColor::Violet as usize],
        [24.0, 230.0, 23.0]
    );
    assert_eq!(
        BLOOD_COLOR_SUBTRACTIVE_RGB_GS[BloodColor::Black as usize],
        [194.0, 210.0, 180.0]
    );

    let normal = blood_color_subtractive_rgb_norm(BloodColor::Normal);
    assert!((normal[0] - 40.0 / 255.0).abs() < 1e-6);
    assert!((normal[1] - 1.0).abs() < 1e-6);
    assert!((normal[2] - 230.0 / 255.0).abs() < 1e-6);
}

#[test]
fn three_stage_death_pool_envelope_matches_slus_motion_info() {
    // Stage 0..2s: scale 0 -> 0.3, alpha 0 -> 0
    let (s0, a0) = evaluate_three_stage_envelope(2.0, &BLOOD_02_MOTION_INFO);
    assert!((s0 - 0.3).abs() < 1e-5);
    assert!(a0.abs() < 1e-5);

    // Stage 2..8s: scale 0.3 -> 0.8, alpha 0 -> 0.35
    let (s1, a1) = evaluate_three_stage_envelope(8.0, &BLOOD_02_MOTION_INFO);
    assert!((s1 - 0.8).abs() < 1e-5);
    assert!((a1 - 0.35).abs() < 1e-5);

    // Stage 8..16s: scale 0.8 -> 1.0, alpha 0.35 -> 1.0
    let (s2, a2) = evaluate_three_stage_envelope(16.0, &BLOOD_02_MOTION_INFO);
    assert!((s2 - 1.0).abs() < 1e-5);
    assert!((a2 - 1.0).abs() < 1e-5);
}

#[test]
fn floor_stain_envelope_matches_slus_motion_info() {
    // SLUS_202.28 0x0036db10: [0.0, 0.70, 0.0], [1.0, 0.15, 0.0], [2.0, 0.10, 0.35], [4.0, 0.05, 0.65]
    let (s0, a0) = evaluate_three_stage_envelope(0.0, &BLOOD_00_MOTION_INFO);
    assert!((s0 - 0.70).abs() < 1e-5);
    assert!(a0.abs() < 1e-5);

    let (s1, a1) = evaluate_three_stage_envelope(1.0, &BLOOD_00_MOTION_INFO);
    assert!((s1 - 0.85).abs() < 1e-5);
    assert!(a1.abs() < 1e-5);

    let (s2, a2) = evaluate_three_stage_envelope(3.0, &BLOOD_00_MOTION_INFO);
    assert!((s2 - 0.95).abs() < 1e-5);
    assert!((a2 - 0.35).abs() < 1e-5);

    let (s3, a3) = evaluate_three_stage_envelope(7.0, &BLOOD_00_MOTION_INFO);
    assert!((s3 - 1.0).abs() < 1e-5);
    assert!((a3 - 1.0).abs() < 1e-5);
}

#[test]
fn falling_blood_drop_spawns_floor_stain_on_floor_strike() {
    let mut sys = BloodEffectSystem::new();
    let cfg = BloodSystemConfig::default();

    sys.post_impact(ImpactDescriptor {
        kind: ImpactKind::BloodParticle,
        position_mm: Vec3::new(0.0, -400.0, 0.0),
        velocity_mm_s: Vec3::new(100.0, -200.0, 0.0),
        yaw_rad: 0.0,
        mode: 1, // falling drop
    });
    assert_eq!(sys.active_counts().0, 1);

    // Step at 60 Hz until the drop strikes floor y = 0.0
    for _ in 0..60 {
        sys.step(
            BLOOD_DT_60HZ,
            |_| 0.0,
            Vec3::new(5000.0, 0.0, 5000.0),
            0.0,
            false,
            cfg,
        );
    }

    let (particles, stains, _, _) = sys.active_counts();
    assert_eq!(particles, 0);
    assert_eq!(stains, 1);
}

#[test]
fn death_pool_spawns_3_pools_and_charges_10_bloody_footprints() {
    let mut sys = BloodEffectSystem::new();
    let cfg = BloodSystemConfig::default();

    sys.post_enemy_death_pool(Vec3::ZERO);

    // Advance 6 seconds at 30 Hz so all 3 pools from _Time_Table spawn and expand
    for _ in 0..180 {
        sys.step(
            BLOOD_DT_30HZ,
            |_| 0.0,
            Vec3::new(5000.0, 0.0, 5000.0),
            0.0,
            false,
            cfg,
        );
    }
    assert_eq!(sys.active_counts().2, 3);

    // Step James into the pool center to charge BloodStick00
    sys.step(BLOOD_DT_30HZ, |_| 0.0, Vec3::ZERO, 0.0, false, cfg);
    assert_eq!(sys.bloody_steps_remaining(), MAX_BLOODY_STEPS);

    // Walk away and trigger 12 heel strikes -> should stamp exactly 10 footprints
    for i in 0..12 {
        sys.step(
            BLOOD_DT_30HZ,
            |_| 0.0,
            Vec3::new(2000.0 + i as f32 * 300.0, 0.0, 0.0),
            0.0,
            true,
            cfg,
        );
    }
    assert_eq!(sys.bloody_steps_remaining(), 0);
    assert_eq!(sys.active_counts().3, usize::from(MAX_BLOODY_STEPS));
}

#[test]
fn room_transition_respects_vanilla_blood_clear_vs_persistent_decals() {
    let mut sys = BloodEffectSystem::new();
    let persistent_cfg = BloodSystemConfig {
        persistent_room_decals: true,
        ..Default::default()
    };

    sys.post_impact(ImpactDescriptor {
        kind: ImpactKind::FloorStain,
        position_mm: Vec3::new(100.0, 0.0, 100.0),
        velocity_mm_s: Vec3::ZERO,
        yaw_rad: 0.0,
        mode: 0,
    });
    assert_eq!(sys.active_counts().1, 1);

    // Persistent mode preserves & restores room decals on revisit
    sys.on_room_change("er01", "er02", true);
    assert_eq!(sys.active_counts().1, 0);
    sys.on_room_change("er02", "er01", true);
    assert_eq!(sys.active_counts().1, 1);

    // Vanilla PS2 mode calls blood_clear() on room exit
    sys.on_room_change("er01", "er02", false);
    assert_eq!(sys.active_counts().1, 0);
    sys.on_room_change("er02", "er01", false);
    assert_eq!(sys.active_counts().1, 0);
    let _ = persistent_cfg;
}

#[test]
fn bloody_footprint_chirality_matches_sh_james_effect_foot() {
    let cfg = BloodSystemConfig::default();

    for yaw in [0.0_f32, std::f32::consts::FRAC_PI_2] {
        let mut sys = BloodEffectSystem::new();
        sys.post_impact(ImpactDescriptor {
            kind: ImpactKind::ExpandingPool,
            position_mm: Vec3::ZERO,
            velocity_mm_s: Vec3::ZERO,
            yaw_rad: 0.0,
            mode: 0,
        });
        for _ in 0..480 {
            sys.step(
                BLOOD_DT_30HZ,
                |_| 0.0,
                Vec3::new(5000.0, 0.0, 5000.0),
                yaw,
                false,
                cfg,
            );
        }

        // Step inside the pool to charge BloodStick00, then take two footsteps outside the pool.
        sys.step(BLOOD_DT_30HZ, |_| 0.0, Vec3::ZERO, yaw, false, cfg);
        assert_eq!(sys.bloody_steps_remaining(), MAX_BLOODY_STEPS);

        let walk_center_0 = Vec3::new(2000.0, 0.0, 2000.0);
        let walk_center_1 = Vec3::new(2500.0, 0.0, 2500.0);
        sys.step(BLOOD_DT_30HZ, |_| 0.0, walk_center_0, yaw, true, cfg);
        sys.step(BLOOD_DT_30HZ, |_| 0.0, walk_center_1, yaw, true, cfg);

        let mut items = Vec::new();
        sys.build_render_items(cfg, &mut items);
        let footprints: Vec<_> = items
            .iter()
            .filter(|it| {
                (it.half_extents_mm[0] - BLOOD_FOOTMARK_HALF_WIDTH_MM).abs() < 1e-3
                    && (it.half_extents_mm[1] - BLOOD_FOOTMARK_HALF_LENGTH_MM).abs() < 1e-3
            })
            .collect();
        assert_eq!(footprints.len(), 2);

        let right_vec = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
        let expected_left_pos = walk_center_0 - right_vec * BLOOD_FOOTMARK_STANCE_OFFSET_MM;
        let expected_right_pos = walk_center_1 + right_vec * BLOOD_FOOTMARK_STANCE_OFFSET_MM;

        // First footprint (`side=0`): left shoe at `-right_vec`, `u = [0.125, 0.25]`.
        assert!((footprints[0].position_mm - expected_left_pos).length() < 1e-3);
        assert!((footprints[0].uv_rect[0] - 0.125).abs() < 1e-6);
        assert!((footprints[0].uv_rect[2] - 0.25).abs() < 1e-6);
        assert!((footprints[0].yaw_rad - yaw).abs() < 1e-6);

        // Second footprint (`side=1`): right shoe at `+right_vec`, `u = [0.0, 0.125]`.
        assert!((footprints[1].position_mm - expected_right_pos).length() < 1e-3);
        assert!((footprints[1].uv_rect[0] - 0.0).abs() < 1e-6);
        assert!((footprints[1].uv_rect[2] - 0.125).abs() < 1e-6);
        assert!((footprints[1].yaw_rad - yaw).abs() < 1e-6);
    }
}

#[test]
fn blood_room_archives_lru_and_emitter_caps_enforced() {
    let mut sys = BloodEffectSystem::new();

    // Emitter caps match SLUS_202.28 0x00370910 (splash=20, pool=4).
    for i in 0..40 {
        sys.post_hit_splash(Vec3::new(i as f32, 0.0, 0.0), Vec3::Z);
        sys.post_enemy_death_pool(Vec3::new(i as f32, 0.0, 0.0));
    }
    assert_eq!(
        sys.active_emitter_counts(),
        (MAX_BLOOD_SPLASH_EMITTERS, MAX_BLOOD_POOL_EMITTERS)
    );

    // Room archive LRU caps at MAX_ARCHIVED_BLOOD_ROOMS (16) and evicts oldest rooms.
    for r in 0..(MAX_ARCHIVED_BLOOD_ROOMS + 6) {
        let cur = format!("room_{r:02}");
        let next = format!("room_{:02}", r + 1);
        sys.post_impact(ImpactDescriptor {
            kind: ImpactKind::FloorStain,
            position_mm: Vec3::new(r as f32, 0.0, 0.0),
            velocity_mm_s: Vec3::ZERO,
            yaw_rad: 0.0,
            mode: 0,
        });
        sys.on_room_change(&cur, &next, true);
    }
    assert_eq!(sys.archived_room_count(), MAX_ARCHIVED_BLOOD_ROOMS);

    // Room 00 was evicted; returning to it yields 0 restored stains.
    sys.on_room_change("scratch", "room_00", true);
    assert_eq!(sys.active_counts().1, 0);

    // Most recent archived room is still present and restores its stain.
    let latest = format!("room_{:02}", MAX_ARCHIVED_BLOOD_ROOMS + 5);
    sys.on_room_change("scratch", &latest, true);
    assert_eq!(sys.active_counts().1, 1);

    sys.reset_all();
    assert_eq!(sys.archived_room_count(), 0);
    assert_eq!(sys.active_emitter_counts(), (0, 0));
}

#[test]
fn sh2_345_blood_splash_cone_strict_floor_hit_and_stain_fade_parity() {
    // 1. Gunshot splash speed (`0x0025a8d0`: 2000.0 mm/s) + `Object_Initialize`/`Impact_Parameter_Calculator`
    // (`0x00256370` / `0x00256510`) cone spread and `ch==1` `-500.0` Y impulse.
    let mut sys = BloodEffectSystem::new();
    let cfg = BloodSystemConfig::default();
    sys.post_hit_splash(Vec3::new(0.0, -900.0, 0.0), Vec3::ZERO);
    sys.step(BLOOD_DT_60HZ, |_| 0.0, Vec3::ZERO, 0.0, false, cfg);
    assert!(
        sys.active_counts().0 >= 2,
        "ch==0 mist and ch==1 drop must emit on first tick"
    );

    // 2. Strict `HH_Class_Blood_01` (`0x002548e0:270`) floor check (`world_pos.y > floor_y`)
    // without any fabricated `elapsed_sec > 0.02` delay: a falling drop already below floor
    // converts to a FloorStain on its very first step.
    let mut floor_sys = BloodEffectSystem::new();
    floor_sys.post_impact(ImpactDescriptor {
        kind: ImpactKind::BloodParticle,
        position_mm: Vec3::new(0.0, 1.0, 0.0),
        velocity_mm_s: Vec3::new(0.0, 100.0, 0.0),
        yaw_rad: 0.0,
        mode: 1,
    });
    floor_sys.step(0.005, |_| 0.0, Vec3::ZERO, 0.0, false, cfg);
    assert_eq!(floor_sys.active_counts().0, 0);
    assert_eq!(floor_sys.active_counts().1, 1);

    // 3. `HH_Class_Blood_00` (`0x002541a0:236`) fade rate: after 30.0s hold, decrements 1.0/128.0
    // per 30 Hz tick (`30.0 / 128.0 = 0.234375 / s`), so after 2.0s fade it is still > 0.5 alpha
    // (the old guessed `0.5/s` would have deleted it at 2.0s) and expires by 4.3s.
    for _ in 0..30 {
        floor_sys.step(1.0, |_| 0.0, Vec3::ZERO, 0.0, false, cfg);
    }
    floor_sys.step(2.0, |_| 0.0, Vec3::ZERO, 0.0, false, cfg);
    assert_eq!(floor_sys.active_counts().1, 1);
    floor_sys.step(2.4, |_| 0.0, Vec3::ZERO, 0.0, false, cfg);
    assert_eq!(floor_sys.active_counts().1, 0);
}

#[test]
fn blood_size_scale_gates_sh2ee_and_propagates_to_expanding_pools() {
    assert!((resolve_blood_size_scale(false) - 1.0).abs() < 1e-6);
    assert!((resolve_blood_size_scale(true) - SH2EE_BLOOD_SIZE_SCALE).abs() < 1e-6);

    let mut sys = BloodEffectSystem::new();
    let custom_cfg = BloodSystemConfig {
        blood_size_scale: 0.75,
        ..BloodSystemConfig::default()
    };
    sys.step(BLOOD_DT_60HZ, |_| 0.0, Vec3::ZERO, 0.0, false, custom_cfg);
    sys.post_impact(ImpactDescriptor {
        kind: ImpactKind::ExpandingPool,
        position_mm: Vec3::ZERO,
        velocity_mm_s: Vec3::ZERO,
        yaw_rad: 0.0,
        mode: 0,
    });
    assert!((sys.pools[0].size_scale - 0.75).abs() < 1e-6);
}
