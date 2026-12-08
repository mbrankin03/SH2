//! SH2:EE `LightingTransition.cpp` parity (`Patches/LightingTransition.cpp:28-78, 186-200`,
//! `sh2pc.exe` `0x0050D6F0` inside `FUN_0050d6c0` / `SLUS_202.28` `sh_Kari_LightSetSpot`
//! `0x001265f0` vs `LightSetPoint` `0x00126320`).

use crate::config::LightingProfile;

/// Light slot mode written by `sh_Kari_LightSetSpot` (`SLUS_202.28` `0x001265f0`, `sh2pc.exe`
/// `0x0050d6c0` `(&DAT_00aa9cf8)[param_1 * 0x26] = 3`) vs `LightSetPoint` (`0x00126320`, `*__s = 2`),
/// patched by `Patches/LightingTransition.cpp:35-72`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum SpotLightTransitionMode {
    /// `2` = Point light (`LightSetPoint`, used for smooth lighting transitions in specific rooms).
    Point = 2,
    /// `3` = Spot light (`sh_Kari_LightSetSpot`, vanilla default).
    Spot = 3,
}

/// Evaluates `LightingTransitionASM` (`Patches/LightingTransition.cpp:35-72`, hooking
/// `sh2pc.exe` `0x0050d6f0` inside `FUN_0050d6c0`):
///
/// - In [`LightingProfile::Ps2Authentic`]: always returns [`SpotLightTransitionMode::Spot`] (`3`).
/// - In `EnhancedEdition` / `NativeEnhanced`:
///   - `R_MAN_S_HALL_2F` (`0xD0`): [`SpotLightTransitionMode::Point`] (`2`) for all objects.
///   - `R_APT_W_RM_203` (`0x27`), `R_HTL_W_HALL_2F` (`0xA0`), `R_HTL_ALT_EMPLOYEE_STAIRS` (`0xAB`),
///     `R_HTL_ALT_W_ROOM_HALL_2F` (`0xB1`), `R_HTL_ALT_W_HALL_2F` (`0xB2`),
///     `R_HTL_ALT_E_ROOM_HALL_2F` (`0xB4`): [`SpotLightTransitionMode::Point`] (`2`) for James,
///     [`SpotLightTransitionMode::Spot`] (`3`) for other objects.
#[must_use]
pub const fn lighting_transition_mode(
    room_id: u32,
    is_player_james: bool,
    profile: LightingProfile,
) -> SpotLightTransitionMode {
    if matches!(profile, LightingProfile::Ps2Authentic) {
        return SpotLightTransitionMode::Spot;
    }
    const R_APT_W_RM_203: u32 = 0x27;
    const R_HTL_W_HALL_2F: u32 = 0xA0;
    const R_HTL_ALT_EMPLOYEE_STAIRS: u32 = 0xAB;
    const R_HTL_ALT_W_ROOM_HALL_2F: u32 = 0xB1;
    const R_HTL_ALT_W_HALL_2F: u32 = 0xB2;
    const R_HTL_ALT_E_ROOM_HALL_2F: u32 = 0xB4;
    const R_MAN_S_HALL_2F: u32 = 0xD0;

    match room_id {
        R_MAN_S_HALL_2F => SpotLightTransitionMode::Point,
        R_APT_W_RM_203
        | R_HTL_W_HALL_2F
        | R_HTL_ALT_EMPLOYEE_STAIRS
        | R_HTL_ALT_W_ROOM_HALL_2F
        | R_HTL_ALT_W_HALL_2F
        | R_HTL_ALT_E_ROOM_HALL_2F => {
            if is_player_james {
                SpotLightTransitionMode::Point
            } else {
                SpotLightTransitionMode::Spot
            }
        }
        _ => SpotLightTransitionMode::Spot,
    }
}

/// Evaluates `RunLightingTransition` (`Patches/LightingTransition.cpp:186-200`):
/// disables flashlight rendering during `CS_END_MARIA_EPILOGUE` (`0x5C`, `Patches.h:141`) and
/// `CS_BOWL_LAURA_EDDIE` (`0x19`, `Patches.h:74`) when SH2:EE fixes are active.
#[must_use]
pub const fn should_disable_cutscene_flashlight(
    cutscene_id: u32,
    profile: LightingProfile,
) -> bool {
    if matches!(profile, LightingProfile::Ps2Authentic) {
        return false;
    }
    const CS_BOWL_LAURA_EDDIE: u32 = 0x19;
    const CS_END_MARIA_EPILOGUE: u32 = 0x5C;
    matches!(cutscene_id, CS_BOWL_LAURA_EDDIE | CS_END_MARIA_EPILOGUE)
}
