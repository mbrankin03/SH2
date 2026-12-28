//! Cutaway, shadow, lighting, outdoor streaming, water, and FMV quality options.

use serde::{Deserialize, Serialize};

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

/// Pre-grain anti-aliasing mode (`native-upgrade`, `SH2-86`, `SH2-433`).
///
/// Runs before the 30 Hz film-grain overlay so high-contrast geometry edges and binary `0/255`
/// alpha-cutout foliage/hedges/fences/grates (`SH2-70`, `SH2-433`) are smoothed without blurring
/// film grain. Strictly disabled (`Off`, `sample_count = 1`, `alpha_to_coverage = false`) in
/// 1:1 Vanilla PS2 and SH2:EE presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum AntiAliasingMode {
    /// Strict 1:1 PS2 / SH2:EE (no anti-aliasing, `sample_count = 1`).
    #[default]
    Off,
    /// Fast Pre-Grain SMAA 1x (`threshold = 0.12`, `max_search_steps = 8`).
    SmaaLow,
    /// High-precision Pre-Grain SMAA 1x (`threshold = 0.08`, `max_search_steps = 16`).
    SmaaHigh,
    /// Ultra Pre-Grain SMAA 1x (`threshold = 0.05`, `max_search_steps = 32`, Jimenez et al. Ultra).
    SmaaUltra,
    /// Hardware 4x MSAA + Alpha-to-Coverage (`native-upgrade`, `SH2-433`).
    /// Enables `sample_count = 4` on world `.map` opaque/alpha-cutout and skeletal geometry with
    /// `alpha_to_coverage_enabled = true` strictly on the opaque alpha-cutout `.map` pipeline.
    Msaa4x,
    /// Hardware 8x MSAA + Alpha-to-Coverage (`native-upgrade`, `SH2-433`).
    /// Enables `sample_count = 8` (requires `TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES` + adapter
    /// `MULTISAMPLE_X8`, safely falling back to 4x or 1x when unsupported) for ultra-fine 8-level
    /// alpha-to-coverage smoothing on binary `0/255` foliage, hedges, fences, and grates.
    Msaa8x,
}

impl AntiAliasingMode {
    /// User-facing label for the Video Options menu.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "OFF (PS2 1:1)",
            Self::SmaaLow => "SMAA Low (Pre-Grain)",
            Self::SmaaHigh => "SMAA High (Pre-Grain)",
            Self::SmaaUltra => "SMAA Ultra (Pre-Grain)",
            Self::Msaa4x => "4x MSAA + A2C",
            Self::Msaa8x => "8x MSAA + A2C",
        }
    }

    /// Returns `true` when any GPU anti-aliasing mode (SMAA or hardware MSAA) is active.
    #[must_use]
    pub const fn is_enabled(self) -> bool {
        !matches!(self, Self::Off)
    }

    /// Returns `true` when hardware 4x MSAA + Alpha-to-Coverage (`SH2-433`) is active.
    #[must_use]
    pub const fn uses_msaa4x(self) -> bool {
        matches!(self, Self::Msaa4x)
    }

    /// Returns `true` when hardware 8x MSAA + Alpha-to-Coverage (`SH2-433`) is active.
    #[must_use]
    pub const fn uses_msaa8x(self) -> bool {
        matches!(self, Self::Msaa8x)
    }

    /// Returns `true` when any hardware MSAA + Alpha-to-Coverage mode (`4x` or `8x`) is active.
    #[must_use]
    pub const fn uses_msaa(self) -> bool {
        matches!(self, Self::Msaa4x | Self::Msaa8x)
    }

    /// Returns the hardware MSAA sample count (`4` for `Msaa4x`, `8` for `Msaa8x`, `1` otherwise).
    #[must_use]
    pub const fn sample_count(self) -> u32 {
        match self {
            Self::Msaa4x => 4,
            Self::Msaa8x => 8,
            Self::Off | Self::SmaaLow | Self::SmaaHigh | Self::SmaaUltra => 1,
        }
    }

    /// Cycles to the next anti-aliasing mode.
    pub const fn next(self) -> Self {
        match self {
            Self::Off => Self::SmaaLow,
            Self::SmaaLow => Self::SmaaHigh,
            Self::SmaaHigh => Self::SmaaUltra,
            Self::SmaaUltra => Self::Msaa4x,
            Self::Msaa4x => Self::Msaa8x,
            Self::Msaa8x => Self::Off,
        }
    }

    /// Cycles to the previous anti-aliasing mode.
    pub const fn prev(self) -> Self {
        match self {
            Self::Off => Self::Msaa8x,
            Self::SmaaLow => Self::Off,
            Self::SmaaHigh => Self::SmaaLow,
            Self::SmaaUltra => Self::SmaaHigh,
            Self::Msaa4x => Self::SmaaUltra,
            Self::Msaa8x => Self::Msaa4x,
        }
    }
}

/// Film grain tiling & tint mode (`SH2-86`).
///
/// Decouples grain particle scale from `texture_quality` so 4K players can keep resolution-cohesive
/// PS2-proportioned film clumps (`3.5` vertical tiles at `448p` virtual height) with either strict
/// PS2 neutral CLUT tint (`0x00`/`0x18`) or SH2:EE warm `0xde99` tint (`1/7.4` attenuation).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum FilmGrainStyle {
    /// Strict 1:1 PS2 `SLUS_202.28` `sh2gfw_SendDraw_Noise` (`0x00177f30`, `448p` virtual `3.5`
    /// vertical tiles, `noise_clut` `0x00`/`0x18`, `DAT_002adb55 = 0xe6`, `ALPHA_1 FIX = 0x60`).
    #[default]
    Ps2Classic448p,
    /// SH2:EE warm `0xde99` tint (`BrightnessControl = 7.4`, `69/255` blend) sampled in virtual
    /// PS2 `448p` texel coordinates with a soft 5-tap bilinear kernel (`SH2-86` 4K cohesive grain).
    Sh2EeVirtualScaled,
    /// SH2:EE native physical-pixel `128px` tiling (`sh2pc.exe` `0x00478070` / `PS2NoiseFilter.cpp`).
    Sh2EeNative128px,
}

impl FilmGrainStyle {
    /// User-facing label for the Video Options menu.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ps2Classic448p => "PS2 Classic (448p Virtual)",
            Self::Sh2EeVirtualScaled => "SH2:EE Warm (4K Virtual PS2)",
            Self::Sh2EeNative128px => "SH2:EE Fine (Native 128px)",
        }
    }

    /// Cycles to the next film grain style.
    pub const fn next(self) -> Self {
        match self {
            Self::Ps2Classic448p => Self::Sh2EeVirtualScaled,
            Self::Sh2EeVirtualScaled => Self::Sh2EeNative128px,
            Self::Sh2EeNative128px => Self::Ps2Classic448p,
        }
    }

    /// Cycles to the previous film grain style.
    pub const fn prev(self) -> Self {
        match self {
            Self::Ps2Classic448p => Self::Sh2EeNative128px,
            Self::Sh2EeVirtualScaled => Self::Ps2Classic448p,
            Self::Sh2EeNative128px => Self::Sh2EeVirtualScaled,
        }
    }
}
