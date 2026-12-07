use super::super::{OptionsMenu, OptionsSoundCue, OptionsSubScreen, OptionsTab};
use sh2_core::config::{ps2_level_to_volume_gain, volume_gain_to_ps2_level, PS2_VOLUME_MAX_LEVEL};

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

    fn adjust_video_value(&mut self, forward: bool) -> Option<OptionsSoundCue> {
        let v = &mut self.draft_config.video;
        match self.selected_index {
            0 => {
                v.resolution = if forward {
                    v.resolution.next()
                } else {
                    v.resolution.prev()
                };
            }
            1 => {
                v.display_mode = if forward {
                    v.display_mode.next()
                } else {
                    v.display_mode.prev()
                };
            }
            2 => v.vsync = !v.vsync,
            3 => {
                v.framerate_cap = if forward {
                    v.framerate_cap.next()
                } else {
                    v.framerate_cap.prev()
                };
            }
            4 => v.fog_quality = v.fog_quality.toggle(),
            5 => {
                let step = if forward { 5 } else { -5 };
                v.grain_intensity = (v.grain_intensity as i32 + step).clamp(0, 100) as u32;
            }
            6 => v.volumetric_light = !v.volumetric_light,
            7 => v.lens_flare = !v.lens_flare,
            8 => v.depth_of_field = !v.depth_of_field,
            9 => {
                v.texture_quality = if forward {
                    v.texture_quality.next()
                } else {
                    v.texture_quality.prev()
                };
            }
            10 => return Some(OptionsSoundCue::LaunchFmvViewer),
            11 => {
                self.open_sub_screen(OptionsSubScreen::BrightnessCalibration);
                return Some(OptionsSoundCue::CursorMove);
            }
            12 => v.aces_tonemapping = !v.aces_tonemapping,
            13 => v.enable_water_reflections = !v.enable_water_reflections,
            14 => v.enable_oar_ripples = !v.enable_oar_ripples,
            16 => v.enable_enhanced_title_screen = !v.enable_enhanced_title_screen,
            18 => {
                v.cutaway_quality = if forward {
                    v.cutaway_quality.next()
                } else {
                    v.cutaway_quality.prev()
                };
            }
            19 => {
                v.cutaway_aspect_mode = v.cutaway_aspect_mode.toggle();
            }
            20 => {
                v.fmv_source = if forward {
                    v.fmv_source.next()
                } else {
                    v.fmv_source.prev()
                };
            }
            21 => {
                v.water_quality = if forward {
                    v.water_quality.next()
                } else {
                    v.water_quality.prev()
                };
            }
            22 => v.enable_enhanced_rain = !v.enable_enhanced_rain,
            23 => v.enable_forward_fog_parallax = !v.enable_forward_fog_parallax,
            24 => v.contact_gtao = !v.contact_gtao,
            25 => {
                v.anti_aliasing = if forward {
                    v.anti_aliasing.next()
                } else {
                    v.anti_aliasing.prev()
                };
            }
            26 => {
                v.film_grain_style = if forward {
                    v.film_grain_style.next()
                } else {
                    v.film_grain_style.prev()
                };
            }
            27 => v.hdr_output = !v.hdr_output,
            28 => {
                use sh2_core::config::video::{
                    HDR_PEAK_NITS_MAX, HDR_PEAK_NITS_MIN, HDR_PEAK_NITS_STEP,
                };
                v.hdr_peak_nits = if forward {
                    (v.hdr_peak_nits + HDR_PEAK_NITS_STEP).min(HDR_PEAK_NITS_MAX)
                } else {
                    v.hdr_peak_nits
                        .saturating_sub(HDR_PEAK_NITS_STEP)
                        .max(HDR_PEAK_NITS_MIN)
                };
            }
            29 => {
                use sh2_core::config::video::{
                    HDR_PAPER_WHITE_MAX, HDR_PAPER_WHITE_MIN, HDR_PAPER_WHITE_STEP,
                };
                v.hdr_paper_white_nits = if forward {
                    (v.hdr_paper_white_nits + HDR_PAPER_WHITE_STEP).min(HDR_PAPER_WHITE_MAX)
                } else {
                    v.hdr_paper_white_nits
                        .saturating_sub(HDR_PAPER_WHITE_STEP)
                        .max(HDR_PAPER_WHITE_MIN)
                };
            }
            30 => v.oled_care_mode = !v.oled_care_mode,
            31 => v.oled_pillarbar_guard = !v.oled_pillarbar_guard,
            32 => {
                self.hdr_wizard_row = 0;
                self.sub_screen = OptionsSubScreen::HdrCalibrationWizard;
                return Some(OptionsSoundCue::CursorMove);
            }
            33 => v.clustered_lighting = !v.clustered_lighting,
            _ => return Some(OptionsSoundCue::None),
        }
        None
    }

    fn adjust_enhanced_value(&mut self, forward: bool) -> Option<OptionsSoundCue> {
        match self.selected_index {
            0 => {
                let current = self.draft_config.detect_enhanced_preset();
                let next = if forward {
                    current.next_selectable()
                } else {
                    current.prev_selectable()
                };
                self.draft_config.apply_enhanced_preset(next);
            }
            1 => {
                let v = &mut self.draft_config.video;
                v.texture_quality = if forward {
                    v.texture_quality.next()
                } else {
                    v.texture_quality.prev()
                };
            }
            2 => {
                self.draft_config.video.fog_quality = self.draft_config.video.fog_quality.toggle();
            }
            3 => {
                self.draft_config.video.volumetric_light =
                    !self.draft_config.video.volumetric_light;
            }
            4 => {
                let v = &mut self.draft_config.video;
                v.shadow_quality = if forward {
                    v.shadow_quality.next()
                } else {
                    v.shadow_quality.prev()
                };
            }
            5 => {
                let v = &mut self.draft_config.video;
                v.lighting_profile = if forward {
                    v.lighting_profile.next()
                } else {
                    v.lighting_profile.prev()
                };
            }
            6 => {
                self.draft_config.audio.spatial_audio_mode =
                    self.draft_config.audio.spatial_audio_mode.toggle();
            }
            7 => {
                self.draft_config.audio.enable_acoustic_occlusion =
                    !self.draft_config.audio.enable_acoustic_occlusion;
            }
            8 => {
                self.draft_config.audio.enable_restored_cut_audio =
                    !self.draft_config.audio.enable_restored_cut_audio;
            }
            9 => {
                let c = &mut self.draft_config.controls;
                c.default_camera_mode = if forward {
                    c.default_camera_mode.next()
                } else {
                    c.default_camera_mode.prev()
                };
            }
            10 => {
                self.draft_config.game.enable_secondary_physics =
                    !self.draft_config.game.enable_secondary_physics;
            }
            11 => {
                self.draft_config.video.aces_tonemapping =
                    !self.draft_config.video.aces_tonemapping;
            }
            12 => {
                self.draft_config.audio.enable_dynamic_room_acoustics =
                    !self.draft_config.audio.enable_dynamic_room_acoustics;
            }
            13 => {
                self.draft_config.game.enable_unlimited_save_slots =
                    !self.draft_config.game.enable_unlimited_save_slots;
            }
            14 => {
                self.draft_config.game.enable_quicksave_autosave =
                    !self.draft_config.game.enable_quicksave_autosave;
            }
            15 => {
                self.draft_config.game.enable_save_thumbnails =
                    !self.draft_config.game.enable_save_thumbnails;
            }
            16 => {
                self.draft_config.game.enable_free_item_orbit =
                    !self.draft_config.game.enable_free_item_orbit;
            }
            17 => {
                self.draft_config.game.enable_cutscene_unequip =
                    !self.draft_config.game.enable_cutscene_unequip;
            }
            18 => {
                self.draft_config.game.enable_foot_ik = !self.draft_config.game.enable_foot_ik;
            }
            19 => {
                self.draft_config.game.enable_persistent_blood_decals =
                    !self.draft_config.game.enable_persistent_blood_decals;
            }
            20 if self.audio_pack_status.both_detected() => {
                let a = &mut self.draft_config.audio;
                a.audio_pack_source = if forward {
                    a.audio_pack_source.next()
                } else {
                    a.audio_pack_source.prev()
                };
            }
            _ => return Some(OptionsSoundCue::None),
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
            11 if self.audio_pack_status.both_detected() => {
                a.audio_pack_source = if forward {
                    a.audio_pack_source.next()
                } else {
                    a.audio_pack_source.prev()
                };
            }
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
            12 => {
                c.combat_input_mode = if forward {
                    c.combat_input_mode.next()
                } else {
                    c.combat_input_mode.prev()
                };
            }
            13 => {
                let step = if forward { 0.05 } else { -0.05 };
                c.r2_heavy_pressure_threshold =
                    (c.r2_heavy_pressure_threshold + step).clamp(0.25, 0.95);
            }
            14 => c.enable_analog_trigger_rowing = !c.enable_analog_trigger_rowing,
            15 => c.widescreen_rail_clearance = c.widescreen_rail_clearance.toggle(),
            16 => {
                c.intra_room_warp_policy = if forward {
                    c.intra_room_warp_policy.next()
                } else {
                    c.intra_room_warp_policy.prev()
                };
            }
            _ => return Some(OptionsSoundCue::None),
        }
        None
    }

    fn adjust_game_value(&mut self, forward: bool) -> Option<OptionsSoundCue> {
        let g = &mut self.draft_config.game;
        match self.selected_index {
            0 => {
                g.action_difficulty = if forward {
                    g.action_difficulty.next()
                } else {
                    g.action_difficulty.prev()
                };
            }
            1 => {
                g.riddle_difficulty = if forward {
                    g.riddle_difficulty.next()
                } else {
                    g.riddle_difficulty.prev()
                };
            }
            2 => g.subtitles = !g.subtitles,
            3 => {
                g.language = if forward {
                    g.language.next()
                } else {
                    g.language.prev()
                };
            }
            4 => {
                g.bullet_multiplier = if forward {
                    g.bullet_multiplier.next()
                } else {
                    g.bullet_multiplier.prev()
                };
            }
            5 => g.save_anywhere = !g.save_anywhere,
            6 => g.enable_delayed_fade_in = !g.enable_delayed_fade_in,
            7 => return Some(OptionsSoundCue::LaunchTestRooms),
            8 => g.auto_load = !g.auto_load,
            9 => {
                g.blood_color = if forward {
                    g.blood_color.next()
                } else {
                    g.blood_color.prev()
                };
            }
            10 => g.view_control = g.view_control.toggle(),
            11 => g.retreat_turn = g.retreat_turn.toggle(),
            12 => {
                g.walk_run_control = if forward {
                    g.walk_run_control.next()
                } else {
                    g.walk_run_control.prev()
                };
            }
            13 => g.show_low_health_cross = !g.show_low_health_cross,
            _ => return Some(OptionsSoundCue::None),
        }
        None
    }

    fn adjust_debug_value(&mut self, forward: bool) -> Option<OptionsSoundCue> {
        let d = &mut self.draft_config.debug;
        match self.selected_index {
            0 => d.instant_room_transitions = !d.instant_room_transitions,
            1 => {
                let cur = d.min_loading_screen_seconds as i32;
                let step = if forward { 1 } else { -1 };
                d.min_loading_screen_seconds = (cur + step).clamp(0, 10) as u32;
            }
            2 => d.require_press_to_continue = !d.require_press_to_continue,
            3 => return Some(OptionsSoundCue::LaunchLoadingTest),
            4 => return Some(OptionsSoundCue::LaunchTestRooms),
            5 => d.show_collision_wireframe = !d.show_collision_wireframe,
            6 => d.show_playtest_overlay = !d.show_playtest_overlay,
            7 => d.enable_dev_console = !d.enable_dev_console,
            _ => return Some(OptionsSoundCue::None),
        }
        None
    }
}
