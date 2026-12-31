//! Atomic `EnhancedPreset` application and detection across all config sections.

use super::{
    AntiAliasingMode, AppConfig, AudioPackPreference, CameraCyclePreset, CombatInputMode,
    CutawayQuality, EnhancedPreset, FilmGrainStyle, FmvCutsceneSource, FmvSharpenLevel, FogQuality,
    GameplayCameraMode, LightingProfile, LoadingScreenStyle, OutdoorStreamingMode,
    ShadowQualityMode, SpatialAudioMode, UiAspectLayoutMode, UiFontRenderer, WaterQualityMode,
    WorldTextureQuality,
};

impl AppConfig {
    /// Applies one of the 3 full version presets (`Ps2Authentic`, `Sh2ee`, `NativeEnhanced`) across
    /// all enhanced video, audio, and camera toggles in a single atomic operation.
    pub fn apply_enhanced_preset(&mut self, preset: EnhancedPreset) {
        match preset {
            EnhancedPreset::Ps2Authentic => {
                self.video.handheld_low_ram_mode = false;
                self.video.low_latency_mode = false;
                self.video.texture_quality = WorldTextureQuality::OriginalPs2;
                self.video.cutaway_quality = CutawayQuality::OriginalPs2;
                self.video.cutaway_aspect_mode = crate::cutaway::CutawayAspectMode::Fit4x3Pillarbox;
                self.video.fog_quality = FogQuality::ClassicPs2;
                self.video.volumetric_light = false;
                self.video.shadow_quality = ShadowQualityMode::ClassicPs2Stencil;
                self.video.lighting_profile = LightingProfile::Ps2Authentic;
                self.video.outdoor_streaming_mode = OutdoorStreamingMode::ClassicPs2LoadBg2x2;
                self.video.seamless_door_streaming = false;
                self.video.aces_tonemapping = false;
                self.video.water_quality = WaterQualityMode::ClassicPs2;
                self.video.enable_water_reflections = false;
                self.video.enable_oar_ripples = false;
                self.video.enable_spark_flash_lights = false;
                self.video.enable_enhanced_rain = false;
                self.video.enable_enhanced_title_screen = false;
                self.video.enable_forward_fog_parallax = false;
                self.video.modern_camera_fog_compensation = false;
                self.video.contact_gtao = false;
                self.video.clustered_lighting = false;
                self.video.decouple_baked_vertex_lighting = false;
                self.video.anti_aliasing = AntiAliasingMode::Off;
                self.video.film_grain_style = FilmGrainStyle::Ps2Classic448p;
                self.video.hdr_output = false;
                self.video.oled_care_mode = false;
                self.video.oled_pillarbar_guard = false;
                self.video.fmv_source = FmvCutsceneSource::VanillaPc;
                self.video.fmv_film_grain_enabled = false;
                self.video.fmv_sharpen_level = FmvSharpenLevel::Off;
                self.video.font_renderer = UiFontRenderer::AuthenticBitmap;
                self.video.ui_aspect_layout_mode = UiAspectLayoutMode::Authentic4x3Pillarbox;
                self.video.cutscene_widescreen_mode =
                    crate::cutscene::CutsceneWidescreenMode::Pillarbox4x3;
                self.video.cutscene_border_mode = crate::cutscene::CutsceneBorderMode::Enabled;
                self.video.grain_intensity = 100;
                self.audio.spatial_audio_mode = SpatialAudioMode::ClassicPs2Stereo;
                self.audio.enable_acoustic_occlusion = false;
                self.audio.enable_dynamic_room_acoustics = false;
                self.audio.enable_restored_cut_audio = false;
                self.audio.enable_chainsaw_sound_fix = false;
                self.audio.enable_double_footstep_fix = false;
                self.audio.audio_pack_source = AudioPackPreference::Ps2Original;
                self.controls.default_camera_mode = GameplayCameraMode::ClassicPs2Rail;
                self.controls.camera_cycle_preset = CameraCyclePreset::ClassicOnly;
                self.controls.widescreen_rail_clearance =
                    crate::widescreen_rail::WidescreenClearanceMode::Authentic4x3Crt;
                self.controls.enable_analog_trigger_rowing = false;
                self.controls.combat_input_mode = CombatInputMode::Ps2Pressure;
                self.controls.enable_modern_fps_aiming = false;
                self.controls.first_person_track_event_anim_head = false;
                self.game.enable_delayed_fade_in = false;
                self.game.enable_secondary_physics = false;
                self.game.enable_sh2ee_world_fixes = false;
                self.game.enable_unlimited_save_slots = false;
                self.game.enable_quicksave_autosave = false;
                self.game.enable_save_thumbnails = false;
                self.game.enable_free_item_orbit = false;
                self.game.enable_cutscene_unequip = false;
                self.game.enable_foot_ik = false;
                self.game.enable_hit_reaction_springs = false;
                self.game.enable_corpse_ragdoll = false;
                self.game.enable_persistent_blood_decals = false;
                self.game.show_low_health_cross = false;
                self.game.loading_screen_style = LoadingScreenStyle::RetailFootstepsOriginal;
                self.debug.instant_room_transitions = false;
                self.debug.enable_dev_console = false;
                self.debug.enable_photo_mode = false;
                self.debug.report_upload_enabled = false;
                self.debug.crash_upload_enabled = false;
            }
            EnhancedPreset::Sh2ee => {
                self.video.handheld_low_ram_mode = false;
                self.video.low_latency_mode = false;
                self.video.texture_quality = WorldTextureQuality::Sh2eeHd;
                self.video.cutaway_quality = CutawayQuality::Sh2eeHd;
                self.video.cutaway_aspect_mode =
                    crate::cutaway::CutawayAspectMode::Fill16x9WidescreenCrop;
                self.video.fog_quality = FogQuality::ClassicPs2;
                self.video.volumetric_light = false;
                self.video.shadow_quality = ShadowQualityMode::EnhancedEditionSoft;
                self.video.lighting_profile = LightingProfile::EnhancedEdition;
                self.video.outdoor_streaming_mode = OutdoorStreamingMode::ClassicPs2LoadBg2x2;
                self.video.seamless_door_streaming = false;
                self.video.aces_tonemapping = false;
                self.video.water_quality = WaterQualityMode::EnhancedEdition;
                self.video.enable_water_reflections = false;
                self.video.enable_oar_ripples = false;
                self.video.enable_spark_flash_lights = false;
                self.video.enable_enhanced_rain = true;
                self.video.enable_enhanced_title_screen = true;
                self.video.enable_forward_fog_parallax = false;
                self.video.modern_camera_fog_compensation = false;
                self.video.contact_gtao = false;
                self.video.clustered_lighting = false;
                self.video.decouple_baked_vertex_lighting = false;
                self.video.anti_aliasing = AntiAliasingMode::Off;
                self.video.film_grain_style = FilmGrainStyle::Sh2EeNative128px;
                self.video.fmv_source = FmvCutsceneSource::Enhanced1080p60;
                self.video.fmv_film_grain_enabled = false;
                self.video.fmv_sharpen_level = FmvSharpenLevel::Off;
                self.video.font_renderer = UiFontRenderer::AuthenticBitmap;
                self.video.ui_aspect_layout_mode = UiAspectLayoutMode::Authentic4x3Pillarbox;
                self.video.cutscene_widescreen_mode =
                    crate::cutscene::CutsceneWidescreenMode::Sh2eeZoom16x9;
                self.video.cutscene_border_mode = crate::cutscene::CutsceneBorderMode::Auto;
                self.audio.spatial_audio_mode = SpatialAudioMode::ClassicPs2Stereo;
                self.audio.enable_acoustic_occlusion = false;
                self.audio.enable_dynamic_room_acoustics = false;
                self.audio.enable_restored_cut_audio = true;
                self.audio.enable_chainsaw_sound_fix = true;
                self.audio.enable_double_footstep_fix = true;
                self.audio.audio_pack_source = AudioPackPreference::Sh2eeLossless;
                self.controls.default_camera_mode = GameplayCameraMode::ClassicPs2Rail;
                self.controls.camera_cycle_preset = CameraCyclePreset::ClassicOnly;
                self.controls.widescreen_rail_clearance =
                    crate::widescreen_rail::WidescreenClearanceMode::DynamicAspectScaled;
                self.controls.enable_analog_trigger_rowing = false;
                self.controls.combat_input_mode = CombatInputMode::Sh2eeTapHold;
                self.controls.enable_modern_fps_aiming = false;
                self.controls.first_person_track_event_anim_head = false;
                self.game.enable_delayed_fade_in = true;
                self.game.enable_secondary_physics = false;
                self.game.enable_sh2ee_world_fixes = true;
                self.game.enable_unlimited_save_slots = false;
                self.game.enable_quicksave_autosave = false;
                self.game.enable_save_thumbnails = false;
                self.game.enable_free_item_orbit = false;
                self.game.enable_cutscene_unequip = true;
                self.game.enable_foot_ik = false;
                self.game.enable_hit_reaction_springs = false;
                self.game.enable_corpse_ragdoll = false;
                self.game.enable_persistent_blood_decals = false;
                self.game.show_low_health_cross = true;
                self.game.loading_screen_style = LoadingScreenStyle::RetailFootstepsSh2eeHd;
                self.debug.instant_room_transitions = false;
                self.debug.enable_dev_console = false;
                self.debug.enable_photo_mode = false;
                self.debug.report_upload_enabled = false;
                self.debug.crash_upload_enabled = false;
            }
            EnhancedPreset::NativeEnhanced => {
                self.video.handheld_low_ram_mode = false;
                self.video.low_latency_mode = true;
                self.video.texture_quality = WorldTextureQuality::Ai4kMaster;
                self.video.cutaway_quality = CutawayQuality::Ai4kMaster;
                self.video.cutaway_aspect_mode =
                    crate::cutaway::CutawayAspectMode::Fill16x9WidescreenCrop;
                self.video.fog_quality = FogQuality::ModernVolumetric;
                self.video.volumetric_light = true;
                self.video.shadow_quality = ShadowQualityMode::NativePcss;
                self.video.lighting_profile = LightingProfile::NativeEnhanced;
                self.video.outdoor_streaming_mode = OutdoorStreamingMode::NativeWholeTown;
                self.video.seamless_door_streaming = false;
                self.video.aces_tonemapping = false;
                self.video.water_quality = WaterQualityMode::NativeEnhanced;
                self.video.enable_water_reflections = true;
                self.video.enable_oar_ripples = true;
                self.video.enable_spark_flash_lights = true;
                self.video.enable_enhanced_rain = true;
                self.video.enable_enhanced_title_screen = true;
                self.video.enable_forward_fog_parallax = true;
                self.video.modern_camera_fog_compensation = true;
                self.video.contact_gtao = false;
                self.video.clustered_lighting = true;
                self.video.decouple_baked_vertex_lighting = false;
                self.video.anti_aliasing = AntiAliasingMode::Msaa4x;
                self.video.film_grain_style = FilmGrainStyle::Sh2EeVirtualScaled;
                self.video.fmv_source = FmvCutsceneSource::Auto;
                self.video.fmv_film_grain_enabled = true;
                self.video.fmv_sharpen_level = FmvSharpenLevel::Soft;
                self.video.font_renderer = UiFontRenderer::HdVectorPalatino;
                self.video.ui_aspect_layout_mode = UiAspectLayoutMode::ResponsiveWidescreen;
                self.video.cutscene_widescreen_mode =
                    crate::cutscene::CutsceneWidescreenMode::UltrawideHorPlusSmartCull;
                self.video.cutscene_border_mode = crate::cutscene::CutsceneBorderMode::Auto;
                self.audio.spatial_audio_mode = SpatialAudioMode::BinauralHrtf;
                self.audio.enable_acoustic_occlusion = true;
                self.audio.enable_dynamic_room_acoustics = true;
                self.audio.enable_restored_cut_audio = true;
                self.audio.enable_chainsaw_sound_fix = true;
                self.audio.enable_double_footstep_fix = true;
                self.audio.audio_pack_source = AudioPackPreference::Auto;
                self.controls.default_camera_mode = GameplayCameraMode::OverTheShoulder;
                self.controls.camera_cycle_preset = CameraCyclePreset::AllThree;
                self.controls.widescreen_rail_clearance =
                    crate::widescreen_rail::WidescreenClearanceMode::DynamicAspectScaled;
                self.controls.enable_analog_trigger_rowing = true;
                self.controls.combat_input_mode = CombatInputMode::NativeZeroLatency;
                self.controls.enable_modern_fps_aiming = true;
                self.controls.first_person_track_event_anim_head = true;
                self.game.enable_delayed_fade_in = true;
                self.game.enable_secondary_physics = true;
                self.game.enable_sh2ee_world_fixes = true;
                self.game.enable_unlimited_save_slots = true;
                self.game.enable_quicksave_autosave = true;
                self.game.enable_save_thumbnails = true;
                self.game.enable_free_item_orbit = true;
                self.game.enable_cutscene_unequip = true;
                self.game.enable_foot_ik = true;
                self.game.enable_hit_reaction_springs = false;
                self.game.enable_corpse_ragdoll = false;
                self.game.enable_persistent_blood_decals = true;
                self.game.show_low_health_cross = true;
                self.game.loading_screen_style = LoadingScreenStyle::RetailFootstepsSh2eeHd;
                self.debug.instant_room_transitions = false;
            }
            EnhancedPreset::Custom => {}
        }
    }

    /// Inspects all enhanced toggles and returns the matching [`EnhancedPreset`], or
    /// [`EnhancedPreset::Custom`] if the user has mixed individual settings.
    #[must_use]
    pub fn detect_enhanced_preset(&self) -> EnhancedPreset {
        let is_ps2 = self.video.texture_quality == WorldTextureQuality::OriginalPs2
            && !self.video.low_latency_mode
            && self.video.cutaway_quality == CutawayQuality::OriginalPs2
            && self.video.cutaway_aspect_mode == crate::cutaway::CutawayAspectMode::Fit4x3Pillarbox
            && self.video.fog_quality == FogQuality::ClassicPs2
            && !self.video.volumetric_light
            && self.video.shadow_quality == ShadowQualityMode::ClassicPs2Stencil
            && self.video.lighting_profile == LightingProfile::Ps2Authentic
            && self.video.outdoor_streaming_mode == OutdoorStreamingMode::ClassicPs2LoadBg2x2
            && !self.video.seamless_door_streaming
            && !self.video.aces_tonemapping
            && self.video.water_quality == WaterQualityMode::ClassicPs2
            && !self.video.enable_water_reflections
            && !self.video.enable_oar_ripples
            && !self.video.enable_spark_flash_lights
            && !self.video.enable_enhanced_rain
            && !self.video.enable_enhanced_title_screen
            && !self.video.enable_forward_fog_parallax
            && !self.video.modern_camera_fog_compensation
            && !self.video.contact_gtao
            && !self.video.clustered_lighting
            && !self.video.decouple_baked_vertex_lighting
            && self.video.anti_aliasing == AntiAliasingMode::Off
            && self.video.film_grain_style == FilmGrainStyle::Ps2Classic448p
            && self.video.fmv_source == FmvCutsceneSource::VanillaPc
            && !self.video.fmv_film_grain_enabled
            && self.video.fmv_sharpen_level == FmvSharpenLevel::Off
            && self.video.font_renderer == UiFontRenderer::AuthenticBitmap
            && self.video.ui_aspect_layout_mode == UiAspectLayoutMode::Authentic4x3Pillarbox
            && self.video.cutscene_widescreen_mode
                == crate::cutscene::CutsceneWidescreenMode::Pillarbox4x3
            && self.video.cutscene_border_mode == crate::cutscene::CutsceneBorderMode::Enabled
            && self.controls.widescreen_rail_clearance
                == crate::widescreen_rail::WidescreenClearanceMode::Authentic4x3Crt
            && self.audio.spatial_audio_mode == SpatialAudioMode::ClassicPs2Stereo
            && !self.audio.enable_acoustic_occlusion
            && !self.audio.enable_dynamic_room_acoustics
            && !self.audio.enable_restored_cut_audio
            && !self.audio.enable_chainsaw_sound_fix
            && !self.audio.enable_double_footstep_fix
            && self.controls.default_camera_mode == GameplayCameraMode::ClassicPs2Rail
            && !self.controls.enable_analog_trigger_rowing
            && self.controls.combat_input_mode == CombatInputMode::Ps2Pressure
            && !self.game.enable_delayed_fade_in
            && !self.game.enable_secondary_physics
            && !self.game.enable_sh2ee_world_fixes
            && !self.game.enable_unlimited_save_slots
            && !self.game.enable_quicksave_autosave
            && !self.game.enable_save_thumbnails
            && !self.game.enable_free_item_orbit
            && !self.game.enable_cutscene_unequip
            && !self.game.enable_foot_ik
            && !self.game.enable_hit_reaction_springs
            && !self.game.enable_corpse_ragdoll
            && !self.game.enable_persistent_blood_decals
            && !self.game.show_low_health_cross
            && self.effective_loading_screen_style() == LoadingScreenStyle::RetailFootstepsOriginal;
        if is_ps2 {
            return EnhancedPreset::Ps2Authentic;
        }

        let is_sh2ee = self.video.texture_quality == WorldTextureQuality::Sh2eeHd
            && !self.video.low_latency_mode
            && self.video.cutaway_quality == CutawayQuality::Sh2eeHd
            && self.video.cutaway_aspect_mode
                == crate::cutaway::CutawayAspectMode::Fill16x9WidescreenCrop
            && self.video.fog_quality == FogQuality::ClassicPs2
            && !self.video.volumetric_light
            && self.video.shadow_quality == ShadowQualityMode::EnhancedEditionSoft
            && self.video.lighting_profile == LightingProfile::EnhancedEdition
            && self.video.outdoor_streaming_mode == OutdoorStreamingMode::ClassicPs2LoadBg2x2
            && !self.video.seamless_door_streaming
            && !self.video.aces_tonemapping
            && self.video.water_quality == WaterQualityMode::EnhancedEdition
            && !self.video.enable_water_reflections
            && !self.video.enable_oar_ripples
            && !self.video.enable_spark_flash_lights
            && self.video.enable_enhanced_rain
            && !self.video.enable_forward_fog_parallax
            && !self.video.modern_camera_fog_compensation
            && !self.video.contact_gtao
            && !self.video.clustered_lighting
            && !self.video.decouple_baked_vertex_lighting
            && self.video.anti_aliasing == AntiAliasingMode::Off
            && self.video.film_grain_style == FilmGrainStyle::Sh2EeNative128px
            && self.video.fmv_source == FmvCutsceneSource::Enhanced1080p60
            && !self.video.fmv_film_grain_enabled
            && self.video.fmv_sharpen_level == FmvSharpenLevel::Off
            && self.video.font_renderer == UiFontRenderer::AuthenticBitmap
            && self.video.ui_aspect_layout_mode == UiAspectLayoutMode::Authentic4x3Pillarbox
            && self.video.cutscene_widescreen_mode
                == crate::cutscene::CutsceneWidescreenMode::Sh2eeZoom16x9
            && self.video.cutscene_border_mode == crate::cutscene::CutsceneBorderMode::Auto
            && self.controls.widescreen_rail_clearance
                == crate::widescreen_rail::WidescreenClearanceMode::DynamicAspectScaled
            && self.audio.spatial_audio_mode == SpatialAudioMode::ClassicPs2Stereo
            && !self.audio.enable_acoustic_occlusion
            && !self.audio.enable_dynamic_room_acoustics
            && self.audio.enable_restored_cut_audio
            && self.audio.enable_chainsaw_sound_fix
            && self.audio.enable_double_footstep_fix
            && self.controls.default_camera_mode == GameplayCameraMode::ClassicPs2Rail
            && !self.controls.enable_analog_trigger_rowing
            && self.controls.combat_input_mode == CombatInputMode::Sh2eeTapHold
            && self.game.enable_delayed_fade_in
            && !self.game.enable_secondary_physics
            && self.game.enable_sh2ee_world_fixes
            && !self.game.enable_unlimited_save_slots
            && !self.game.enable_quicksave_autosave
            && !self.game.enable_save_thumbnails
            && !self.game.enable_free_item_orbit
            && self.game.enable_cutscene_unequip
            && !self.game.enable_foot_ik
            && !self.game.enable_hit_reaction_springs
            && !self.game.enable_corpse_ragdoll
            && !self.game.enable_persistent_blood_decals
            && self.game.show_low_health_cross
            && self.effective_loading_screen_style() == LoadingScreenStyle::RetailFootstepsSh2eeHd;
        if is_sh2ee {
            return EnhancedPreset::Sh2ee;
        }

        let is_native = self.video.texture_quality.uses_4k_albedo()
            && self.video.low_latency_mode
            && self.video.cutaway_quality == CutawayQuality::Ai4kMaster
            && self.video.cutaway_aspect_mode
                == crate::cutaway::CutawayAspectMode::Fill16x9WidescreenCrop
            && self.video.fog_quality == FogQuality::ModernVolumetric
            && self.video.volumetric_light
            && self.video.shadow_quality == ShadowQualityMode::NativePcss
            && self.video.lighting_profile == LightingProfile::NativeEnhanced
            && self.video.outdoor_streaming_mode == OutdoorStreamingMode::NativeWholeTown
            && !self.video.seamless_door_streaming
            && !self.video.aces_tonemapping
            && self.video.water_quality == WaterQualityMode::NativeEnhanced
            && self.video.enable_water_reflections
            && self.video.enable_oar_ripples
            && self.video.enable_spark_flash_lights
            && self.video.enable_enhanced_rain
            && self.video.enable_forward_fog_parallax
            && self.video.modern_camera_fog_compensation
            && !self.video.contact_gtao
            && self.video.clustered_lighting
            && !self.video.decouple_baked_vertex_lighting
            && self.video.anti_aliasing == AntiAliasingMode::Msaa4x
            && self.video.film_grain_style == FilmGrainStyle::Sh2EeVirtualScaled
            && self.video.fmv_source == FmvCutsceneSource::Auto
            && self.video.fmv_film_grain_enabled
            && self.video.fmv_sharpen_level == FmvSharpenLevel::Soft
            && self.video.font_renderer == UiFontRenderer::HdVectorPalatino
            && self.video.ui_aspect_layout_mode == UiAspectLayoutMode::ResponsiveWidescreen
            && self.video.cutscene_widescreen_mode
                == crate::cutscene::CutsceneWidescreenMode::UltrawideHorPlusSmartCull
            && self.video.cutscene_border_mode == crate::cutscene::CutsceneBorderMode::Auto
            && self.controls.widescreen_rail_clearance
                == crate::widescreen_rail::WidescreenClearanceMode::DynamicAspectScaled
            && self.audio.spatial_audio_mode == SpatialAudioMode::BinauralHrtf
            && self.audio.enable_acoustic_occlusion
            && self.audio.enable_dynamic_room_acoustics
            && self.audio.enable_restored_cut_audio
            && self.audio.enable_chainsaw_sound_fix
            && self.audio.enable_double_footstep_fix
            && self.controls.default_camera_mode == GameplayCameraMode::OverTheShoulder
            && self.controls.enable_analog_trigger_rowing
            && self.controls.combat_input_mode == CombatInputMode::NativeZeroLatency
            && self.game.enable_delayed_fade_in
            && self.game.enable_secondary_physics
            && self.game.enable_sh2ee_world_fixes
            && self.game.enable_unlimited_save_slots
            && self.game.enable_quicksave_autosave
            && self.game.enable_save_thumbnails
            && self.game.enable_free_item_orbit
            && self.game.enable_cutscene_unequip
            && self.game.enable_foot_ik
            && !self.game.enable_hit_reaction_springs
            && !self.game.enable_corpse_ragdoll
            && self.game.enable_persistent_blood_decals
            && self.game.show_low_health_cross
            && self.effective_loading_screen_style() == LoadingScreenStyle::RetailFootstepsSh2eeHd;
        if is_native {
            return EnhancedPreset::NativeEnhanced;
        }

        EnhancedPreset::Custom
    }
}
