//! Video, graphics, shadow, lighting, and outdoor streaming configuration options.

use serde::{Deserialize, Serialize};

/// Internal rendering resolution option.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum InternalResolution {
    /// Native window / screen resolution (1x).
    #[default]
    Native,
    /// 1080p (1920x1080).
    Res1080p,
    /// 1440p (2560x1440).
    Res1440p,
    /// 4K UHD (3840x2160).
    Res4k,
}

impl InternalResolution {
    /// Return the width and height pair for the resolution.
    pub fn dimensions(&self, native_w: u32, native_h: u32) -> (u32, u32) {
        match self {
            Self::Native => (native_w, native_h),
            Self::Res1080p => (1920, 1080),
            Self::Res1440p => (2560, 1440),
            Self::Res4k => (3840, 2160),
        }
    }

    /// User-facing label string.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Native => "Native",
            Self::Res1080p => "1080p (1920x1080)",
            Self::Res1440p => "1440p (2560x1440)",
            Self::Res4k => "4K UHD (3840x2160)",
        }
    }

    /// Next cyclical resolution setting.
    pub fn next(&self) -> Self {
        match self {
            Self::Native => Self::Res1080p,
            Self::Res1080p => Self::Res1440p,
            Self::Res1440p => Self::Res4k,
            Self::Res4k => Self::Native,
        }
    }

    /// Previous cyclical resolution setting.
    pub fn prev(&self) -> Self {
        match self {
            Self::Native => Self::Res4k,
            Self::Res1080p => Self::Native,
            Self::Res1440p => Self::Res1080p,
            Self::Res4k => Self::Res1440p,
        }
    }
}

/// Window display mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WindowDisplayMode {
    /// Borderless window covering the current monitor.
    #[default]
    BorderlessFullscreen,
    /// Standard window with system titlebar.
    Windowed,
    /// Exclusive full screen mode.
    ExclusiveFullscreen,
}

impl WindowDisplayMode {
    /// User-facing label.
    pub fn label(&self) -> &'static str {
        match self {
            Self::BorderlessFullscreen => "Borderless Fullscreen",
            Self::Windowed => "Windowed",
            Self::ExclusiveFullscreen => "Exclusive Fullscreen",
        }
    }

    /// Cycle to next display mode.
    pub fn next(&self) -> Self {
        match self {
            Self::BorderlessFullscreen => Self::Windowed,
            Self::Windowed => Self::ExclusiveFullscreen,
            Self::ExclusiveFullscreen => Self::BorderlessFullscreen,
        }
    }

    /// Cycle to previous display mode.
    pub fn prev(&self) -> Self {
        match self {
            Self::BorderlessFullscreen => Self::ExclusiveFullscreen,
            Self::Windowed => Self::BorderlessFullscreen,
            Self::ExclusiveFullscreen => Self::Windowed,
        }
    }
}

/// Atmospheric fog quality mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FogQuality {
    /// Classic fixed-function PS2 atmospheric emulation.
    #[default]
    ClassicPs2,
    /// Modern 3D volumetric compute fog.
    ModernVolumetric,
}

impl FogQuality {
    /// User-facing label.
    pub fn label(&self) -> &'static str {
        match self {
            Self::ClassicPs2 => "Classic PS2 (Emulated)",
            Self::ModernVolumetric => "Modern Volumetric (Compute)",
        }
    }

    /// Cycle fog quality.
    pub fn toggle(&self) -> Self {
        match self {
            Self::ClassicPs2 => Self::ModernVolumetric,
            Self::ModernVolumetric => Self::ClassicPs2,
        }
    }
}

/// Frame rate cap mode supporting 30 Hz, 60 Hz, high-refresh OLED (120/144/240 Hz), and Uncapped VRR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FrameRateCap {
    Fps30,
    #[default]
    Fps60,
    Fps120,
    Fps144,
    Fps240,
    Uncapped,
}

impl FrameRateCap {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Fps30 => "30 FPS (PS2 Cutscene Rate)",
            Self::Fps60 => "60 FPS (Authentic)",
            Self::Fps120 => "120 FPS (High Refresh)",
            Self::Fps144 => "144 FPS (High Refresh)",
            Self::Fps240 => "240 FPS (OLED Ultra)",
            Self::Uncapped => "Uncapped (VRR)",
        }
    }

    /// Returns the numeric target frames per second, or `None` when uncapped.
    pub fn target_fps(&self) -> Option<u32> {
        match self {
            Self::Fps30 => Some(30),
            Self::Fps60 => Some(60),
            Self::Fps120 => Some(120),
            Self::Fps144 => Some(144),
            Self::Fps240 => Some(240),
            Self::Uncapped => None,
        }
    }

    /// Returns the exact target frame interval duration, or `None` when uncapped.
    pub fn target_frame_duration(&self) -> Option<std::time::Duration> {
        self.target_fps().map(|fps| {
            std::time::Duration::from_nanos((1_000_000_000u64 + (fps as u64 / 2)) / fps as u64)
        })
    }

    pub fn next(&self) -> Self {
        match self {
            Self::Fps30 => Self::Fps60,
            Self::Fps60 => Self::Fps120,
            Self::Fps120 => Self::Fps144,
            Self::Fps144 => Self::Fps240,
            Self::Fps240 => Self::Uncapped,
            Self::Uncapped => Self::Fps30,
        }
    }

    pub fn prev(&self) -> Self {
        match self {
            Self::Fps30 => Self::Uncapped,
            Self::Fps60 => Self::Fps30,
            Self::Fps120 => Self::Fps60,
            Self::Fps144 => Self::Fps120,
            Self::Fps240 => Self::Fps144,
            Self::Uncapped => Self::Fps240,
        }
    }
}

/// 4-tier World (`.map`) & Character (`.mdl`) texture quality setting (`SH2-92`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WorldTextureQuality {
    /// 4K AI Super-Resolution Albedo + Colab Neural PBR Normal & Roughness Maps
    /// (`mods/sh2_4k_pbr_colab/` Marigold v1.1), falling back to `Ai4kMaster` -> `Sh2eeHd` -> `OriginalPs2`.
    Ai4kNeuralPbr,
    /// 4K AI Super-Resolution Master Pack (`realesr-general-wdn-x4v3` + Sobel Detail Maps),
    /// falling back to `Sh2eeHd` -> `OriginalPs2`.
    Ai4kMaster,
    /// Silent Hill 2: Enhanced Edition HD texture pack (`sh2e/bg/` and `sh2e/chr/`).
    #[default]
    Sh2eeHd,
    /// Original PS2 / Retail PC textures (`data/bg/` and `data/chr/`).
    OriginalPs2,
}

impl WorldTextureQuality {
    /// User-facing label string.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Ai4kNeuralPbr => "4K AI Master + Neural PBR",
            Self::Ai4kMaster => "4K AI Master (Sobel PBR)",
            Self::Sh2eeHd => "SH2:EE HD",
            Self::OriginalPs2 => "Original PS2 / PC",
        }
    }

    /// Returns `true` when this tier loads 4K AI Master albedo overrides (`mods/sh2_4k_textures/`).
    #[must_use]
    pub const fn uses_4k_albedo(self) -> bool {
        matches!(self, Self::Ai4kNeuralPbr | Self::Ai4kMaster)
    }

    /// Returns `true` when this tier binds 4K tangent-space normal + roughness maps in PBR shading.
    ///
    /// Strict 1:1 Vanilla PS2 (`OriginalPs2`) and `Sh2eeHd` always return `false`.
    #[must_use]
    pub const fn uses_pbr_normals(self) -> bool {
        matches!(self, Self::Ai4kNeuralPbr | Self::Ai4kMaster)
    }

    /// Returns `true` when this tier prefers the Colab Marigold v1.1 Neural PBR pack
    /// (`mods/sh2_4k_pbr_colab/`) over the baseline Sobel normal pack.
    #[must_use]
    pub const fn prefers_neural_pbr(self) -> bool {
        matches!(self, Self::Ai4kNeuralPbr)
    }

    /// Cycle to next texture quality tier.
    pub fn next(&self) -> Self {
        match self {
            Self::Ai4kNeuralPbr => Self::Ai4kMaster,
            Self::Ai4kMaster => Self::Sh2eeHd,
            Self::Sh2eeHd => Self::OriginalPs2,
            Self::OriginalPs2 => Self::Ai4kNeuralPbr,
        }
    }

    /// Cycle to previous texture quality tier.
    pub fn prev(&self) -> Self {
        match self {
            Self::Ai4kNeuralPbr => Self::OriginalPs2,
            Self::Ai4kMaster => Self::Ai4kNeuralPbr,
            Self::Sh2eeHd => Self::Ai4kMaster,
            Self::OriginalPs2 => Self::Sh2eeHd,
        }
    }
}

/// 3-tier Cutaway, Puzzle & Map Image quality setting (`SH2-91`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CutawayQuality {
    /// 4K AI Super-Resolution Master Pack (`mods/4k_cutaways/`, up to `4096x4096`),
    /// falling back to `Sh2eeHd` -> `OriginalPs2`.
    Ai4kMaster,
    /// Silent Hill 2: Enhanced Edition HD Pack (`sh2e/pic/`, `2048x2048`).
    #[default]
    Sh2eeHd,
    /// Original PS2 / Retail PC (`data/pic/`, `512x512`).
    OriginalPs2,
}

impl CutawayQuality {
    /// User-facing label string for the Options menu.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ai4kMaster => "4K AI Master (4096x4096)",
            Self::Sh2eeHd => "SH2:EE HD (2048x2048)",
            Self::OriginalPs2 => "Original PS2/PC (512x512)",
        }
    }

    /// Cycle to next cutaway quality tier.
    pub const fn next(self) -> Self {
        match self {
            Self::Ai4kMaster => Self::Sh2eeHd,
            Self::Sh2eeHd => Self::OriginalPs2,
            Self::OriginalPs2 => Self::Ai4kMaster,
        }
    }

    /// Cycle to previous cutaway quality tier.
    pub const fn prev(self) -> Self {
        match self {
            Self::Ai4kMaster => Self::OriginalPs2,
            Self::Sh2eeHd => Self::Ai4kMaster,
            Self::OriginalPs2 => Self::Sh2eeHd,
        }
    }
}

/// Shadow rendering backend mode (`SH2-81`).
///
/// Allows purist players to select authentic 1:1 PS2 `.kg1`/`.kg2` stencil & drop shadows,
/// SH2:EE soft-opacity stencil shadows, or Native Enhanced GPU PCSS contact-hardening soft
/// self-shadows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ShadowQualityMode {
    /// Authentic PS2 `.kg1`/`.kg2` two-pass stencil shadow volumes + lit-room drop shadows (`sh2shd_shadow_model.c`).
    ClassicPs2Stencil,
    /// SH2:EE per-room opacity (`170/255` default) + `~33`-frame fade-in soft stencil shadows (`EnableSoftShadows`).
    #[default]
    EnhancedEditionSoft,
    /// Native `wgpu` Percentage-Closer Soft Shadows (PCSS) with contact-hardening penumbras & true self-shadowing.
    NativePcss,
}

impl ShadowQualityMode {
    /// User-facing label for the Video Options menu.
    pub const fn label(self) -> &'static str {
        match self {
            Self::ClassicPs2Stencil => "Classic PS2 (.kg1/.kg2 Stencil)",
            Self::EnhancedEditionSoft => "SH2:EE Soft Stencil",
            Self::NativePcss => "Native PCSS (Soft Self-Shadow)",
        }
    }

    /// Cycles to the next shadow mode.
    pub const fn next(self) -> Self {
        match self {
            Self::ClassicPs2Stencil => Self::EnhancedEditionSoft,
            Self::EnhancedEditionSoft => Self::NativePcss,
            Self::NativePcss => Self::ClassicPs2Stencil,
        }
    }

    /// Cycles to the previous shadow mode.
    pub const fn prev(self) -> Self {
        match self {
            Self::ClassicPs2Stencil => Self::NativePcss,
            Self::EnhancedEditionSoft => Self::ClassicPs2Stencil,
            Self::NativePcss => Self::EnhancedEditionSoft,
        }
    }
}

/// Room & character lighting parity profile (`SH2-81`).
///
/// Controls whether SH2:EE lighting patches (`PS2FlashlightBrightness`, `HalogenLightFix`,
/// `CatacombsMeatRoomFix`, `EnemyRevealLighting`, `SpecularFix`) are applied over raw PS2
/// `DrawEnvData` tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LightingProfile {
    /// Strict 1:1 original PS2 `DrawEnvData` lighting without SH2:EE overrides.
    Ps2Authentic,
    /// PS2 `DrawEnvData` plus SH2:EE lighting parity fixes (`EnhancedFlashlight`, `CatacombsMeatRoom`, `SpecularFix`).
    #[default]
    EnhancedEdition,
    /// SH2:EE lighting parity fixes combined with Native Enhanced PCSS self-shadowing.
    NativeEnhanced,
}

impl LightingProfile {
    /// User-facing label for the Video Options menu.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ps2Authentic => "PS2 Authentic (1:1 Original)",
            Self::EnhancedEdition => "SH2:EE (Lighting Fixes)",
            Self::NativeEnhanced => "Native Enhanced (Fixes + PCSS)",
        }
    }

    /// Cycles to the next lighting profile.
    pub const fn next(self) -> Self {
        match self {
            Self::Ps2Authentic => Self::EnhancedEdition,
            Self::EnhancedEdition => Self::NativeEnhanced,
            Self::NativeEnhanced => Self::Ps2Authentic,
        }
    }

    /// Cycles to the previous lighting profile.
    pub const fn prev(self) -> Self {
        match self {
            Self::Ps2Authentic => Self::NativeEnhanced,
            Self::EnhancedEdition => Self::Ps2Authentic,
            Self::NativeEnhanced => Self::EnhancedEdition,
        }
    }
}

/// Outdoor `.map` tile residency & streaming mode (`SH2-78`).
///
/// Allows purist players to select strict 1:1 PS2 `loadbg_2x2` (`0x26f910` / `0x270ad0`)
/// `2x2` quadrant streaming with `7,500..17,500 mm` bands, or native `wgpu` `5x5` /
/// Whole-Town GPU residency (`< 45 MB` VRAM) eliminating tile-boundary stutters and pop-in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum OutdoorStreamingMode {
    /// Authentic 1:1 PS2 `loadbg_2x2` 2x2 quadrant streaming (`SLUS_202.28` `0x270dd0`).
    #[default]
    ClassicPs2LoadBg2x2,
    /// Native `5x5` neighborhood GPU residency (25 tiles around the player's current cell).
    Native5x5Grid,
    /// Native Whole-Town GPU residency (pre-streams all tiles in the outdoor area onto GPU buffers).
    NativeWholeTown,
}

impl OutdoorStreamingMode {
    /// User-facing label for the Video Options menu.
    pub const fn label(self) -> &'static str {
        match self {
            Self::ClassicPs2LoadBg2x2 => "Classic PS2 (2x2 LoadBg)",
            Self::Native5x5Grid => "Native 5x5 Tile Grid",
            Self::NativeWholeTown => "Native Whole-Town Residency",
        }
    }

    /// Cycles to the next outdoor streaming mode.
    pub const fn next(self) -> Self {
        match self {
            Self::ClassicPs2LoadBg2x2 => Self::Native5x5Grid,
            Self::Native5x5Grid => Self::NativeWholeTown,
            Self::NativeWholeTown => Self::ClassicPs2LoadBg2x2,
        }
    }

    /// Cycles to the previous outdoor streaming mode.
    pub const fn prev(self) -> Self {
        match self {
            Self::ClassicPs2LoadBg2x2 => Self::NativeWholeTown,
            Self::Native5x5Grid => Self::ClassicPs2LoadBg2x2,
            Self::NativeWholeTown => Self::Native5x5Grid,
        }
    }
}

/// Water surface rendering quality mode (`SH2-104`).
///
/// Controls whether water surfaces use strict 1:1 Vanilla PS2 rendering, SH2:EE
/// `WaterEnhancement.cpp` DuDv refraction + scrolling caustics + `HotelWater.cpp`
/// flashlight-off overrides, or Native Enhanced depth-buffer shoreline blending.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WaterQualityMode {
    /// Strict 1:1 Vanilla PS2 water (untextured Gouraud pond/lake, `water02.tbn2` Hotel basement
    /// with PS2 flashlight cone & `Specular_Calculator`, zero DuDv/caustics/shoreline alteration).
    #[default]
    ClassicPs2,
    /// SH2:EE `WaterEnhancement.cpp` DuDv refraction + caustics + `HotelWater.cpp` flashlight-off
    /// visibility/specular overrides.
    EnhancedEdition,
    /// SH2:EE DuDv + caustics + `HotelWater.cpp` + native depth-buffer shoreline blending
    /// (`400.0` mm exterior / `150.0` mm indoor) and planar reflections / oar ripples.
    NativeEnhanced,
}

impl WaterQualityMode {
    /// User-facing label for the Video Options menu.
    pub const fn label(self) -> &'static str {
        match self {
            Self::ClassicPs2 => "Classic PS2 (1:1 Original)",
            Self::EnhancedEdition => "SH2:EE (DuDv + Caustics)",
            Self::NativeEnhanced => "Native Enhanced (Shoreline)",
        }
    }

    /// Returns `true` when SH2:EE DuDv refraction & scrolling caustics are active.
    #[must_use]
    pub const fn uses_dudv_refraction(self) -> bool {
        matches!(self, Self::EnhancedEdition | Self::NativeEnhanced)
    }

    /// Returns `true` when `HotelWater.cpp` flashlight-off RGB/specular overrides are active.
    #[must_use]
    pub const fn uses_hotel_water_fixes(self) -> bool {
        matches!(self, Self::EnhancedEdition | Self::NativeEnhanced)
    }

    /// Returns `true` when native depth-buffer shoreline alpha blending is active.
    #[must_use]
    pub const fn uses_shoreline_blending(self) -> bool {
        matches!(self, Self::NativeEnhanced)
    }

    /// Returns the numeric shader mode (`0.0` = `ClassicPs2`, `1.0` = `EnhancedEdition`, `2.0` = `NativeEnhanced`).
    #[must_use]
    pub const fn shader_mode(self) -> f32 {
        match self {
            Self::ClassicPs2 => 0.0,
            Self::EnhancedEdition => 1.0,
            Self::NativeEnhanced => 2.0,
        }
    }

    /// Cycles to the next water quality mode.
    pub const fn next(self) -> Self {
        match self {
            Self::ClassicPs2 => Self::EnhancedEdition,
            Self::EnhancedEdition => Self::NativeEnhanced,
            Self::NativeEnhanced => Self::ClassicPs2,
        }
    }

    /// Cycles to the previous water quality mode.
    pub const fn prev(self) -> Self {
        match self {
            Self::ClassicPs2 => Self::NativeEnhanced,
            Self::EnhancedEdition => Self::ClassicPs2,
            Self::NativeEnhanced => Self::EnhancedEdition,
        }
    }
}

/// FMV cutscene video source preference (`SH2-90`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FmvCutsceneSource {
    /// Automatically select `Upscaled4kMp4` when the 4K AI VSR pack is detected on disk, else `Enhanced1080p60`.
    Auto,
    /// 4K AI VSR Master (`3840x2160` 30fps AV1 + multi-track FLAC).
    Upscaled4kMp4,
    /// SH2:EE 1080p60 AI-upscaled Bink (`sh2e/movie/*.bik`).
    #[default]
    Enhanced1080p60,
    /// OG HQ PS2 Masters (`Natural 30fps Bink`).
    OgHqPs2Masters,
    /// Original 2001 PC (`640x384 Bink` in `data/movie/*.bik`).
    VanillaPc,
}

impl FmvCutsceneSource {
    /// User-facing label for the Video Options menu.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (4K VSR if detected)",
            Self::Upscaled4kMp4 => "4K AI VSR (3840x2160 AV1)",
            Self::Enhanced1080p60 => "SH2:EE 1080p60 (Bink)",
            Self::OgHqPs2Masters => "OG HQ PS2 (30fps Bink)",
            Self::VanillaPc => "Original 2001 PC (Bink)",
        }
    }

    /// Cycles to the next FMV cutscene source.
    pub const fn next(self) -> Self {
        match self {
            Self::Auto => Self::Upscaled4kMp4,
            Self::Upscaled4kMp4 => Self::Enhanced1080p60,
            Self::Enhanced1080p60 => Self::OgHqPs2Masters,
            Self::OgHqPs2Masters => Self::VanillaPc,
            Self::VanillaPc => Self::Auto,
        }
    }

    /// Cycles to the previous FMV cutscene source.
    pub const fn prev(self) -> Self {
        match self {
            Self::Auto => Self::VanillaPc,
            Self::Upscaled4kMp4 => Self::Auto,
            Self::Enhanced1080p60 => Self::Upscaled4kMp4,
            Self::OgHqPs2Masters => Self::Enhanced1080p60,
            Self::VanillaPc => Self::OgHqPs2Masters,
        }
    }
}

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
            enable_enhanced_title_screen: true,
            fmv_source: FmvCutsceneSource::default(),
        }
    }
}
