//! Runtime loading screen style selection (`SH2-76`).

use serde::{Deserialize, Serialize};

/// Selectable loading screen style across Silent Hill 2 versions (`SH2-76`).
///
/// Binary ground truth & prototype drift:
/// - **Jul 2001 PS2 Prototype** (`SLUS_202.28` `now_loading.c`, `NowLoadingCheck` `0x00298fc0` /
///   `NowLoadingDraw` `0x00299170`): text-only centered `"Now loading"` jittering inside a `5x5`
///   box every 64 frames (`_count_51 & 0x3f == 0`) with `4.0s` fade decay. No footsteps.
/// - **Retail PS2 & Retail PC** (`sh2pc.exe` `FUN_00406ab0` / `FUN_00406be0` /
///   `FUN_004c8500..0x004c8bc0`): animated walking footprints (`1.0s` cadence, `4.0s` decay)
///   plus `"NOW LOADING..."` (`common_msg_e.mes` ID `25`) using vanilla `64x64` DXT5
///   `data/etc/effect/footmark.tbn2`.
/// - **SH2: Enhanced Edition**: identical footstep animation using `256x256` DXT5
///   `sh2e/effect/footmark.tbn2` (upgrading to `1024x1024` `mods/sh2_4k_textures/effect/footmark.dds`
///   when a 4K texture quality tier is active).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum LoadingScreenStyle {
    /// Strict 1:1 Retail PS2 & Retail PC footsteps (`data/etc/effect/footmark.tbn2`, `64x64`).
    RetailFootstepsOriginal,
    /// SH2:EE HD footsteps (`sh2e/effect/footmark.tbn2`, `256x256`; upgrades to `4K` when `Ai4k*` is active).
    #[default]
    RetailFootstepsSh2eeHd,
    /// Jul 2001 PS2 Prototype jittered `"Now loading"` text (`SLUS_202.28` `NowLoadingDraw` `0x00299170`).
    Ps2PrototypeText,
    /// Speedrun / debug skip: bypass loading screen immediately.
    Instant,
}

impl LoadingScreenStyle {
    /// User-facing label for the Options menu (`Options -> Game`).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::RetailFootstepsOriginal => "Retail (64x64)",
            Self::RetailFootstepsSh2eeHd => "SH2:EE HD (256x256)",
            Self::Ps2PrototypeText => "PS2 (Now loading)",
            Self::Instant => "Instant (Skip)",
        }
    }

    /// Cycle forward (`Original 64x64 -> SH2:EE HD 256x256 -> PS2 Prototype -> Instant -> Original 64x64`).
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::RetailFootstepsOriginal => Self::RetailFootstepsSh2eeHd,
            Self::RetailFootstepsSh2eeHd => Self::Ps2PrototypeText,
            Self::Ps2PrototypeText => Self::Instant,
            Self::Instant => Self::RetailFootstepsOriginal,
        }
    }

    /// Cycle backward (`Original 64x64 -> Instant -> PS2 Prototype -> SH2:EE HD 256x256 -> Original 64x64`).
    #[must_use]
    pub const fn prev(self) -> Self {
        match self {
            Self::RetailFootstepsOriginal => Self::Instant,
            Self::RetailFootstepsSh2eeHd => Self::RetailFootstepsOriginal,
            Self::Ps2PrototypeText => Self::RetailFootstepsSh2eeHd,
            Self::Instant => Self::Ps2PrototypeText,
        }
    }

    /// Returns `true` when this variant requires `sh2e/effect/footmark.tbn2` on disk.
    #[must_use]
    pub const fn requires_sh2ee_footmark(self) -> bool {
        matches!(self, Self::RetailFootstepsSh2eeHd)
    }
}
