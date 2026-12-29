use glam::Vec3;

use super::*;

#[test]
fn shadow_env_bg_tables_and_dynamic_rules_match_retail_sh2pc() {
    assert_eq!(
        sh2shd_get_shadow_env_bg(2, 0x1e, 0, false, 0.0, 0.0),
        ShadowEnvEntry::new(0x1e, 888, 8000.0)
    );
    // Retail `CC_ENV` 6 entries (`0x008ef0a8`) + `0x35` x < -84320 suppression
    assert_eq!(
        sh2shd_get_shadow_env_bg(3, 0x2f, 0, false, 0.0, 0.0),
        ShadowEnvEntry::new(0x2f, 999, 6000.0)
    );
    assert_eq!(
        sh2shd_get_shadow_env_bg_full(3, 0x35, 0, false, -85_000.0, 0.0, 0.0, 0.0)
            .0
            .flag,
        0x29a
    );
    // Stage 0xc room 0x11 doorway yaw gate (`FUN_005abed0:5471-5480`)
    assert_eq!(
        sh2shd_get_shadow_env_bg_full(0xc, 0x11, 0, false, -62_000.0, -64_000.0, -0.5, 0.0)
            .0
            .flag,
        0x29a
    );
    assert_eq!(
        sh2shd_get_shadow_env_bg_full(0xc, 0x11, 0, false, -62_000.0, -64_000.0, 0.5, 0.0)
            .0
            .flag,
        0
    );
    // Stage 7 room 1 & Stage 0xc room 0x19 BG light overrides
    let (s7, ov7) = sh2shd_get_shadow_env_bg_full(7, 1, 0, false, 0.0, 0.0, 0.0, 0.0);
    assert_eq!(s7.dist_mm, 3000.0);
    assert!(matches!(
        ov7,
        Some(BgShadowLightOverride::SpotOverride { .. })
    ));

    assert_eq!(
        sh2shd_get_shadow_env_bg(9, 0x2a, 4, false, 0.0, 0.0).flag,
        0x29a
    );
    assert_eq!(
        sh2shd_get_shadow_env_bg(9, 0x2a, 5, false, 0.0, 0.0).flag,
        0
    );
    assert_eq!(
        sh2shd_get_shadow_env_bg(10, 0x96, 0, false, -220_000.0, 0.0).flag,
        999
    );
    assert_eq!(
        sh2shd_get_shadow_env_bg(0xb, 0x91, 0, false, 0.0, -2500.0),
        ShadowEnvEntry::new(0x91, 0x29a, 2500.0)
    );
    assert_eq!(
        sh2shd_get_shadow_env_bg(0xc, 0x15, 0, false, 0.0, 0.0),
        ShadowEnvEntry::new(0x15, 666, 6000.0)
    );
    assert_eq!(
        sh2shd_get_shadow_env_bg(0xc, 0x1d, 0, false, 0.0, 0.0),
        ShadowEnvEntry::new(0x1d, 999, 8000.0)
    );
    assert_eq!(
        sh2shd_get_shadow_env_bg(0xd, 0x3d, 0, false, 0.0, 0.0),
        ShadowEnvEntry::new(0x3d, 999, 6000.0)
    );
}

#[test]
fn shadow_env_chr_and_demo_and_bg_light_exist_match_retail_sh2pc() {
    assert_eq!(
        sh2shd_get_shadow_env_chr(1, 0, 0x100, Vec3::ZERO, false).dist_mm,
        5000.0
    );
    assert_eq!(
        sh2shd_get_shadow_env_chr(9, 0x58, 0x100, Vec3::ZERO, false),
        ShadowEnvEntry::new(1, 999, 3000.0)
    );
    assert_eq!(
        sh2shd_get_shadow_env_chr(9, 0x32, 0x200, Vec3::new(-104_000.0, 0.0, 11_000.0), false).flag,
        0x29a
    );
    assert_eq!(
        sh2shd_get_shadow_env_chr(0xb, 0x91, 0x100, Vec3::ZERO, false).flag,
        999
    );
    // Retail `FUN_005ac400` demo BG (shifted `0x26 -> 0x27`, `0x28 -> 0x29`, `0x42 -> 0x44`)
    assert_eq!(sh2shd_get_demo_shadow_env_for_bg(0x27, 0.0).dist_mm, 2500.0);
    assert_eq!(sh2shd_get_demo_shadow_env_for_bg(0x09, 0.0).dist_mm, 8000.0);
    assert_eq!(
        sh2shd_get_demo_shadow_env_for_char(0x29, 0x100, 800.0, Vec3::ZERO).flag,
        0x29a
    );
    assert_eq!(
        sh2shd_get_demo_shadow_env_for_char(0x2f, 0x100, 760.0, Vec3::ZERO).dist_mm,
        800.0
    );
    assert_eq!(check_bg_light_exist(7, 1), 0);
    assert_eq!(check_bg_light_exist(0x0c, 0x19), 0);
    assert_eq!(check_bg_light_exist(0x0c, 0x5b), 4);
    assert_eq!(check_bg_light_exist(0x10, 0x45), 0);
    assert_eq!(check_bg_light_exist(9, 0x2a), 0);
    assert_eq!(check_bg_light_exist(9, 0x1e), 9);
    assert_eq!(check_bg_light_exist(10, 1), 9);
}

#[test]
fn drop_shadow_env_matches_retail_sh2pc_drift() {
    let ap84 = sh2shd_get_drop_shadow_env(9, 0x54, 0.0, 0.0);
    assert_eq!(ap84.param1, 32.0);
    assert_eq!(ap84.radius_or_alpha, 32.0);
    assert_eq!(ap84.blur_or_mode, 8);
    let ps189 = sh2shd_get_drop_shadow_env(0xb, 0xbd, 0.0, 0.0);
    assert_eq!(ps189.param1, 32.0);
    assert_eq!(ps189.radius_or_alpha, 32.0);
    assert_eq!(
        sh2shd_get_drop_shadow_env(3, 0x40, 0.0, 0.0).radius_or_alpha,
        16.0
    );
    assert_eq!(sh2shd_get_drop_shadow_env(5, 0, 0.0, 0.0).blur_or_mode, 0);

    for demo in [0x48, 0x49, 0x4a, 0x4b, 0x58, 0x5b, 0x5d, 0x5e, 0x60] {
        let env = sh2shd_get_demo_drop_shadow_env(demo);
        assert_eq!(env.param1, 32.0, "demo {demo:#x}");
        assert_eq!(env.radius_or_alpha, 32.0, "demo {demo:#x}");
        assert_eq!(env.blur_or_mode, 0, "demo {demo:#x}");
    }
    assert_eq!(
        sh2shd_get_demo_drop_shadow_env_at_frame(0x5c, 500.0).param1,
        8.0
    );
    assert_eq!(
        sh2shd_get_demo_drop_shadow_env_at_frame(0x5c, 800.0).param1,
        32.0
    );
}

#[test]
fn jms_shadow_env_and_gameplay_suppression_and_overrides_match_retail_sh2pc() {
    let (env, action) = sh2shd_get_jms_shadow_env(
        9,
        0x48,
        0,
        Vec3::ZERO,
        Vec3::new(18_000.0, 0.0, 0.0),
        0,
        false,
    );
    assert_eq!(env.shadow_type, 4);
    assert!(matches!(
        action,
        Some(JmsShadowEnvAction::HideHeadWithLightDir(_))
    ));

    // Retail `FUN_005acd60`: `0x44` frames `2290..=2550` -> `shadow_type = 1`, `0x51/0x52` -> `4`
    assert_eq!(
        sh2shd_get_demo_jms_shadow_env(0x44, 2400.0, 0.0).shadow_type,
        1
    );
    assert_eq!(
        sh2shd_get_demo_jms_shadow_env(0x44, 750.0, 0.0).shadow_type,
        9
    );
    assert_eq!(
        sh2shd_get_demo_jms_shadow_env(0x52, 0.0, 0.0).shadow_type,
        4
    );

    // Retail `FUN_005abb00`
    assert!(is_pc_gameplay_char_shadow_suppressed(
        9,
        0x58,
        0x200,
        Vec3::ZERO,
        Vec3::ZERO,
        true,
        Vec3::NEG_Y
    ));
    assert!(is_pc_gameplay_char_shadow_suppressed(
        0xb,
        0xc1,
        0x421,
        Vec3::ZERO,
        Vec3::ZERO,
        false,
        Vec3::NEG_Y
    ));

    // Retail `FUN_005ad010`
    let mut st = CharShadowLightState {
        shadow_type: 0,
        light_pos_mm: Vec3::ZERO,
        parallel_light_dir: None,
        disable_bg_shadow: false,
    };
    apply_pc_char_shadow_light_override(
        &mut st,
        0x104,
        Vec3::ZERO,
        Vec3::ZERO,
        0x52,
        100.0,
        9,
        0,
        false,
    );
    assert_eq!(st.shadow_type, 4);
    assert!(st.parallel_light_dir.is_some());
}
