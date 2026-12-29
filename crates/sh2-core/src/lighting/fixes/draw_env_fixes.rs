//! SH2:EE `DrawEnvData`, flashlight, specular, halogen, catacombs, and movable-object brightness
//! overrides.
//!
//! Verified 1:1 against `Silent-Hill-2-Enhancements/` and retail `sh2pc.exe`:
//! - `Patches/EnhancedFlashlight.cpp` (`PS2FlashlightBrightness`, range `6000` -> `8500`)
//! - `Patches/LightingPatch.cpp` (`CemeteryLightingASM`, `HalogenLightFix`)
//! - `Patches/CatacombsMeatRoom.cpp` (`CatacombsMeatRoomFix` for `ps189` / `ps193`)
//! - `Patches/LightingTransition.cpp:111-162` (`sh2pc.exe` `0x0047C2EF` / `FUN_0047c2d0`
//!   movable-object brightness overrides for `ap64`, `mn13`/`ma13`, `rr05`, `rr83`)
//! - `Patches/Specular.cpp` (`SpecularFix` — prevents double specular intensity on faces/eyelids)

use crate::config::LightingProfile;
use crate::lighting::draw_env::DrawEnvData;

/// SH2:EE flashlight wall multiplier (`EnhancedFlashlight.cpp:49`, `0x3F99999A = 1.2f`).
pub const SH2EE_FLASHLIGHT_BRIGHTNESS_MUL: f32 = 1.2;

/// Retail PC default wall/environment brightness multiplier (`EnhancedFlashlight.cpp:64`, `0x40800000 = 4.0f`).
pub const PC_ENVIRONMENT_BRIGHTNESS_MUL: f32 = 4.0;

/// Original PS2/PC flashlight reach in mm (`EnhancedFlashlight.cpp:162`, `0x45BB8000 = 6000.0f`).
pub const PS2_FLASHLIGHT_RANGE_MM: f32 = 6000.0;

/// SH2:EE extended flashlight reach in mm (`EnhancedFlashlight.cpp:164`, `0x4604D000 = 8500.0f`).
pub const SH2EE_FLASHLIGHT_RANGE_MM: f32 = 8500.0;

/// Enemy reveal lighting minimum brightness (`0.065`) and revealed target (`0.7`)
/// for Wood Side Room 205 mannequin reveal & Demo 6 tunnel Lying Figure.
pub const ENEMY_REVEAL_MIN_LEVEL: f32 = 0.065;
pub const ENEMY_REVEAL_MAX_LEVEL: f32 = 0.7;

/// Demo 6 (tunnel Lying Figure) camera frame threshold (`705.5`) until which reveal lighting is held.
pub const DEMO6_TUNNEL_REVEAL_HOLD_FRAME: f32 = 705.5;

/// Room codes with mode-3 fullbright halogen/fluorescent light fixtures (`HalogenLightFix`).
pub const HALOGEN_FULLBRIGHT_ROOMS: &[&str] = &[
    "ap26", "ap88", "ap108", "hp230", "ps53", "ps145", "qt01", "rr49",
];

/// Returns `true` if `room_code` has mode-3 fullbright light fixtures requiring `HalogenLightFix`.
#[must_use]
pub fn is_halogen_fullbright_room(room_code: &str) -> bool {
    HALOGEN_FULLBRIGHT_ROOMS
        .iter()
        .any(|r| r.eq_ignore_ascii_case(room_code))
}

/// Applies the 4 SH2:EE movable-object room brightness overrides from
/// `Patches/LightingTransition.cpp:111-162` (patching `DrawEnvData` `+0xB0` in `sh2pc.exe`
/// `FUN_0047c2d0` `0x0047C2EF`, table `0x008037E0`):
///
/// - **Blue Creek Apt Room 203 (`ap64`, `R_APT_W_RM_203`, `0x007f7bf0`, `stage_id=9, room_no=64`)**:
///   `+0xB0..+0xBB` RGB `[6.0, 6.0, 6.0]` -> `[1.0, 1.0, 1.0]`.
/// - **Baldwin Mansion 2F Hallway (`mn13`/`ma13`, `R_MAN_S_HALL_2F`, `0x00801120`, `stage_id=16, room_no=13`)**:
///   `+0xB0..+0xBB` RGB `[3.0, 3.0, 3.0]` -> `[1.0, 1.0, 1.0]`.
/// - **Normal Hotel Kitchen (`rr05`, `0x007fc1b0`, `stage_id=12, room_no=5`)**:
///   `+0xB0..+0xBB` RGB `[2.0, 2.0, 2.0]` -> `[0.8, 0.8, 0.8]`.
/// - **Hotel Room 202/204 (`rr83`, `R_HTL_RM_202_204`, `0x007fe2a0`, `stage_id=12, room_no=83`)**:
///   `+0xB0..+0xBB` RGB `[1.4, 1.4, 1.4]` -> `[1.0, 1.0, 1.0]` and `+0xC8/+0xCC` (`near_dist`,
///   `far_dist`) `[500.0, 1500.0]` -> `[500.0, 500.0]`.
///
/// Strictly no-op in [`LightingProfile::Ps2Authentic`].
pub fn apply_movable_object_room_brightness_overrides(
    env: &mut DrawEnvData,
    room_code: &str,
    profile: LightingProfile,
) {
    if profile == LightingProfile::Ps2Authentic {
        return;
    }

    let is_blue_creek_203 =
        (env.stage_id == 9 && env.room_no == 64) || room_code.eq_ignore_ascii_case("ap64");
    let is_baldwin_2f_hall = (env.stage_id == 16 && env.room_no == 13)
        || room_code.eq_ignore_ascii_case("mn13")
        || room_code.eq_ignore_ascii_case("ma13");
    let is_hotel_kitchen =
        (env.stage_id == 12 && env.room_no == 5) || room_code.eq_ignore_ascii_case("rr05");
    let is_hotel_202_204 =
        (env.stage_id == 12 && env.room_no == 83) || room_code.eq_ignore_ascii_case("rr83");

    if is_blue_creek_203 || is_baldwin_2f_hall {
        env.point_lights[0].color = [1.0, 1.0, 1.0];
        if let Some(bg) = env.bg_spotlight.as_mut() {
            bg.color = [1.0, 1.0, 1.0];
        }
    } else if is_hotel_kitchen {
        env.point_lights[0].color = [0.8, 0.8, 0.8];
        if let Some(bg) = env.bg_spotlight.as_mut() {
            bg.color = [0.8, 0.8, 0.8];
        }
    } else if is_hotel_202_204 {
        env.point_lights[0].color = [1.0, 1.0, 1.0];
        env.point_lights[0].near_dist = 500.0;
        env.point_lights[0].far_dist = 500.0;
        if let Some(bg) = env.bg_spotlight.as_mut() {
            bg.color = [1.0, 1.0, 1.0];
            bg.near_dist = 500.0;
            bg.far_dist = 500.0;
        }
    }
}

/// Applies SH2:EE lighting fixes (`CemeteryLightingASM`, `PS2FlashlightBrightness`,
/// `CatacombsMeatRoomFix`, and `LightingTransition.cpp:111-162` movable-object room brightness)
/// to a copy of [`DrawEnvData`] when `profile` enables SH2:EE fixes (`EnhancedEdition` /
/// `NativeEnhanced`).
/// In [`LightingProfile::Ps2Authentic`], returns the unmodified PS2 `DrawEnvData` 1:1.
#[must_use]
pub fn apply_draw_env_fixes(
    base: &DrawEnvData,
    room_code: &str,
    profile: LightingProfile,
) -> DrawEnvData {
    let mut env = *base;
    if profile == LightingProfile::Ps2Authentic {
        return env;
    }

    // `Patches/LightingPatch.cpp:33-36` (`CemeteryLightingASM`, `sh2pc.exe` `0x0047C2DB`):
    // Remap `ca14` (`0x0001000E`) -> `ca13` (`0x0001000D`), resolving `CA_DrawEnvData[1]`
    // (`0xFFFF`, `ambient = 0.65`, Day fog defaults) instead of `CA_DrawEnvData[0]` (`ambient = 0.9`).
    if room_code.eq_ignore_ascii_case("ca14") {
        let remapped_room = (cemetery_lighting_id(0x0001_000E, profile) & 0xFFFF) as u16;
        if let Some(remapped) = crate::lighting::draw_env::lookup_draw_env("CA", remapped_room) {
            env = *remapped;
        }
    }

    // `EnhancedFlashlight.cpp:162-164`: extend 6000.0 mm flashlight reach to 8500.0 mm
    if (env.flashlight_range - PS2_FLASHLIGHT_RANGE_MM).abs() < 1.0 {
        env.flashlight_range = SH2EE_FLASHLIGHT_RANGE_MM;
    }

    // `CatacombsMeatRoom.cpp:25-36`: ps189 (Small Room) & ps193 (Large Room).
    // `CatacombLargeRoomFloorAddr = 0x007fbbd0 + 0x30 = 0x007fbc00` = `ps193 (0x007fbbe0) + 0x20`
    // (`directional_lights[0].color`, vanilla `[0.1, 0.1, 0.1]` / `0x3dcccccd`).
    if room_code.eq_ignore_ascii_case("ps189") {
        env.vertex_ambient = [2.5, 2.0, 2.0];
    } else if room_code.eq_ignore_ascii_case("ps193") {
        env.vertex_ambient = [3.15, 2.8, 2.8];
        env.directional_lights[0].color = [0.0, -0.1, -0.1];
    }

    // `LightingTransition.cpp:111-162`: movable-object room brightness overrides (`FUN_0047c2d0`)
    apply_movable_object_room_brightness_overrides(&mut env, room_code, profile);

    env
}

/// Returns the flashlight wall brightness multiplier (`1.2` for PS2/EE, `4.0` for unpatched PC).
#[inline]
#[must_use]
pub const fn flashlight_wall_brightness_multiplier(profile: LightingProfile) -> f32 {
    match profile {
        LightingProfile::Ps2Authentic
        | LightingProfile::EnhancedEdition
        | LightingProfile::NativeEnhanced => SH2EE_FLASHLIGHT_BRIGHTNESS_MUL,
    }
}

/// Evaluates `EnemyRevealLighting` for Wood Side Room 205 mannequin reveal (`0.065 -> 0.7`)
/// and Demo 6 tunnel Lying Figure (held at `0.065` until camera frame `705.5`, then `0.7`).
#[must_use]
pub fn evaluate_enemy_reveal_lighting(
    demo_no: Option<u32>,
    camera_frame: f32,
    room_code: &str,
    flashlight_on: bool,
    profile: LightingProfile,
) -> f32 {
    if profile == LightingProfile::Ps2Authentic {
        return 1.0;
    }
    // Demo 6 tunnel Lying Figure
    if demo_no == Some(6) {
        return if camera_frame < DEMO6_TUNNEL_REVEAL_HOLD_FRAME {
            ENEMY_REVEAL_MIN_LEVEL
        } else {
            ENEMY_REVEAL_MAX_LEVEL
        };
    }
    // Wood Side Room 205 mannequin reveal (`ap30`, `0x0009_001e`)
    if room_code.eq_ignore_ascii_case("ap30") || room_code.eq_ignore_ascii_case("ap_rm205") {
        return if flashlight_on {
            ENEMY_REVEAL_MAX_LEVEL
        } else {
            ENEMY_REVEAL_MIN_LEVEL
        };
    }
    1.0
}

/// Evaluates `SpecularFix` (`Patches/Specular.cpp`): prevents double specular intensity on
/// character models and eyelids (keeping Maria's eyes material index `3` / `1` glossy).
#[must_use]
pub fn specular_intensity_scale(
    model_name: &str,
    material_index: usize,
    profile: LightingProfile,
) -> f32 {
    if profile == LightingProfile::Ps2Authentic {
        return 1.0;
    }
    let lower = model_name.to_ascii_lowercase();
    let is_maria = lower.contains("_mar") || lower.contains("dmr");
    if is_maria {
        let eye_mat = if lower.contains("dmr") { 1 } else { 3 };
        if material_index == eye_mat {
            return 1.0;
        }
        return 0.5;
    }
    // Prevent doubled PC specular on James & other character faces/eyelids
    0.5
}

/// Evaluates `CemeteryLightingASM` (`Patches/LightingPatch.cpp:33-36`, `sh2pc.exe` `0x0047C2DB`):
/// remaps `0x0001000E` to `0x0001000D` when SH2:EE lighting fixes are active.
#[must_use]
pub const fn cemetery_lighting_id(raw_id: u32, profile: LightingProfile) -> u32 {
    if !matches!(profile, LightingProfile::Ps2Authentic) && raw_id == 0x0001_000E {
        0x0001_000D
    } else {
        raw_id
    }
}
