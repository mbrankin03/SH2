use super::*;

#[test]
fn fog_change_wind_clamps_turn_to_60_deg_and_respects_timer_bounds() {
    let mut rng = Ps2FogRng::new(0x1234_5678);
    let mut wind = FogWindState::default();
    wind.init_wind(0, &mut rng);

    for _ in 0..40 {
        let prev = wind.wind_vec;
        let prev_ang = prev[0].atan2(prev[2]);
        wind.change_wind(0, &mut rng);
        let next = wind.wind_vec;
        let next_ang = next[0].atan2(next[2]);
        let diff = super::super::wind::angle_regulate(prev_ang - next_ang).abs();
        assert!(
            diff <= super::super::wind::FOG_WIND_MAX_TURN_RAD + 1e-4,
            "wind turn exceeded 60 deg: {diff} rad"
        );
        assert!(
            (300.0..=900.0).contains(&wind.timer_frames),
            "wind timer out of [300, 900]: {}",
            wind.timer_frames
        );
    }
}

#[test]
fn stationary_particles_drift_at_exact_ps2_terminal_velocity_under_vanilla_and_sh2ee() {
    // Test both wind_type = 0 (0.4 mm/frame² -> 216 mm/s) and wind_type = 0x12 (0.7 mm/frame² -> 378 mm/s),
    // under both Vanilla (`grid_repulsion_override = None`) and SH2:EE (`Some(0.25)`).
    for (accel, expected_mm_per_sec) in [(0.4f32, 216.0f32), (0.7f32, 378.0f32)] {
        assert!(
            (FogWindState::terminal_speed_mm_per_sec(accel) - expected_mm_per_sec).abs() < 1e-4
        );
        for repulsion_override in [None, Some(0.25f32)] {
            let mut vol = FogParticleVolume::new(400, 2000.0, 2000.0);
            vol.env.flags = 0x80; // disable fog_part_obj so James does not obstruct free wind flow
            vol.wind.timer_frames = 10_000.0; // hold constant wind during measurement
            vol.set_wind_accel_per_frame([accel, 0.0, 0.0]);

            for _ in 0..180 {
                vol.step_ps2(
                    1.0 / 60.0,
                    repulsion_override,
                    [0.0, 0.0, 0.0],
                    [0.0, 0.0, 0.0],
                    200.0,
                );
            }

            // Mean cloud X velocity in mm/s (`velocity[0] * 60.0`) matches exact PS2 terminal speed
            let mean_vx = vol
                .particles()
                .iter()
                .map(|p| p.velocity[0] * 60.0)
                .sum::<f32>()
                / (vol.particles().len() as f32);
            assert!(
                (mean_vx - expected_mm_per_sec).abs() < 5.0,
                "accel={accel}, override={repulsion_override:?}: expected ~{expected_mm_per_sec} mm/s, got {mean_vx:.2} mm/s"
            );
        }
    }
}

#[test]
fn fog_speed_fix_only_affects_grid_repulsion_not_wind_drift() {
    let mut vanilla = FogParticleVolume::new(400, 2000.0, 2000.0);
    vanilla.env.flags = 0x80; // isolate wind + fog_part_grid
    let mut sh2ee = vanilla.clone();

    vanilla.wind.timer_frames = 10_000.0;
    sh2ee.wind.timer_frames = 10_000.0;
    vanilla.set_wind_accel_per_frame([0.4, 0.0, 0.0]);
    sh2ee.set_wind_accel_per_frame([0.4, 0.0, 0.0]);

    for _ in 0..120 {
        vanilla.step_ps2(1.0 / 60.0, None, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 200.0);
        sh2ee.step_ps2(
            1.0 / 60.0,
            Some(0.25),
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            200.0,
        );
    }

    // Mean X velocity across the cloud must match PS2 wind terminal velocity (~216 mm/s) in BOTH modes
    let mean_vx_vanilla: f32 = vanilla
        .particles()
        .iter()
        .map(|p| p.velocity[0] * 60.0)
        .sum::<f32>()
        / (vanilla.particles().len() as f32);
    let mean_vx_sh2ee: f32 = sh2ee
        .particles()
        .iter()
        .map(|p| p.velocity[0] * 60.0)
        .sum::<f32>()
        / (sh2ee.particles().len() as f32);

    assert!(
        (mean_vx_vanilla - 216.0).abs() < 5.0,
        "vanilla mean vx should be ~216 mm/s, got {mean_vx_vanilla:.2}"
    );
    assert!(
        (mean_vx_sh2ee - 216.0).abs() < 5.0,
        "sh2ee mean vx should ALSO be ~216 mm/s (not 0.25x = 54 mm/s!), got {mean_vx_sh2ee:.2}"
    );
    // Individual particle positions differ because grid repulsion was 2.0 vs 0.25
    let pos_diff: f32 = vanilla
        .particles()
        .iter()
        .zip(sh2ee.particles().iter())
        .map(|(a, b)| (a.local_pos[0] - b.local_pos[0]).abs())
        .sum();
    assert!(
        pos_diff > 1.0,
        "FogSpeedFix (0.25 vs 2.0) should alter fog_part_grid repulsion spread"
    );
}

#[test]
fn particle_volume_wraps_and_parts_around_james() {
    let mut vol = FogParticleVolume::new(64, 2000.0, 2000.0);
    vol.particles[0].local_pos = [50.0, 0.0, 0.0];
    vol.particles[0].velocity = [-5.0, 0.0, 0.0]; // moving toward James at origin
    vol.step_ps2(1.0 / 60.0, None, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 200.0);
    assert!(
        vol.particles[0].velocity[0] > -5.0,
        "fog_part_obj should deflect inward particle velocity away from James"
    );
    for p in vol.particles() {
        assert!(p.local_pos[0].abs() <= 2000.0 + 1e-3);
        assert!(p.local_pos[2].abs() <= 2000.0 + 1e-3);
        assert!((0.0..=1.0).contains(&p.alpha));
    }
}

#[test]
fn particle_volume_survives_large_anchor_teleport() {
    let mut vol = FogParticleVolume::new(128, 2000.0, 2000.0);
    vol.step_ps2(
        1.0 / 60.0,
        Some(0.25),
        [100_000.0, -5000.0, -85_000.0],
        [100_000.0, -5000.0, -85_000.0],
        200.0,
    );
    let visible_count = vol.particles().iter().filter(|p| p.alpha > 0.1).count();
    assert!(
        visible_count > 64,
        "particles must remain wrapped and visible after large teleport"
    );
    for p in vol.particles() {
        assert!(p.local_pos[0].abs() <= 2000.0 + 1e-3);
        assert!(p.local_pos[2].abs() <= 2000.0 + 1e-3);
    }
}

#[test]
fn volumetric_wind_drift_curves_smoothly_without_snap_when_wind_rotates() {
    let mut vol = FogParticleVolume::new(16, 2000.0, 2000.0);
    vol.wind.timer_frames = 10_000.0;
    vol.set_wind_accel_per_frame([0.4, 0.0, 0.0]);

    // Advance 600 frames (10 s) in +X
    for _ in 0..600 {
        vol.step_ps2(1.0 / 60.0, None, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 200.0);
    }
    let drift_before = vol.volumetric_wind_drift();

    // Rotate wind direction by 60° (simulating `fogChangeWind`) and step 1 frame
    let ang = super::super::wind::FOG_WIND_MAX_TURN_RAD;
    vol.set_wind_accel_per_frame([0.4 * ang.cos(), 0.0, 0.4 * ang.sin()]);
    vol.step_ps2(1.0 / 60.0, None, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 200.0);
    let drift_after = vol.volumetric_wind_drift();

    // Per-frame delta must be tiny (`<= 0.4 * 0.005 * 0.25 = 0.0005`), never snapping!
    let mut du = (drift_after[0] - drift_before[0]).abs();
    if du > 0.5 {
        du = 1.0 - du;
    }
    let mut dv = (drift_after[1] - drift_before[1]).abs();
    if dv > 0.5 {
        dv = 1.0 - dv;
    }
    let step_dist = (du * du + dv * dv).sqrt();
    assert!(
        step_dist <= 0.0005 + 1e-6,
        "volumetric wind drift snapped on wind rotation: step_dist={step_dist:.6}"
    );
    assert!(
        step_dist > 0.0004,
        "volumetric wind drift should continue advancing smoothly: step_dist={step_dist:.6}"
    );
}

#[test]
fn sh2_358_set_environment_preserves_particles_on_small_area_change_and_resizes_incrementally() {
    // Retail `caGB.fcl` zone 3 (`ca24`) -> zone 2 (`ca26`): area 1500 -> 2000 (+500 mm <= 2000 mm).
    // `SLUS_202.28` `fogSetEnvironment` (`0x00168dd0`, `Fog/fog.c:240,322-324`) & `sh2pc.exe`
    // `FUN_00488f40` (`sh2pc_00480000.c:5144,5179-5181`) must NOT call `fogInitParticle()`.
    let mut vol = FogParticleVolume::new(400, 1500.0, 1500.0);
    let zone3 = FogEnvParams {
        part_num: 400,
        range_x_mm: 1500.0,
        range_z_mm: 1500.0,
        size_mm: 400.0,
        alpha_u8: 6,
        subdiv: 1,
        ..FogEnvParams::default()
    };
    vol.set_environment(zone3, false);
    for _ in 0..5 {
        vol.step_ps2(1.0 / 60.0, None, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 200.0);
    }
    let before_positions: Vec<[f32; 3]> = vol.particles().iter().map(|p| p.local_pos).collect();
    let before_alphas: Vec<f32> = vol.particles().iter().map(|p| p.alpha_raw).collect();

    let zone2 = FogEnvParams {
        part_num: 400,
        range_x_mm: 2000.0,
        range_z_mm: 2000.0,
        size_mm: 350.0,
        alpha_u8: 8,
        subdiv: 1,
        ..FogEnvParams::default()
    };
    vol.set_environment(zone2, false);

    assert_eq!(vol.particles().len(), 400);
    for (i, p) in vol.particles().iter().enumerate() {
        assert_eq!(
            p.local_pos, before_positions[i],
            "particle {i} must not be wiped on +500 mm area change"
        );
        assert_eq!(p.alpha_raw, before_alphas[i]);
        assert!((p.radius_mm - 350.0).abs() < 1e-4);
    }

    // `fogSetPartNum` (`0x0016c450`): shrink 400 -> 300 preserves first 300 particles
    let mut shrunk = zone2;
    shrunk.part_num = 300;
    vol.set_environment(shrunk, false);
    assert_eq!(vol.particles().len(), 300);
    assert_eq!(vol.particles()[0].local_pos, before_positions[0]);

    // `fogSetPartNum` (`0x0016c450`): grow 300 -> 350 preserves 0..300 and spawns 300..350 at alpha 0
    let mut grown = zone2;
    grown.part_num = 350;
    vol.set_environment(grown, false);
    assert_eq!(vol.particles().len(), 350);
    assert_eq!(vol.particles()[0].local_pos, before_positions[0]);
    for p in &vol.particles()[300..350] {
        assert_eq!(p.alpha_raw, 0.0);
        assert_eq!(p.clamped_alpha_raw, 0.0);
    }

    // Area expansion > +2000 mm (`2000 -> 4500`) DOES trigger `fogInitParticle()` (`Fog/fog.c:240`)
    let mut huge = grown;
    huge.range_x_mm = 4500.0;
    huge.range_z_mm = 4500.0;
    huge.alpha_u8 = 16;
    vol.set_environment(huge, false);
    assert_eq!(vol.particles().len(), 350);
    assert!((vol.particles()[349].alpha_raw - 16.0).abs() < 1e-4);
}

#[test]
fn sh2_358_zone_alpha_transition_relaxes_smoothly_without_1frame_snap() {
    // Retail `caGB.fcl` `ca21`: zone 0 (`alpha=16, area=2000, size=400`) -> zone 2 (`alpha=8, area=2000, size=350`).
    let mut vol = FogParticleVolume::new(400, 2000.0, 2000.0);
    let zone0 = FogEnvParams {
        part_num: 400,
        range_x_mm: 2000.0,
        range_z_mm: 2000.0,
        size_mm: 400.0,
        flags: 0x08,
        subdiv: 1,
        alpha_u8: 16,
        ..FogEnvParams::default()
    };
    vol.set_environment(zone0, false);
    for _ in 0..30 {
        vol.step_ps2(1.0 / 60.0, None, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 200.0);
    }
    let mean_raw_before: f32 = vol
        .particles()
        .iter()
        .map(|p| p.clamped_alpha_raw)
        .sum::<f32>()
        / (vol.particles().len() as f32);

    // Cross into zone 2 (`alpha_u8 = 8`) and advance 1 frame
    let zone2 = FogEnvParams {
        part_num: 400,
        range_x_mm: 2000.0,
        range_z_mm: 2000.0,
        size_mm: 350.0,
        flags: 0x00,
        subdiv: 1,
        alpha_u8: 8,
        ..FogEnvParams::default()
    };
    vol.set_environment(zone2, false);
    vol.step_ps2(1.0 / 60.0, None, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 200.0);
    let mean_raw_frame1: f32 = vol
        .particles()
        .iter()
        .map(|p| p.clamped_alpha_raw)
        .sum::<f32>()
        / (vol.particles().len() as f32);

    // Frame 1 must NOT snap to half opacity (delta < 1.5 raw units, not ~7 raw units!)
    assert!(
        (mean_raw_before - mean_raw_frame1).abs() < 1.5,
        "1-frame alpha pop detected: before={mean_raw_before:.2}, frame1={mean_raw_frame1:.2}"
    );
    // Render alpha via `evaluate_ps2_particle_raw_floor_alpha` must preserve the smooth raw alpha
    let render_alpha_frame1 = crate::fog::evaluate_ps2_particle_raw_floor_alpha(
        -500.0,
        mean_raw_frame1,
        Some(0.0),
        350.0,
    );
    assert!(
        render_alpha_frame1 > (10.0 / 255.0),
        "frame-1 rendered alpha snapped prematurely to zone 2: {render_alpha_frame1:.4}"
    );

    // After 90 frames (1.5 s), spring-damper (`fog_part_alp`) smoothly relaxes toward zone 2 (~8 raw)
    for _ in 0..90 {
        vol.step_ps2(1.0 / 60.0, None, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 200.0);
    }
    let mean_raw_settled: f32 = vol
        .particles()
        .iter()
        .map(|p| p.clamped_alpha_raw)
        .sum::<f32>()
        / (vol.particles().len() as f32);
    assert!(
        mean_raw_settled < mean_raw_frame1 - 2.0 && mean_raw_settled > 4.0,
        "clamped_alpha_raw should smoothly settle toward zone 2 (alpha=8): settled={mean_raw_settled:.2}"
    );
}

#[test]
fn sh2_358_subdiv_change_ca12_graveyard_preserves_existing_particles_without_wipe() {
    // Retail `caGB.fcl` `env[0]` (`subdiv=1, part_num=400, area=2000, alpha=16`) ->
    // `env[7]` (Graveyard `ca12`: `subdiv=0, part_num=500, area=1500, alpha=16`).
    // `fogSetEnvironment` (`0x00168dd0`, `Fog/fog.c:240,279,322-324`) & `FUN_00488f40`
    // (`sh2pc_00480000.c:5144,5167,5179-5181`) MUST NOT wipe particles when only `subdiv` changes.
    let env0 = FogEnvParams {
        part_num: 400,
        range_x_mm: 2000.0,
        range_z_mm: 2000.0,
        size_mm: 400.0,
        flags: 0x08,
        subdiv: 1,
        alpha_u8: 16,
        ..FogEnvParams::default()
    };
    let mut vol = FogParticleVolume::from_env(env0);
    for _ in 0..5 {
        vol.step_ps2(1.0 / 60.0, None, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 200.0);
    }
    let before_positions: Vec<[f32; 3]> = vol.particles().iter().map(|p| p.local_pos).collect();

    let env7 = FogEnvParams {
        part_num: 500,
        range_x_mm: 1500.0,
        range_z_mm: 1500.0,
        size_mm: 300.0,
        flags: 0x08,
        subdiv: 0,
        alpha_u8: 16,
        ..FogEnvParams::default()
    };
    vol.set_environment(env7, false);

    assert_eq!(vol.particles().len(), 500);
    for (i, p) in vol.particles()[..400].iter().enumerate() {
        assert_eq!(
            p.local_pos, before_positions[i],
            "existing particle {i} must not be wiped on subdiv 1 -> 0 transition"
        );
    }
    for p in &vol.particles()[400..500] {
        assert_eq!(p.alpha_raw, 0.0);
        assert_eq!(p.clamped_alpha_raw, 0.0);
    }
}

#[test]
fn observation_deck_ultrawide_fog_wraps_x_and_applies_single_pass_border_fade() {
    let mut vol = FogParticleVolume::from_env(FogEnvParams {
        part_num: 16,
        range_x_mm: 6500.0,
        range_z_mm: 2000.0,
        size_mm: 300.0,
        subdiv: 1,
        alpha_u8: 32,
        ..FogEnvParams::default()
    });
    // Vanilla PS2 Observation Deck (`range_x_mm = 6500.0`) must NOT enable ultrawide X mode.
    vol.set_environment(
        FogEnvParams {
            part_num: 16,
            range_x_mm: 6500.0,
            range_z_mm: 2000.0,
            size_mm: 300.0,
            wind_type: 0x12,
            subdiv: 1,
            alpha_u8: 32,
            ..FogEnvParams::default()
        },
        true,
    );
    assert!(!vol.observation_deck_ultrawide_x);

    // SH2:EE Observation Deck (`range_x_mm = 24500.0`) enables ultrawide X wrapping & single-pass
    // border fade (`ObservationDeckFogFix.cpp`).
    let (ob_min_x, ob_max_x) = crate::cutscene::observation_deck_fog_bounds_x();
    vol.set_environment(
        FogEnvParams {
            part_num: 16,
            range_x_mm: ob_max_x,
            range_z_mm: 2000.0,
            size_mm: 300.0,
            wind_type: 0x12,
            subdiv: 1,
            alpha_u8: 32,
            ..FogEnvParams::default()
        },
        true,
    );
    assert!(vol.observation_deck_ultrawide_x);

    // Force a particle past +24500 mm and step once; it must wrap cleanly into [ob_min_x, ob_max_x].
    vol.particles[0].local_pos = [ob_max_x + 500.0, -500.0, 0.0];
    vol.particles[0].velocity = [0.0, 0.0, 0.0];
    vol.particles[0].alpha_raw = 32.0;
    vol.step_ps2(
        1.0 / 60.0,
        None,
        [0.0, 1000.0, 7000.0],
        [0.0, 0.0, 0.0],
        200.0,
    );
    let p0 = vol.particles[0];
    assert!(
        p0.local_pos[0] >= ob_min_x && p0.local_pos[0] <= ob_max_x,
        "wrapped X ({}) must stay inside [{ob_min_x}, {ob_max_x}]",
        p0.local_pos[0]
    );
}
