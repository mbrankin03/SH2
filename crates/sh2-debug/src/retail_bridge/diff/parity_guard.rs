//! Strict `VanillaParity` fail-fast validator for headless Golden Trace diffing (`SH2-403`).
//!
//! Ensures `--diff-trace` never produces false-positive CI or regression failures by refusing
//! to execute when any `native-upgrade` or SH2:EE enhancement is enabled on [`AppConfig`].

use sh2_core::config::{
    AppConfig, EnhancedPreset, FogQuality, GameplayCameraMode, LightingProfile, ShadowQualityMode,
    SpatialAudioMode, WorldTextureQuality,
};

use super::TraceDiffError;

/// Construct a clean, strict 1:1 Vanilla PS2 [`AppConfig`] baseline for headless trace diffing.
///
/// Applies [`EnhancedPreset::Ps2Authentic`] onto [`AppConfig::default`] so every `native-upgrade`
/// and SH2:EE enhancement is disabled.
#[must_use]
pub fn strict_vanilla_parity_config() -> AppConfig {
    let mut cfg = AppConfig::default();
    cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    cfg
}

/// Validate that `cfg` strictly satisfies the `VanillaParity` contract (`docs/10_RETAIL_PARITY_BRIDGE_AND_DEBUG_SPEC.md` §3.2).
///
/// Fails fast with [`TraceDiffError::VanillaParityViolation`] listing every enabled
/// `native-upgrade` or SH2:EE override so parity regressions are never masked or polluted.
pub fn validate_vanilla_parity_config(cfg: &AppConfig) -> Result<(), TraceDiffError> {
    let mut violations = Vec::new();

    if cfg.video.texture_quality != WorldTextureQuality::OriginalPs2 {
        violations.push(format!(
            "video.texture_quality = {:?} (must be OriginalPs2)",
            cfg.video.texture_quality
        ));
    }
    if cfg.video.fog_quality != FogQuality::ClassicPs2 {
        violations.push(format!(
            "video.fog_quality = {:?} (must be ClassicPs2)",
            cfg.video.fog_quality
        ));
    }
    if cfg.video.volumetric_light {
        violations.push("video.volumetric_light = true (must be false)".to_string());
    }
    if cfg.video.shadow_quality != ShadowQualityMode::ClassicPs2Stencil {
        violations.push(format!(
            "video.shadow_quality = {:?} (must be ClassicPs2Stencil)",
            cfg.video.shadow_quality
        ));
    }
    if cfg.video.lighting_profile != LightingProfile::Ps2Authentic {
        violations.push(format!(
            "video.lighting_profile = {:?} (must be Ps2Authentic)",
            cfg.video.lighting_profile
        ));
    }
    if cfg.video.contact_gtao {
        violations.push("video.contact_gtao = true (must be false)".to_string());
    }
    if cfg.video.clustered_lighting {
        violations.push("video.clustered_lighting = true (must be false)".to_string());
    }
    if cfg.video.aces_tonemapping {
        violations.push("video.aces_tonemapping = true (must be false)".to_string());
    }
    if cfg.video.enable_enhanced_rain {
        violations.push("video.enable_enhanced_rain = true (must be false)".to_string());
    }
    if cfg.audio.spatial_audio_mode != SpatialAudioMode::ClassicPs2Stereo {
        violations.push(format!(
            "audio.spatial_audio_mode = {:?} (must be ClassicPs2Stereo)",
            cfg.audio.spatial_audio_mode
        ));
    }
    if cfg.audio.enable_acoustic_occlusion {
        violations.push("audio.enable_acoustic_occlusion = true (must be false)".to_string());
    }
    if cfg.audio.enable_double_footstep_fix {
        violations.push("audio.enable_double_footstep_fix = true (must be false)".to_string());
    }
    if cfg.controls.default_camera_mode != GameplayCameraMode::ClassicPs2Rail {
        violations.push(format!(
            "controls.default_camera_mode = {:?} (must be ClassicPs2Rail)",
            cfg.controls.default_camera_mode
        ));
    }
    if cfg.game.enable_foot_ik {
        violations.push("game.enable_foot_ik = true (must be false)".to_string());
    }

    if violations.is_empty() {
        Ok(())
    } else {
        Err(TraceDiffError::VanillaParityViolation(violations))
    }
}
