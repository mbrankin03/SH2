//! Engine and game configuration settings with persistent JSON serialization.

pub mod audio;
pub mod controls;
pub mod game;
pub mod mods;
mod sh2ee_gating;
#[cfg(test)]
mod tests;
pub mod video;

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub use audio::{
    ps2_level_to_sd_arg, ps2_level_to_volume_gain, volume_gain_to_ps2_level, AudioOptions,
    AudioPackDetectionStatus, AudioPackPreference, AudioPackSource, SpatialAudioMode,
    SpeakerConfiguration, PS2_VOLUME_MAX_LEVEL,
};
pub use controls::{
    ButtonGlyphStyle, CameraCyclePreset, CombatInputMode, ControlOptions, ControllerPreset,
    GameplayCameraMode, OtsShoulderSide, Ps2ControllerBindings, ReticleMode,
    PS2_HEAVY_PRESSURE_THRESHOLD_NORM,
};
pub use game::{
    ActionDifficulty, BloodColor, BulletMultiplier, DebugOptions, EndingTrackerMode,
    EnhancedPreset, GameLanguage, GameOptions, LoadingScreenStyle, RetreatTurnMode,
    RiddleDifficulty, ViewControlMode, WalkRunControlMode, PS2_BRIGHTNESS_MULTIPLIERS,
    PS2_DEFAULT_BRIGHTNESS_LEVEL, PS2_MAX_BRIGHTNESS_LEVEL,
};
pub use mods::{ModEntryConfig, ModsConfig};
pub use video::{
    AntiAliasingMode, CutawayQuality, FilmGrainStyle, FmvCutsceneSource, FogQuality, FrameRateCap,
    InternalResolution, LightingProfile, OutdoorStreamingMode, ShadowQualityMode, UiFontRenderer,
    VideoOptions, WaterQualityMode, WindowDisplayMode, WorldTextureQuality,
};

/// Complete game configuration structure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct AppConfig {
    pub video: VideoOptions,
    pub audio: AudioOptions,
    pub controls: ControlOptions,
    pub game: GameOptions,
    #[serde(default)]
    pub debug: DebugOptions,
    #[serde(default)]
    pub mods: ModsConfig,
}

impl AppConfig {
    /// Resolves the effective [`LoadingScreenStyle`] unifying `game.loading_screen_style`
    /// with legacy `debug.instant_room_transitions` (`SH2-76`).
    #[must_use]
    pub const fn effective_loading_screen_style(&self) -> LoadingScreenStyle {
        if self.debug.instant_room_transitions {
            LoadingScreenStyle::Instant
        } else {
            self.game.loading_screen_style
        }
    }

    /// Applies the Handheld / Low-RAM & Thermal profile (`SH2-298`), enabling
    /// `video.handheld_low_ram_mode` (which selects `wgpu::MemoryHints::MemoryUsage` at GPU init)
    /// and configuring low-VRAM / low-thermal graphics defaults:
    /// - `resolution = InternalResolution::Res720p` (`1280x720`)
    /// - `outdoor_streaming_mode = OutdoorStreamingMode::ClassicPs2LoadBg2x2`
    /// - `texture_quality = WorldTextureQuality::Sh2eeHd`
    /// - `shadow_quality = ShadowQualityMode::EnhancedEditionSoft`
    /// - `clustered_lighting = false`, `contact_gtao = false`, `volumetric_light = false`,
    ///   `enable_water_reflections = false`
    ///
    /// Strict 1:1 [`EnhancedPreset::Ps2Authentic`] is never altered unless the player explicitly
    /// enables this profile.
    pub fn apply_handheld_low_ram_profile(&mut self) {
        self.video.handheld_low_ram_mode = true;
        self.video.resolution = InternalResolution::Res720p;
        self.video.outdoor_streaming_mode = OutdoorStreamingMode::ClassicPs2LoadBg2x2;
        self.video.texture_quality = WorldTextureQuality::Sh2eeHd;
        self.video.shadow_quality = ShadowQualityMode::EnhancedEditionSoft;
        self.video.clustered_lighting = false;
        self.video.contact_gtao = false;
        self.video.volumetric_light = false;
        self.video.enable_water_reflections = false;
    }

    /// Applies one of the 3 full version presets (`Ps2Authentic`, `Sh2ee`, `NativeEnhanced`) across
    /// all enhanced video, audio, and camera toggles in a single atomic operation.
    pub fn apply_enhanced_preset(&mut self, preset: EnhancedPreset) {
        match preset {
            EnhancedPreset::Ps2Authentic => {
                self.video.handheld_low_ram_mode = false;
                self.video.texture_quality = WorldTextureQuality::OriginalPs2;
                self.video.cutaway_quality = CutawayQuality::OriginalPs2;
                self.video.cutaway_aspect_mode = crate::cutaway::CutawayAspectMode::Fit4x3Pillarbox;
                self.video.fog_quality = FogQuality::ClassicPs2;
                self.video.volumetric_light = false;
                self.video.shadow_quality = ShadowQualityMode::ClassicPs2Stencil;
                self.video.lighting_profile = LightingProfile::Ps2Authentic;
                self.video.outdoor_streaming_mode = OutdoorStreamingMode::ClassicPs2LoadBg2x2;
                self.video.aces_tonemapping = false;
                self.video.water_quality = WaterQualityMode::ClassicPs2;
                self.video.enable_water_reflections = false;
                self.video.enable_oar_ripples = false;
                self.video.enable_fire_heat_haze = false;
                self.video.enable_spark_flash_lights = false;
                self.video.enable_enhanced_rain = false;
                self.video.enable_enhanced_title_screen = false;
                self.video.enable_forward_fog_parallax = false;
                self.video.modern_camera_fog_compensation = false;
                self.video.contact_gtao = false;
                self.video.clustered_lighting = false;
                self.video.anti_aliasing = AntiAliasingMode::Off;
                self.video.film_grain_style = FilmGrainStyle::Ps2Classic448p;
                self.video.hdr_output = false;
                self.video.oled_care_mode = false;
                self.video.oled_pillarbar_guard = false;
                self.video.fmv_source = FmvCutsceneSource::VanillaPc;
                self.video.font_renderer = UiFontRenderer::AuthenticBitmap;
                self.video.cutscene_widescreen_mode =
                    sh2_assets::formats::demo::CutsceneWidescreenMode::Pillarbox4x3;
                self.video.cutscene_border_mode =
                    sh2_assets::formats::demo::CutsceneBorderMode::Enabled;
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
                self.video.texture_quality = WorldTextureQuality::Sh2eeHd;
                self.video.cutaway_quality = CutawayQuality::Sh2eeHd;
                self.video.cutaway_aspect_mode =
                    crate::cutaway::CutawayAspectMode::Fill16x9WidescreenCrop;
                self.video.fog_quality = FogQuality::ClassicPs2;
                self.video.volumetric_light = false;
                self.video.shadow_quality = ShadowQualityMode::EnhancedEditionSoft;
                self.video.lighting_profile = LightingProfile::EnhancedEdition;
                self.video.outdoor_streaming_mode = OutdoorStreamingMode::ClassicPs2LoadBg2x2;
                self.video.aces_tonemapping = false;
                self.video.water_quality = WaterQualityMode::EnhancedEdition;
                self.video.enable_water_reflections = false;
                self.video.enable_oar_ripples = false;
                self.video.enable_fire_heat_haze = false;
                self.video.enable_spark_flash_lights = false;
                self.video.enable_enhanced_rain = true;
                self.video.enable_enhanced_title_screen = true;
                self.video.enable_forward_fog_parallax = false;
                self.video.modern_camera_fog_compensation = false;
                self.video.contact_gtao = false;
                self.video.clustered_lighting = false;
                self.video.anti_aliasing = AntiAliasingMode::Off;
                self.video.film_grain_style = FilmGrainStyle::Sh2EeNative128px;
                self.video.fmv_source = FmvCutsceneSource::Enhanced1080p60;
                self.video.font_renderer = UiFontRenderer::AuthenticBitmap;
                self.video.cutscene_widescreen_mode =
                    sh2_assets::formats::demo::CutsceneWidescreenMode::Sh2eeZoom16x9;
                self.video.cutscene_border_mode =
                    sh2_assets::formats::demo::CutsceneBorderMode::Auto;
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
                self.video.texture_quality = WorldTextureQuality::Ai4kMaster;
                self.video.cutaway_quality = CutawayQuality::Ai4kMaster;
                self.video.cutaway_aspect_mode =
                    crate::cutaway::CutawayAspectMode::Fill16x9WidescreenCrop;
                self.video.fog_quality = FogQuality::ModernVolumetric;
                self.video.volumetric_light = true;
                self.video.shadow_quality = ShadowQualityMode::NativePcss;
                self.video.lighting_profile = LightingProfile::NativeEnhanced;
                self.video.outdoor_streaming_mode = OutdoorStreamingMode::NativeWholeTown;
                self.video.aces_tonemapping = false;
                self.video.water_quality = WaterQualityMode::NativeEnhanced;
                self.video.enable_water_reflections = true;
                self.video.enable_oar_ripples = true;
                self.video.enable_fire_heat_haze = true;
                self.video.enable_spark_flash_lights = true;
                self.video.enable_enhanced_rain = true;
                self.video.enable_enhanced_title_screen = true;
                self.video.enable_forward_fog_parallax = true;
                self.video.modern_camera_fog_compensation = true;
                self.video.contact_gtao = false;
                self.video.clustered_lighting = true;
                self.video.anti_aliasing = AntiAliasingMode::SmaaHigh;
                self.video.film_grain_style = FilmGrainStyle::Sh2EeVirtualScaled;
                self.video.fmv_source = FmvCutsceneSource::Auto;
                self.video.font_renderer = UiFontRenderer::HdVectorPalatino;
                self.video.cutscene_widescreen_mode =
                    sh2_assets::formats::demo::CutsceneWidescreenMode::UltrawideHorPlusSmartCull;
                self.video.cutscene_border_mode =
                    sh2_assets::formats::demo::CutsceneBorderMode::Auto;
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
            && self.video.cutaway_quality == CutawayQuality::OriginalPs2
            && self.video.cutaway_aspect_mode == crate::cutaway::CutawayAspectMode::Fit4x3Pillarbox
            && self.video.fog_quality == FogQuality::ClassicPs2
            && !self.video.volumetric_light
            && self.video.shadow_quality == ShadowQualityMode::ClassicPs2Stencil
            && self.video.lighting_profile == LightingProfile::Ps2Authentic
            && self.video.outdoor_streaming_mode == OutdoorStreamingMode::ClassicPs2LoadBg2x2
            && !self.video.aces_tonemapping
            && self.video.water_quality == WaterQualityMode::ClassicPs2
            && !self.video.enable_water_reflections
            && !self.video.enable_oar_ripples
            && !self.video.enable_fire_heat_haze
            && !self.video.enable_spark_flash_lights
            && !self.video.enable_enhanced_rain
            && !self.video.enable_enhanced_title_screen
            && !self.video.enable_forward_fog_parallax
            && !self.video.modern_camera_fog_compensation
            && !self.video.contact_gtao
            && !self.video.clustered_lighting
            && self.video.anti_aliasing == AntiAliasingMode::Off
            && self.video.film_grain_style == FilmGrainStyle::Ps2Classic448p
            && self.video.fmv_source == FmvCutsceneSource::VanillaPc
            && self.video.font_renderer == UiFontRenderer::AuthenticBitmap
            && self.video.cutscene_widescreen_mode
                == sh2_assets::formats::demo::CutsceneWidescreenMode::Pillarbox4x3
            && self.video.cutscene_border_mode
                == sh2_assets::formats::demo::CutsceneBorderMode::Enabled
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
            && !self.game.enable_persistent_blood_decals
            && !self.game.show_low_health_cross
            && self.effective_loading_screen_style() == LoadingScreenStyle::RetailFootstepsOriginal;
        if is_ps2 {
            return EnhancedPreset::Ps2Authentic;
        }

        let is_sh2ee = self.video.texture_quality == WorldTextureQuality::Sh2eeHd
            && self.video.cutaway_quality == CutawayQuality::Sh2eeHd
            && self.video.cutaway_aspect_mode
                == crate::cutaway::CutawayAspectMode::Fill16x9WidescreenCrop
            && self.video.fog_quality == FogQuality::ClassicPs2
            && !self.video.volumetric_light
            && self.video.shadow_quality == ShadowQualityMode::EnhancedEditionSoft
            && self.video.lighting_profile == LightingProfile::EnhancedEdition
            && self.video.outdoor_streaming_mode == OutdoorStreamingMode::ClassicPs2LoadBg2x2
            && !self.video.aces_tonemapping
            && self.video.water_quality == WaterQualityMode::EnhancedEdition
            && !self.video.enable_water_reflections
            && !self.video.enable_oar_ripples
            && !self.video.enable_fire_heat_haze
            && !self.video.enable_spark_flash_lights
            && self.video.enable_enhanced_rain
            && !self.video.enable_forward_fog_parallax
            && !self.video.modern_camera_fog_compensation
            && !self.video.contact_gtao
            && !self.video.clustered_lighting
            && self.video.anti_aliasing == AntiAliasingMode::Off
            && self.video.film_grain_style == FilmGrainStyle::Sh2EeNative128px
            && self.video.fmv_source == FmvCutsceneSource::Enhanced1080p60
            && self.video.font_renderer == UiFontRenderer::AuthenticBitmap
            && self.video.cutscene_widescreen_mode
                == sh2_assets::formats::demo::CutsceneWidescreenMode::Sh2eeZoom16x9
            && self.video.cutscene_border_mode
                == sh2_assets::formats::demo::CutsceneBorderMode::Auto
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
            && !self.game.enable_persistent_blood_decals
            && self.game.show_low_health_cross
            && self.effective_loading_screen_style() == LoadingScreenStyle::RetailFootstepsSh2eeHd;
        if is_sh2ee {
            return EnhancedPreset::Sh2ee;
        }

        let is_native = self.video.texture_quality.uses_4k_albedo()
            && self.video.cutaway_quality == CutawayQuality::Ai4kMaster
            && self.video.cutaway_aspect_mode
                == crate::cutaway::CutawayAspectMode::Fill16x9WidescreenCrop
            && self.video.fog_quality == FogQuality::ModernVolumetric
            && self.video.volumetric_light
            && self.video.shadow_quality == ShadowQualityMode::NativePcss
            && self.video.lighting_profile == LightingProfile::NativeEnhanced
            && self.video.outdoor_streaming_mode == OutdoorStreamingMode::NativeWholeTown
            && !self.video.aces_tonemapping
            && self.video.water_quality == WaterQualityMode::NativeEnhanced
            && self.video.enable_water_reflections
            && self.video.enable_oar_ripples
            && self.video.enable_fire_heat_haze
            && self.video.enable_spark_flash_lights
            && self.video.enable_enhanced_rain
            && self.video.enable_forward_fog_parallax
            && self.video.modern_camera_fog_compensation
            && !self.video.contact_gtao
            && self.video.clustered_lighting
            && self.video.anti_aliasing == AntiAliasingMode::SmaaHigh
            && self.video.film_grain_style == FilmGrainStyle::Sh2EeVirtualScaled
            && self.video.fmv_source == FmvCutsceneSource::Auto
            && self.video.font_renderer == UiFontRenderer::HdVectorPalatino
            && self.video.cutscene_widescreen_mode
                == sh2_assets::formats::demo::CutsceneWidescreenMode::UltrawideHorPlusSmartCull
            && self.video.cutscene_border_mode
                == sh2_assets::formats::demo::CutsceneBorderMode::Auto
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
            && self.game.enable_persistent_blood_decals
            && self.game.show_low_health_cross
            && self.effective_loading_screen_style() == LoadingScreenStyle::RetailFootstepsSh2eeHd;
        if is_native {
            return EnhancedPreset::NativeEnhanced;
        }

        EnhancedPreset::Custom
    }
    /// Serialize and write configuration to disk atomically.
    ///
    /// Writes to a temporary `.tmp` sibling file, flushes to disk, and renames over the target path.
    /// This prevents configuration corruption or zero-byte file writes if the application terminates
    /// or crashes during saving.
    pub fn save_to_file<P: AsRef<Path>>(&self, path: P) -> std::io::Result<()> {
        let serialized = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let target = path.as_ref();
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp_path = target.with_extension(format!(
            "tmp.{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::write(&tmp_path, serialized)?;
        fs::rename(&tmp_path, target)?;
        Ok(())
    }

    /// Load configuration from disk, falling back to default if file is missing or invalid.
    pub fn load_from_file<P: AsRef<Path>>(path: P) -> Self {
        if let Ok(data) = fs::read_to_string(path) {
            if let Ok(config) = serde_json::from_str(&data) {
                return config;
            }
        }
        Self::default()
    }
}
