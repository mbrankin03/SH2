use super::subscreens;
use super::{OptionsMenu, OptionsSoundCue, OptionsSubScreen, OptionsTab};
use sh2_core::config::{
    AppConfig, AudioPackDetectionStatus, ControllerPreset, PS2_MAX_BRIGHTNESS_LEVEL,
};

impl OptionsMenu {
    /// Updates `selected_index` when hovering over visible rows in `512×448` options space (`[0..512] × [0..448]`).
    /// Returns `true` if `selected_index` changed.
    pub fn handle_mouse_move(&mut self, ps2_x: f32, ps2_y: f32) -> bool {
        if self.sub_screen == OptionsSubScreen::UnsavedChangesPrompt {
            return self.handle_unsaved_prompt_mouse_move(ps2_x, ps2_y);
        }
        if self.sub_screen != OptionsSubScreen::None || !(28.0..=484.0).contains(&ps2_x) {
            return false;
        }
        let item_count = self.item_count();
        let (max_visible_rows, base_y_v, step_y_v) = if self.active_tab == OptionsTab::Root {
            (11usize, 74.0f32, 25.0f32)
        } else {
            (10usize, 81.0f32, 27.0f32)
        };
        let visible_start = self.scroll_offset.min(item_count.saturating_sub(1));
        let visible_end = (visible_start + max_visible_rows).min(item_count);
        for (vis_row, idx) in (visible_start..visible_end).enumerate() {
            let row_top = base_y_v + vis_row as f32 * step_y_v - 4.0;
            if (row_top..=row_top + step_y_v).contains(&ps2_y) {
                if self.selected_index != idx {
                    self.selected_index = idx;
                    return true;
                }
                return false;
            }
        }
        false
    }

    /// Scrolls the active options list vertically via mouse wheel (`steps > 0` = scroll down,
    /// `steps < 0` = scroll up) without wrapping around the top/bottom ends, and re-evaluates
    /// `hover_ps2` so the row under the mouse cursor stays highlighted as the list scrolls.
    pub fn handle_mouse_wheel(
        &mut self,
        steps: i32,
        hover_ps2: Option<(f32, f32)>,
    ) -> OptionsSoundCue {
        if steps == 0 || self.sub_screen != OptionsSubScreen::None {
            return OptionsSoundCue::None;
        }
        let item_count = self.item_count();
        if item_count == 0 {
            return OptionsSoundCue::None;
        }
        let max_vis = if self.active_tab == OptionsTab::Root {
            11
        } else {
            10
        };
        let max_scroll = item_count.saturating_sub(max_vis);
        let prev_scroll = self.scroll_offset;
        let prev_sel = self.selected_index;

        if max_scroll > 0 {
            let next_scroll =
                (self.scroll_offset as i32 + steps).clamp(0, max_scroll as i32) as usize;
            self.scroll_offset = next_scroll;
            if let Some((px, py)) = hover_ps2 {
                self.handle_mouse_move(px, py);
            }
            if self.selected_index < self.scroll_offset {
                self.selected_index = self.scroll_offset;
            } else if self.selected_index >= self.scroll_offset + max_vis {
                self.selected_index = (self.scroll_offset + max_vis - 1).min(item_count - 1);
            }
        } else {
            let next_sel =
                (self.selected_index as i32 + steps).clamp(0, item_count as i32 - 1) as usize;
            self.selected_index = next_sel;
        }

        if self.scroll_offset != prev_scroll || self.selected_index != prev_sel {
            OptionsSoundCue::CursorMove
        } else {
            OptionsSoundCue::None
        }
    }

    /// Handles a left mouse click at `(ps2_x, ps2_y)` in `512×448` options space:
    /// - On the right-edge scrollbar track (`x ∈ [454.0..=482.0]`, `y ∈ [76.0..=348.0]`) when `item_count > max_vis`, jumps `scroll_offset` to the clicked track position.
    /// - On submenu rows (`Game Options`, `Advanced Options`, `Audio Options`, `Control Options`, `Enhanced Options`), enters the submenu.
    /// - On 15-bar volume rows, sets volume directly to the clicked bar (`0..=15`) when clicking in the bar region (`x >= 265`).
    /// - On any other setting row, cycles/toggles its value forward (or backward if clicking the left label side `x < 256`).
    pub fn handle_mouse_click(&mut self, ps2_x: f32, ps2_y: f32) -> Option<OptionsSoundCue> {
        let item_count = self.item_count();
        let max_vis = if self.active_tab == OptionsTab::Root {
            11
        } else {
            10
        };
        if self.sub_screen == OptionsSubScreen::None
            && item_count > max_vis
            && (454.0..=482.0).contains(&ps2_x)
            && (76.0..=348.0).contains(&ps2_y)
        {
            let max_scroll = item_count - max_vis;
            let t = ((ps2_y - 80.0) / (344.0 - 80.0)).clamp(0.0, 1.0);
            let next_scroll = (t * max_scroll as f32).round() as usize;
            self.scroll_offset = next_scroll.min(max_scroll);
            self.selected_index = self
                .selected_index
                .clamp(self.scroll_offset, self.scroll_offset + max_vis - 1);
            return Some(OptionsSoundCue::CursorMove);
        }
        self.handle_mouse_move(ps2_x, ps2_y);
        if self.enter_submenu() {
            return Some(OptionsSoundCue::CursorMove);
        }
        if let Some((label, _)) = self.item_display(self.selected_index) {
            let is_slider = (self.active_tab == OptionsTab::Audio
                || self.active_tab == OptionsTab::Root)
                && (label == "BGM Volume"
                    || label == "SFX Volume"
                    || label == "Master Volume"
                    || label == "Dialogue Volume");
            if is_slider && ps2_x >= 265.0 {
                let bar = (((ps2_x - 271.0) / 11.0).floor() as i32 + 1).clamp(0, 15) as u8;
                let gain = sh2_core::config::ps2_level_to_volume_gain(bar);
                match label {
                    "Master Volume" => self.draft_config.audio.master_volume = gain,
                    "BGM Volume" => self.draft_config.audio.bgm_volume = gain,
                    "SFX Volume" => self.draft_config.audio.sfx_volume = gain,
                    "Dialogue Volume" => self.draft_config.audio.dialogue_volume = gain,
                    _ => {}
                }
                self.is_dirty = self.draft_config != self.original_config;
                return Some(OptionsSoundCue::ValueChange);
            }
        }
        if self.active_tab == OptionsTab::Mods && !self.mods.is_empty() {
            if (400.0..432.0).contains(&ps2_x) {
                return Some(self.move_selected_mod(-1));
            }
            if ps2_x >= 432.0 {
                return Some(self.move_selected_mod(1));
            }
        }
        let dir = if ps2_x < 245.0 { -1 } else { 1 };
        Some(self.adjust_value(dir))
    }

    /// Closes any active PS2 Options subscreen back to the main tabbed options view.
    pub fn close_sub_screen(&mut self) -> bool {
        if self.sub_screen != OptionsSubScreen::None {
            self.sub_screen = OptionsSubScreen::None;
            true
        } else {
            false
        }
    }

    /// Enters a submenu from `OptionsTab::Root` (`Game Options`, `Advanced Options`, `Control Options`)
    /// or `Enhanced Options` inside `Advanced Options` (`OptionsTab::Video`).
    pub fn enter_submenu(&mut self) -> bool {
        if self.sub_screen != OptionsSubScreen::None {
            return false;
        }
        if self.active_tab == OptionsTab::Enhanced {
            if self.selected_index == self.enhanced_credits_row_index() {
                self.open_credits_attribution();
                return true;
            }
            if Some(self.selected_index) == self.enhanced_sh2ee_action_row_index() {
                return self.import_sh2ee_d3d8_ini() != OptionsSoundCue::None;
            }
        }
        let target = match (self.active_tab, self.selected_index) {
            (OptionsTab::Root, 0) => Some(OptionsTab::Game),
            (OptionsTab::Root, 1) => Some(OptionsTab::Video),
            (OptionsTab::Root, 2) => Some(OptionsTab::Audio),
            (OptionsTab::Root, 3) => Some(OptionsTab::Controls),
            (OptionsTab::Video, 15) => Some(OptionsTab::Enhanced),
            (OptionsTab::Video, 17) => Some(OptionsTab::Mods),
            _ => None,
        };
        if let Some(tab) = target {
            self.active_tab = tab;
            self.selected_index = 0;
            self.scroll_offset = 0;
            true
        } else {
            false
        }
    }

    /// Steps back one submenu level (`Enhanced -> Video`, `Game/Video/Audio/Controls -> Root`).
    pub fn exit_to_root(&mut self) -> bool {
        if self.active_tab == OptionsTab::Root {
            return false;
        }
        let (parent_tab, parent_idx) = match self.active_tab {
            OptionsTab::Enhanced => (OptionsTab::Video, 15),
            OptionsTab::Mods => (OptionsTab::Video, 17),
            OptionsTab::Game => (OptionsTab::Root, 0),
            OptionsTab::Video | OptionsTab::Debug => (OptionsTab::Root, 1),
            OptionsTab::Audio => (OptionsTab::Root, 2),
            OptionsTab::Controls => (OptionsTab::Root, 3),
            OptionsTab::Root => (OptionsTab::Root, 0),
        };
        self.active_tab = parent_tab;
        self.selected_index = parent_idx;
        let max_vis = if parent_tab == OptionsTab::Root {
            11
        } else {
            10
        };
        self.scroll_offset = parent_idx.saturating_sub(max_vis - 1);
        true
    }

    /// Handles Confirm inside an active PS2 subscreen. Returns `Some(cue)` if consumed.
    pub fn handle_subscreen_confirm(&mut self) -> Option<OptionsSoundCue> {
        match self.sub_screen {
            OptionsSubScreen::None => None,
            OptionsSubScreen::BrightnessCalibration => {
                self.sub_screen = OptionsSubScreen::None;
                Some(OptionsSoundCue::ConfirmSave)
            }
            OptionsSubScreen::HdrCalibrationWizard => {
                if self.hdr_wizard_row == super::hdr_wizard::HDR_WIZARD_ROW_COUNT - 1 {
                    super::hdr_wizard::reset_hdr_wizard_defaults(self);
                    self.is_dirty = self.draft_config != self.original_config;
                    Some(OptionsSoundCue::ValueChange)
                } else {
                    self.sub_screen = OptionsSubScreen::None;
                    Some(OptionsSoundCue::ConfirmSave)
                }
            }
            OptionsSubScreen::ControllerConfig => {
                if self.config_row == 0 {
                    match self.config_preset_col {
                        0 => {
                            self.sub_screen = OptionsSubScreen::None;
                            Some(OptionsSoundCue::ConfirmSave)
                        }
                        1 => {
                            self.draft_config
                                .controls
                                .ps2_bindings
                                .apply_preset(ControllerPreset::Type1);
                            self.is_dirty = self.draft_config != self.original_config;
                            Some(OptionsSoundCue::ValueChange)
                        }
                        2 => {
                            self.draft_config
                                .controls
                                .ps2_bindings
                                .apply_preset(ControllerPreset::Type2);
                            self.is_dirty = self.draft_config != self.original_config;
                            Some(OptionsSoundCue::ValueChange)
                        }
                        3 => {
                            self.draft_config
                                .controls
                                .ps2_bindings
                                .apply_preset(ControllerPreset::Type3);
                            self.is_dirty = self.draft_config != self.original_config;
                            Some(OptionsSoundCue::ValueChange)
                        }
                        4 => {
                            self.draft_config
                                .controls
                                .ps2_bindings
                                .apply_preset(ControllerPreset::Type1);
                            self.is_dirty = self.draft_config != self.original_config;
                            Some(OptionsSoundCue::ValueChange)
                        }
                        _ => Some(OptionsSoundCue::None),
                    }
                } else {
                    Some(OptionsSoundCue::None)
                }
            }
            OptionsSubScreen::UnsavedChangesPrompt => None,
            OptionsSubScreen::CreditsAttribution => {
                self.sub_screen = OptionsSubScreen::None;
                Some(OptionsSoundCue::CancelDiscard)
            }
        }
    }

    /// Updates the detected filesystem audio pack status (`SH2-59`).
    pub fn set_audio_pack_status(&mut self, status: AudioPackDetectionStatus) {
        self.audio_pack_status = status;
    }

    /// Sets the list of available host audio devices.
    pub fn set_audio_devices(&mut self, mut devices: Vec<String>) {
        if !devices.iter().any(|d| d == "Default (System)") {
            devices.insert(0, "Default (System)".into());
        }
        self.audio_devices = devices;
    }

    /// Navigate up / down within active tab or active PS2 subscreen.
    pub fn navigate_vertical(&mut self, delta: i32) -> OptionsSoundCue {
        match self.sub_screen {
            OptionsSubScreen::BrightnessCalibration => return OptionsSoundCue::None,
            OptionsSubScreen::HdrCalibrationWizard => {
                let count = super::hdr_wizard::HDR_WIZARD_ROW_COUNT;
                if delta < 0 {
                    self.hdr_wizard_row = if self.hdr_wizard_row == 0 {
                        count - 1
                    } else {
                        self.hdr_wizard_row - 1
                    };
                } else if delta > 0 {
                    self.hdr_wizard_row = (self.hdr_wizard_row + 1) % count;
                }
                return OptionsSoundCue::CursorMove;
            }
            OptionsSubScreen::ControllerConfig => {
                // `config_main` (`0x00213a50`): `key_cur ∈ 0..=13` wrapping.
                if delta < 0 {
                    self.config_row = if self.config_row == 0 {
                        13
                    } else {
                        self.config_row - 1
                    };
                } else if delta > 0 {
                    self.config_row = (self.config_row + 1) % 14;
                }
                return OptionsSoundCue::CursorMove;
            }
            OptionsSubScreen::UnsavedChangesPrompt => {
                return self.navigate_unsaved_prompt(delta);
            }
            OptionsSubScreen::CreditsAttribution => return OptionsSoundCue::None,
            OptionsSubScreen::None => {}
        }

        let count = self.item_count();
        if count == 0 {
            return OptionsSoundCue::None;
        }

        if delta < 0 {
            if self.selected_index == 0 {
                self.selected_index = count - 1;
            } else {
                self.selected_index -= 1;
            }
        } else if delta > 0 {
            self.selected_index = (self.selected_index + 1) % count;
        }
        let max_vis = if self.active_tab == OptionsTab::Root {
            11
        } else {
            10
        };
        if self.selected_index < self.scroll_offset {
            self.scroll_offset = self.selected_index;
        } else if self.selected_index >= self.scroll_offset + max_vis {
            self.scroll_offset = self.selected_index + 1 - max_vis;
        }
        OptionsSoundCue::CursorMove
    }

    /// Adjusts active PS2 subscreen horizontal parameter (`bright_main`, `position_main`,
    /// `config_main`). Returns `Some(cue)` if consumed by a subscreen.
    pub(crate) fn adjust_subscreen_horizontal(&mut self, forward: bool) -> Option<OptionsSoundCue> {
        match self.sub_screen {
            OptionsSubScreen::None => None,
            OptionsSubScreen::BrightnessCalibration => {
                let cur = self.draft_config.game.brightness_level as i16;
                let next = (cur + if forward { 1 } else { -1 })
                    .clamp(0, PS2_MAX_BRIGHTNESS_LEVEL as i16) as u8;
                self.draft_config.game.brightness_level = next;
                self.is_dirty = self.draft_config != self.original_config;
                Some(OptionsSoundCue::ValueChange)
            }
            OptionsSubScreen::HdrCalibrationWizard => {
                let changed =
                    super::hdr_wizard::adjust_hdr_wizard_row(self, if forward { 1 } else { -1 });
                self.is_dirty = self.draft_config != self.original_config;
                Some(if changed {
                    OptionsSoundCue::ValueChange
                } else {
                    OptionsSoundCue::None
                })
            }
            OptionsSubScreen::ControllerConfig => {
                if self.config_row == 0 {
                    if forward {
                        self.config_preset_col = (self.config_preset_col + 1) % 5;
                    } else {
                        self.config_preset_col = if self.config_preset_col == 0 {
                            4
                        } else {
                            self.config_preset_col - 1
                        };
                    }
                    Some(OptionsSoundCue::CursorMove)
                } else {
                    // Individual button remapping on rows `1..=13` (`key_conf` `0x002137f0` / `key_conf_check` `0x00213840`)
                    let action_idx = self.config_row - 1;
                    let cur_mask = self.draft_config.controls.ps2_bindings.actions[action_idx];
                    let bits = subscreens::PS2_REMAPPABLE_BUTTON_BITS;
                    let cur_pos = bits.iter().position(|&b| (cur_mask & b) != 0).unwrap_or(0);
                    let len = bits.len();
                    for step in 1..=len {
                        let next_pos = if forward {
                            (cur_pos + step) % len
                        } else {
                            (cur_pos + len - (step % len)) % len
                        };
                        if self.remap_controller_action(bits[next_pos])
                            == OptionsSoundCue::ValueChange
                        {
                            return Some(OptionsSoundCue::ValueChange);
                        }
                    }
                    Some(OptionsSoundCue::None)
                }
            }
            OptionsSubScreen::UnsavedChangesPrompt => {
                Some(self.navigate_unsaved_prompt(if forward { 1 } else { -1 }))
            }
            OptionsSubScreen::CreditsAttribution => Some(OptionsSoundCue::None),
        }
    }

    /// Remaps the currently highlighted `ControllerConfig` action row (`config_row in 1..=13`) to
    /// `button_mask` via `key_conf` (`0x002137f0`) and `key_conf_check` (`0x00213840`).
    pub fn remap_controller_action(&mut self, button_mask: u32) -> OptionsSoundCue {
        if self.sub_screen != OptionsSubScreen::ControllerConfig
            || self.config_row == 0
            || self.config_row > 13
        {
            return OptionsSoundCue::None;
        }
        let action_idx = self.config_row - 1;
        if subscreens::key_conf_check(
            action_idx,
            button_mask,
            &mut self.draft_config.controls.ps2_bindings.actions,
        ) {
            self.is_dirty = self.draft_config != self.original_config;
            OptionsSoundCue::ValueChange
        } else {
            OptionsSoundCue::None
        }
    }

    /// Switch active tab left or right.
    pub fn switch_tab(&mut self, next: bool) -> OptionsSoundCue {
        self.active_tab = if next {
            self.active_tab.next()
        } else {
            self.active_tab.prev()
        };
        self.selected_index = 0;
        self.scroll_offset = 0;
        OptionsSoundCue::CursorMove
    }

    /// Save draft modifications and commit as new baseline.
    pub fn commit_changes(&mut self) -> (AppConfig, OptionsSoundCue) {
        self.original_config = self.draft_config.clone();
        self.is_dirty = false;
        (self.original_config.clone(), OptionsSoundCue::ConfirmSave)
    }

    /// Reset draft configuration to default factory settings.
    pub fn reset_to_defaults(&mut self) -> OptionsSoundCue {
        self.draft_config = AppConfig::default();
        self.enforce_draft_sh2ee_gates();
        self.is_dirty = true;
        OptionsSoundCue::ValueChange
    }

    /// Discard modifications and revert to baseline.
    pub fn discard_changes(&mut self) -> OptionsSoundCue {
        self.draft_config = self.original_config.clone();
        self.is_dirty = false;
        OptionsSoundCue::CancelDiscard
    }

    /// Toggles a normalized PS2 button bit (`0x0001..0x80000`) on the currently selected action
    /// row (`config_row` in `1..=13`) inside [`OptionsSubScreen::ControllerConfig`]
    /// (`SLUS_202.28` `Item/otn_option.c` `config_main` `0x00213a50`, lines `1180..=1293`, `SH2-279`).
    pub fn handle_controller_config_pad_bit(&mut self, ps2_bit: u32) -> OptionsSoundCue {
        if self.sub_screen != OptionsSubScreen::ControllerConfig
            || self.config_row == 0
            || self.config_row > 13
            || ps2_bit == 0
        {
            return OptionsSoundCue::None;
        }
        let action_idx = self.config_row - 1;
        let current = self.draft_config.controls.ps2_bindings.actions[action_idx];
        let toggled = current ^ ps2_bit;
        // `otn_option.c:1189,1201,1231,1257,1276`: Enter (0), Cancel (1), Action (5), Item (8),
        // and Aim (10) cannot be left completely unbound (`== 0`).
        let must_remain_non_empty = matches!(action_idx, 0 | 1 | 5 | 8 | 10);
        if toggled == 0 && must_remain_non_empty {
            return OptionsSoundCue::None;
        }
        self.draft_config.controls.ps2_bindings.actions[action_idx] = toggled;
        self.is_dirty = self.draft_config != self.original_config;
        OptionsSoundCue::ValueChange
    }
}
