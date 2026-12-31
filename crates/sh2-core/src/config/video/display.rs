//! Display resolution, window mode, fog, frame-rate cap, and world texture quality options.

use serde::{Deserialize, Serialize};

/// Internal rendering resolution option.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum InternalResolution {
    /// Native window / screen resolution (1x).
    #[default]
    Native,
    /// 720p HD (1280x720) — handheld / low-RAM & thermal profile target (`SH2-298`).
    Res720p,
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
            Self::Res720p => (1280, 720),
            Self::Res1080p => (1920, 1080),
            Self::Res1440p => (2560, 1440),
            Self::Res4k => (3840, 2160),
        }
    }

    /// User-facing label string.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Native => "Native",
            Self::Res720p => "720p (1280x720)",
            Self::Res1080p => "1080p (1920x1080)",
            Self::Res1440p => "1440p (2560x1440)",
            Self::Res4k => "4K UHD (3840x2160)",
        }
    }

    /// Next cyclical resolution setting.
    pub fn next(&self) -> Self {
        match self {
            Self::Native => Self::Res720p,
            Self::Res720p => Self::Res1080p,
            Self::Res1080p => Self::Res1440p,
            Self::Res1440p => Self::Res4k,
            Self::Res4k => Self::Native,
        }
    }

    /// Previous cyclical resolution setting.
    pub fn prev(&self) -> Self {
        match self {
            Self::Native => Self::Res4k,
            Self::Res720p => Self::Native,
            Self::Res1080p => Self::Res720p,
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
    pub const fn target_fps(&self) -> Option<u32> {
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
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

/// UI text font rendering backend (`SH2-124`, `native-upgrade`).
///
/// Defaults to [`Self::AuthenticBitmap`] so strict 1:1 Vanilla PS2/PC parity is unaffected
/// unless the player opts into [`Self::HdVectorPalatino`] (or selects the `NativeEnhanced` preset).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum UiFontRenderer {
    /// 1:1 original PS2 / SH2:EE bitmap glyph atlas (`font000.png` / embedded `font_normal.png`).
    #[default]
    AuthenticBitmap,
    /// Crisp infinite-resolution vector Palatino Regular (`120%` vertical / `97%` horizontal
    /// scaling) locked to `RETAIL_FONT0_WIDTHS` (`sh2pc.exe @ 0x803920` / `SLUS_202.28 @ 0x002BAF48`).
    HdVectorPalatino,
}

impl UiFontRenderer {
    /// User-facing Options label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::AuthenticBitmap => "Authentic Bitmap (font000)",
            Self::HdVectorPalatino => "HD Vector Palatino",
        }
    }

    /// Toggles between `AuthenticBitmap` and `HdVectorPalatino`.
    #[must_use]
    pub const fn toggle(self) -> Self {
        match self {
            Self::AuthenticBitmap => Self::HdVectorPalatino,
            Self::HdVectorPalatino => Self::AuthenticBitmap,
        }
    }

    /// Returns `true` when crisp vector Palatino glyph rasterization is active.
    #[must_use]
    pub const fn is_vector(self) -> bool {
        matches!(self, Self::HdVectorPalatino)
    }
}

/// Aspect-ratio layout mode for 2D UI screens and HUD overlays (`native-upgrade`, `SH2-512`).
///
/// Strict `EnhancedPreset::Ps2Authentic` and `EnhancedPreset::Sh2ee` always force-coerce to
/// [`Self::Authentic4x3Pillarbox`] so original `4:3` `512x448` / `512x480` framing stays 100%
/// bit-identical. No PS2 binary counterpart; user-toggleable in Options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum UiAspectLayoutMode {
    /// Authentic `4:3` pillarboxed `512x448` / `512x480` PS2/PC framing (default, strict 1:1).
    #[default]
    Authentic4x3Pillarbox,
    /// Unstretched anchor-aware widescreen layout (`16:9` / `21:9` / `32:9` safe frame).
    ResponsiveWidescreen,
}

impl UiAspectLayoutMode {
    /// User-facing Options label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Authentic4x3Pillarbox => "4:3 Pillarbox (PS2 1:1)",
            Self::ResponsiveWidescreen => "Responsive Widescreen",
        }
    }

    /// Toggles between `Authentic4x3Pillarbox` and `ResponsiveWidescreen`.
    #[must_use]
    pub const fn toggle(self) -> Self {
        match self {
            Self::Authentic4x3Pillarbox => Self::ResponsiveWidescreen,
            Self::ResponsiveWidescreen => Self::Authentic4x3Pillarbox,
        }
    }

    /// Returns `true` when anchor-aware widescreen layout is active.
    #[must_use]
    pub const fn is_responsive_widescreen(self) -> bool {
        matches!(self, Self::ResponsiveWidescreen)
    }
}
