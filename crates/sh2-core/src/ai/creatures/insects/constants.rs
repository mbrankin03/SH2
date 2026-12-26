//! Binary-verified constants and helpers for Room Insects / Mary Moth Swarm (`en_insect.c`).
//!
//! # Ground Truth
//! - `SLUS_202.28` (`docs/decomp/slus/Enemy/en_insect.c`): `enINSInitData` (`0x0027d0b0`),
//!   `enSetInsect` (`0x0027d210`), `enINSCtrlApproach` (`0x0027d640`), `enINSCtrlAttack`
//!   (`0x0027d800`), `enINSCtrlChase` (`0x0027db00`), `enINSMove` (`0x0027de00`),
//!   `enINSCheckWall` (`0x0027e0e0`), `enINSAnimeExec` (`0x0027e270`), `escape_point[3]`
//!   (`0x00375b60`).
//! - Retail PC `sh2pc.exe`: `enINSCtrlApproach` (`0x004abec0..0x004ac080`),
//!   `enINSCtrlAttack` (`0x004ac090`), `enINSCtrlChase` (`0x004ac300`),
//!   `enINSMove` (`0x004abc10`).

use glam::Vec3;

/// Discrete 30 Hz spring-recurrence tick interval (`enINSMove` `SLUS_202.28` `0x0027de00` /
/// `sh2pc.exe` `FUN_004abc10` `0x004abc10`, executed once per 30 Hz game frame).
pub const INSECT_SPRING_TICK_SECS: f32 = 1.0 / 30.0;

/// Vertical & speed-acceleration `shSway1f` turbulence amplitude (`0xc37a0000 = -250.0`,
/// `enINSMove` `SLUS_202.28` `0x0027de00` lines 485 & 495 / `sh2pc.exe` `0x004abc10` lines 8421 & 8439).
pub const INSECT_SWAY_VEL_AMP: f32 = -250.0;

/// Companion orbit-radius `shSway1f` turbulence amplitude (`0xc0a00000 = -5.0`,
/// `enINSMove` `SLUS_202.28` `0x0027de00` line 530 / `sh2pc.exe` `0x004abc10` line 8482).
pub const INSECT_SWAY_WING_AMP: f32 = -5.0;

/// Hyperbolic `shSway1f` sharpness parameter (`0x3dcccccd = 0.1`,
/// `enINSMove` `SLUS_202.28` `0x0027de00` / `sh2pc.exe` `0x004abc10`).
pub const INSECT_SWAY_SHARPNESS: f32 = 0.1;

/// Insect billboard size in PS2 world mm (`enSetSize(0x42480000)` = `50.0` mm in
/// `enINSInitData` `SLUS_202.28 0x0027d0b0` & `enSetInsect` `0x0027d210`).
pub const INSECT_BILLBOARD_SIZE_MM: f32 = 50.0;

/// PS2 CRT 4:3 non-square pixel-aspect multiplier (`512x448 -> 4:3`) used by `enEfctDrawInsect`
/// on PlayStation 2 (`SLUS_202.28 0x0014f440`). Retail PC (`sh2pc.exe` `FUN_004a4b80`) and
/// square-pixel `wgpu` render insect billboards 1:1 square without this stretch (`SH2-375`).
pub const INSECT_ASPECT_RATIO: f32 = 1.333_333_4;

/// 2×2 sprite-sheet cycle period (`0x2580 = 9600`, `enINSAnimeExec` `SLUS_202.28 0x0027e270`).
pub const INSECT_ANIM_PERIOD: i32 = 0x2580;

/// Per-frame divisor across the 4 quadrants (`0x960 = 2400`, `enINSAnimeExec` `SLUS_202.28 0x0027e270`).
pub const INSECT_ANIM_FRAME_DIVISOR: i32 = 0x0960;

/// Delta-time scale factor (`144000.0`, `enINSAnimeExec` `SLUS_202.28 0x0027e270`).
pub const INSECT_ANIM_DT_SCALE: f32 = 144_000.0;

/// Default Q12 animation speed (`0x0400 = 1024`, `enINSInitData` `0x0027d0b0` / `enSetInsect` `0x0027d210`).
pub const INSECT_ANIM_DEFAULT_SPEED_Q12: i16 = 0x0400;

/// Forward/backward wall probe half-span in mm (`0x43fa0000 = 500.0` mm, `enINSCheckWall` `SLUS_202.28 0x0027e0e0`).
pub const INSECT_WALL_PROBE_DIST_MM: f32 = 500.0;

/// Wall push-back distance along wall normal in mm (`0x42480000 = 50.0` mm, `enINSCheckWall` `SLUS_202.28 0x0027e0e0`).
pub const INSECT_WALL_PUSH_DIST_MM: f32 = 50.0;

/// Stage ID for Wood Side Apartments 2F (`ApartE2f`, `EvRoomInit` `sh2pc.exe` `0x0059b9d0`).
pub const STAGE_APART_E2F_ID: u16 = 7;

/// Numeric `RoomNameJms()` ID for Room 202 / Butterfly Room (`ap34`, `sh2pc.exe` `EvRoomInit`
/// `0x0059ba61: cmp esi, 0x16`).
pub const ROOM_APART_E2F_BUTTERFLY_ID: u16 = 0x16;

/// World-space home position `[x, y, z]` in PS2 mm passed to `enSetInsect` on entering Room 202
/// (`ap34`, `sh2pc.exe` `0x0059ba68: push 0x008e3254`, static vector at `0x008e3254`:
/// `[-22800.0, -700.0, 59200.0, 1.0]`).
pub const APART_E2F_INSECT_HOME_POS_MM: [f32; 3] = [-22_800.0, -700.0, 59_200.0];

/// Number of `RoomInsect` (`0x0f`) controllers spawned by `EvRoomInit` in Room 202 (`ap34`,
/// `sh2pc.exe` `0x0059ba66: push 0x5`, `0x0059ba6d: call 0x004ab8c0`). Each controller draws 2
/// billboards via `enEfctDrawInsect` (`0x0014f440`), yielding 10 visible flying moths.
pub const APART_E2F_INSECT_COUNT: usize = 5;

/// Per-axis random spawn scatter half-extent in PS2 mm passed to `shRandV_Scale` in `enSetInsect`
/// (`SLUS_202.28` `0x0027d210` line 100: `0x43fa0000` = `500.0` mm; retail PC `sh2pc.exe`
/// `0x004ab941: push 0x43fa0000`).
pub const EN_SET_INSECT_SCATTER_MM: f32 = 500.0;

/// Rooftop moth target altitude in PS2 world mm (`0xc6834000` = `-16800.0` mm, ~800 mm above the
/// `ru73` rooftop floor at `-16000.0` mm, keeping moths at James's chest/body level).
///
/// Overwritten verbatim onto the player target Y coordinate in all three combat moth states:
/// `enINSCtrlApproach` (`SLUS 0x0027d640` / `sh2pc 0x004abfd1`), `enINSCtrlAttack`
/// (`SLUS 0x0027d800` / `sh2pc 0x004ac0b9`), and `enINSCtrlChase` (`SLUS 0x0027db00` / `sh2pc 0x004ac343`).
pub const INSECT_ROOFTOP_ATTACK_TARGET_Y_MM: f32 = -16_800.0;

/// Retail PC `enINSCtrlApproach` pursuit timeout in 60 Hz ticks before escaping
/// (`sh2pc.exe` `0x004abef4..0x004ac056`: `[0x12c, 0x12c, 0x12c, 0x190, 0x258]`).
pub const INSECT_APPROACH_TIMEOUT_TICKS_PC: [f32; 5] = [300.0, 300.0, 300.0, 400.0, 600.0];

/// Retail PC `enINSCtrlApproach` pursuit speed multipliers by action difficulty
/// (`sh2pc.exe` `0x004ac010`: `[0.4, 0.6, 1.0, 1.0, 1.5]`).
pub const INSECT_APPROACH_SPEED_MULT_PC: [f32; 5] = [0.4, 0.6, 1.0, 1.0, 1.5];

/// Mary boss rooftop moth escape points (`escape_point[3]` `SLUS 0x00375b60`).
pub const INSECT_ESCAPE_POINTS: [Vec3; 3] = [
    Vec3::new(58_600.0, -16_500.0, 63_600.0),
    Vec3::new(61_400.0, -16_500.0, 63_600.0),
    Vec3::new(58_600.0, -16_500.0, 56_400.0),
];

/// Computes the 2×2 sprite-sheet UV rect `[u_min, v_min, u_max, v_max]` for `fly1.tbn2` frame `0..=3`
/// (`enEfctDrawInsect` `SLUS_202.28 0x0014f440`, `u = (frame & 1) * 0.5`, `v = (frame >> 1) * 0.5`).
#[must_use]
pub const fn insect_uv_quadrant(frame: u8) -> [f32; 4] {
    let f = frame & 3;
    let u0 = if (f & 1) != 0 { 0.5 } else { 0.0 };
    let v0 = if (f >> 1) != 0 { 0.5 } else { 0.0 };
    [u0, v0, u0 + 0.5, v0 + 0.5]
}

/// Advances the 2×2 insect sprite-sheet ticker (`enINSAnimeExec` `SLUS_202.28 0x0027e270`).
///
/// Formula:
/// - `timer += (speed_q12 as i32 * (dt * 144000.0) as i32) >> 12`
/// - wraps modulo `0x2580` (`9600`)
/// - `frame = ((timer / 0x960) & 3) as u8`
#[inline]
pub fn step_insect_anime(timer: &mut i32, speed_q12: i16, dt: f32) -> u8 {
    let dt_scaled = (dt.max(0.0) * INSECT_ANIM_DT_SCALE) as i32;
    let delta = (i32::from(speed_q12) * dt_scaled) >> 12;
    let mut next = *timer + delta;
    if next >= INSECT_ANIM_PERIOD {
        next %= INSECT_ANIM_PERIOD;
    } else if next < 0 {
        next = next.rem_euclid(INSECT_ANIM_PERIOD);
    }
    *timer = next;
    ((next / INSECT_ANIM_FRAME_DIVISOR) & 3) as u8
}
