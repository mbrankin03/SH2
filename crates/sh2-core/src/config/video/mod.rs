//! Video, graphics, shadow, lighting, and outdoor streaming configuration options.

mod display;
mod effects;

use serde::{Deserialize, Serialize};

pub use display::{
    FogQuality, FrameRateCap, InternalResolution, WindowDisplayMode, WorldTextureQuality,
};
pub use effects::{
    AntiAliasingMode, CutawayQuality, FilmGrainStyle, FmvCutsceneSource, LightingProfile,
    OutdoorStreamingMode, ShadowQualityMode, WaterQualityMode,
};

/// Video and graphics options.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoOptions {
    pub resolution: InternalResolution,
    pub display_mode: WindowDisplayMode,
    pub vsync: bool,
    pub framerate_cap: FrameRateCap,
    pub fog_quality: FogQuality,
    /// Procedural film grain noise intensity in percentage (0 to 100).
    pub grain_intensity: u32,
    pub volumetric_light: bool,
    pub lens_flare: bool,
    pub depth_of_field: bool,
    /// 3-tier World (`.map`) & Character (`.mdl`) texture quality (`SH2-92`).
    #[serde(default)]
    pub texture_quality: WorldTextureQuality,
    /// 3-tier Cutaway, Puzzle & Map image quality (`SH2-91`).
    #[serde(default)]
    pub cutaway_quality: CutawayQuality,
    /// SH2:EE `FullscreenImages.cpp` cutaway scaling (`4:3` pillarboxed vs `16:9` widescreen crop, `SH2-91`).
    #[serde(default)]
    pub cutaway_aspect_mode: crate::cutaway::CutawayAspectMode,
    /// Shadow rendering mode: Classic PS2 `.kg1`/`.kg2` stencil, SH2:EE soft stencil, or Native PCSS (`SH2-81`).
    #[serde(default)]
    pub shadow_quality: ShadowQualityMode,
    /// Room & character lighting parity profile (`SH2-81`).
    #[serde(default)]
    pub lighting_profile: LightingProfile,
    /// Outdoor `.map` tile residency mode: Classic PS2 `2x2`, Native `5x5`, or Whole-Town (`SH2-78`).
    #[serde(default)]
    pub outdoor_streaming_mode: OutdoorStreamingMode,
    /// Modern ACES filmic tonemapping (`native-upgrade`, `SH2-136`). Disabled in strict 1:1 Vanilla PS2 mode.
    #[serde(default)]
    pub aces_tonemapping: bool,
    /// Water surface quality mode (`ClassicPs2` / `EnhancedEdition` / `NativeEnhanced`, `SH2-104`).
    #[serde(default)]
    pub water_quality: WaterQualityMode,
    /// Real-time planar water reflections on Toluca Lake (`native-upgrade`, `SH2-80`). Disabled in strict 1:1 Vanilla PS2 mode.
    #[serde(default)]
    pub enable_water_reflections: bool,
    /// Interactive oar water ripple rings on Toluca Lake (`native-upgrade`, `SH2-80`). Disabled in strict 1:1 Vanilla PS2 mode.
    #[serde(default)]
    pub enable_oar_ripples: bool,
    /// Subtle screen-space heat-haze distortion, embers, and flickering orange point-light bounce for fire (`native-upgrade`, `SH2-100`). Disabled in strict 1:1 Vanilla PS2 mode.
    #[serde(default)]
    pub enable_fire_heat_haze: bool,
    /// Dynamic micro-point-light flash on metallic bullet impact sparks (`native-upgrade`, `SH2-100`). Disabled in strict 1:1 Vanilla PS2 mode.
    #[serde(default)]
    pub enable_spark_flash_lights: bool,
    /// SH2:EE 4-triangle tapered raindrop teardrops (`RainParticles.cpp`, `halfWidth = 1.0`,
    /// `halfHeight = 50.0` mm) with `45°` flashlight cone illumination (`SH2-119`).
    /// When `false` (`Ps2Authentic`), renders 1:1 PS2 thin vertical gradient streaks
    /// (`Effect/ef_rain.c` `efRainDropDrawLINE` `0x0022cce0`).
    #[serde(default)]
    pub enable_enhanced_rain: bool,
    /// Use SH2:EE title screen (`SILENT HILL 2 / ENHANCED EDITION`) when `true`, or original PS2 (`SILENT HILL 2`) when `false`.
    #[serde(default = "default_true")]
    pub enable_enhanced_title_screen: bool,
    /// Opt-in forward-Z camera-movement UV drift on the 2D screen-fog overlay (`SH2-229`).
    /// When `false` (default, strict 1:1 PS2 `fog_view_screen_fog` `0x0016c1c0`), screen-fog UV
    /// scrolling couples strictly to view-space `X`/`Y` displacement and wind.
    #[serde(default)]
    pub enable_forward_fog_parallax: bool,
    /// Subtle screen-space grime Contact GTAO (`native-upgrade`, `SH2-102`).
    /// Disabled (`false`) in `Ps2Authentic` and `Sh2ee`; enabled (`true`) in `NativeEnhanced`.
    #[serde(default)]
    pub contact_gtao: bool,
    /// Pre-grain morphological anti-aliasing (`native-upgrade`, `SH2-86`).
    /// `Off` in `Ps2Authentic` and `Sh2ee`; `SmaaHigh` in `NativeEnhanced`.
    #[serde(default)]
    pub anti_aliasing: AntiAliasingMode,
    /// Film grain tiling & tint style (`SH2-86`).
    /// `Ps2Classic448p` in `Ps2Authentic`, `Sh2EeNative128px` in `Sh2ee`, `Sh2EeVirtualScaled` in `NativeEnhanced`.
    #[serde(default)]
    pub film_grain_style: FilmGrainStyle,
    /// FMV cutscene video source preference (`SH2-90`).
    #[serde(default)]
    pub fmv_source: FmvCutsceneSource,
}

const fn default_true() -> bool {
    true
}

impl Default for VideoOptions {
    fn default() -> Self {
        Self {
            resolution: InternalResolution::default(),
            display_mode: WindowDisplayMode::default(),
            vsync: true,
            framerate_cap: FrameRateCap::default(),
            fog_quality: FogQuality::default(),
            grain_intensity: 65,
            volumetric_light: false,
            lens_flare: true,
            depth_of_field: true,
            texture_quality: WorldTextureQuality::default(),
            cutaway_quality: CutawayQuality::default(),
            cutaway_aspect_mode: crate::cutaway::CutawayAspectMode::default(),
            shadow_quality: ShadowQualityMode::default(),
            lighting_profile: LightingProfile::default(),
            outdoor_streaming_mode: OutdoorStreamingMode::default(),
            aces_tonemapping: false,
            water_quality: WaterQualityMode::default(),
            enable_water_reflections: false,
            enable_oar_ripples: false,
            enable_fire_heat_haze: false,
            enable_spark_flash_lights: false,
            enable_enhanced_rain: false,
            enable_forward_fog_parallax: false,
            contact_gtao: false,
            anti_aliasing: AntiAliasingMode::default(),
            film_grain_style: FilmGrainStyle::default(),
            enable_enhanced_title_screen: true,
            fmv_source: FmvCutsceneSource::default(),
        }
    }
}
