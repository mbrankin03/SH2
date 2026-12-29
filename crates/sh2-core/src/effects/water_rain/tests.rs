use super::super::FxRng;
use super::*;
use glam::Vec3;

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

#[test]
fn water_20_parabola_matches_slus_00266400_peak_and_floor_kill() {
    // Exact nominal 45-degree droplet from `[0, -2500, 0]` mm/s impact (`0x0037b430` / `0x0089e7d4`):
    // `vy = -2500 * sin(45 deg) * 0.5494505 = -971.3005 mm/s`, `0.5*g = 4038.4612 mm/s^2`.
    let vy = -2500.0 * std::f32::consts::FRAC_1_SQRT_2 * WATER_20_VEL_SCALE;
    let spawn_pos = Vec3::new(0.0, -60.0, 0.0);
    let mut splash = WaterSplashSystem {
        droplets: vec![WaterSplashDroplet {
            spawn_pos,
            pos: spawn_pos,
            vel: Vec3::new(0.0, vy, 0.0),
            floor_y_mm: spawn_pos.y,
            uv_variant: 0,
            scale_variant: 0,
            alpha_variant: 0,
            spin_rad: 0.0,
            age: 0.0,
            life: WATER_20_MAX_LIFE_SEC,
        }],
    };
    // At t = 0.12026 s: peak is 58.40 mm above spawn_pos (-118.40 mm in PS2 Y-down).
    splash.step(0.12026);
    assert_eq!(splash.droplets.len(), 1);
    let rise_mm = spawn_pos.y - splash.droplets[0].pos.y;
    assert!((rise_mm - 58.4025).abs() < 0.05, "got rise_mm={rise_mm}");

    // At t = 0.242 s (> 0.2405 s): droplet falls below floor_y_mm and is killed (`0x00266b20`).
    splash.step(0.122);
    assert!(
        splash.droplets.is_empty(),
        "expected floor-kill after 0.2405 s"
    );
}

#[test]
fn water_splash_spawns_ten_droplets_with_valid_variants_and_spin() {
    let mut rng = FxRng::new(2026);
    let mut splash = WaterSplashSystem::default();
    splash.spawn_footstep_splash(
        Vec3::new(0.0, -60.0, 0.0),
        Vec3::from_array(WATER_FOOTSTEP_SPLASH_VEL_MM_S),
        &mut rng,
    );
    assert_eq!(splash.droplets.len(), WATER_SPLASH_DROPLET_COUNT);
    assert_eq!(WATER_SPLASH_DROPLET_COUNT, 10);
    let initial_spins: Vec<f32> = splash.droplets.iter().map(|d| d.spin_rad).collect();
    for d in &splash.droplets {
        assert!(d.uv_variant < 2);
        assert!(d.scale_variant < 3);
        assert!(d.alpha_variant < 3);
        assert!(
            (-std::f32::consts::PI..=std::f32::consts::PI).contains(&d.spin_rad),
            "expected wrapped spin in [-PI, PI], got {}",
            d.spin_rad
        );
    }
    let dt = 1.0 / 60.0;
    splash.step(dt);
    let expected_delta = f32::from_bits(0x3cfa_35dd);
    for (d, s0) in splash.droplets.iter().zip(initial_spins) {
        let delta = d.spin_rad - s0;
        let expected = if s0 < 0.0 {
            -expected_delta
        } else {
            expected_delta
        };
        assert!((delta - expected).abs() < 1e-5, "got delta={delta}");
    }
}

#[test]
fn water_20_angle_wrap_matches_sh2pc_004d5d40() {
    use std::f32::consts::{PI, TAU};
    assert_eq!(pool_splash::wrap_water_20_angle_rad(0.0), 0.0);
    assert!((pool_splash::wrap_water_20_angle_rad(PI) - PI).abs() < 1e-6);
    assert!((pool_splash::wrap_water_20_angle_rad(-PI) + PI).abs() < 1e-6);
    // `300°` wraps to `-60°` before the `0x004d6009` sign flip.
    let deg300 = 300.0 * 0.017_453_292;
    assert!((pool_splash::wrap_water_20_angle_rad(deg300) - (deg300 - TAU)).abs() < 1e-5);
    // `> 2π` and `< -2π` wrap via `fmod(x, ±2π)` then fold into `[-π, π]`.
    assert!(
        (pool_splash::wrap_water_20_angle_rad(TAU + 0.5) - 0.5).abs() < 1e-5,
        "positive > 2pi"
    );
    assert!(
        (pool_splash::wrap_water_20_angle_rad(-1.5 * PI) - (0.5 * PI)).abs() < 1e-5,
        "negative < -pi folds up by +2pi"
    );
}

#[test]
fn plural_phenomenon_01_room_dispatch_matches_sh2pc_004c7c10_and_004ebc90() {
    // `ap92` (`0x25`, `align_2x2(0x2ac) = 0x28c`, verified live) and adjacent `0x26`:
    // 4 pool ripples always; splash only when `floor_mat == Water`.
    assert_eq!(
        water_footstep_dispatch_for_room(0x26, false, -10.0, -10.0, false),
        WaterFootstepDispatch {
            pool_ripple_count: 4,
            emit_splash: false,
        }
    );
    assert_eq!(
        water_footstep_dispatch_for_room(0x26, true, -10.0, -10.0, false),
        WaterFootstepDispatch {
            pool_ripple_count: 4,
            emit_splash: true,
        }
    );
    assert_eq!(
        water_footstep_dispatch_for_room(0x25, true, 0.0, 0.0, false).pool_ripple_count,
        4
    );
    // Retail PC addition `0x6a`: splash only on Water, zero pool ripples.
    assert_eq!(
        water_footstep_dispatch_for_room(0x6a, true, 0.0, 0.0, false),
        WaterFootstepDispatch {
            pool_ripple_count: 0,
            emit_splash: true,
        }
    );
    assert!(!water_footstep_dispatch_for_room(0x6a, false, 0.0, 0.0, false).emit_splash);
    // `0x62`: 4 pool ripples + unconditional splash.
    assert_eq!(
        water_footstep_dispatch_for_room(0x62, false, 0.0, 0.0, false),
        WaterFootstepDispatch {
            pool_ripple_count: 4,
            emit_splash: true,
        }
    );
    // `0x63`: splash only on Water, zero pool ripples.
    assert!(!water_footstep_dispatch_for_room(0x63, false, 0.0, 0.0, false).emit_splash);
    assert_eq!(
        water_footstep_dispatch_for_room(0x63, true, 0.0, 0.0, false),
        WaterFootstepDispatch {
            pool_ripple_count: 0,
            emit_splash: true,
        }
    );
    // Dust+splash rooms: splash with 0 pool ripples.
    for room in [0x7a, 0x7c, 0x7e, 0x80, 0x82, 0x85, 0xb6, 0xb7, 0xb9] {
        assert_eq!(
            water_footstep_dispatch_for_room(room, false, 0.0, 0.0, false),
            WaterFootstepDispatch {
                pool_ripple_count: 0,
                emit_splash: true,
            },
            "room {room:#x}"
        );
    }
    // `0xab`: suppressed only when both foot points <= -10.0 mm (`0x004c7c10:2565`).
    assert!(!water_footstep_dispatch_for_room(0xab, false, -10.0, -10.0, false).emit_splash);
    assert!(water_footstep_dispatch_for_room(0xab, false, -9.5, -10.0, false).emit_splash);
    // `0xb8`: gated by flag 502 (`0x004c7c10:2570`).
    assert!(!water_footstep_dispatch_for_room(0xb8, false, 0.0, 0.0, false).emit_splash);
    assert!(water_footstep_dispatch_for_room(0xb8, false, 0.0, 0.0, true).emit_splash);
    // `0x21`, removed prototype room `0xbb`, and unlisted rooms emit neither.
    for room in [0x21, 0xbb, 0x00, 0x17] {
        assert_eq!(
            water_footstep_dispatch_for_room(room, true, 0.0, 0.0, true),
            WaterFootstepDispatch::default(),
            "room {room:#x}"
        );
    }
}
