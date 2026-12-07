//! SH2:EE external-install gating and `d3d8.ini` preference import for [`OptionsMenu`] (`SH2-256`).

use sh2_assets::{Sh2eeD3d8IniPrefs, Sh2eeInstallStatus};
use sh2_core::config::EnhancedPreset;

use super::{OptionsMenu, OptionsSoundCue};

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
        self.sh2ee_d3d8_ini_prefs = if self.sh2ee_installed {
            d3d8_prefs
        } else {
            None
        };
        if !self.sh2ee_installed {
            self.original_config.enforce_sh2ee_install_gate(false);
            self.draft_config.enforce_sh2ee_install_gate(false);
            self.is_dirty = self.draft_config != self.original_config;
        }
    }

    /// Returns the index of the optional SH2:EE status / `d3d8.ini` import row in
    /// `OptionsTab::Enhanced`, if currently visible.
    #[must_use]
    pub(crate) fn enhanced_sh2ee_action_row_index(&self) -> Option<usize> {
        let base = if self.audio_pack_status.both_detected() {
            21
        } else {
            20
        };
        if !self.sh2ee_installed || self.sh2ee_d3d8_ini_prefs.is_some() {
            Some(base)
        } else {
            None
        }
    }

    /// Cycles [`EnhancedPreset`] while skipping [`EnhancedPreset::Sh2ee`] when `sh2e/` is
    /// not installed on disk.
    pub(crate) fn cycle_enhanced_preset_gated(&mut self, forward: bool) {
        let current = self.draft_config.detect_enhanced_preset();
        let mut next = if forward {
            current.next_selectable()
        } else {
            current.prev_selectable()
        };
        if !self.sh2ee_installed && next == EnhancedPreset::Sh2ee {
            next = if forward {
                next.next_selectable()
            } else {
                next.prev_selectable()
            };
        }
        self.draft_config
            .apply_enhanced_preset_gated(next, self.sh2ee_installed);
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
    use crate::options::OptionsTab;
    use sh2_core::config::{AppConfig, LightingProfile, WorldTextureQuality};

    #[test]
    fn options_menu_locks_sh2ee_preset_and_toggles_when_not_installed() {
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

        // Cycling EnhancedPreset skips EnhancedPreset::Sh2ee when not installed.
        menu.active_tab = OptionsTab::Enhanced;
        menu.selected_index = 0;
        menu.draft_config
            .apply_enhanced_preset_gated(EnhancedPreset::Ps2Authentic, false);
        menu.adjust_value(1);
        assert_ne!(
            menu.draft_config.detect_enhanced_preset(),
            EnhancedPreset::Sh2ee
        );
        assert!(!menu.draft_config.game.enable_sh2ee_world_fixes);

        // Trying to toggle Delayed Fade-In (SH2:EE) on Game tab row 6 stays locked OFF.
        menu.active_tab = OptionsTab::Game;
        menu.selected_index = 6;
        menu.adjust_value(1);
        assert!(!menu.draft_config.game.enable_delayed_fade_in);
    }

    #[test]
    fn options_menu_imports_d3d8_ini_when_sh2ee_installed() {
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
        };
        let prefs = Sh2eeD3d8IniPrefs::parse_str(
            "EnableTexAddrHack = 1\nEnableSoftShadows = 1\nSpecularFix = 1\nCatacombsMeatRoomFix = 1\n",
        );
        menu.set_sh2ee_install_status(&status, Some(prefs));

        assert!(menu.sh2ee_installed);
        assert!(menu.enhanced_sh2ee_action_row_index().is_some());
        let cue = menu.import_sh2ee_d3d8_ini();
        assert_eq!(cue, OptionsSoundCue::ConfirmSave);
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
