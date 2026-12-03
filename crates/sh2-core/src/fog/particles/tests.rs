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
