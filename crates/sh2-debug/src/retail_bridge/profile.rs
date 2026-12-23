//! 3-way visual mode & `VanillaParity` isolation contract for live retail mirroring (`SH2-401`).

use sh2_core::config::{AppConfig, EnhancedPreset};

/// Visual rendering & feature profile active during `sh2-app --mirror-retail`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MirrorVisualMode {
    /// Strict 1:1 Vanilla PS2/PC parity profile (all `native-upgrade` features disabled via
    /// [`EnhancedPreset::Ps2Authentic`]). Default mode for valid 1:1 parity checks.
    #[default]
    VanillaPs2,
    /// SH2:EE-matched profile ([`EnhancedPreset::Sh2ee`]) for comparing against `sh2pc.exe` + SH2:EE.
    Sh2eeMatched,
    /// User's saved `AppConfig` (with modern `native-upgrade` features active) — **visual sanity
    /// preview only**, explicitly badged as NOT a 1:1 parity check.
    ModernPreview,
}

impl MirrorVisualMode {
    /// Cycle to the next visual mode (`VanillaPs2` → `Sh2eeMatched` → `ModernPreview` → `VanillaPs2`).
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::VanillaPs2 => Self::Sh2eeMatched,
            Self::Sh2eeMatched => Self::ModernPreview,
            Self::ModernPreview => Self::VanillaPs2,
        }
    }

    /// Returns `true` when this profile is valid for strict 1:1 parity comparison.
    #[must_use]
    pub const fn is_parity_valid(self) -> bool {
        !matches!(self, Self::ModernPreview)
    }

    /// Concise HUD status badge clearly distinguishing parity-valid profiles from modern previews.
    #[must_use]
    pub const fn hud_badge(self) -> &'static str {
        match self {
            Self::VanillaPs2 => "VANILLA PS2 PARITY (1:1)",
            Self::Sh2eeMatched => "SH2:EE-MATCHED PARITY",
            Self::ModernPreview => {
                "VISUAL PREVIEW ONLY — MODERN FEATURES ACTIVE (NOT A 1:1 PARITY CHECK)"
            }
        }
    }
}

/// Camera source selector during live retail mirroring (for A/B comparing `vc_calc` vs retail).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MirrorCameraSource {
    /// Override `sh2-app`'s camera with retail `sh2pc.exe`'s exact `vcWork` eye/target/FOV.
    #[default]
    RetailMirrored,
    /// Keep `sh2-app`'s local `vc_calc` rail camera active while mirroring James's pose.
    LocalVcCalc,
}

impl MirrorCameraSource {
    /// Toggle between mirrored retail camera and local `vc_calc` camera.
    #[must_use]
    pub const fn toggle(self) -> Self {
        match self {
            Self::RetailMirrored => Self::LocalVcCalc,
            Self::LocalVcCalc => Self::RetailMirrored,
        }
    }

    /// Concise HUD label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::RetailMirrored => "CAM: RETAIL vcWork",
            Self::LocalVcCalc => "CAM: LOCAL vc_calc",
        }
    }
}

/// Construct the effective [`AppConfig`] for `mode` without mutating the user's saved config.
///
/// - [`MirrorVisualMode::VanillaPs2`] atomically applies [`EnhancedPreset::Ps2Authentic`].
/// - [`MirrorVisualMode::Sh2eeMatched`] atomically applies [`EnhancedPreset::Sh2ee`].
/// - [`MirrorVisualMode::ModernPreview`] returns `user_saved_config` unchanged.
#[must_use]
pub fn build_config_for_mirror_mode(
    mode: MirrorVisualMode,
    user_saved_config: &AppConfig,
) -> AppConfig {
    let mut cfg = user_saved_config.clone();
    match mode {
        MirrorVisualMode::VanillaPs2 => {
            cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
        }
        MirrorVisualMode::Sh2eeMatched => {
            cfg.apply_enhanced_preset(EnhancedPreset::Sh2ee);
        }
        MirrorVisualMode::ModernPreview => {}
    }
    cfg
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_core::config::{FogQuality, GameplayCameraMode, SpatialAudioMode, WorldTextureQuality};

    #[test]
    fn vanilla_ps2_mirror_profile_disables_all_modern_upgrades() {
        let mut user_cfg = AppConfig::default();
        user_cfg.apply_enhanced_preset(EnhancedPreset::NativeEnhanced);
        user_cfg.game.enable_foot_ik = true;
        user_cfg.audio.enable_acoustic_occlusion = true;

        let parity_cfg = build_config_for_mirror_mode(MirrorVisualMode::VanillaPs2, &user_cfg);
        assert_eq!(
            parity_cfg.video.texture_quality,
            WorldTextureQuality::OriginalPs2
        );
        assert_eq!(parity_cfg.video.fog_quality, FogQuality::ClassicPs2);
        assert!(!parity_cfg.video.volumetric_light);
        assert!(!parity_cfg.audio.enable_acoustic_occlusion);
        assert_eq!(
            parity_cfg.audio.spatial_audio_mode,
            SpatialAudioMode::ClassicPs2Stereo
        );
        assert_eq!(
            parity_cfg.controls.default_camera_mode,
            GameplayCameraMode::ClassicPs2Rail
        );
        assert!(!parity_cfg.game.enable_foot_ik);
        assert!(MirrorVisualMode::VanillaPs2.is_parity_valid());
    }

    #[test]
    fn modern_preview_restores_user_config_and_marks_non_parity() {
        let mut user_cfg = AppConfig::default();
        user_cfg.apply_enhanced_preset(EnhancedPreset::NativeEnhanced);
        let preview_cfg = build_config_for_mirror_mode(MirrorVisualMode::ModernPreview, &user_cfg);
        assert_eq!(preview_cfg, user_cfg);
        assert!(!MirrorVisualMode::ModernPreview.is_parity_valid());
        assert!(MirrorVisualMode::ModernPreview
            .hud_badge()
            .contains("NOT A 1:1 PARITY CHECK"));
    }
}
