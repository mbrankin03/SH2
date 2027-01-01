use super::super::{OptionsMenu, OptionsSoundCue, OptionsSubScreen};

impl OptionsMenu {
    pub(super) fn adjust_video_value(&mut self, forward: bool) -> Option<OptionsSoundCue> {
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
            4 => v.low_latency_mode = !v.low_latency_mode,
            5 => {
                let step = if forward { 5 } else { -5 };
                v.grain_intensity = (v.grain_intensity as i32 + step).clamp(0, 100) as u32;
            }
            6 => v.lens_flare = !v.lens_flare,
            7 => v.depth_of_field = !v.depth_of_field,
            8 => self.cycle_texture_quality_gated(forward),
            9 => return Some(OptionsSoundCue::LaunchFmvViewer),
            10 => {
                self.open_sub_screen(OptionsSubScreen::BrightnessCalibration);
                return Some(OptionsSoundCue::CursorMove);
            }
            11 => v.aces_tonemapping = !v.aces_tonemapping,
            12 => v.enable_water_reflections = !v.enable_water_reflections,
            13 => v.enable_oar_ripples = !v.enable_oar_ripples,
            15 => v.enable_enhanced_title_screen = !v.enable_enhanced_title_screen,
            17 => self.cycle_cutaway_quality_gated(forward),
            18 => {
                v.cutaway_aspect_mode = v.cutaway_aspect_mode.toggle();
            }
            19 => self.cycle_fmv_source_gated(forward),
            20 => self.cycle_water_quality_gated(forward),
            21 => v.enable_enhanced_rain = !v.enable_enhanced_rain,
            22 => v.enable_forward_fog_parallax = !v.enable_forward_fog_parallax,
            23 => {
                v.anti_aliasing = if forward {
                    v.anti_aliasing.next()
                } else {
                    v.anti_aliasing.prev()
                };
            }
            24 => self.cycle_film_grain_style_gated(forward),
            25 => v.hdr_output = !v.hdr_output,
            26 => {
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
            27 => {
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
            28 => v.oled_care_mode = !v.oled_care_mode,
            29 => v.oled_pillarbar_guard = !v.oled_pillarbar_guard,
            30 => {
                self.hdr_wizard_row = 0;
                self.sub_screen = OptionsSubScreen::HdrCalibrationWizard;
                return Some(OptionsSoundCue::CursorMove);
            }
            31 => v.font_renderer = v.font_renderer.toggle(),
            32 => {
                let mut next = if forward {
                    v.cutscene_widescreen_mode.next()
                } else {
                    v.cutscene_widescreen_mode.prev()
                };
                if !self.sh2ee_installed && next == sh2_core::CutsceneWidescreenMode::Sh2eeZoom16x9
                {
                    next = if forward { next.next() } else { next.prev() };
                }
                v.cutscene_widescreen_mode = next;
            }
            33 => {
                v.cutscene_border_mode = if forward {
                    v.cutscene_border_mode.next()
                } else {
                    v.cutscene_border_mode.prev()
                };
            }
            34 => {
                if self.draft_config.video.handheld_low_ram_mode {
                    self.draft_config.video.handheld_low_ram_mode = false;
                } else {
                    self.draft_config.apply_handheld_low_ram_profile();
                }
            }
            35 => {
                self.draft_config.video.modern_camera_fog_compensation =
                    !self.draft_config.video.modern_camera_fog_compensation;
            }
            36 => {
                if !self.display_monitors.is_empty() {
                    let cur_name = self
                        .draft_config
                        .video
                        .display_monitor
                        .as_deref()
                        .unwrap_or("Auto (Primary)");
                    let cur_idx = self
                        .display_monitors
                        .iter()
                        .position(|m| m == cur_name)
                        .unwrap_or(0);
                    let next_idx = if forward {
                        (cur_idx + 1) % self.display_monitors.len()
                    } else if cur_idx == 0 {
                        self.display_monitors.len() - 1
                    } else {
                        cur_idx - 1
                    };
                    let chosen = &self.display_monitors[next_idx];
                    self.draft_config.video.display_monitor = if chosen == "Auto (Primary)" {
                        None
                    } else {
                        Some(chosen.clone())
                    };
                }
            }
            37 => {
                v.outdoor_streaming_mode = if forward {
                    v.outdoor_streaming_mode.next()
                } else {
                    v.outdoor_streaming_mode.prev()
                };
            }
            38 => {
                v.fmv_film_grain_enabled = !v.fmv_film_grain_enabled;
            }
            39 => {
                v.fmv_sharpen_level = if forward {
                    v.fmv_sharpen_level.next()
                } else {
                    v.fmv_sharpen_level.prev()
                };
            }
            40 => {
                v.ui_aspect_layout_mode = v.ui_aspect_layout_mode.toggle();
            }
            41 => {
                v.seamless_door_streaming = !v.seamless_door_streaming;
            }
            _ => return Some(OptionsSoundCue::None),
        }
        None
    }

    pub(super) fn adjust_enhanced_value(&mut self, forward: bool) -> Option<OptionsSoundCue> {
        match self.selected_index {
            0 => {
                self.cycle_enhanced_preset_gated(forward);
            }
            1 => self.cycle_texture_quality_gated(forward),
            2 => self.cycle_shadow_quality_gated(forward),
            3 => self.cycle_lighting_profile_gated(forward),
            4 => {
                self.draft_config.audio.spatial_audio_mode =
                    self.draft_config.audio.spatial_audio_mode.toggle();
            }
            5 => {
                self.draft_config.audio.enable_acoustic_occlusion =
                    !self.draft_config.audio.enable_acoustic_occlusion;
            }
            6 => {
                self.draft_config.audio.enable_restored_cut_audio =
                    !self.draft_config.audio.enable_restored_cut_audio;
            }
            7 => {
                let c = &mut self.draft_config.controls;
                c.default_camera_mode = if forward {
                    c.default_camera_mode.next()
                } else {
                    c.default_camera_mode.prev()
                };
            }
            8 => {
                self.draft_config.game.enable_secondary_physics =
                    !self.draft_config.game.enable_secondary_physics;
            }
            9 => {
                self.draft_config.video.aces_tonemapping =
                    !self.draft_config.video.aces_tonemapping;
            }
            10 => {
                self.draft_config.audio.enable_dynamic_room_acoustics =
                    !self.draft_config.audio.enable_dynamic_room_acoustics;
            }
            11 => {
                self.draft_config.game.enable_unlimited_save_slots =
                    !self.draft_config.game.enable_unlimited_save_slots;
            }
            12 => {
                self.draft_config.game.enable_quicksave_autosave =
                    !self.draft_config.game.enable_quicksave_autosave;
            }
            13 => {
                self.draft_config.game.enable_save_thumbnails =
                    !self.draft_config.game.enable_save_thumbnails;
            }
            14 => {
                self.draft_config.game.enable_free_item_orbit =
                    !self.draft_config.game.enable_free_item_orbit;
            }
            15 => {
                if !self.sh2ee_installed {
                    return Some(OptionsSoundCue::None);
                }
                self.draft_config.game.enable_cutscene_unequip =
                    !self.draft_config.game.enable_cutscene_unequip;
            }
            16 => {
                self.draft_config.game.enable_foot_ik = !self.draft_config.game.enable_foot_ik;
            }
            17 => {
                self.draft_config.game.enable_persistent_blood_decals =
                    !self.draft_config.game.enable_persistent_blood_decals;
            }
            18 => {
                self.draft_config.video.font_renderer =
                    self.draft_config.video.font_renderer.toggle();
            }
            19 => {
                if !self.sh2ee_installed {
                    return Some(OptionsSoundCue::None);
                }
                self.draft_config.game.enable_sh2ee_world_fixes =
                    !self.draft_config.game.enable_sh2ee_world_fixes;
            }
            20 => {
                self.draft_config.game.enable_hit_reaction_springs =
                    !self.draft_config.game.enable_hit_reaction_springs;
            }
            21 => {
                self.draft_config.game.enable_corpse_ragdoll =
                    !self.draft_config.game.enable_corpse_ragdoll;
            }
            22 if self.audio_pack_status.both_detected() => self.cycle_audio_pack_gated(forward),
            idx if idx == self.enhanced_credits_row_index() => {
                self.open_credits_attribution();
                return Some(OptionsSoundCue::CursorMove);
            }
            idx if Some(idx) == self.enhanced_sh2ee_action_row_index() => {
                return Some(self.import_sh2ee_d3d8_ini());
            }
            _ => return Some(OptionsSoundCue::None),
        }
        None
    }
}
