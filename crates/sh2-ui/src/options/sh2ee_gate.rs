//! SH2:EE external-install gating, skip-cycling, `d3d8.ini` preference import, and
//! in-game Credits & Attribution subscreen routing for [`OptionsMenu`] (`SH2-256`).

use sh2_assets::{Sh2eeD3d8IniPrefs, Sh2eeInstallStatus};
use sh2_core::config::{
    AudioPackPreference, CombatInputMode, CutawayQuality, EnhancedPreset, FilmGrainStyle,
    FmvCutsceneSource, LightingProfile, LoadingScreenStyle, ShadowQualityMode, WaterQualityMode,
    WorldTextureQuality,
};

use super::{OptionsMenu, OptionsSoundCue, OptionsSubScreen};

/// Steps a cyclic enum in `forward` direction, skipping any SH2:EE-only variant when
/// `sh2ee_installed` is `false` so multi-tier controls never trap the player on Vanilla.
pub(crate) fn step_enum_skipping_sh2ee<T: Copy + PartialEq>(
    current: T,
    forward: bool,
    sh2ee_installed: bool,
    next_fn: fn(T) -> T,
    prev_fn: fn(T) -> T,
    is_sh2ee_only: fn(T) -> bool,
) -> T {
    let step = if forward { next_fn } else { prev_fn };
    let mut candidate = step(current);
    if !sh2ee_installed {
        for _ in 0..8 {
            if !is_sh2ee_only(candidate) || candidate == current {
                break;
            }
            candidate = step(candidate);
        }
    }
    candidate
}

impl OptionsMenu {
    /// Updates the detected external SH2:EE (`sh2e/`) installation status and optional parsed
    /// `d3d8.ini` preferences (`SH2-256`).
    ///
    /// When `status.is_installed()` is `false`, immediately clamps both `original_config` and
    /// `draft_config` to strict 1:1 Vanilla PS2/PC values so SH2:EE fixes cannot be enabled
    /// without installing the official SH2:EE pack.
    pub fn set_sh2ee_install_status(
        &mut self,
        status: &Sh2eeInstallStatus,
        d3d8_prefs: Option<Sh2eeD3d8IniPrefs>,
    ) {
        self.sh2ee_installed = status.is_installed();
        self.sh2ee_credits_bik_present = status.is_installed() && status.has_credits_bik;
        self.sh2ee_footmark_present = status.is_installed() && status.has_footmark_hd;
        self.sh2ee_d3d8_ini_prefs = if self.sh2ee_installed {
            d3d8_prefs
        } else {
            None
        };
        self.sh2ee_pack_summary = if self.sh2ee_installed {
            Some(status.pack_summary())
        } else {
            None
        };
        if !self.sh2ee_installed {
            self.original_config.enforce_sh2ee_install_gate(false);
        }
        if !self.sh2ee_footmark_present
            && self.original_config.game.loading_screen_style
                == LoadingScreenStyle::RetailFootstepsSh2eeHd
        {
            self.original_config.game.loading_screen_style =
                LoadingScreenStyle::RetailFootstepsOriginal;
        }
        self.enforce_draft_sh2ee_gates();
        self.is_dirty = self.draft_config != self.original_config;
    }

    /// Preserves SH2:EE installation/asset flags and optional `d3d8.ini` preferences from an
    /// existing [`OptionsMenu`] when rebuilding a menu (`reopen_options_menu` / baseline checks),
    /// and re-applies draft gates so partial or Vanilla installs never unlock `SH2:EE` rows
    /// (`SH2-256`, `SH2-76`).
    pub fn inherit_sh2ee_state_from(&mut self, source: &Self) {
        self.sh2ee_installed = source.sh2ee_installed;
        self.sh2ee_credits_bik_present = source.sh2ee_credits_bik_present;
        self.sh2ee_footmark_present = source.sh2ee_footmark_present;
        self.sh2ee_d3d8_ini_prefs = source.sh2ee_d3d8_ini_prefs.clone();
        self.sh2ee_pack_summary = source.sh2ee_pack_summary.clone();
        self.enforce_draft_sh2ee_gates();
    }

    /// Clamps SH2:EE-only fields inside `draft_config` whenever `sh2e/` or
    /// `sh2e/effect/footmark.tbn2` is absent on disk (`SH2-256`, `SH2-76`).
    pub(crate) fn enforce_draft_sh2ee_gates(&mut self) {
        if !self.sh2ee_installed {
            self.draft_config.enforce_sh2ee_install_gate(false);
        }
        if !(self.sh2ee_installed && self.sh2ee_footmark_present)
            && self.draft_config.game.loading_screen_style
                == LoadingScreenStyle::RetailFootstepsSh2eeHd
        {
            self.draft_config.game.loading_screen_style =
                LoadingScreenStyle::RetailFootstepsOriginal;
        }
    }

    /// Returns the row index of `"Credits & Attribution"` in `OptionsTab::Enhanced`.
    #[must_use]
    pub(crate) fn enhanced_credits_row_index(&self) -> usize {
        if self.audio_pack_status.both_detected() {
            22
        } else {
            21
        }
    }

    /// Returns the index of the optional SH2:EE status / `d3d8.ini` import row in
    /// `OptionsTab::Enhanced`, if currently visible.
    #[must_use]
    pub(crate) fn enhanced_sh2ee_action_row_index(&self) -> Option<usize> {
        if !self.sh2ee_installed || self.sh2ee_d3d8_ini_prefs.is_some() {
            Some(self.enhanced_credits_row_index() + 1)
        } else {
            None
        }
    }

    /// Cycles [`EnhancedPreset`] while skipping [`EnhancedPreset::Sh2ee`] when `sh2e/` is
    /// not installed on disk.
    pub(crate) fn cycle_enhanced_preset_gated(&mut self, forward: bool) {
        let current = self.draft_config.detect_enhanced_preset();
        let next = step_enum_skipping_sh2ee(
            current,
            forward,
            self.sh2ee_installed,
            EnhancedPreset::next_selectable,
            EnhancedPreset::prev_selectable,
            |p| p == EnhancedPreset::Sh2ee,
        );
        self.draft_config
            .apply_enhanced_preset_gated(next, self.sh2ee_installed);
    }

    /// Cycles [`WorldTextureQuality`] skipping [`WorldTextureQuality::Sh2eeHd`] when absent.
    pub(crate) fn cycle_texture_quality_gated(&mut self, forward: bool) {
        let v = &mut self.draft_config.video;
        v.texture_quality = step_enum_skipping_sh2ee(
            v.texture_quality,
            forward,
            self.sh2ee_installed,
            |q| q.next(),
            |q| q.prev(),
            |q| q == WorldTextureQuality::Sh2eeHd,
        );
    }

    /// Cycles [`CutawayQuality`] skipping [`CutawayQuality::Sh2eeHd`] when absent.
    pub(crate) fn cycle_cutaway_quality_gated(&mut self, forward: bool) {
        let v = &mut self.draft_config.video;
        v.cutaway_quality = step_enum_skipping_sh2ee(
            v.cutaway_quality,
            forward,
            self.sh2ee_installed,
            CutawayQuality::next,
            CutawayQuality::prev,
            |q| q == CutawayQuality::Sh2eeHd,
        );
    }

    /// Cycles [`ShadowQualityMode`] skipping [`ShadowQualityMode::EnhancedEditionSoft`] when absent.
    pub(crate) fn cycle_shadow_quality_gated(&mut self, forward: bool) {
        let v = &mut self.draft_config.video;
        v.shadow_quality = step_enum_skipping_sh2ee(
            v.shadow_quality,
            forward,
            self.sh2ee_installed,
            ShadowQualityMode::next,
            ShadowQualityMode::prev,
            |q| q == ShadowQualityMode::EnhancedEditionSoft,
        );
    }

    /// Cycles [`LightingProfile`] skipping [`LightingProfile::EnhancedEdition`] when absent.
    pub(crate) fn cycle_lighting_profile_gated(&mut self, forward: bool) {
        let v = &mut self.draft_config.video;
        v.lighting_profile = step_enum_skipping_sh2ee(
            v.lighting_profile,
            forward,
            self.sh2ee_installed,
            LightingProfile::next,
            LightingProfile::prev,
            |p| p == LightingProfile::EnhancedEdition,
        );
    }

    /// Cycles [`WaterQualityMode`] skipping [`WaterQualityMode::EnhancedEdition`] when absent.
    pub(crate) fn cycle_water_quality_gated(&mut self, forward: bool) {
        let v = &mut self.draft_config.video;
        v.water_quality = step_enum_skipping_sh2ee(
            v.water_quality,
            forward,
            self.sh2ee_installed,
            WaterQualityMode::next,
            WaterQualityMode::prev,
            |q| q == WaterQualityMode::EnhancedEdition,
        );
    }

    /// Cycles [`FilmGrainStyle`] skipping SH2:EE grain variants when absent.
    pub(crate) fn cycle_film_grain_style_gated(&mut self, forward: bool) {
        let v = &mut self.draft_config.video;
        v.film_grain_style = step_enum_skipping_sh2ee(
            v.film_grain_style,
            forward,
            self.sh2ee_installed,
            FilmGrainStyle::next,
            FilmGrainStyle::prev,
            |s| {
                matches!(
                    s,
                    FilmGrainStyle::Sh2EeVirtualScaled | FilmGrainStyle::Sh2EeNative128px
                )
            },
        );
    }

    /// Cycles [`FmvCutsceneSource`] skipping SH2:EE / Auto variants when absent.
    pub(crate) fn cycle_fmv_source_gated(&mut self, forward: bool) {
        let v = &mut self.draft_config.video;
        v.fmv_source = step_enum_skipping_sh2ee(
            v.fmv_source,
            forward,
            self.sh2ee_installed,
            FmvCutsceneSource::next,
            FmvCutsceneSource::prev,
            |s| {
                matches!(
                    s,
                    FmvCutsceneSource::Enhanced1080p60 | FmvCutsceneSource::Auto
                )
            },
        );
    }

    /// Cycles [`AudioPackPreference`] skipping SH2:EE / Auto variants when absent.
    pub(crate) fn cycle_audio_pack_gated(&mut self, forward: bool) {
        let a = &mut self.draft_config.audio;
        a.audio_pack_source = step_enum_skipping_sh2ee(
            a.audio_pack_source,
            forward,
            self.sh2ee_installed,
            |p| p.next(),
            |p| p.prev(),
            |p| {
                matches!(
                    p,
                    AudioPackPreference::Sh2eeLossless | AudioPackPreference::Auto
                )
            },
        );
    }

    /// Cycles [`CombatInputMode`] skipping [`CombatInputMode::Sh2eeTapHold`] when absent.
    pub(crate) fn cycle_combat_input_gated(&mut self, forward: bool) {
        let c = &mut self.draft_config.controls;
        c.combat_input_mode = step_enum_skipping_sh2ee(
            c.combat_input_mode,
            forward,
            self.sh2ee_installed,
            CombatInputMode::next,
            CombatInputMode::prev,
            |m| m == CombatInputMode::Sh2eeTapHold,
        );
    }

    /// Cycles [`LoadingScreenStyle`] skipping [`LoadingScreenStyle::RetailFootstepsSh2eeHd`]
    /// when `sh2e/effect/footmark.tbn2` is absent on disk (`SH2-76`).
    pub(crate) fn cycle_loading_screen_style_gated(&mut self, forward: bool) {
        let footmark_available = self.sh2ee_installed && self.sh2ee_footmark_present;
        let current = self.draft_config.effective_loading_screen_style();
        let next = step_enum_skipping_sh2ee(
            current,
            forward,
            footmark_available,
            LoadingScreenStyle::next,
            LoadingScreenStyle::prev,
            LoadingScreenStyle::requires_sh2ee_footmark,
        );
        self.draft_config.game.loading_screen_style = next;
        self.draft_config.debug.instant_room_transitions = next == LoadingScreenStyle::Instant;
    }

    /// Opens the in-game Credits & Attribution subscreen (`OptionsSubScreen::CreditsAttribution`).
    pub fn open_credits_attribution(&mut self) {
        self.sub_screen = OptionsSubScreen::CreditsAttribution;
    }

    /// Imports user preferences from the detected external SH2:EE `d3d8.ini` file into
    /// `draft_config` (`SH2-256`).
    pub fn import_sh2ee_d3d8_ini(&mut self) -> OptionsSoundCue {
        if !self.sh2ee_installed {
            return OptionsSoundCue::None;
        }
        let Some(ref prefs) = self.sh2ee_d3d8_ini_prefs else {
            return OptionsSoundCue::None;
        };
        if self.draft_config.apply_sh2ee_d3d8_ini(prefs, true) {
            self.enforce_draft_sh2ee_gates();
            self.is_dirty = self.draft_config != self.original_config;
            OptionsSoundCue::ConfirmSave
        } else {
            OptionsSoundCue::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atlas_font::AtlasFont;
    use crate::font::TextRasterizer;
    use crate::options::{draw_options_screen, OptionsTab};
    use sh2_core::config::AppConfig;

    #[test]
    fn options_menu_locks_sh2ee_and_skips_variants_without_trapping() {
        let mut cfg = AppConfig::default();
        cfg.apply_enhanced_preset(EnhancedPreset::Sh2ee);
        let mut menu = OptionsMenu::new(cfg);

        let absent = Sh2eeInstallStatus::default();
        menu.set_sh2ee_install_status(&absent, None);

        assert!(!menu.sh2ee_installed);
        assert!(!menu.draft_config.game.enable_sh2ee_world_fixes);
        assert_eq!(
            menu.draft_config.video.texture_quality,
            WorldTextureQuality::OriginalPs2
        );
        assert_eq!(
            menu.draft_config.video.lighting_profile,
            LightingProfile::Ps2Authentic
        );

        // Cycling WorldTextureQuality forward from OriginalPs2 must SKIP Sh2eeHd and reach 4K!
        menu.active_tab = OptionsTab::Enhanced;
        menu.selected_index = 1;
        menu.adjust_value(1);
        assert_ne!(
            menu.draft_config.video.texture_quality,
            WorldTextureQuality::Sh2eeHd
        );
        assert_ne!(
            menu.draft_config.video.texture_quality,
            WorldTextureQuality::OriginalPs2,
            "skip-cycling must advance past Sh2eeHd rather than trapping on OriginalPs2"
        );

        // Cycling EnhancedPreset skips EnhancedPreset::Sh2ee when not installed.
        menu.selected_index = 0;
        menu.draft_config
            .apply_enhanced_preset_gated(EnhancedPreset::Ps2Authentic, false);
        menu.adjust_value(1);
        assert_ne!(
            menu.draft_config.detect_enhanced_preset(),
            EnhancedPreset::Sh2ee
        );
        assert!(!menu.draft_config.game.enable_sh2ee_world_fixes);
    }

    #[test]
    fn enter_opens_credits_attribution_and_imports_d3d8_ini() {
        let mut cfg = AppConfig::default();
        cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
        let mut menu = OptionsMenu::new(cfg);

        let status = Sh2eeInstallStatus {
            sh2e_dir_present: true,
            d3d8_ini_path: Some(std::path::PathBuf::from("d3d8.ini")),
            has_credits_bik: true,
            has_movie_pack: true,
            has_pic_pack: true,
            has_sound_pack: true,
            has_model_pack: true,
            has_footmark_hd: true,
            detected_subdirs: vec!["movie".into(), "pic".into(), "sound".into()],
        };
        let prefs = Sh2eeD3d8IniPrefs::parse_str(
            "EnableTexAddrHack = 1\nEnableSoftShadows = 1\nSpecularFix = 1\nCatacombsMeatRoomFix = 1\n",
        );
        menu.set_sh2ee_install_status(&status, Some(prefs));

        // 1. Pressing Enter (`enter_submenu`) on Credits & Attribution opens the subscreen and renders it.
        menu.active_tab = OptionsTab::Enhanced;
        menu.selected_index = menu.enhanced_credits_row_index();
        assert!(menu.enter_submenu());
        assert_eq!(menu.sub_screen, OptionsSubScreen::CreditsAttribution);

        let font = AtlasFont::load_embedded();
        let mut rast = TextRasterizer::new(1280, 720);
        draw_options_screen(&menu, &font, &mut rast);
        let non_bg = rast
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] > 12 || px[1] > 12 || px[2] > 12)
            .count();
        assert!(non_bg > 500, "CreditsAttribution subscreen must render");
        assert!(menu.handle_subscreen_confirm().is_some());
        assert_eq!(menu.sub_screen, OptionsSubScreen::None);

        // 2. Pressing Enter (`enter_submenu`) on Import SH2:EE d3d8.ini triggers import cleanly.
        menu.selected_index = menu
            .enhanced_sh2ee_action_row_index()
            .expect("d3d8.ini row present");
        assert!(menu.enter_submenu());
        assert!(menu.draft_config.game.enable_sh2ee_world_fixes);
        assert_eq!(
            menu.draft_config.video.texture_quality,
            WorldTextureQuality::Sh2eeHd
        );
        assert_eq!(
            menu.draft_config.video.lighting_profile,
            LightingProfile::EnhancedEdition
        );
    }
}
