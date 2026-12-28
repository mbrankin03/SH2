//! Room-specific water-depth footstep override matching `enCheckWater`
//! (`SLUS_202.28` `0x00141ed0`, `Enemy/en_common.c:635-672` / `sh2pc.exe` `FUN_004a5dc0` `0x004a5dc0`).

use glam::Vec3;

/// Water-wading footstep / crawl splash SE ID (`0x4978` = `18808`), emitted by `en_mkn.c`,
/// `en_scu.c`, `en_nse.c`, `en_pap.c`, `en_red.c`, and `en_oni.c` whenever [`en_check_water`]
/// returns `true`.
pub const SE_ENEMY_WATER_STEP: u32 = 0x4978;

/// Returns the exact PS2/PC Y-down water surface threshold in mm for `room_id`, or `None` when
/// the room has no standing-water footstep override (`enCheckWater` `0x00141ed0` / `0x004a5dc0`).
///
/// Verified zero drift between `SLUS_202.28` and retail PC `sh2pc.exe` jump table
/// `0x004a5e60` / index map `0x004a5e88` (`0x004a5de6..0x004a5e9f`, floats `0x6b34b4..0x6b34d0`
/// and `0x69f388 = 160.0`).
#[must_use]
pub const fn en_water_threshold_y_mm(room_id: u32) -> Option<f32> {
    match room_id {
        0xb9 => Some(-350.0),
        0xb8 => Some(-360.0),
        0xab => Some(-320.0),
        0xb7 => Some(-310.0),
        0xb6 => Some(-280.0),
        0xbb => Some(160.0),
        0x7a | 0x7c => Some(-165.0),
        0x7e | 0x80 | 0x82 | 0x85 => Some(-180.0),
        0x62 | 0x63 => Some(-200.0),
        _ => None,
    }
}

/// Evaluates `enCheckWater` (`0x00141ed0` / `0x004a5dc0`): returns `true` when `pos_mm.y` is at
/// or below (PS2 Y-down: `pos_mm.y >= threshold`) the water threshold for the resolved room.
#[must_use]
pub fn en_check_water(stage_id: u16, pos_mm: Vec3) -> bool {
    let room_id = u32::from(crate::campaign::room_name::room_name_for_stage_pos(
        stage_id,
        pos_mm.to_array(),
    ));
    en_water_threshold_y_mm(room_id).is_some_and(|threshold| pos_mm.y >= threshold)
}
