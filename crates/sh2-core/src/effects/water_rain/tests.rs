use super::*;

#[test]
fn water_pool_ripple_matches_motion_info_table() {
    let mut rng = FxRng::new(11);
    let mut ripple = WaterPoolRipple::new(Vec3::ZERO, &mut rng);
    ripple.size_variant = 0;
    ripple.age = 0.4;
    ripple.step(0.0);
    assert!((ripple.scale_mm[0] - 100.0).abs() < 1e-2);
    assert!((ripple.rgba[3] - (255.0 + (50.0 - 255.0) * 0.3)).abs() < 1.0);
}

#[test]
fn water_grid_ping_pong_and_specular_threshold() {
    let mut grid = WaterGrid2D::default();
    grid.buffers[0][24 + 24 * 48] = 10.0;
    grid.step();
    assert!((grid.buffers[1][23 + 24 * 48] - 4.6875).abs() < 1e-4);
    assert_eq!(WaterGrid2D::eval_specular(Vec3::Y, Vec3::Y, Vec3::Y), 1.0);
    assert_eq!(WaterGrid2D::eval_specular(Vec3::X, Vec3::Y, Vec3::Y), 0.0);
}

#[test]
fn rain_drop_system_enforces_pool_cap_and_clear() {
    let mut rng = FxRng::new(42);
    let mut rain = RainDropSystem::default();
    rain.spawn_around(Vec3::ZERO, 100, &mut rng);
    assert_eq!(rain.drops.len(), 100);

    rain.spawn_around(Vec3::ZERO, 500, &mut rng);
    assert_eq!(rain.drops.len(), MAX_RAIN_DROPS);

    rain.clear();
    assert!(rain.drops.is_empty());
}

#[test]
fn rain_drop_yaw_center_ground_spray_and_ps2_alpha_match_ef_rain_c() {
    // Camera-yaw +1000.0 mm spawn center (`0x0022c5b0`)
    let c = RainDropSystem::spawn_center(Vec3::ZERO, std::f32::consts::FRAC_PI_2);
    assert!((c.x - 1000.0).abs() < 1e-3);
    assert!(c.z.abs() < 1e-3);

    // Floor impact transitions to 4-line splash spray at hit_y - 25.0 (`0x0022ca80`)
    let mut rng = FxRng::new(7);
    let mut rain = RainDropSystem::default();
    rain.drops.push(RainDrop {
        pos: Vec3::new(100.0, -110.0, 200.0),
        spray_tips: [Vec3::ZERO; 4],
        spray_timer_secs: 0.0,
        spraying: false,
    });
    rain.step_with_yaw(Vec3::ZERO, 0.0, 0.0, 1.0 / 30.0, &mut rng);
    assert!(rain.drops[0].spraying);
    assert!(
        (rain.drops[0].spray_timer_secs - 1.0 / 30.0).abs() < 1e-4
            || (rain.drops[0].spray_timer_secs - 2.0 / 30.0).abs() < 1e-4
    );
    let mut segs = Vec::new();
    rain.collect_segments_into(&mut segs);
    assert_eq!(segs.len(), 4);
    assert!(segs
        .iter()
        .all(|s| s.is_spray && (s.start.y - (-25.0)).abs() < 1e-4));

    // PS2 spotlight alpha (`0x0022cce0`): ratio=0.0 -> 0.3 * 80 / 128 = 0.1875; ratio=1.0 -> 80 / 128 = 0.625
    assert!((compute_ps2_rain_alpha(true, 0.0, 0.0, 0.0) - (24.0 / 128.0)).abs() < 1e-5);
    assert!((compute_ps2_rain_alpha(true, 1.0, 0.0, 0.0) - (80.0 / 128.0)).abs() < 1e-5);
}

#[test]
fn water_pool_and_splash_systems_enforce_ps2_pool_caps() {
    let mut rng = FxRng::new(77);
    let mut pool = WaterPoolSystem::default();
    for i in 0..(MAX_WATER_POOL_RIPPLES + 50) {
        pool.spawn_ripple(Vec3::new(i as f32, 0.0, 0.0), &mut rng);
    }
    assert_eq!(pool.ripples.len(), MAX_WATER_POOL_RIPPLES);
    assert!(
        (pool.ripples.last().unwrap().pos.x - (MAX_WATER_POOL_RIPPLES + 49) as f32).abs() < 1e-4
    );

    let mut splash = WaterSplashSystem::default();
    for i in 0..40 {
        splash.spawn_footstep_splash(
            Vec3::new(i as f32, 0.0, 0.0),
            Vec3::new(0.0, 500.0, 0.0),
            &mut rng,
        );
    }
    assert_eq!(splash.droplets.len(), MAX_WATER_SPLASH_DROPLETS);
}
