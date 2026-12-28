use super::*;

#[test]
fn test_spotlight_uniforms_layout() {
    assert_eq!(std::mem::size_of::<SpotlightUniforms>(), 512);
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

#[test]
fn sh2_436_ru49_and_ru25_draw_env_constants_match_live_retail() {
    // Live retail `sh2pc.exe` capture for `ru49` (`0x000d0031`, `env.ambient = 0.15`,
    // `s_flash_level = 8.0` via `FUN_0050ab80` `0x0050b0b4`):
    // - `c19 = 3.0 * 0.125 = 0.375`
    // - `c21 = 0.765 * 0.0625 = 0.0478125`
    // - `char_global_ambient`: `0.615` in `EnhancedEdition` (`0.15 * 2.0 * 1.05 + 0.3 * min(8.0, 1.0)`),
    //   `0.315` in `Ps2Authentic` & `NativeEnhanced` (`SLUS_202.28` `0x00128e70`).
    let ru49 = sh2_core::lighting::lookup_draw_env("RU", 49).expect("RU room 49 DrawEnvData");
    let mut u = SpotlightUniforms::default();
    u.set_draw_env_constants(
        ru49,
        0.0,
        8.0,
        true,
        sh2_core::config::LightingProfile::EnhancedEdition,
    );
    assert!((u.map_ambient_c19[0] - 0.375).abs() < 1e-6);
    assert!((u.map_base_ambient_c21[0] - 0.047_812_5).abs() < 1e-6);
    assert!((u.char_global_ambient[0] - 0.615).abs() < 1e-5);

    for profile in [
        sh2_core::config::LightingProfile::Ps2Authentic,
        sh2_core::config::LightingProfile::NativeEnhanced,
    ] {
        u.set_draw_env_constants(ru49, 0.0, 8.0, true, profile);
        assert!((u.char_global_ambient[0] - 0.315).abs() < 1e-5);
    }

    // Live retail `sh2pc.exe` capture for `ru25` (`0x000d0019`, `env.ambient = 0.25`):
    // - Gameplay FL-OFF (`dark_trim = 0.75`): `c19 = 0.171875`, `char_global_ambient = 0.750`
    //   in `EnhancedEdition` vs `0.525` in `Ps2Authentic` & `NativeEnhanced`.
    // - Cutscene `red_taiketsu` (`dark_trim = 1.0`): `c19 = 0.1875`, `c21 = 0.0084375`,
    //   `char_global_ambient = 0.825` in `EnhancedEdition` vs `0.525` in `Ps2Authentic` & `NativeEnhanced`.
    let ru25 = sh2_core::lighting::lookup_draw_env("RU", 25).expect("RU room 25 DrawEnvData");
    u.set_draw_env_constants(
        ru25,
        0.0,
        0.75,
        true,
        sh2_core::config::LightingProfile::EnhancedEdition,
    );
    assert!((u.map_ambient_c19[0] - 0.171_875).abs() < 1e-6);
    assert!((u.char_global_ambient[0] - 0.750).abs() < 1e-5);

    u.set_draw_env_constants(
        ru25,
        0.0,
        1.0,
        true,
        sh2_core::config::LightingProfile::EnhancedEdition,
    );
    assert!((u.map_ambient_c19[0] - 0.1875).abs() < 1e-6);
    assert!((u.map_base_ambient_c21[0] - 0.008_437_5).abs() < 1e-6);
    assert!((u.char_global_ambient[0] - 0.825).abs() < 1e-5);

    for profile in [
        sh2_core::config::LightingProfile::Ps2Authentic,
        sh2_core::config::LightingProfile::NativeEnhanced,
    ] {
        u.set_draw_env_constants(ru25, 0.0, 0.75, true, profile);
        assert!((u.char_global_ambient[0] - 0.525).abs() < 1e-5);
    }
}

#[test]
fn sh2_441_c21_dark_trim_and_spot_cone_cos_by_profile() {
    let ap18 = sh2_core::lighting::lookup_draw_env("AP", 18).expect("AP 18");
    let expected_ps2_spot_c21 =
        (ap18.base_ambient[0] * (1.0 + 0.5 * 1.0)) * PS2_MAP_BASE_AMBIENT_C21_SCALE;
    let expected_para3_or_pc_c21 =
        (ap18.base_ambient[0] * (1.0 + 2.0 * 1.0)) * PS2_MAP_BASE_AMBIENT_C21_SCALE;

    // 1. 1-spot + 2-parallel mode (`sh2gfw_setsp1para2LGT_blk` `0x0017ddd0:648`):
    //    `0.5 * dark_trim` in `Ps2Authentic` & `NativeEnhanced`, `2.0 * dark_trim` in `EnhancedEdition`.
    let mut u_spot = SpotlightUniforms::default(); // position[3] = 1.0, non-zero color_outer
    for profile in [
        sh2_core::config::LightingProfile::Ps2Authentic,
        sh2_core::config::LightingProfile::NativeEnhanced,
    ] {
        u_spot.set_draw_env_constants(ap18, 0.0, 1.0, true, profile);
        assert!((u_spot.map_base_ambient_c21[0] - expected_ps2_spot_c21).abs() < 1e-7);
    }
    u_spot.set_draw_env_constants(
        ap18,
        0.0,
        1.0,
        true,
        sh2_core::config::LightingProfile::EnhancedEdition,
    );
    assert!((u_spot.map_base_ambient_c21[0] - expected_para3_or_pc_c21).abs() < 1e-7);

    // 2. 3-parallel FL-OFF mode (`sh2gfw_LightSet_ForBG` `0x0017daf0:505-521` ->
    //    `sh2gfw_setparal3LGT_blk` `0x0017d7f0:471`): `2.0 * dark_trim` across ALL profiles.
    let mut u_para3 = SpotlightUniforms {
        position: [0.0, 0.0, 0.0, 0.0],
        color_outer: [0.0, 0.0, 0.0, std::f32::consts::FRAC_1_SQRT_2],
        ..Default::default()
    };
    for profile in [
        sh2_core::config::LightingProfile::Ps2Authentic,
        sh2_core::config::LightingProfile::NativeEnhanced,
        sh2_core::config::LightingProfile::EnhancedEdition,
    ] {
        u_para3.set_draw_env_constants(ap18, 0.0, 1.0, true, profile);
        assert!((u_para3.map_base_ambient_c21[0] - expected_para3_or_pc_c21).abs() < 1e-7);
    }

    // Unified spotlight cone-angle math by profile (`SH2-441`)
    let fl_cos = std::f32::consts::FRAC_1_SQRT_2;
    let (in_ps2_fl, out_ps2_fl) =
        spot_cone_cos_for_profile(fl_cos, sh2_core::config::LightingProfile::Ps2Authentic);
    assert!((in_ps2_fl - 1.0).abs() < 1e-6);
    assert!((out_ps2_fl - fl_cos).abs() < 1e-6);

    let (in_ps2_bg, out_ps2_bg) =
        spot_cone_cos_for_profile(0.642, sh2_core::config::LightingProfile::Ps2Authentic);
    assert!((in_ps2_bg - 1.0).abs() < 1e-6);
    assert!((out_ps2_bg - 0.642).abs() < 1e-6);

    for profile in [
        sh2_core::config::LightingProfile::EnhancedEdition,
        sh2_core::config::LightingProfile::NativeEnhanced,
    ] {
        assert_eq!(
            spot_cone_cos_for_profile(fl_cos, profile),
            retail_pc_spot_cone_cos(fl_cos)
        );
        assert_eq!(
            spot_cone_cos_for_profile(0.642, profile),
            retail_pc_spot_cone_cos(0.642)
        );
    }
}
