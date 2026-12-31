//! Engine and game configuration settings with persistent JSON serialization.

pub mod audio;
pub mod controls;
pub mod game;
pub mod mods;
mod presets;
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
    AntiAliasingMode, CutawayQuality, FilmGrainStyle, FmvCutsceneSource, FmvSharpenLevel,
    FogQuality, FrameRateCap, InternalResolution, LightingProfile, OutdoorStreamingMode,
    ShadowQualityMode, UiAspectLayoutMode, UiFontRenderer, VideoOptions, WaterQualityMode,
    WindowDisplayMode, WorldTextureQuality,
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
    /// Resolves the effective [`UiAspectLayoutMode`], force-coercing to
    /// [`UiAspectLayoutMode::Authentic4x3Pillarbox`] whenever [`Self::detect_enhanced_preset`] is
    /// [`EnhancedPreset::Ps2Authentic`] or [`EnhancedPreset::Sh2ee`] (`SH2-512`).
    #[must_use]
    pub fn effective_ui_aspect_layout_mode(&self) -> UiAspectLayoutMode {
        if matches!(
            self.detect_enhanced_preset(),
            EnhancedPreset::Ps2Authentic | EnhancedPreset::Sh2ee
        ) {
            UiAspectLayoutMode::Authentic4x3Pillarbox
        } else {
            self.video.ui_aspect_layout_mode
        }
    }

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
    /// - `anti_aliasing = AntiAliasingMode::SmaaHigh` (lightweight post-AA instead of 4x MSAA)
    /// - `clustered_lighting = false`, `enable_spark_flash_lights = false`,
    ///   `contact_gtao = false`, `volumetric_light = false`, `enable_water_reflections = false`
    ///
    /// Strict 1:1 [`EnhancedPreset::Ps2Authentic`] is never altered unless the player explicitly
    /// enables this profile.
    pub fn apply_handheld_low_ram_profile(&mut self) {
        self.video.handheld_low_ram_mode = true;
        self.video.resolution = InternalResolution::Res720p;
        self.video.outdoor_streaming_mode = OutdoorStreamingMode::ClassicPs2LoadBg2x2;
        self.video.seamless_door_streaming = false;
        self.video.texture_quality = WorldTextureQuality::Sh2eeHd;
        self.video.shadow_quality = ShadowQualityMode::EnhancedEditionSoft;
        self.video.anti_aliasing = AntiAliasingMode::SmaaHigh;
        self.video.clustered_lighting = false;
        self.video.enable_spark_flash_lights = false;
        self.video.contact_gtao = false;
        self.video.volumetric_light = false;
        self.video.enable_water_reflections = false;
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
        if let Err(err) = crate::fs_atomic::rename_replacing_with_retry(&tmp_path, target) {
            let _ = fs::remove_file(&tmp_path);
            return Err(err);
        }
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
