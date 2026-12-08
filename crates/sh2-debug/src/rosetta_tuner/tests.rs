//! Unit tests for E3 2001 (`SLPM_123.45`) Rosetta Stone live parameter tuners.

use super::*;

#[test]
fn test_rosetta_default_is_inactive_and_non_destructive() {
    let mut state = RosettaTunerState::default();
    assert!(!state.active);
    assert!(!state.is_effective(false));
    assert!(!state.is_effective(true));
    assert_eq!(state.fog.density_scale_override(), None);
    assert_eq!(state.ambifog.fog_color_norm(), None);
    assert_eq!(state.spot_light.outer_cos(), None);
    assert_eq!(state.gamma.effective_exposure_scale(), None);
    assert!((state.noise.effective_grain_intensity(0.35) - 0.35).abs() < 1e-6);

    // Even when `active == true`, disabling Dev Mode (`dev_mode_enabled == false`) makes
    // Rosetta overrides a strict no-op to protect the Vanilla PS2 baseline.
    state.active = true;
    assert!(!state.is_effective(false));
    assert!(state.is_effective(true));
}

#[test]
fn test_dbg_fogparm_ctl_exact_bounds_and_steps() {
    let mut fog = RosettaFogTuner::default();
    fog.step_near(-10_000, 100.0, 5000.0);
    assert!((fog.fog_near_mm.unwrap() - ROSETTA_FOG_NEAR_MIN_MM).abs() < 1e-4);

    fog.step_far(10_000, 100.0, 5000.0);
    assert!((fog.fog_far_mm.unwrap() - ROSETTA_FOG_FAR_MAX_MM).abs() < 1e-4);

    // Near cannot cross `far - 5.0`
    fog.fog_far_mm = Some(500.0);
    fog.step_near(200, 100.0, 500.0);
    assert!((fog.fog_near_mm.unwrap() - 495.0).abs() < 1e-4);

    // Clamp bounds `0.3..=255.0` step `0.1`
    fog.step_min_clamp(10);
    assert!((fog.fog_min_clamp.unwrap() - 1.3).abs() < 1e-4);
    fog.step_max_clamp(-10);
    assert!((fog.fog_max_clamp.unwrap() - 254.0).abs() < 1e-4);
    assert!(fog.density_scale_override().is_some());
}

#[test]
fn test_dbg_ambifog_ctl_exact_bounds_and_steps() {
    let mut ambi = RosettaAmbiFogTuner::default();
    ambi.step_ambient_scale(2, 1.0);
    assert!((ambi.ambient_scale.unwrap() - 1.05).abs() < 1e-6);
    ambi.step_ambient_scale(500, 1.0);
    assert!((ambi.ambient_scale.unwrap() - ROSETTA_AMBIENT_SCALE_MAX).abs() < 1e-6);
    ambi.step_ambient_scale(-500, 1.0);
    assert!((ambi.ambient_scale.unwrap() - ROSETTA_AMBIENT_SCALE_MIN).abs() < 1e-6);

    ambi.step_clear_alpha(-10);
    assert!((ambi.clear_alpha_param - ROSETTA_CLEAR_ALPHA_MIN).abs() < 1e-6);
    ambi.step_clear_alpha(1000);
    assert!((ambi.clear_alpha_param - ROSETTA_CLEAR_ALPHA_MAX).abs() < 1e-6);

    ambi.fog_color_rgb = Some([255, 128, 0]);
    let norm = ambi.fog_color_norm().unwrap();
    assert!((norm[0] - 1.0).abs() < 1e-6);
    assert!((norm[1] - (128.0 / 255.0)).abs() < 1e-6);
    assert!((norm[2] - 0.0).abs() < 1e-6);
}

#[test]
fn test_dbg_spot_light_ctl_cone_cos_and_range_bounds() {
    let mut spot = RosettaSpotLightTuner::default();
    spot.step_outer_cone(1, 0.5);
    let expected = 0.5 + ROSETTA_SPOT_CONE_STEP_RAD;
    assert!((spot.outer_cone_rad.unwrap() - expected).abs() < 1e-6);
    assert!((spot.outer_cos().unwrap() - expected.cos()).abs() < 1e-6);

    spot.step_outer_cone(1000, 0.5);
    assert!((spot.outer_cone_rad.unwrap() - ROSETTA_SPOT_CONE_MAX_RAD).abs() < 1e-6);
    spot.step_outer_cone(-1000, 0.5);
    assert!((spot.outer_cone_rad.unwrap() - ROSETTA_SPOT_CONE_MIN_RAD).abs() < 1e-6);

    spot.step_range(10_000, 2000.0);
    assert!((spot.range_mm.unwrap() - ROSETTA_SPOT_RANGE_MAX_MM).abs() < 1e-4);
    spot.step_range(-10_000, 2000.0);
    assert!((spot.range_mm.unwrap() - ROSETTA_SPOT_RANGE_MIN_MM).abs() < 1e-4);

    spot.step_color_uniform(2, [1.0, 1.0, 1.0]);
    assert!((spot.color_rgb.unwrap()[0] - 1.2).abs() < 1e-6);
}

#[test]
fn test_dbg_gamma_ctl_and_dbg_noise_set() {
    let mut gamma = RosettaGammaTuner::default();
    assert_eq!(gamma.mode, 0);
    assert_eq!(gamma.effective_exposure_scale(), None);
    gamma.toggle_mode();
    assert_eq!(gamma.mode, ROSETTA_GAMMA_MODE_ACTIVE);
    assert!((gamma.effective_exposure_scale().unwrap() - 1.0).abs() < 1e-6);
    gamma.step_rgb_uniform(64);
    assert_eq!(gamma.rgb, [192, 192, 192]);
    assert!((gamma.effective_exposure_scale().unwrap() - 1.5).abs() < 1e-6);
    gamma.step_rgb_uniform(-500);
    assert_eq!(gamma.rgb, [1, 1, 1]);

    let mut noise = RosettaNoiseTuner {
        enabled: Some(false),
        ..Default::default()
    };
    assert_eq!(noise.effective_grain_intensity(0.5), 0.0);
    noise.enabled = Some(true);
    noise.intensity_u8 = Some(255);
    assert!((noise.effective_grain_intensity(0.1) - 1.0).abs() < 1e-6);
}
