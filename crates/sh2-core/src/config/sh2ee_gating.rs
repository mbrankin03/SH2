//! Detection-gated Silent Hill 2: Enhanced Edition (`sh2e/`) opt-in & `d3d8.ini` import (`SH2-256`).
//!
//! All SH2:EE enhancements — both external `sh2e/` asset packs and clean-room Rust
//! re-implementations of SH2:EE bugfixes — are strictly locked when the user does not have
//! an external `sh2e/` installation on disk. This ensures:
//! 1. Players without SH2:EE installed run strict 1:1 Vanilla PS2/PC parity by default.
//! 2. Players who want SH2:EE enhancements are directed to download the official pack from
//!    <https://enhanced.townofsilenthill.com/SH2/>, crediting and driving traffic to the SH2:EE team.

use sh2_assets::Sh2eeD3d8IniPrefs;

use super::{
    AntiAliasingMode, AppConfig, AudioPackPreference, CombatInputMode, CutawayQuality,
    EnhancedPreset, FilmGrainStyle, FmvCutsceneSource, LightingProfile, LoadingScreenStyle,
    ShadowQualityMode, WaterQualityMode, WorldTextureQuality,
};
use crate::cutaway::CutawayAspectMode;

impl AppConfig {
    /// Loads `config.json` from `path` (or initializes defaults when absent) and enforces
    /// the external `sh2e/` installation gate (`SH2-256`).
    ///
    /// When `sh2ee_installed` is `false`, all SH2:EE-specific toggles and asset-pack
    /// selections are clamped to their strict 1:1 Vanilla PS2/PC equivalents.
    #[must_use]
    pub fn load_for_install(path: &str, sh2ee_installed: bool) -> Self {
        let mut cfg = Self::load_from_file(path);
        cfg.enforce_sh2ee_install_gate(sh2ee_installed);
        cfg
    }

    /// Returns `true` when an external `sh2e/` installation is present on disk AND the user
    /// has opted into SH2:EE enhancements (used to gate `sh2e/movie/credits.bik`, `sh2e/`
    /// overrides, and SH2:EE world fixes).
    #[must_use]
    pub fn sh2ee_effectively_enabled(&self, sh2ee_installed: bool) -> bool {
        if !sh2ee_installed {
            return false;
        }
        self.game.enable_sh2ee_world_fixes
            || self.game.enable_delayed_fade_in
            || self.game.enable_cutscene_unequip
            || self.video.texture_quality == WorldTextureQuality::Sh2eeHd
            || self.video.cutaway_quality == CutawayQuality::Sh2eeHd
            || self.video.shadow_quality == ShadowQualityMode::EnhancedEditionSoft
            || self.video.lighting_profile == LightingProfile::EnhancedEdition
            || self.video.water_quality == WaterQualityMode::EnhancedEdition
            || self.video.fmv_source == FmvCutsceneSource::Enhanced1080p60
            || self.video.cutscene_widescreen_mode
                == sh2_assets::formats::demo::CutsceneWidescreenMode::Sh2eeZoom16x9
            || self.video.enable_enhanced_title_screen
            || self.video.enable_enhanced_rain
            || matches!(
                self.video.film_grain_style,
                FilmGrainStyle::Sh2EeVirtualScaled | FilmGrainStyle::Sh2EeNative128px
            )
            || self.audio.audio_pack_source == AudioPackPreference::Sh2eeLossless
            || self.audio.enable_double_footstep_fix
            || self.controls.combat_input_mode == CombatInputMode::Sh2eeTapHold
            || self.game.loading_screen_style == LoadingScreenStyle::RetailFootstepsSh2eeHd
    }

    /// Strictly locks and resets all SH2:EE enhancements to their 1:1 Vanilla PS2/PC
    /// equivalents when `sh2ee_installed` is `false` (`SH2-256`).
    ///
    /// Returns `true` if any field was modified.
    pub fn enforce_sh2ee_install_gate(&mut self, sh2ee_installed: bool) -> bool {
        if sh2ee_installed {
            return false;
        }

        let before = self.clone();

        if self.video.texture_quality == WorldTextureQuality::Sh2eeHd {
            self.video.texture_quality = WorldTextureQuality::OriginalPs2;
        }
        if self.video.cutaway_quality == CutawayQuality::Sh2eeHd {
            self.video.cutaway_quality = CutawayQuality::OriginalPs2;
        }
        if self.video.shadow_quality == ShadowQualityMode::EnhancedEditionSoft {
            self.video.shadow_quality = ShadowQualityMode::ClassicPs2Stencil;
        }
        if self.video.lighting_profile == LightingProfile::EnhancedEdition {
            self.video.lighting_profile = LightingProfile::Ps2Authentic;
        }
        if self.video.water_quality == WaterQualityMode::EnhancedEdition {
            self.video.water_quality = WaterQualityMode::ClassicPs2;
        }
        if matches!(
            self.video.film_grain_style,
            FilmGrainStyle::Sh2EeVirtualScaled | FilmGrainStyle::Sh2EeNative128px
        ) {
            self.video.film_grain_style = FilmGrainStyle::Ps2Classic448p;
        }
        if matches!(
            self.video.fmv_source,
            FmvCutsceneSource::Enhanced1080p60 | FmvCutsceneSource::Auto
        ) {
            self.video.fmv_source = FmvCutsceneSource::VanillaPc;
        }
        if self.video.cutscene_widescreen_mode
            == sh2_assets::formats::demo::CutsceneWidescreenMode::Sh2eeZoom16x9
        {
            self.video.cutscene_widescreen_mode =
                sh2_assets::formats::demo::CutsceneWidescreenMode::Pillarbox4x3;
        }
        self.video.enable_enhanced_rain = false;
        self.video.enable_enhanced_title_screen = false;

        if matches!(
            self.audio.audio_pack_source,
            AudioPackPreference::Sh2eeLossless | AudioPackPreference::Auto
        ) {
            self.audio.audio_pack_source = AudioPackPreference::Ps2Original;
        }
        self.audio.enable_double_footstep_fix = false;
        if self.controls.combat_input_mode == CombatInputMode::Sh2eeTapHold {
            self.controls.combat_input_mode = CombatInputMode::Ps2Pressure;
        }

        self.game.enable_sh2ee_world_fixes = false;
        self.game.enable_delayed_fade_in = false;
        self.game.enable_cutscene_unequip = false;
        if self.game.loading_screen_style == LoadingScreenStyle::RetailFootstepsSh2eeHd {
            self.game.loading_screen_style = LoadingScreenStyle::RetailFootstepsOriginal;
        }

        *self != before
    }

    /// Applies an [`EnhancedPreset`] while honoring `sh2ee_installed`.
    ///
    /// When `sh2ee_installed` is `false`, requesting [`EnhancedPreset::Sh2ee`] is refused
    /// (falling back to [`EnhancedPreset::Ps2Authentic`]) and any SH2:EE-only toggles inside
    /// other presets are clamped off.
    pub fn apply_enhanced_preset_gated(&mut self, preset: EnhancedPreset, sh2ee_installed: bool) {
        let effective = if !sh2ee_installed && preset == EnhancedPreset::Sh2ee {
            EnhancedPreset::Ps2Authentic
        } else {
            preset
        };
        self.apply_enhanced_preset(effective);
        self.enforce_sh2ee_install_gate(sh2ee_installed);
    }

    /// Imports user preferences from an external SH2:EE `d3d8.ini` file (`SH2-256`).
    ///
    /// Strictly gated on `sh2ee_installed`: returns `false` without mutating `self` when
    /// `sh2e/` is not installed.
    pub fn apply_sh2ee_d3d8_ini(
        &mut self,
        prefs: &Sh2eeD3d8IniPrefs,
        sh2ee_installed: bool,
    ) -> bool {
        if !sh2ee_installed {
            return false;
        }

        if let Some(tex_hack) = prefs.enable_tex_addr_hack {
            if tex_hack {
                self.video.texture_quality = WorldTextureQuality::Sh2eeHd;
                self.video.cutaway_quality = CutawayQuality::Sh2eeHd;
                self.game.loading_screen_style = LoadingScreenStyle::RetailFootstepsSh2eeHd;
            } else {
                self.video.texture_quality = WorldTextureQuality::OriginalPs2;
                self.video.cutaway_quality = CutawayQuality::OriginalPs2;
                self.game.loading_screen_style = LoadingScreenStyle::RetailFootstepsOriginal;
            }
        }
        if let Some(sfx_hack) = prefs.enable_sfx_addr_hack {
            self.audio.audio_pack_source = if sfx_hack {
                AudioPackPreference::Sh2eeLossless
            } else {
                AudioPackPreference::Ps2Original
            };
        }
        if let Some(soft_shadows) = prefs.enable_soft_shadows {
            self.video.shadow_quality = if soft_shadows {
                ShadowQualityMode::EnhancedEditionSoft
            } else {
                ShadowQualityMode::ClassicPs2Stencil
            };
        }
        if let Some(specular_fix) = prefs.specular_fix {
            self.video.lighting_profile = if specular_fix {
                LightingProfile::EnhancedEdition
            } else {
                LightingProfile::Ps2Authentic
            };
        }
        if let Some(water) = prefs.water_enhanced_render {
            self.video.water_quality = if water {
                WaterQualityMode::EnhancedEdition
            } else {
                WaterQualityMode::ClassicPs2
            };
        }
        if let Some(ps2_noise) = prefs.ps2_style_noise_filter {
            self.video.film_grain_style = if ps2_noise {
                FilmGrainStyle::Sh2EeVirtualScaled
            } else {
                FilmGrainStyle::Sh2EeNative128px
            };
        }
        if let Some(smaa) = prefs.enable_smaa {
            self.video.anti_aliasing = if smaa {
                AntiAliasingMode::SmaaHigh
            } else {
                AntiAliasingMode::Off
            };
        }
        if let Some(fs_img) = prefs.fullscreen_images {
            self.video.cutaway_aspect_mode = match fs_img {
                0 | 1 => CutawayAspectMode::Fit4x3Pillarbox,
                2 | 3 => CutawayAspectMode::Fill16x9WidescreenCrop,
                _ => self.video.cutaway_aspect_mode,
            };
        }
        if let Some(fs_vid) = prefs.fullscreen_videos {
            self.video.fmv_source = match fs_vid {
                0 => FmvCutsceneSource::VanillaPc,
                1..=3 => FmvCutsceneSource::Enhanced1080p60,
                _ => self.video.fmv_source,
            };
        }
        if let Some(rain) = prefs.rain_particles {
            self.video.enable_enhanced_rain = rain;
        }
        if let Some(borders) = prefs.disable_cutscene_borders {
            self.video.cutscene_border_mode = match borders {
                0 => sh2_assets::formats::demo::CutsceneBorderMode::Enabled,
                1 => sh2_assets::formats::demo::CutsceneBorderMode::Disabled,
                2 | 3 => sh2_assets::formats::demo::CutsceneBorderMode::Auto,
                _ => self.video.cutscene_border_mode,
            };
        }
        if let Some(unused_audio) = prefs.play_unused_audio {
            self.audio.enable_restored_cut_audio = unused_audio;
        }
        if let Some(chainsaw) = prefs.chainsaw_sound_fix {
            self.audio.enable_chainsaw_sound_fix = chainsaw;
        }
        if let Some(disable_cross) = prefs.disable_red_cross {
            self.game.show_low_health_cross = !disable_cross;
        }
        if let Some(swap_atk) = prefs.swap_light_heavy_attack {
            self.controls.combat_input_mode = if swap_atk {
                CombatInputMode::Sh2eeTapHold
            } else {
                CombatInputMode::Ps2Pressure
            };
        }
        if let Some(world_fixes) = prefs.enable_world_fixes {
            self.game.enable_sh2ee_world_fixes = world_fixes;
            if prefs.delayed_fade_in.is_none() {
                self.game.enable_delayed_fade_in = world_fixes;
            }
            if prefs.cutscene_unequip.is_none() {
                self.game.enable_cutscene_unequip = world_fixes;
            }
        }
        if let Some(delayed) = prefs.delayed_fade_in {
            self.game.enable_delayed_fade_in = delayed;
        }
        if let Some(unequip) = prefs.cutscene_unequip {
            self.game.enable_cutscene_unequip = unequip;
        }
        if let Some(tex_hack) = prefs.enable_tex_addr_hack {
            self.video.enable_enhanced_title_screen = tex_hack;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sh2ee_gate_locks_all_sh2ee_toggles_when_not_installed() {
        let mut cfg = AppConfig::default();
        cfg.apply_enhanced_preset(EnhancedPreset::Sh2ee);
        assert!(cfg.sh2ee_effectively_enabled(true));

        let changed = cfg.enforce_sh2ee_install_gate(false);
        assert!(changed);
        assert!(!cfg.sh2ee_effectively_enabled(false));
        assert_eq!(cfg.video.texture_quality, WorldTextureQuality::OriginalPs2);
        assert_eq!(cfg.video.cutaway_quality, CutawayQuality::OriginalPs2);
        assert_eq!(
            cfg.video.shadow_quality,
            ShadowQualityMode::ClassicPs2Stencil
        );
        assert_eq!(cfg.video.lighting_profile, LightingProfile::Ps2Authentic);
        assert_eq!(cfg.video.water_quality, WaterQualityMode::ClassicPs2);
        assert_eq!(cfg.video.film_grain_style, FilmGrainStyle::Ps2Classic448p);
        assert_eq!(cfg.video.fmv_source, FmvCutsceneSource::VanillaPc);
        assert!(!cfg.video.enable_enhanced_rain);
        assert!(!cfg.video.enable_enhanced_title_screen);
        assert_eq!(
            cfg.audio.audio_pack_source,
            AudioPackPreference::Ps2Original
        );
        assert_eq!(cfg.controls.combat_input_mode, CombatInputMode::Ps2Pressure);
        assert!(!cfg.game.enable_sh2ee_world_fixes);
        assert!(!cfg.game.enable_delayed_fade_in);
        assert!(!cfg.game.enable_cutscene_unequip);
        assert_eq!(
            cfg.game.loading_screen_style,
            LoadingScreenStyle::RetailFootstepsOriginal
        );
    }

    #[test]
    fn preset_gated_refuses_sh2ee_without_install() {
        let mut cfg = AppConfig::default();
        cfg.apply_enhanced_preset_gated(EnhancedPreset::Sh2ee, false);
        assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Ps2Authentic);
        assert!(!cfg.sh2ee_effectively_enabled(false));
    }

    #[test]
    fn d3d8_ini_import_respects_install_gate_and_maps_keys() {
        let prefs = Sh2eeD3d8IniPrefs::parse_str(
            "EnableTexAddrHack = 1\nEnableSFXAddrHack = 1\nEnableSoftShadows = 1\n\
             SpecularFix = 1\nWaterEnhancedRender = 1\nPS2StyleNoiseFilter = 1\n\
             EnableSMAA = 0\nFullscreenImages = 1\nCatacombsMeatRoomFix = 1\n",
        );

        let mut blocked = AppConfig::default();
        blocked.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
        assert!(!blocked.apply_sh2ee_d3d8_ini(&prefs, false));
        assert!(!blocked.game.enable_sh2ee_world_fixes);

        let mut imported = AppConfig::default();
        imported.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
        assert!(imported.apply_sh2ee_d3d8_ini(&prefs, true));
        assert_eq!(imported.video.texture_quality, WorldTextureQuality::Sh2eeHd);
        assert_eq!(
            imported.audio.audio_pack_source,
            AudioPackPreference::Sh2eeLossless
        );
        assert_eq!(
            imported.video.shadow_quality,
            ShadowQualityMode::EnhancedEditionSoft
        );
        assert_eq!(
            imported.video.lighting_profile,
            LightingProfile::EnhancedEdition
        );
        assert_eq!(
            imported.video.water_quality,
            WaterQualityMode::EnhancedEdition
        );
        assert_eq!(
            imported.video.cutaway_aspect_mode,
            CutawayAspectMode::Fit4x3Pillarbox
        );
        assert!(imported.game.enable_sh2ee_world_fixes);
        assert!(imported.sh2ee_effectively_enabled(true));
    }

    #[test]
    fn d3d8_ini_audited_keys_map_accurately_without_side_effects() {
        let prefs = Sh2eeD3d8IniPrefs::parse_str(
            "FullscreenImages = 1\nFullscreenVideos = 0\nDelayedFadeIn = 0\n\
             CutsceneUnequip = 1\nRainParticles = 1\nDisableCutsceneBorders = 2\n\
             PlayUnusedAudio = 1\nChainsawSoundFix = 1\nDisableRedCross = 1\n\
             SwapLightHeavyAttack = 1\nCatacombsMeatRoomFix = 1\nUnknownFutureKey2027 = 1\n",
        );
        assert_eq!(prefs.unknown_keys, vec!["UnknownFutureKey2027".to_string()]);

        let mut cfg = AppConfig::default();
        cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
        assert!(cfg.apply_sh2ee_d3d8_ini(&prefs, true));
        assert_eq!(
            cfg.video.cutaway_aspect_mode,
            CutawayAspectMode::Fit4x3Pillarbox
        );
        assert_eq!(
            cfg.video.fmv_source,
            FmvCutsceneSource::VanillaPc,
            "FullscreenImages=1 must not force Enhanced1080p60 when FullscreenVideos=0"
        );
        assert!(!cfg.game.enable_delayed_fade_in);
        assert!(cfg.game.enable_cutscene_unequip);
        assert!(cfg.game.enable_sh2ee_world_fixes);
        assert!(cfg.video.enable_enhanced_rain);
        assert_eq!(
            cfg.video.cutscene_border_mode,
            sh2_assets::formats::demo::CutsceneBorderMode::Auto
        );
        assert!(cfg.audio.enable_restored_cut_audio);
        assert!(cfg.audio.enable_chainsaw_sound_fix);
        assert!(!cfg.game.show_low_health_cross);
        assert_eq!(
            cfg.controls.combat_input_mode,
            CombatInputMode::Sh2eeTapHold
        );
    }

    #[test]
    fn ps2_authentic_preset_isolates_world_fixes_and_sh2ee_toggles_even_when_installed() {
        let mut cfg = AppConfig::default();
        cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
        assert!(!cfg.game.enable_sh2ee_world_fixes);
        assert!(!cfg.game.enable_delayed_fade_in);
        assert!(!cfg.game.enable_cutscene_unequip);
        assert_eq!(cfg.video.lighting_profile, LightingProfile::Ps2Authentic);
        assert!(
            !cfg.sh2ee_effectively_enabled(true),
            "PS2 Authentic (1:1 Original) must never activate SH2:EE enhancements even when sh2e/ is installed"
        );
    }
}
