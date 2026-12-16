use super::super::{OptionsMenu, OptionsSoundCue, OptionsSubScreen, OptionsTab};
use sh2_core::config::{
    ps2_level_to_volume_gain, volume_gain_to_ps2_level, LoadingScreenStyle, PS2_VOLUME_MAX_LEVEL,
};

impl OptionsMenu {
    /// Adjust value of currently selected setting left (-1) or right (+1).
    pub fn adjust_value(&mut self, direction: i32) -> OptionsSoundCue {
        let forward = direction >= 0;

        if let Some(sub_cue) = self.adjust_subscreen_horizontal(forward) {
            return sub_cue;
        }

        let special_cue = match self.active_tab {
            OptionsTab::Root => self.adjust_root_value(forward),
            OptionsTab::Video => self.adjust_video_value(forward),
            OptionsTab::Audio => self.adjust_audio_value(forward),
            OptionsTab::Controls => self.adjust_controls_value(forward),
            OptionsTab::Game => self.adjust_game_value(forward),
            OptionsTab::Enhanced => self.adjust_enhanced_value(forward),
            OptionsTab::Mods => {
                if let Some(m) = self.mods.get_mut(self.selected_index) {
                    m.enabled = !m.enabled;
                    self.sync_mods_to_draft_config();
                    Some(OptionsSoundCue::ValueChange)
                } else {
                    Some(OptionsSoundCue::None)
                }
            }
            OptionsTab::Debug => self.adjust_debug_value(forward),
        };

        if let Some(cue) = special_cue {
            return cue;
        }

        self.enforce_draft_sh2ee_gates();
        self.is_dirty = self.draft_config != self.original_config;
        OptionsSoundCue::ValueChange
    }

    fn adjust_root_value(&mut self, forward: bool) -> Option<OptionsSoundCue> {
        match self.selected_index {
            0..=3 => return Some(OptionsSoundCue::None),
            4 => {
                let c = &mut self.draft_config.controls;
                c.tank_controls = !c.tank_controls;
            }
            5 => {
                let c = &mut self.draft_config.controls;
                const LEVELS: [f32; 4] = [0.0, 0.33, 0.66, 1.0];
                let cur_idx = if c.vibration_intensity >= 0.85 {
                    3
                } else if c.vibration_intensity >= 0.45 {
                    2
                } else if c.vibration_intensity > 0.05 {
                    1
                } else {
                    0
                };
                let next_idx = if forward {
                    (cur_idx + 1) % LEVELS.len()
                } else {
                    (cur_idx + LEVELS.len() - 1) % LEVELS.len()
                };
                c.vibration_intensity = LEVELS[next_idx];
            }
            6 => {
                let g = &mut self.draft_config.game;
                g.language = if forward {
                    g.language.next()
                } else {
                    g.language.prev()
                };
            }
            7 => {
                self.draft_config.game.subtitles = !self.draft_config.game.subtitles;
            }
            8 => {
                let cur = volume_gain_to_ps2_level(self.draft_config.audio.master_volume) as i32;
                let next = (cur + if forward { 1 } else { -1 })
                    .clamp(0, PS2_VOLUME_MAX_LEVEL as i32) as u8;
                self.draft_config.audio.master_volume = ps2_level_to_volume_gain(next);
            }
            9 => {
                let cur = volume_gain_to_ps2_level(self.draft_config.audio.bgm_volume) as i32;
                let next = (cur + if forward { 1 } else { -1 })
                    .clamp(0, PS2_VOLUME_MAX_LEVEL as i32) as u8;
                self.draft_config.audio.bgm_volume = ps2_level_to_volume_gain(next);
            }
            10 => {
                let cur = volume_gain_to_ps2_level(self.draft_config.audio.sfx_volume) as i32;
                let next = (cur + if forward { 1 } else { -1 })
                    .clamp(0, PS2_VOLUME_MAX_LEVEL as i32) as u8;
                self.draft_config.audio.sfx_volume = ps2_level_to_volume_gain(next);
            }
            _ => {}
        }
        None
    }

    fn adjust_audio_value(&mut self, forward: bool) -> Option<OptionsSoundCue> {
        let step_ps2_vol = |current: f32| -> f32 {
            let level = volume_gain_to_ps2_level(current) as i16;
            let next =
                (level + if forward { 1 } else { -1 }).clamp(0, PS2_VOLUME_MAX_LEVEL as i16) as u8;
            ps2_level_to_volume_gain(next)
        };
        let a = &mut self.draft_config.audio;
        match self.selected_index {
            0 => a.master_volume = step_ps2_vol(a.master_volume),
            1 => a.bgm_volume = step_ps2_vol(a.bgm_volume),
            2 => a.sfx_volume = step_ps2_vol(a.sfx_volume),
            3 => a.dialogue_volume = step_ps2_vol(a.dialogue_volume),
            4 => {
                if !self.audio_devices.is_empty() {
                    let cur_name = a
                        .selected_output_device
                        .as_deref()
                        .unwrap_or("Default (System)");
                    let cur_idx = self
                        .audio_devices
                        .iter()
                        .position(|d| d == cur_name)
                        .unwrap_or(0);
                    let next_idx = if forward {
                        (cur_idx + 1) % self.audio_devices.len()
                    } else if cur_idx == 0 {
                        self.audio_devices.len() - 1
                    } else {
                        cur_idx - 1
                    };
                    let chosen = &self.audio_devices[next_idx];
                    if chosen == "Default (System)" {
                        a.selected_output_device = None;
                    } else {
                        a.selected_output_device = Some(chosen.clone());
                    }
                }
            }
            5 => {
                a.speaker_config = if forward {
                    a.speaker_config.next()
                } else {
                    a.speaker_config.prev()
                };
            }
            6 => {
                a.spatial_audio_mode = if forward {
                    a.spatial_audio_mode.next()
                } else {
                    a.spatial_audio_mode.prev()
                };
            }
            7 => a.enable_acoustic_occlusion = !a.enable_acoustic_occlusion,
            8 => a.mute_in_background = !a.mute_in_background,
            9 => a.enable_restored_cut_audio = !a.enable_restored_cut_audio,
            10 => a.enable_dynamic_room_acoustics = !a.enable_dynamic_room_acoustics,
            11 => a.enable_chainsaw_sound_fix = !a.enable_chainsaw_sound_fix,
            12 => a.enable_double_footstep_fix = !a.enable_double_footstep_fix,
            13 if self.audio_pack_status.both_detected() => self.cycle_audio_pack_gated(forward),
            _ => return Some(OptionsSoundCue::None),
        }
        None
    }

    fn adjust_controls_value(&mut self, forward: bool) -> Option<OptionsSoundCue> {
        let c = &mut self.draft_config.controls;
        match self.selected_index {
            0 => c.tank_controls = !c.tank_controls,
            1 => {
                c.glyph_style = if forward {
                    c.glyph_style.next()
                } else {
                    c.glyph_style.prev()
                };
            }
            2 => {
                let step = if forward { 0.05 } else { -0.05 };
                c.stick_deadzone = (c.stick_deadzone + step).clamp(0.0, 0.5);
            }
            3 => {
                let step = if forward { 0.1 } else { -0.1 };
                c.stick_sensitivity = (c.stick_sensitivity + step).clamp(0.5, 3.0);
            }
            4 => {
                let step = if forward { 0.1 } else { -0.1 };
                c.vibration_intensity = (c.vibration_intensity + step).clamp(0.0, 1.0);
            }
            5 => {
                c.default_camera_mode = if forward {
                    c.default_camera_mode.next()
                } else {
                    c.default_camera_mode.prev()
                };
            }
            6 => {
                c.camera_cycle_preset = if forward {
                    c.camera_cycle_preset.next()
                } else {
                    c.camera_cycle_preset.prev()
                };
            }
            7 => {
                c.ots_shoulder = if forward {
                    c.ots_shoulder.next()
                } else {
                    c.ots_shoulder.prev()
                };
            }
            8 => {
                c.ots_reticle = if forward {
                    c.ots_reticle.next()
                } else {
                    c.ots_reticle.prev()
                };
            }
            9 => {
                let step: i32 = if forward { 5 } else { -5 };
                c.first_person_fov_deg =
                    (c.first_person_fov_deg as i32 + step).clamp(55, 100) as u32;
            }
            10 => {
                c.first_person_head_bob = !c.first_person_head_bob;
            }
            11 => {
                self.open_sub_screen(OptionsSubScreen::ControllerConfig);
                return Some(OptionsSoundCue::CursorMove);
            }
            12 => self.cycle_combat_input_gated(forward),
            13 => {
                let step = if forward { 0.05 } else { -0.05 };
                c.r2_heavy_pressure_threshold =
                    (c.r2_heavy_pressure_threshold + step).clamp(0.25, 0.95);
            }
            14 => c.enable_analog_trigger_rowing = !c.enable_analog_trigger_rowing,
            15 => c.widescreen_rail_clearance = c.widescreen_rail_clearance.toggle(),
            16 => c.enable_modern_fps_aiming = !c.enable_modern_fps_aiming,
            17 => c.first_person_track_event_anim_head = !c.first_person_track_event_anim_head,
            _ => return Some(OptionsSoundCue::None),
        }
        None
    }

    fn adjust_game_value(&mut self, forward: bool) -> Option<OptionsSoundCue> {
        if (7..=11).contains(&self.selected_index) && !self.are_extra_options_visible() {
            return Some(OptionsSoundCue::None);
        }
        match self.selected_index {
            0 => {
                let g = &mut self.draft_config.game;
                g.action_difficulty = if forward {
                    g.action_difficulty.next()
                } else {
                    g.action_difficulty.prev()
                };
            }
            1 => {
                let g = &mut self.draft_config.game;
                g.riddle_difficulty = if forward {
                    g.riddle_difficulty.next()
                } else {
                    g.riddle_difficulty.prev()
                };
            }
            2 => self.draft_config.game.subtitles = !self.draft_config.game.subtitles,
            3 => {
                let g = &mut self.draft_config.game;
                g.bullet_multiplier = if forward {
                    g.bullet_multiplier.next()
                } else {
                    g.bullet_multiplier.prev()
                };
            }
            4 => self.draft_config.game.save_anywhere = !self.draft_config.game.save_anywhere,
            5 => {
                if !self.sh2ee_installed {
                    return Some(OptionsSoundCue::None);
                }
                self.draft_config.game.enable_delayed_fade_in =
                    !self.draft_config.game.enable_delayed_fade_in;
            }
            6 => return Some(OptionsSoundCue::LaunchTestRooms),
            7 => self.draft_config.game.auto_load = !self.draft_config.game.auto_load,
            8 => {
                let g = &mut self.draft_config.game;
                g.blood_color = if forward {
                    g.blood_color.next()
                } else {
                    g.blood_color.prev()
                };
            }
            9 => {
                self.draft_config.game.view_control = self.draft_config.game.view_control.toggle();
            }
            10 => {
                self.draft_config.game.retreat_turn = self.draft_config.game.retreat_turn.toggle();
            }
            11 => {
                let g = &mut self.draft_config.game;
                g.walk_run_control = if forward {
                    g.walk_run_control.next()
                } else {
                    g.walk_run_control.prev()
                };
            }
            12 => {
                self.draft_config.game.show_low_health_cross =
                    !self.draft_config.game.show_low_health_cross;
            }
            13 => self.cycle_loading_screen_style_gated(forward),
            _ => return Some(OptionsSoundCue::None),
        }
        None
    }

    fn adjust_debug_value(&mut self, forward: bool) -> Option<OptionsSoundCue> {
        match self.selected_index {
            0 => {
                let next_instant = self.draft_config.effective_loading_screen_style()
                    != LoadingScreenStyle::Instant;
                self.draft_config.debug.instant_room_transitions = next_instant;
                if !next_instant
                    && self.draft_config.game.loading_screen_style == LoadingScreenStyle::Instant
                {
                    self.draft_config.game.loading_screen_style =
                        LoadingScreenStyle::RetailFootstepsOriginal;
                }
            }
            1 => {
                let d = &mut self.draft_config.debug;
                let cur = d.min_loading_screen_seconds as i32;
                let step = if forward { 1 } else { -1 };
                d.min_loading_screen_seconds = (cur + step).clamp(0, 10) as u32;
            }
            2 => {
                self.draft_config.debug.require_press_to_continue =
                    !self.draft_config.debug.require_press_to_continue;
            }
            3 => return Some(OptionsSoundCue::LaunchLoadingTest),
            4 => return Some(OptionsSoundCue::LaunchTestRooms),
            5 => {
                self.draft_config.debug.show_collision_wireframe =
                    !self.draft_config.debug.show_collision_wireframe;
            }
            6 => {
                self.draft_config.debug.show_playtest_overlay =
                    !self.draft_config.debug.show_playtest_overlay;
            }
            7 => {
                self.draft_config.debug.enable_dev_console =
                    !self.draft_config.debug.enable_dev_console;
            }
            8 => {
                let mode = self.draft_config.debug.ending_tracker_mode;
                self.draft_config.debug.ending_tracker_mode =
                    if forward { mode.next() } else { mode.prev() };
            }
            9 => {
                self.draft_config.debug.enable_photo_mode =
                    !self.draft_config.debug.enable_photo_mode;
            }
            10 => {
                self.draft_config.debug.report_upload_enabled =
                    !self.draft_config.debug.report_upload_enabled;
            }
            11 => {
                self.draft_config.debug.crash_upload_enabled =
                    !self.draft_config.debug.crash_upload_enabled;
            }
            12 => {
                self.draft_config.debug.keep_local_reports_after_upload =
                    !self.draft_config.debug.keep_local_reports_after_upload;
            }
            _ => return Some(OptionsSoundCue::None),
        }
        None
    }
}
