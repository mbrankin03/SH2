use super::*;

#[test]
fn gun_fire_and_smoke_sizes_match_slus_ef_stage() {
    assert_eq!(
        gun_fire_object_size(GunFxWeaponKind::Handgun),
        (96.0, 96.0, 144.0)
    );
    assert_eq!(
        gun_fire_object_size(GunFxWeaponKind::Shotgun),
        (288.0, 288.0, 96.0)
    );
    assert_eq!(
        gun_fire_object_size(GunFxWeaponKind::Rifle),
        (72.0, 72.0, 180.0)
    );

    assert_eq!(
        gun_smoke_object_size(GunFxWeaponKind::Handgun),
        (130.0, 130.0)
    );
    assert_eq!(
        gun_smoke_object_size(GunFxWeaponKind::Shotgun),
        (180.0, 180.0)
    );
    assert_eq!(
        gun_smoke_object_size(GunFxWeaponKind::Rifle),
        (160.0, 160.0)
    );
}

#[test]
fn gun_fire_and_smoke_colors_match_indoor_outdoor_slus() {
    assert_eq!(gun_fire_color(false, false), [0x24, 0x20, 0x20, 0x26]);
    assert_eq!(gun_fire_color(true, false), [0x28, 0x28, 0x28, 0x26]);
    assert_eq!(gun_fire_color(false, true), [0x28, 0x28, 0x28, 0x26]);

    assert_eq!(gun_smoke_color(false, false), [0x1a, 0x1a, 0x1f, 0x60]);
    assert_eq!(gun_smoke_color(true, false), [0x2a, 0x2a, 0x2a, 0x60]);
    assert_eq!(gun_smoke_color(false, true), [0x2a, 0x2a, 0x2a, 0x60]);
}

#[test]
fn efct_decrease_alpha_piecewise_rates_match_slus_0013f8c0() {
    assert_eq!(efct_decrease_alpha_rate(0), 0.0);
    assert_eq!(efct_decrease_alpha_rate(1), 30.0);
    assert_eq!(efct_decrease_alpha_rate(9), 30.0);
    assert_eq!(efct_decrease_alpha_rate(10), 60.0);
    assert_eq!(efct_decrease_alpha_rate(0x1f), 60.0);
    assert_eq!(efct_decrease_alpha_rate(0x20), 120.0);
    assert_eq!(efct_decrease_alpha_rate(0x2f), 120.0);
    assert_eq!(efct_decrease_alpha_rate(0x30), 150.0);
    assert_eq!(efct_decrease_alpha_rate(0x60), 150.0);

    // At 30 Hz (dt = 1/30 s), alpha=96 drops by trunc(150/30) = 5 -> 91
    assert_eq!(efct_decrease_alpha_step(0x60, 1.0 / 30.0), 91);
    // At alpha=40 (< 0x30), drops by trunc(120/30) = 4 -> 36
    assert_eq!(efct_decrease_alpha_step(40, 1.0 / 30.0), 36);
    // At alpha=20 (< 0x20), drops by trunc(60/30) = 2 -> 18
    assert_eq!(efct_decrease_alpha_step(20, 1.0 / 30.0), 18);
    // At alpha=5 (< 10), drops by trunc(30/30) = 1 -> 4
    assert_eq!(efct_decrease_alpha_step(5, 1.0 / 30.0), 4);
    assert_eq!(efct_decrease_alpha_step(0, 1.0 / 30.0), 0);
}

#[test]
fn gun_fire_12_vanes_and_gun_smoke_expansion_and_expiry() {
    let mut rng = FxRng::new(42);
    let mut sys = GunFxSystem::default();
    sys.spawn_gunshot(
        Vec3::new(100.0, -1200.0, 500.0),
        Vec3::Z,
        GunFxWeaponKind::Handgun,
        false,
        false,
        &mut rng,
    );
    assert_eq!(sys.flashes.len(), 1);
    assert_eq!(sys.smokes.len(), GUN_SMOKE_LAYER_COUNT);
    assert_eq!(sys.flashes[0].vanes.len(), 12);

    // Vanes span 0..TAU with +-15 deg jitter
    for (i, vane) in sys.flashes[0].vanes.iter().enumerate() {
        let expected = (i as f32) * (TAU / 12.0);
        assert!((vane.roll_z_rad - expected).abs() <= 15.0 * EFCT_DEG_TO_RAD + 1e-4);
        // Tip vertices have z == length (144.0) when firing along +Z
        assert!((vane.local_verts[2].z - 144.0).abs() < 1e-3);
        assert!((vane.local_verts[3].z - 144.0).abs() < 1e-3);
    }

    // Step 0.03s -> GunFire expires (lifetime 0.025s), GunSmoke expands by (0.03/0.8)*130 = 4.875 mm
    let initial_w = sys.smokes[0].width_mm;
    sys.step(0.03);
    assert!(sys.flashes.is_empty());
    assert_eq!(sys.smokes.len(), GUN_SMOKE_LAYER_COUNT);
    assert!((sys.smokes[0].width_mm - (initial_w + 4.875)).abs() < 1e-3);
    assert!(sys.smokes[0].rgba_gs[3] < 0x60);

    // Step past 0.8s -> all GunSmoke expires
    sys.step(0.8);
    assert!(sys.smokes.is_empty());
}

#[test]
fn gun_fx_system_enforces_ps2_pool_caps_and_clear() {
    let mut rng = FxRng::new(99);
    let mut sys = GunFxSystem::default();
    for i in 0..64 {
        sys.spawn_gunshot(
            Vec3::new(i as f32, 0.0, 0.0),
            Vec3::Z,
            GunFxWeaponKind::Handgun,
            false,
            false,
            &mut rng,
        );
    }
    assert_eq!(sys.flashes.len(), MAX_GUN_FIRE_FLASHES);
    assert_eq!(sys.smokes.len(), MAX_GUN_SMOKE_LAYERS);
    // FIFO eviction preserves the newest shot's origin
    assert!((sys.flashes.last().unwrap().origin_mm.x - 63.0).abs() < 1e-4);

    sys.clear();
    assert!(sys.flashes.is_empty());
    assert!(sys.smokes.is_empty());
}
