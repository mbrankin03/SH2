//! Deterministic golden-vector and live-pipeline tests for **SH2-466**:
//! - `CreatureStats::step_hit_back` (`SLUS_202.28` `enMoveExec` `0x00143aa0`,
//!   `sh2pc.exe` `FUN_004aa2f0` `0x004aa2f0`) telescoping 30 Hz decay.
//! - `TribeCommunicationBus::tick_with_dt` (`SLUS_202.28` `enExecTask` `0x001413f0`,
//!   `sh2pc.exe` `FUN_004a8d70` `0x004a8d70`) O(1) 30 Hz expiry.

use glam::Vec3;
use sh2_core::ai::creatures::{CreatureStats, EnemySpecies, TribeCommunicationBus};
use sh2_core::ai::AiSubsystem;

#[test]
fn golden_sh2_466_hitback_telescoping_30hz_vs_60hz() {
    let dt30 = 1.0_f32 / 30.0;
    let dt60 = 1.0_f32 / 60.0;

    // 1. Unclamped regime (`sp = 40.0` -> `v0 = 80.0`, `radius = 150.0`, `M = 100.0`):
    //    2×60 Hz ticks telescope identically to 1×30 Hz tick (`40.0` mm moved, `40.0` mm remaining).
    let mut s30 = CreatureStats::new(700.0, 285.0, 0.0);
    let mut s60 = CreatureStats::new(700.0, 285.0, 0.0);
    s30.set_hit_back([0.0, 1.0], 40.0);
    s60.set_hit_back([0.0, 1.0], 40.0);
    let disp30 = s30.step_hit_back(150.0, dt30);
    let disp60 = s60.step_hit_back(150.0, dt60) + s60.step_hit_back(150.0, dt60);
    assert!((disp30.z - 40.0).abs() < 1e-4);
    assert!((disp60.z - disp30.z).abs() < 1e-4);
    assert!((s60.hitback_speed - s30.hitback_speed).abs() < 1e-4);

    // 2. Fully clamped regime (`sp = 150.0` -> `v0 = 300.0 >= 2.4142 * 100.0`):
    //    both 60 Hz sub-steps saturate at `50.0` mm (`100.0` mm total), matching 1×30 Hz.
    s30.set_hit_back([1.0, 0.0], 150.0);
    s60.set_hit_back([1.0, 0.0], 150.0);
    let c30 = s30.step_hit_back(150.0, dt30);
    let c60 = s60.step_hit_back(150.0, dt60) + s60.step_hit_back(150.0, dt60);
    assert!((c30.x - 100.0).abs() < 1e-4);
    assert!((c60.x - c30.x).abs() < 1e-4);
    assert!((s60.hitback_speed - s30.hitback_speed).abs() < 1e-4);

    // 3. Intermediate per-step clamp regime (`v0 = 220.0`, `1.7071 * M < v0 < 2.4142 * M`):
    //    first 60 Hz half-step clamps at `50.0`, second moves `220/sqrt(2) - 110 = 45.5635` mm.
    s30.set_hit_back([1.0, 0.0], 110.0);
    s60.set_hit_back([1.0, 0.0], 110.0);
    let mid30 = s30.step_hit_back(150.0, dt30);
    let mid60 = s60.step_hit_back(150.0, dt60) + s60.step_hit_back(150.0, dt60);
    assert!((mid30.x - 100.0).abs() < 1e-4);
    assert!((mid60.x - (50.0 + 220.0 * (0.5_f32.sqrt() - 0.5))).abs() < 1e-3);
    assert!((s60.hitback_speed - s30.hitback_speed).abs() < 1e-4);

    // 4. Lag-spike overshoot (`dt = 2/30`, `v0 = 250.0`, `M = 100.0`):
    //    single step gives `187.5` mm vs PS2 2×30 Hz `100.0 + 62.5 = 162.5` mm (`+15.4%`).
    s30.set_hit_back([1.0, 0.0], 125.0);
    s60.set_hit_back([1.0, 0.0], 125.0);
    let two_ps2 = s30.step_hit_back(150.0, dt30) + s30.step_hit_back(150.0, dt30);
    let lag_one = s60.step_hit_back(150.0, 2.0 * dt30);
    assert!((two_ps2.x - 162.5).abs() < 1e-4);
    assert!((lag_one.x - 187.5).abs() < 1e-4);
    assert!((s60.hitback_speed - s30.hitback_speed).abs() < 1e-4);

    // 5. Tail zeroing cutoff (`< 1.0` in `enMoveExec` `0x00143aa0`):
    //    - `v0 = 1.9` (`v_half = 1.3435 >= 1.0`, `v1 = 0.95 < 1.0`): 2×60 Hz matches 1×30 Hz.
    s30.set_hit_back([0.0, 1.0], 0.95);
    s60.set_hit_back([0.0, 1.0], 0.95);
    let t30 = s30.step_hit_back(150.0, dt30);
    let t60 = s60.step_hit_back(150.0, dt60) + s60.step_hit_back(150.0, dt60);
    assert!((t30.z - 0.95).abs() < 1e-4);
    assert!((t60.z - t30.z).abs() < 1e-4);
    assert_eq!(s30.hitback_speed, 0.0);
    assert_eq!(s60.hitback_speed, 0.0);
    //    - `v0 = 1.2` (`v_half = 0.8485 < 1.0`): 60 Hz tail zeroes half a PS2 tick early.
    s30.set_hit_back([0.0, 1.0], 0.6);
    s60.set_hit_back([0.0, 1.0], 0.6);
    let e30 = s30.step_hit_back(150.0, dt30);
    let e60 = s60.step_hit_back(150.0, dt60) + s60.step_hit_back(150.0, dt60);
    assert!((e30.z - 0.6).abs() < 1e-4);
    assert!((e60.z - 1.2 * (1.0 - 0.5_f32.sqrt())).abs() < 1e-4);
    assert_eq!(s30.hitback_speed, 0.0);
    assert_eq!(s60.hitback_speed, 0.0);

    // 6. Zero, negative, NaN, INFINITY, and `f32::MAX` dt (`steps = inf`) leave impulse intact
    //    and never produce NaN even when `body_radius_mm == 50.0` (`0.0 * inf`).
    s30.set_hit_back([1.0, 0.0], 0.4); // v0 = 0.8 < 1.0
    for bad_dt in [0.0, -1.0 / 60.0, f32::NAN, f32::INFINITY, f32::MAX] {
        assert_eq!(s30.step_hit_back(50.0, bad_dt), Vec3::ZERO);
    }
    assert!((s30.hitback_speed - 0.8).abs() < 1e-6);
}

#[test]
fn golden_sh2_466_tribe_bus_tick_with_dt_30hz_parity() {
    let mut bus30 = TribeCommunicationBus::default();
    let mut bus60 = TribeCommunicationBus::default();
    let mut bus144 = TribeCommunicationBus::default();
    let mut bus165 = TribeCommunicationBus::default();
    assert!(bus30.post(2000.0, 1, 1, Vec3::ZERO, 10));
    assert!(bus60.post(2000.0, 1, 1, Vec3::ZERO, 10));
    assert!(bus144.post(2000.0, 1, 1, Vec3::ZERO, 10));
    assert!(bus165.post(2000.0, 1, 1, Vec3::ZERO, 10));

    // Exact expiry at wall-clock `10 / 30.0` s under 30 Hz (10 calls), 60 Hz (20 calls),
    // and 144 Hz (48 calls — verifying `f64` accumulator avoids `f32` drift).
    for _ in 0..9 {
        bus30.tick_with_dt(1.0 / 30.0);
    }
    assert_eq!(bus30.active_count(), 1);
    bus30.tick_with_dt(1.0 / 30.0);
    assert_eq!(bus30.active_count(), 0);

    for _ in 0..19 {
        bus60.tick_with_dt(1.0 / 60.0);
    }
    assert_eq!(bus60.active_count(), 1);
    bus60.tick_with_dt(1.0 / 60.0);
    assert_eq!(bus60.active_count(), 0);

    for _ in 0..47 {
        bus144.tick_with_dt(1.0 / 144.0);
    }
    assert_eq!(bus144.active_count(), 1);
    bus144.tick_with_dt(1.0 / 144.0);
    assert_eq!(bus144.active_count(), 0);

    // Documented `165 Hz` `f32` input quantization: 55 frames sum to `9.999999683350` -> 9 ticks,
    // expiring 1 frame late on call 56.
    for _ in 0..55 {
        bus165.tick_with_dt(1.0 / 165.0);
    }
    assert_eq!(bus165.active_count(), 1);
    bus165.tick_with_dt(1.0 / 165.0);
    assert_eq!(bus165.active_count(), 0);

    // Zero drift across 10×30 Hz vs 20×60 Hz ticks for a longer TTL alert.
    assert!(bus30.post(2000.0, 1, 1, Vec3::ZERO, 15));
    assert!(bus60.post(2000.0, 1, 1, Vec3::ZERO, 15));
    for _ in 0..10 {
        bus30.tick_with_dt(1.0 / 30.0);
    }
    for _ in 0..20 {
        bus60.tick_with_dt(1.0 / 60.0);
    }
    assert_eq!(bus30.query_nearest(1, Vec3::ZERO).unwrap().ttl_ticks, 5);
    assert_eq!(bus60.query_nearest(1, Vec3::ZERO).unwrap().ttl_ticks, 5);

    // `clear()` resets fractional accumulator.
    bus60.tick_with_dt(1.0 / 60.0); // 0.5 tick accumulated
    bus60.clear();
    assert!(bus60.post(2000.0, 1, 1, Vec3::ZERO, 1));
    bus60.tick_with_dt(1.0 / 60.0);
    assert_eq!(bus60.active_count(), 1);
    bus60.tick_with_dt(1.0 / 60.0);
    assert_eq!(bus60.active_count(), 0);

    // Zero, negative, NaN, and INFINITY dt are ignored; huge finite `f32::MAX` finishes in O(1).
    assert!(bus60.post(2000.0, 1, 1, Vec3::ZERO, 10));
    for bad_dt in [0.0, -1.0 / 60.0, f32::NAN, f32::INFINITY] {
        bus60.tick_with_dt(bad_dt);
    }
    assert_eq!(bus60.query_nearest(1, Vec3::ZERO).unwrap().ttl_ticks, 10);
    bus60.tick_with_dt(f32::MAX);
    assert_eq!(bus60.active_count(), 0);
}

#[test]
fn live_ai_subsystem_update_30hz_vs_60hz_hitback_and_tribe_parity() {
    let player_pos = Vec3::new(0.0, 0.0, -12_000.0);
    let mut ai30 = AiSubsystem::default();
    let mut ai60 = AiSubsystem::default();
    ai30.spawn_enemy(EnemySpecies::LyingFigure, 1, Vec3::ZERO, 0.0);
    ai60.spawn_enemy(EnemySpecies::LyingFigure, 1, Vec3::ZERO, 0.0);
    ai30.enemies[0].stats_mut().set_hit_back([1.0, 0.0], 40.0);
    ai60.enemies[0].stats_mut().set_hit_back([1.0, 0.0], 40.0);
    assert!(ai30.tribe_bus.post(4000.0, 1, 1, Vec3::ZERO, 10));
    assert!(ai60.tribe_bus.post(4000.0, 1, 1, Vec3::ZERO, 10));

    // After 1×30 Hz vs 2×60 Hz live pipeline updates, hitback X displacement & remaining speed match.
    ai30.update(player_pos, 0.0, false, false, false, 1.0 / 30.0);
    ai60.update(player_pos, 0.0, false, false, false, 1.0 / 60.0);
    ai60.update(player_pos, 0.0, false, false, false, 1.0 / 60.0);
    assert!((ai30.enemies[0].position().x - 40.0).abs() < 1e-3);
    assert!((ai60.enemies[0].position().x - ai30.enemies[0].position().x).abs() < 1e-3);
    assert!(
        (ai60.enemies[0].stats().hitback_speed - ai30.enemies[0].stats().hitback_speed).abs()
            < 1e-3
    );

    // Finish remaining 9×30 Hz vs 18×60 Hz updates (`10 / 30.0` s total): both tribe alerts expire.
    for _ in 0..8 {
        ai30.update(player_pos, 0.0, false, false, false, 1.0 / 30.0);
    }
    for _ in 0..16 {
        ai60.update(player_pos, 0.0, false, false, false, 1.0 / 60.0);
    }
    assert_eq!(ai30.tribe_bus.active_count(), 1);
    assert_eq!(ai60.tribe_bus.active_count(), 1);
    ai30.update(player_pos, 0.0, false, false, false, 1.0 / 30.0);
    ai60.update(player_pos, 0.0, false, false, false, 1.0 / 60.0);
    ai60.update(player_pos, 0.0, false, false, false, 1.0 / 60.0);
    assert_eq!(ai30.tribe_bus.active_count(), 0);
    assert_eq!(ai60.tribe_bus.active_count(), 0);
}
