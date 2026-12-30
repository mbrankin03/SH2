//! Shared Options Menu lifecycle, commit/discard, live audio preview, and unsaved-changes
//! confirmation flow for [`AppMenuController`] (`SH2-253`).

use super::AppMenuController;
use sh2_core::config::AppConfig;
use sh2_ui::menu::{MenuSoundCue, TitlePhase};
use sh2_ui::options::{OptionsMenu, OptionsSoundCue, OptionsTab, UnsavedPromptChoice};

impl AppMenuController {
    /// Returns the committed configuration (`original_config`) used by all runtime systems
    /// so unapplied `draft_config` edits never leak half-applied into gameplay or telemetry.
    #[must_use]
    pub fn committed_config(&self) -> &AppConfig {
        self.options_menu.committed_config()
    }

    /// Re-initializes `options_menu` from `original_config`, preserving discovered `mods` and
    /// SH2:EE installation/footmark gating flags while refreshing live host audio output devices
    /// across Title, Pause, and Inventory entry points (`SH2-256`, `SH2-76`).
    pub fn reopen_options_menu(&mut self) {
        let existing_mods = self.options_menu.mods.clone();
        let existing_monitors = self.options_menu.display_monitors.clone();
        let fresh_devices = sh2_audio::AudioEngine::enumerate_output_devices();
        let mut reopened = OptionsMenu::new_with_audio_packs(
            self.options_menu.original_config.clone(),
            self.audio_pack_status,
        );
        reopened.inherit_sh2ee_state_from(&self.options_menu);
        reopened.set_localized_messages(self.options_menu.localized_messages.clone());
        reopened.set_audio_devices(fresh_devices);
        reopened.set_display_monitors(existing_monitors);
        reopened.set_mods(existing_mods);
        self.options_menu = reopened;
    }

    /// Commits `draft_config -> original_config`, rebuilds `mod_vfs` if mods changed, persists
    /// to `config_path`, refreshes `save_dir`, and queues a full engine config apply.
    pub fn commit_options_and_save(&mut self) -> MenuSoundCue {
        let mods_changed =
            self.options_menu.original_config.mods != self.options_menu.draft_config.mods;
        let (saved_cfg, cue) = self.options_menu.commit_changes();
        if mods_changed {
            self.rebuild_mod_vfs(&saved_cfg);
        }
        self.audio_preview_pending = None;
        self.config_applied_pending = Some(saved_cfg.clone());
        if let Err(e) = saved_cfg.save_to_file(&self.config_path) {
            tracing::warn!("Failed to persist config to {:?}: {}", self.config_path, e);
        } else {
            tracing::info!("Saved configuration to {:?}", self.config_path);
        }
        self.refresh_save_dir(&saved_cfg);
        if cue == OptionsSoundCue::ConfirmSave {
            MenuSoundCue::Confirm
        } else {
            MenuSoundCue::None
        }
    }

    /// Reverts `draft_config` to `original_config` and queues an audio-only preview restore
    /// so live-previewed volume/speaker changes snap back without triggering swapchain/texture reloads.
    pub fn discard_options_and_restore_audio(&mut self) {
        self.options_menu.discard_changes();
        self.audio_preview_pending = Some(self.options_menu.original_config.audio.clone());
    }

    /// Queues an isolated audio-only live preview when the user adjusts volume sliders or audio
    /// settings on the Audio tab or Root volume rows (never sets `config_applied_pending`).
    pub fn queue_audio_preview_if_needed(&mut self) {
        let is_audio_preview_row = self.options_menu.active_tab == OptionsTab::Audio
            || (self.options_menu.active_tab == OptionsTab::Root
                && matches!(self.options_menu.selected_index, 8..=10));
        if is_audio_preview_row {
            self.audio_preview_pending = Some(self.options_menu.draft_config.audio.clone());
        }
    }

    /// Resolves a selection inside [`sh2_ui::options::OptionsSubScreen::UnsavedChangesPrompt`].
    pub(crate) fn resolve_unsaved_prompt_choice(
        &mut self,
        choice: UnsavedPromptChoice,
        in_pause: bool,
    ) -> MenuSoundCue {
        match choice {
            UnsavedPromptChoice::SaveAndApply => {
                let cue = self.commit_options_and_save();
                self.exit_options_surface(in_pause);
                cue
            }
            UnsavedPromptChoice::Discard => {
                self.discard_options_and_restore_audio();
                self.exit_options_surface(in_pause);
                MenuSoundCue::Cancel
            }
            UnsavedPromptChoice::Cancel => MenuSoundCue::Cancel,
        }
    }

    /// Enters Pause -> Options with `1.0` s fade-in from solid black (`SLUS_202.28`
    /// `Item/otn_option.c` `look_scr` `0x0021bb90` + `fade_in` `0x002170c0`).
    pub fn enter_pause_options(&mut self) {
        self.reopen_options_menu();
        self.pause_options_fade_alpha = 1.0;
        self.pause_options_closing = false;
    }

    /// Exits the Options screen back to Title Main Menu or Pause Main Menu.
    pub(crate) fn exit_options_surface(&mut self, in_pause: bool) {
        sh2_ui::options::clear_hdr_wizard_caches();
        if in_pause {
            // `otn_option.c` `fade_out` (`0x00217120`): `1.0` s fade to black before returning to Pause Main
            self.pause_options_closing = true;
        } else {
            self.title_sm.phase = TitlePhase::MainMenu;
            self.title_sm.start_fade_in_duration(0.5);
        }
    }
}
