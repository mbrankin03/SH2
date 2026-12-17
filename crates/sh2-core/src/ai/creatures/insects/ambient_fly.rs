//! Ambient Fly (`en_fly.c`) & Team Silent hyperbolic sway RNG (`shSway1f`, `SLUS_202.28`
//! `0x0016f080` / `sh2pc.exe` `FUN_00448770` `0x00448770`).

use crate::ai::sensory::normalize_angle;
use glam::Vec3;

use super::{insect_uv_quadrant, step_insect_anime, INSECT_ANIM_DEFAULT_SPEED_Q12};

/// Team Silent LCG multiplier (`shSway1f_asm` `SLUS_202.28` `0x0016f0a0` / `sh2pc.exe`
/// `FUN_00448770` `0x00448770`: `0x41c64e6d`, bit-identical under `& 0x7fffffff` to x86
/// `-0x3e39b193`).
const SH_RAND_LCG_MUL: u32 = 0x41c6_4e6d;

/// Team Silent LCG increment (`shSway1f_asm` `SLUS_202.28` `0x0016f0a0` / `sh2pc.exe` `0x00448770`).
const SH_RAND_LCG_INC: u32 = 0x3039;

/// Team Silent 31-bit LCG mask (`0x7fffffff`, `shSway1f_asm` `0x0016f0a0` / `0x00448770`).
const SH_RAND_LCG_MASK: u32 = 0x7fff_ffff;

/// Inverse of `2^31` (`4.656613e-10`, `sh2pc.exe` `FUN_00448770` `0x00448770` line 4500).
const SH_RAND_INV_2_31: f32 = 1.0 / 2_147_483_648.0;

/// Sign-flip test bit (`0x1000`) when `amplitude < 0.0` (`sh2pc.exe` `FUN_00448770` `0x00448770`
/// line 4495).
const SH_SWAY_SIGN_BIT: u32 = 0x1000;

/// Evaluates Team Silent's hyperbolic sway turbulence generator `shSway1f(amplitude, sharpness)`
/// (`SLUS_202.28` `0x0016f080` / `shSway1f_asm` `0x0016f0a0`, `sh2pc.exe` `FUN_00448770`
/// `0x00448770` lines 4486–4502).
///
/// - When `amplitude < 0.0`, advances the LCG once and flips sign if `(seed & 0x1000) != 0`,
///   yielding symmetric impulses in `[-|amplitude|, +|amplitude|]`.
/// - Advances the LCG again to produce `r = seed * 2^-31 ∈ [0, 1)` and returns
///   `(((sharpness + 1.0) * sharpness) / (r + sharpness) - sharpness) * signed_amplitude`.
#[inline]
pub fn sh_sway_1f(seed: &mut u32, amplitude: f32, sharpness: f32) -> f32 {
    let mut signed_amp = amplitude;
    if signed_amp < 0.0 {
        let next = seed
            .wrapping_mul(SH_RAND_LCG_MUL)
            .wrapping_add(SH_RAND_LCG_INC);
        *seed = next & SH_RAND_LCG_MASK;
        if (next & SH_SWAY_SIGN_BIT) != 0 {
            signed_amp = -signed_amp;
        }
    }
    *seed = seed
        .wrapping_mul(SH_RAND_LCG_MUL)
        .wrapping_add(SH_RAND_LCG_INC)
        & SH_RAND_LCG_MASK;
    let r = (*seed as f32) * SH_RAND_INV_2_31;
    (((sharpness + 1.0) * sharpness) / (r + sharpness) - sharpness) * signed_amp
}

/// Ambient Fly / Moth controller (`en_fly.c`: `flyInit` `0x001db2a0`, `flyMove` `0x001db3c0` / `sh2pc 0x005b6eb0`).
#[derive(Debug, Clone)]
pub struct AmbientFlyController {
    pub position: Vec3,
    pub base_y: f32,
    pub min_y: f32,
    pub max_y: f32,
    pub yaw: f32,
    pub vel_y: f32,
    pub yaw_acc: f32,
    pub yaw_off: f32,
    /// 2×2 sprite-sheet animation timer (`enINSAnimeExec` `0x0027e270`).
    pub anim_timer: i32,
    /// Q12 animation speed (`0x0400` default).
    pub anim_speed_q12: i16,
    /// Current 2×2 `fly1.tbn2` quadrant index `0..=3`.
    pub anim_frame: u8,
}

impl AmbientFlyController {
    /// Initialize ambient fly (`flyInit` `SLUS 0x001db2a0`).
    pub fn new(position: Vec3, initial_yaw: f32) -> Self {
        Self {
            position,
            base_y: position.y,
            min_y: position.y - 500.0,
            max_y: position.y + 500.0,
            yaw: normalize_angle(initial_yaw),
            vel_y: 0.0,
            yaw_acc: 0.0,
            yaw_off: 0.0,
            anim_timer: 0,
            anim_speed_q12: INSECT_ANIM_DEFAULT_SPEED_Q12,
            anim_frame: 0,
        }
    }

    /// Execute one tick of `flyMove` (`SLUS 0x001db3c0` / `sh2pc 0x005b6eb0`, 0% drift).
    ///
    /// - `sway_y`: sample in `[-25.0, 25.0]` matching `shSway1f(-25.0, 0.1)`.
    /// - `sway_yaw`: sample in `[-0.034906585, 0.034906585]` (`±2°`) matching `shSway1f(-0.034906585, 0.1)`.
    pub fn update(&mut self, sway_y: f32, sway_yaw: f32, dt: f32) {
        self.vel_y = ((self.vel_y + sway_y) - (self.position.y - self.base_y) * 0.01) * 0.95;
        self.position.y = (self.position.y + self.vel_y).clamp(self.min_y, self.max_y);

        self.yaw_acc = ((self.yaw_acc + sway_yaw) - self.yaw_off * 0.01) * 0.95;
        self.yaw_off = (self.yaw_off + self.yaw_acc) * 0.95;

        let step = self.yaw_off.clamp(-0.261_799_4, 0.261_799_4);
        self.yaw = normalize_angle(self.yaw + step);

        // Moves at 1500.0 mm/s (`flyMove` `0x001db3c0` / `0x005b6eb0`).
        self.position.x += self.yaw.sin() * (dt * 1500.0);
        self.position.z += self.yaw.cos() * (dt * 1500.0);
        self.anim_frame = step_insect_anime(&mut self.anim_timer, self.anim_speed_q12, dt);
    }

    /// Returns the active 2×2 `fly1.tbn2` UV quadrant `[u_min, v_min, u_max, v_max]`.
    #[must_use]
    pub const fn uv_quadrant(&self) -> [f32; 4] {
        insect_uv_quadrant(self.anim_frame)
    }
}
