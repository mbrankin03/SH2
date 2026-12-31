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
            5 => v.fog_quality = v.fog_quality.toggle(),
            6 => {
                let step = if forward { 5 } else { -5 };
                v.grain_intensity = (v.grain_intensity as i32 + step).clamp(0, 100) as u32;
            }
            7 => v.volumetric_light = !v.volumetric_light,
            8 => v.lens_flare = !v.lens_flare,
            9 => v.depth_of_field = !v.depth_of_field,
            10 => self.cycle_texture_quality_gated(forward),
            11 => return Some(OptionsSoundCue::LaunchFmvViewer),
            12 => {
                self.open_sub_screen(OptionsSubScreen::BrightnessCalibration);
                return Some(OptionsSoundCue::CursorMove);
            }
            13 => v.aces_tonemapping = !v.aces_tonemapping,
            14 => v.enable_water_reflections = !v.enable_water_reflections,
            15 => v.enable_oar_ripples = !v.enable_oar_ripples,
            17 => v.enable_enhanced_title_screen = !v.enable_enhanced_title_screen,
            19 => self.cycle_cutaway_quality_gated(forward),
            20 => {
                v.cutaway_aspect_mode = v.cutaway_aspect_mode.toggle();
            }
            21 => self.cycle_fmv_source_gated(forward),
            22 => self.cycle_water_quality_gated(forward),
            23 => v.enable_enhanced_rain = !v.enable_enhanced_rain,
            24 => v.enable_forward_fog_parallax = !v.enable_forward_fog_parallax,
            25 => v.contact_gtao = !v.contact_gtao,
            26 => {
                v.anti_aliasing = if forward {
                    v.anti_aliasing.next()
                } else {
                    v.anti_aliasing.prev()
                };
            }
            27 => self.cycle_film_grain_style_gated(forward),
            28 => v.hdr_output = !v.hdr_output,
            29 => {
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
            30 => {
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
            31 => v.oled_care_mode = !v.oled_care_mode,
            32 => v.oled_pillarbar_guard = !v.oled_pillarbar_guard,
            33 => {
                self.hdr_wizard_row = 0;
                self.sub_screen = OptionsSubScreen::HdrCalibrationWizard;
                return Some(OptionsSoundCue::CursorMove);
            }
            34 => v.clustered_lighting = !v.clustered_lighting,
            35 => v.font_renderer = v.font_renderer.toggle(),
            36 => {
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
            37 => {
                v.cutscene_border_mode = if forward {
                    v.cutscene_border_mode.next()
                } else {
                    v.cutscene_border_mode.prev()
                };
            }
            38 => {
                if self.draft_config.video.handheld_low_ram_mode {
                    self.draft_config.video.handheld_low_ram_mode = false;
                } else {
                    self.draft_config.apply_handheld_low_ram_profile();
                }
            }
            39 => {
                self.draft_config.video.modern_camera_fog_compensation =
                    !self.draft_config.video.modern_camera_fog_compensation;
            }
            40 => {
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
            // Live-applied via `original_config` on the first unpaused frame after closing Options:
            // `campaign_room/tick.rs:248-256` -> `step_campaign_orchestrator_if_unpaused()`
            // (`campaign_room/mod.rs:49`, calling `orch.outdoor_streamer.set_mode()`).
            41 => {
                v.outdoor_streaming_mode = if forward {
                    v.outdoor_streaming_mode.next()
                } else {
                    v.outdoor_streaming_mode.prev()
                };
            }
            // Live-applied via `original_config` in `combat_step.rs` & `clustered_lights.rs`
            // (both `combat_arena` and `campaign_room`). Requires `clustered_lighting == true`
            // to emit micro-point lights (`clustered_lights.rs:25-29`).
            42 => {
                v.enable_spark_flash_lights = !v.enable_spark_flash_lights;
            }
            // Live-applied via `menu_events/config_apply.rs::sync_fmv_config` -> `FmvPlaybackState`
            // (shipping + Campaign/Attract/Credits) and `FmvViewerState` (`dev-tools`).
            // `compute_fmv_post_filters` always forces `(0.0, 0.0)` on `VanillaPc` / non-HD streams.
            43 => {
                v.fmv_film_grain_enabled = !v.fmv_film_grain_enabled;
            }
            44 => {
                v.fmv_sharpen_level = if forward {
                    v.fmv_sharpen_level.next()
                } else {
                    v.fmv_sharpen_level.prev()
                };
            }
            45 => {
                v.ui_aspect_layout_mode = v.ui_aspect_layout_mode.toggle();
            }
            // Live-applied via `original_config` in `campaign_room` / `seamless_door.rs`.
            // Strictly forced `false` in `Ps2Authentic`, `Sh2ee`, and `handheld_low_ram_mode`.
            46 => {
                v.seamless_door_streaming = !v.seamless_door_streaming;
            }
            47 => {
                v.decouple_baked_vertex_lighting = !v.decouple_baked_vertex_lighting;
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
            2 => {
                self.draft_config.video.fog_quality = self.draft_config.video.fog_quality.toggle();
            }
            3 => {
                self.draft_config.video.volumetric_light =
                    !self.draft_config.video.volumetric_light;
            }
            4 => self.cycle_shadow_quality_gated(forward),
            5 => self.cycle_lighting_profile_gated(forward),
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
                if !self.sh2ee_installed {
                    return Some(OptionsSoundCue::None);
                }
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
            20 => {
                self.draft_config.video.font_renderer =
                    self.draft_config.video.font_renderer.toggle();
            }
            21 => {
                if !self.sh2ee_installed {
                    return Some(OptionsSoundCue::None);
                }
                self.draft_config.game.enable_sh2ee_world_fixes =
                    !self.draft_config.game.enable_sh2ee_world_fixes;
            }
            22 => {
                self.draft_config.game.enable_hit_reaction_springs =
                    !self.draft_config.game.enable_hit_reaction_springs;
            }
            23 => {
                self.draft_config.game.enable_corpse_ragdoll =
                    !self.draft_config.game.enable_corpse_ragdoll;
            }
            24 if self.audio_pack_status.both_detected() => self.cycle_audio_pack_gated(forward),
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
