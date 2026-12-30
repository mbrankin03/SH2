//! FMV cutscene post-processing configuration (`native-upgrade`).

use serde::{Deserialize, Serialize};

/// Contrast-adaptive sharpening (CAS) strength tier for non-vanilla FMV playback.
///
/// Strictly `native-upgrade` with no binary counterpart: retail PS2 `SLUS_202.28` `MovieMain`
/// (`0x002877b0`) and PC `sh2pc.exe` `FUN_0043dd10` (`0x0043dd10`) / `_BinkDoFrame@4`
/// (`0x0056fc70`, IAT `0x024a6bcc`) apply zero CAS sharpening over decoded FMV frames.
/// Runtime FMV presentation (`compute_fmv_post_filters`) always forces `0.0` when
/// `FmvCutsceneSource::VanillaPc` or a non-HD fallback stream is active.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum FmvSharpenLevel {
    /// Disabled (`0.0`, strict 1:1 PS2/PC parity).
    #[default]
    Off = 0,
    /// Soft CAS sharpening (`0.35`, `native-upgrade` default in `EnhancedPreset::NativeEnhanced`).
    Soft = 1,
    /// Medium CAS sharpening (`0.70`, `native-upgrade`).
    Medium = 2,
    /// Strong CAS sharpening (`1.00`, `native-upgrade`).
    Strong = 3,
}

impl FmvSharpenLevel {
    /// Ordered list of all sharpening strength tiers (`0..=3`).
    pub const ALL: [Self; 4] = [Self::Off, Self::Soft, Self::Medium, Self::Strong];

    /// Converts a raw numeric tier (`0..=3`, values `>= 3` clamp to [`Self::Strong`]).
    #[must_use]
    pub const fn from_tier(tier: u8) -> Self {
        match tier {
            0 => Self::Off,
            1 => Self::Soft,
            2 => Self::Medium,
            _ => Self::Strong,
        }
    }

    /// Returns the numeric tier index (`0..=3`).
    #[must_use]
    pub const fn tier(self) -> u8 {
        self as u8
    }

    /// Returns the contrast-adaptive sharpening strength (`0.0..=1.0`, single source of truth).
    ///
    /// Strictly `native-upgrade` with no binary counterpart (`SLUS_202.28` `MovieMain` `0x002877b0`
    /// and `sh2pc.exe` `FUN_0043dd10` `0x0043dd10` / `_BinkDoFrame@4` `0x0056fc70`, IAT
    /// `0x024a6bcc` apply `0.0`).
    #[must_use]
    pub const fn strength(self) -> f32 {
        match self {
            Self::Off => 0.0,
            Self::Soft => 0.35,
            Self::Medium => 0.7,
            Self::Strong => 1.0,
        }
    }

    /// User-facing label for the Video Options menu.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "OFF (PS2 1:1)",
            Self::Soft => "Soft (0.35)",
            Self::Medium => "Medium (0.70)",
            Self::Strong => "Strong (1.00)",
        }
    }

    /// User-facing label shown when `FmvCutsceneSource::VanillaPc` bypasses CAS sharpening.
    #[must_use]
    pub const fn bypassed_pc_label(self) -> &'static str {
        match self {
            Self::Off => "OFF (PS2 1:1)",
            Self::Soft => "Soft (PC 1:1 Off)",
            Self::Medium => "Medium (PC 1:1 Off)",
            Self::Strong => "Strong (PC 1:1 Off)",
        }
    }

    /// Cycles forward to the next sharpening tier (`Off -> Soft -> Medium -> Strong -> Off`).
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Off => Self::Soft,
            Self::Soft => Self::Medium,
            Self::Medium => Self::Strong,
            Self::Strong => Self::Off,
        }
    }

    /// Cycles backward to the previous sharpening tier (`Off -> Strong -> Medium -> Soft -> Off`).
    #[must_use]
    pub const fn prev(self) -> Self {
        match self {
            Self::Off => Self::Strong,
            Self::Soft => Self::Off,
            Self::Medium => Self::Soft,
            Self::Strong => Self::Medium,
        }
    }
}
