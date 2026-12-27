use super::*;

#[test]
fn test_spotlight_uniforms_layout() {
    assert_eq!(std::mem::size_of::<SpotlightUniforms>(), 432);
    assert_eq!(std::mem::align_of::<SpotlightUniforms>(), 4);
}

#[test]
fn test_default_uses_ps2_mm_units() {
    let u = SpotlightUniforms::default();
    assert_eq!(u.position[1], -1500.0);
    assert_eq!(u.fill_and_range[1], 6000.0);
}

#[test]
fn test_linear_and_hyperbolic_falloff_knees() {
    let near = 1500.0_f32;
    let far = 6000.0_f32;
    // At or before near knee: 1.0
    assert!((eval_linear_falloff(0.0, near, far) - 1.0).abs() < 1e-6);
    assert!((eval_linear_falloff(near, near, far) - 1.0).abs() < 1e-6);
    assert!((eval_hyperbolic_falloff(0.0, near, far) - 1.0).abs() < 1e-6);
    assert!((eval_hyperbolic_falloff(near, near, far) - 1.0).abs() < 1e-6);
    // At midpoint 3750 mm: linear = 0.5, hyperbolic = (1500*6000/4500)/3750 - 1500/4500 = 0.2
    let mid = 0.5 * (near + far);
    assert!((eval_linear_falloff(mid, near, far) - 0.5).abs() < 1e-6);
    let expected_hyper_mid = (near * far / (far - near)) / mid - near / (far - near);
    assert!((eval_hyperbolic_falloff(mid, near, far) - expected_hyper_mid).abs() < 1e-6);
    // At or beyond far cutoff: 0.0
    assert!(eval_linear_falloff(far, near, far).abs() < 1e-6);
    assert!(eval_linear_falloff(9000.0, near, far).abs() < 1e-6);
    assert!(eval_hyperbolic_falloff(far, near, far).abs() < 1e-6);
    assert!(eval_hyperbolic_falloff(9000.0, near, far).abs() < 1e-6);
}

#[test]
fn test_draw_env_constants_match_sh2pc_00479da0_and_slus_00128e70() {
    let er01 = sh2_core::lighting::lookup_draw_env("ER", 1).expect("ER room 1 DrawEnvData");
    let mut u = SpotlightUniforms::default();
    u.set_draw_env_constants(
        er01,
        0.0,
        0.0,
        false,
        sh2_core::config::LightingProfile::Ps2Authentic,
    );

    // `FUN_00479da0` (`0x00479da0`) + `FUN_0047a090` (`0x0047a090`):
    // - c19 = (0.5 * 4.0) * 0.125 = 0.25
    // - c20 = 22.4 * 0.0625 = 1.4
    // - c21 = 0.045 * 0.0625 = 0.0028125
    // - c22 = 4.0 * 0.25 = 1.0
    assert!((u.map_ambient_c19[0] - 0.25).abs() < 1e-5);
    assert_eq!(u.map_ambient_c19[3], 1.0);
    assert!((u.map_base_color_c20[0] - 1.4).abs() < 1e-5);
    assert!((u.map_base_ambient_c21[0] - 0.002_812_5).abs() < 1e-6);
    assert!((u.map_vertex_ambient_c22[0] - 1.0).abs() < 1e-5);

    // `SLUS_202.28` `Model3UpdateGlobalAmbient` (`0x00128e70`) + `Set_DrawEnvData` (`0x00251060`):
    // `er01` (`stage_id == 6 >= 5`) uses `DAT_002ad9e0 = 1.05`: `0.5 * 2.0 * 1.05 = 1.05`.
    assert!((u.char_global_ambient[0] - 1.05).abs() < 1e-5);
    assert_eq!(u.char_global_ambient[3], 1.0);

    // Dark room (`AP` room 18, `ambient = 0.15`, `base_ambient = 0.045`, `vertex_ambient = 4.0`)
    // with `dark_trim = 0.5` and `gun_light = 0.0` (`SH2-168`):
    let ap18 = sh2_core::lighting::lookup_draw_env("AP", 18).expect("AP room 18 DrawEnvData");
    // Retail PC (`EnhancedEdition`): includes `sh2pc.exe` `FUN_0050dd00` `+ 0.3 * min(dark_trim, 1.0)`.
    u.set_draw_env_constants(
        ap18,
        0.0,
        0.5,
        true,
        sh2_core::config::LightingProfile::EnhancedEdition,
    );
    let expected_c19 = (0.15 * 4.0 + 2.0 * 0.5 * 0.15) * 0.125;
    let expected_c21 = (0.045 + 2.0 * 0.5 * 0.045) * 0.0625;
    let expected_char_amb = 0.15 * 2.0 * 1.05 + 0.3 * 0.5;
    assert!((u.map_ambient_c19[0] - expected_c19).abs() < 1e-6);
    assert!((u.map_base_ambient_c21[0] - expected_c21).abs() < 1e-6);
    assert!((u.map_vertex_ambient_c22[0] - 1.0).abs() < 1e-6);
    assert!((u.char_global_ambient[0] - expected_char_amb).abs() < 1e-5);

    // PS2 formula (`Ps2Authentic` & `NativeEnhanced`): omits retail PC `dark_trim` add per
    // `SLUS_202.28` `Model3UpdateGlobalAmbient` (`0x00128e70`).
    for profile in [
        sh2_core::config::LightingProfile::Ps2Authentic,
        sh2_core::config::LightingProfile::NativeEnhanced,
    ] {
        u.set_draw_env_constants(ap18, 0.0, 0.5, true, profile);
        assert!((u.char_global_ambient[0] - 0.15 * 2.0 * 1.05).abs() < 1e-5);
    }
}

#[test]
fn test_primary_spot_prescaled_2x_preserved_across_set_draw_env_constants() {
    let ap18 = sh2_core::lighting::lookup_draw_env("AP", 18).expect("AP 18");
    let mut u = SpotlightUniforms::default();
    assert_eq!(u.map_vertex_ambient_c22[3], 0.0);
    u.set_primary_spot_prescaled_2x(true);
    u.set_draw_env_constants(
        ap18,
        0.0,
        0.0,
        true,
        sh2_core::config::LightingProfile::Ps2Authentic,
    );
    assert_eq!(u.map_vertex_ambient_c22[3], 1.0);
    u.set_primary_spot_prescaled_2x(false);
    assert_eq!(u.map_vertex_ambient_c22[3], 0.0);
}
