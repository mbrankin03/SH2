//! Final Boss Rooftop (`ru73`, `0x000d_0049`) fog, clear-color, and black pit cover quad logic:
//! - Retail `sh2pc.exe` `FUN_0050e530` (`0x0050e530:9169-9178`): switches stairwell (`cam_y > -16000.0`)
//!   fog RGB to black (`0x00000000`) while preserving `RU_DrawEnvData[15]` (`0x00800580`) storm-grey
//!   (`[0x64, 0x64, 0x64]`) on the upper rooftop (`cam_y <= -16000.0`).
//! - SH2:EE `FinalAreaBoss1ASM` & `FinalAreaBoss2ASM` (`Patches/FogAdjustments.cpp:40,76-125`):
//!   shifts the rooftop/stairwell threshold to `-15750.0` mm and disables upper-rooftop depth fog.
//! - Retail `sh2pc.exe` `0x004413ad..0x0044159d` & SH2:EE `RunFinalBossRoomFix`
//!   (`Patches/FinalBossRoomFix.cpp:28-41`): opaque unlit, unfogged black stairwell pit cover quad
//!   (`0xff000000`, `X = [56350..63650]`, `Z = [54350..65650]`) in Vanilla PS2/PC (`Y = -12000.0`
//!   on rooftop, `Y = -4000.0` in mid-shaft), retired on rooftop in SH2:EE where real `geo[2]`/`geo[3]`
//!   bottom geometry and `clip_far = 30000.0` mm seal the shaft.

use super::constants::{
    FINAL_BOSS_CAMERA_Y_THRESHOLD_MM, FINAL_BOSS_VANILLA_CAMERA_Y_THRESHOLD_MM,
    RU73_BLACK_PIT_PLAYER_Y_MID_MM, RU73_BLACK_PIT_PLAYER_Y_ROOF_MM, RU73_BLACK_PIT_QUAD_Y_MID_MM,
    RU73_BLACK_PIT_QUAD_Y_ROOF_MM,
};
use crate::cutscene::{FINAL_BOSS_JAMES_ELEVATION_THRESHOLD_Y, R_FINAL_BOSS_RM_ID};

/// Returns `true` when the camera is on the upper rooftop of the Final Boss arena (`ru73`,
/// `0x000d_0049`) rather than inside the lower metal stairwell:
/// - Strict 1:1 Vanilla PS2/PC (`enable_sh2ee_world_fixes == false`): `camera_pos_y_mm <= -16000.0`
///   (`sh2pc.exe` `FUN_0050e530` `0x0050e530:9172` and `0x0044073d`, `0x006388c0 = -16000.0`).
/// - SH2:EE (`enable_sh2ee_world_fixes == true`): `camera_pos_y_mm < -15750.0`
///   (`FogAdjustments.cpp:40,76-125` `FinalAreaBoss1ASM` & `FinalAreaBoss2ASM`).
#[inline]
#[must_use]
pub const fn is_final_boss_upper_rooftop_camera(
    camera_pos_y_mm: f32,
    enable_sh2ee_world_fixes: bool,
) -> bool {
    if enable_sh2ee_world_fixes {
        camera_pos_y_mm < FINAL_BOSS_CAMERA_Y_THRESHOLD_MM
    } else {
        camera_pos_y_mm <= FINAL_BOSS_VANILLA_CAMERA_Y_THRESHOLD_MM
    }
}

/// Resolves the framebuffer clear color RGBA for `ru73` (`0x000d_0049`) matching `sh2pc.exe`
/// `FUN_0050e530` (`0x0050e530:9169-9178`) and SH2:EE `FinalAreaBoss1ASM`
/// (`FogAdjustments.cpp:76-95`):
/// - On the upper rooftop (`is_final_boss_upper_rooftop_camera == true`), preserves `RU[15]`'s
///   storm-grey `[0x64, 0x64, 0x64, 0x64]` sky visible through the open windows & roof trusses.
/// - In the lower stairwell below the roof (`is_final_boss_upper_rooftop_camera == false`),
///   switches clear RGB to pitch black `[0x00, 0x00, 0x00]` so the stairwell shaft never reveals
///   a bright storm-grey void.
#[inline]
#[must_use]
pub const fn resolve_final_boss_clear_color_rgba(
    base_clear_rgba: Option<[u8; 4]>,
    packed_map_id: Option<u32>,
    camera_pos_y_mm: f32,
    enable_sh2ee_world_fixes: bool,
) -> Option<[u8; 4]> {
    if !matches!(packed_map_id, Some(0x000d_0049)) {
        return base_clear_rgba;
    }
    if is_final_boss_upper_rooftop_camera(camera_pos_y_mm, enable_sh2ee_world_fixes) {
        base_clear_rgba
    } else {
        let a = match base_clear_rgba {
            Some([_, _, _, alpha]) => alpha,
            None => 0x64,
        };
        Some([0, 0, 0, a])
    }
}

/// Evaluates the exact world Y altitude (PS2 mm) of Team Silent's opaque black stairwell pit cover
/// quad (`0xff000000`, `D3DRS_FOGENABLE = 0`, `X = [56350..63650]`, `Z = [54350..65650]`) in
/// Final Boss `ru73` (`sh2pc.exe` `0x004413ad..0x0044159d`), gated by SH2:EE `RunFinalBossRoomFix`
/// (`FinalBossRoomFix.cpp:30-35`):
///
/// - Outside `R_FINAL_BOSS_RM`: `None`.
/// - When `enable_sh2ee_world_fixes && player_y_mm < -14600.0`: `None` (SH2:EE patches `0x0063b854`
///   to `-30000.0`, retiring the black cover quad while rendering real `geo[2]`/`geo[3]` bottom
///   floor at `Y = +4000` with `clip_far = 30000.0`).
/// - Strict Vanilla PS2/PC (or lower shaft `player_y_mm >= -14600.0`):
///   - `player_y_mm < -15500.0 || flag_504 || cam_y_mm < -16000.0` -> `Some(-12000.0)` (`0x0063b854`).
///   - `player_y_mm < -9750.0` -> `Some(-4000.0)` (`0x006388f8`).
///   - Otherwise `None`.
#[inline]
#[must_use]
pub const fn evaluate_ru73_black_pit_quad_y_mm(
    room_id: u32,
    player_y_mm: f32,
    cam_y_mm: f32,
    flag_504: bool,
    enable_sh2ee_world_fixes: bool,
) -> Option<f32> {
    if room_id != R_FINAL_BOSS_RM_ID {
        return None;
    }
    if enable_sh2ee_world_fixes && player_y_mm < FINAL_BOSS_JAMES_ELEVATION_THRESHOLD_Y {
        return None;
    }
    if player_y_mm < RU73_BLACK_PIT_PLAYER_Y_ROOF_MM
        || flag_504
        || cam_y_mm < FINAL_BOSS_VANILLA_CAMERA_Y_THRESHOLD_MM
    {
        Some(RU73_BLACK_PIT_QUAD_Y_ROOF_MM)
    } else if player_y_mm < RU73_BLACK_PIT_PLAYER_Y_MID_MM {
        Some(RU73_BLACK_PIT_QUAD_Y_MID_MM)
    } else {
        None
    }
}
