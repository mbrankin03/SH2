//! Shattering Window & Street-Car Glass Burst (`Effect/ef_broken_glass.c`,
//! `SLUS_202.28` `0x0013a8f0..0x0013bc80`, `sh2pc.exe` `0x004f23f0..0x004f2c20`).

use glam::{Mat3, Vec3};
use std::f32::consts::{PI, TAU};

use super::super::FxRng;

/// Number of irregular glass quads in a single `ef_broken_glass.c` burst
/// (`InitEffectVertexBrokenGlass` `0x0013aa40`: `iVar1 < 300`, `0x4b0` = 1200 vertices).
pub const BROKEN_GLASS_PARTICLE_COUNT: usize = 300;

/// Maximum simultaneous `ef_broken_glass.c` bursts (`1`), matching PS2's single global
/// `particle[300]` array (`SLUS_202.28` `0x00491920`, `InitEffectObjectBrokenGlass` `0x0013a8f0`).
pub const MAX_ACTIVE_WINDOW_BURSTS: usize = 1;

/// Base half-width/half-height in PS2 mm (`0x40a00000` = `5.0`,
/// `InitEffectObjectBrokenGlass` `0x0013a8f0`).
pub const BROKEN_GLASS_BASE_HALF_SIZE_MM: f32 = 5.0;

/// Phase-1 gravity acceleration in PS2 mm/s² (`GetParticleTrans` `0x0013b8b0`: `2450.0`,
/// half-gravity `1225.0`).
pub const BROKEN_GLASS_PHASE1_GRAVITY_MM_S2: f32 = 2450.0;

/// Phase-2 post-apex gravity scale base in PS2 mm/s² (`GetParticleTrans` `0x0013b8b0`:
/// `fall_scale * 0.5 * 4900.0 * dt²`).
pub const BROKEN_GLASS_PHASE2_GRAVITY_MM_S2: f32 = 4900.0;

/// Tumble angular velocity around X (`4π` = `12.566371` rad/s, `ReplaceParticlePos` `0x0013b750`).
pub const BROKEN_GLASS_TUMBLE_X_RAD_S: f32 = 12.566_371;

/// Tumble angular velocity around Y (`8π/3` = `8.377581` rad/s, `ReplaceParticlePos` `0x0013b750`).
pub const BROKEN_GLASS_TUMBLE_Y_RAD_S: f32 = 8.377_581;

/// Base RGBA (`0x62, 0x60, 0x58, 0x70`) for `CalcLightParam` (`0x0013bac0`).
pub const BROKEN_GLASS_BASE_RGBA_U8: [u8; 4] = [0x62, 0x60, 0x58, 0x70];

/// Specular flash angular half-window in radians (`0.2`, `CalcLightParam` `0x0013bac0`).
pub const BROKEN_GLASS_FLASH_WINDOW_RAD: f32 = 0.2;

/// Specular flash RGB delta (`+0x34` = `+52`) per matching axis (`CalcLightParam` `0x0013bac0`).
pub const BROKEN_GLASS_FLASH_RGB_ADD: u8 = 0x34;

/// Specular flash alpha delta (`+8`) per matching axis (`CalcLightParam` `0x0013bac0`).
pub const BROKEN_GLASS_FLASH_ALPHA_ADD: u8 = 8;

/// UV tile step (`0.0625` = `1/16`, `SetBrokenGlassSTValue` `0x0013af40`).
pub const GLASS_UV_STEP: f32 = 0.0625;

/// Degree-to-radian multiplier (`0.017453292`, `InitParticleParam` `0x0013ad60`).
pub(super) const DEG_TO_RAD: f32 = 0.017_453_292;

/// Single irregular shard in [`BrokenGlassBurst`] (`Effect/ef_broken_glass.c` `0x0013ad60..0x0013bc80`).
#[derive(Debug, Clone, Copy)]
pub struct BrokenGlassParticle {
    /// Initial local spawn offset `(±150, ±150, ±5)` mm (`InitParticleParam` `0x0013ad60`).
    pub local_offset: Vec3,
    /// Current ballistic displacement from `local_offset` in PS2 mm (`GetParticleTrans` `0x0013b8b0`).
    pub trans: Vec3,
    /// Initial velocity `(±440, -(rand*2880+120), rand*500+45)` mm/s (`0x0013ad60`).
    pub vel: Vec3,
    /// Current Euler tumble angles `(rx, ry, rz)` in radians (`ReplaceParticlePos` `0x0013b750`).
    pub rot_rad: Vec3,
    /// Four irregular local XY corner positions in PS2 mm (`SetGlassVertex` `0x0013bc80`).
    pub local_corners: [[f32; 2]; 4],
    /// Sub-atlas UV rect `[u_min, v_min, u_max, v_max]` in `glas03.tbn2` (`SetBrokenGlassSTValue` `0x0013af40`).
    pub uv_rect: [f32; 4],
    /// Recorded apex Y displacement once vertical velocity crosses `0.0` (`+0xa4`, `0x0013b8b0`).
    pub apex_y: f32,
    /// Post-apex gravity multiplier `rand * 0.45 + 0.05` (`+0xa8`, `0x0013b8b0`).
    pub fall_scale: f32,
    /// Elapsed burst time when apex was reached (`+0xac`, `0x0013b8b0`).
    pub apex_time: f32,
    /// Whether the shard has transitioned to phase-2 falling.
    pub past_apex: bool,
    /// World-space center position updated on each step.
    pub world_pos: Vec3,
    /// Evaluated `CalcLightParam` (`0x0013bac0`) RGBA in `0..255`.
    pub rgba_u8: [u8; 4],
}

impl BrokenGlassParticle {
    /// Evaluates `CalcLightParam` (`SLUS_202.28` `0x0013bac0`) for this shard against
    /// the burst's reference direction angle `(dir_angle_x, dir_angle_y)`.
    #[must_use]
    pub fn calc_light_param(&self, dir_angle_x: f32, dir_angle_y: f32) -> [u8; 4] {
        let mut rgb_add: u16 = 0;
        let mut alpha: u16 = u16::from(BROKEN_GLASS_BASE_RGBA_U8[3]);
        if self.rot_rad.x > dir_angle_x - BROKEN_GLASS_FLASH_WINDOW_RAD
            && self.rot_rad.x < dir_angle_x + BROKEN_GLASS_FLASH_WINDOW_RAD
        {
            rgb_add += u16::from(BROKEN_GLASS_FLASH_RGB_ADD);
            alpha += u16::from(BROKEN_GLASS_FLASH_ALPHA_ADD);
        }
        if self.rot_rad.y > dir_angle_y - BROKEN_GLASS_FLASH_WINDOW_RAD
            && self.rot_rad.y < dir_angle_y + BROKEN_GLASS_FLASH_WINDOW_RAD
        {
            rgb_add += u16::from(BROKEN_GLASS_FLASH_RGB_ADD);
            alpha += u16::from(BROKEN_GLASS_FLASH_ALPHA_ADD);
        }
        [
            (u16::from(BROKEN_GLASS_BASE_RGBA_U8[0]) + rgb_add).min(255) as u8,
            (u16::from(BROKEN_GLASS_BASE_RGBA_U8[1]) + rgb_add).min(255) as u8,
            (u16::from(BROKEN_GLASS_BASE_RGBA_U8[2]) + rgb_add).min(255) as u8,
            alpha.min(255) as u8,
        ]
    }
}

/// Full 300-shard shattering window/street-car glass burst
/// (`Effect/ef_broken_glass.c` `0x0013a8f0..0x0013bc80` / `sh2pc` `0x004f23f0..0x004f2c20`).
#[derive(Debug, Clone)]
pub struct BrokenGlassBurst {
    /// World-space burst origin in PS2 mm (Y-down).
    pub origin: Vec3,
    /// Burst orientation Euler angles `(pitch_x, yaw_y, roll_z)` derived from shatter direction
    /// (`GetAngleFromVec` `0x0013bc60`).
    pub dir_angle: Vec3,
    /// Total elapsed time `_total_time` in seconds (`DrawBrokenGlass` `0x0013b470`).
    pub total_time: f32,
    /// All 300 irregular shards (`InitEffectVertexBrokenGlass` `0x0013aa40`).
    pub particles: Vec<BrokenGlassParticle>,
    /// True once all shards have fallen past `floor_y_mm` (`IsBrokenGlassEffectFinished` `0x0013bbc0`).
    pub finished: bool,
}

impl BrokenGlassBurst {
    /// Spawns a 300-shard burst at `origin` directed along `direction`
    /// (`InitEffectObjectBrokenGlass` `0x0013a8f0`, `InitEffectVertexBrokenGlass` `0x0013aa40`,
    /// `InitParticleParam` `0x0013ad60`, `SetBrokenGlassSTValue` `0x0013af40`,
    /// `SetGlassVertex` `0x0013bc80`).
    #[must_use]
    pub fn spawn(origin: Vec3, direction: Vec3, rng: &mut FxRng) -> Self {
        let dir = direction.normalize_or_zero();
        let yaw_y = dir.x.atan2(dir.z);
        let horiz = (dir.x * dir.x + dir.z * dir.z).sqrt();
        let pitch_x = (-dir.y).atan2(horiz);
        let dir_angle = Vec3::new(pitch_x, yaw_y, 0.0);
        let dir_mat = Mat3::from_rotation_y(dir_angle.y) * Mat3::from_rotation_x(dir_angle.x);

        let mut particles = Vec::with_capacity(BROKEN_GLASS_PARTICLE_COUNT);
        for _ in 0..BROKEN_GLASS_PARTICLE_COUNT {
            // `InitEffectVertexBrokenGlass` (`0x0013aa40` line 118): base 5.0 * (rand*2.5 + 0.5)
            let half_w = BROKEN_GLASS_BASE_HALF_SIZE_MM * (rng.next_f32() * 2.5 + 0.5);
            let half_h = BROKEN_GLASS_BASE_HALF_SIZE_MM * (rng.next_f32() * 2.5 + 0.5);
            // `SetGlassVertex` (`0x0013bc80`): 4 irregular corners scaled by (rand*2.0 + 0.5)
            let local_corners = [
                [
                    -half_w * (rng.next_f32() * 2.0 + 0.5),
                    -half_h * (rng.next_f32() * 2.0 + 0.5),
                ],
                [
                    half_w * (rng.next_f32() * 2.0 + 0.5),
                    -half_h * (rng.next_f32() * 2.0 + 0.5),
                ],
                [
                    -half_w * (rng.next_f32() * 2.0 + 0.5),
                    half_h * (rng.next_f32() * 2.0 + 0.5),
                ],
                [
                    half_w * (rng.next_f32() * 2.0 + 0.5),
                    half_h * (rng.next_f32() * 2.0 + 0.5),
                ],
            ];
            // `InitParticleParam` (`0x0013ad60`)
            let rot_rad = Vec3::new(
                rng.sway(-180.0, 180.0) * DEG_TO_RAD,
                rng.sway(-180.0, 180.0) * DEG_TO_RAD,
                rng.sway(-180.0, 180.0) * DEG_TO_RAD,
            );
            let local_offset = Vec3::new(
                rng.sway(-150.0, 150.0),
                rng.sway(-150.0, 150.0),
                rng.sway(-5.0, 5.0),
            );
            let vel = Vec3::new(
                rng.sway(-440.0, 440.0),
                -(rng.next_f32() * 2880.0 + 120.0),
                rng.next_f32() * 500.0 + 45.0,
            );
            // `SetBrokenGlassSTValue` (`0x0013af40`): 3x3 UV grid with 0.0625 step
            let tile = (rng.next_u32() % 9) as usize;
            let col = (tile % 3) as f32;
            let row = (tile / 3) as f32;
            let uv_rect = [
                col * GLASS_UV_STEP,
                row * GLASS_UV_STEP,
                (col + 1.0) * GLASS_UV_STEP,
                (row + 1.0) * GLASS_UV_STEP,
            ];

            let world_pos = origin + dir_mat * local_offset;
            let mut p = BrokenGlassParticle {
                local_offset,
                trans: Vec3::ZERO,
                vel,
                rot_rad,
                local_corners,
                uv_rect,
                apex_y: 0.0,
                fall_scale: 0.0,
                apex_time: 0.0,
                past_apex: false,
                world_pos,
                rgba_u8: BROKEN_GLASS_BASE_RGBA_U8,
            };
            p.rgba_u8 = p.calc_light_param(dir_angle.x, dir_angle.y);
            particles.push(p);
        }

        Self {
            origin,
            dir_angle,
            total_time: 0.0,
            particles,
            finished: false,
        }
    }

    /// Advances all 300 shards by `dt` seconds (`DrawBrokenGlass` `0x0013b470`,
    /// `GetParticleTrans` `0x0013b8b0`, `ReplaceParticlePos` `0x0013b750`,
    /// `CalcLightParam` `0x0013bac0`, `IsBrokenGlassEffectFinished` `0x0013bbc0`).
    pub fn step(&mut self, dt: f32, floor_y_mm: f32, rng: &mut FxRng) {
        if self.finished || dt <= 0.0 {
            return;
        }
        self.total_time += dt;
        let t = self.total_time;
        let dir_mat =
            Mat3::from_rotation_y(self.dir_angle.y) * Mat3::from_rotation_x(self.dir_angle.x);

        let mut all_below_floor = true;
        for p in &mut self.particles {
            // `GetParticleTrans` (`0x0013b8b0`)
            p.trans.x = p.vel.x * t;
            p.trans.z = p.vel.z * t;
            if !p.past_apex {
                p.trans.y = (BROKEN_GLASS_PHASE1_GRAVITY_MM_S2 * 0.5) * t * t + p.vel.y * t;
                if p.vel.y + t * BROKEN_GLASS_PHASE1_GRAVITY_MM_S2 >= 0.0 {
                    p.apex_y = p.trans.y;
                    p.fall_scale = rng.next_f32() * 0.45 + 0.05;
                    p.apex_time = t;
                    p.past_apex = true;
                }
            } else {
                let dt_apex = t - p.apex_time;
                p.trans.y = p.apex_y
                    + p.fall_scale * 0.5 * BROKEN_GLASS_PHASE2_GRAVITY_MM_S2 * dt_apex * dt_apex;
            }

            // `ReplaceParticlePos` (`0x0013b750`)
            p.rot_rad.x += dt * BROKEN_GLASS_TUMBLE_X_RAD_S;
            if p.rot_rad.x > PI {
                p.rot_rad.x -= TAU;
            }
            p.rot_rad.y += dt * BROKEN_GLASS_TUMBLE_Y_RAD_S;
            if p.rot_rad.y > PI {
                p.rot_rad.y -= TAU;
            }

            // `ConvertLocalToWorld` (`0x0013b130`)
            let local_xz = Vec3::new(
                p.local_offset.x + p.trans.x,
                p.local_offset.y,
                p.local_offset.z + p.trans.z,
            );
            p.world_pos = self.origin + dir_mat * local_xz + Vec3::new(0.0, p.trans.y, 0.0);
            p.rgba_u8 = p.calc_light_param(self.dir_angle.x, self.dir_angle.y);

            if p.world_pos.y < floor_y_mm {
                all_below_floor = false;
            }
        }
        self.finished = all_below_floor;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_glass_burst_spawns_300_shards_with_two_phase_gravity_and_flash() {
        let mut rng = FxRng::new(1);
        let mut burst = BrokenGlassBurst::spawn(
            Vec3::new(0.0, -1200.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            &mut rng,
        );
        assert_eq!(burst.particles.len(), BROKEN_GLASS_PARTICLE_COUNT);

        // Verify CalcLightParam (`0x0013bac0`) golden values:
        let mut p = burst.particles[0];
        p.rot_rad = Vec3::new(1.0, 1.0, 0.0);
        assert_eq!(p.calc_light_param(0.0, 0.0), [0x62, 0x60, 0x58, 0x70]);
        p.rot_rad = Vec3::new(0.1, 1.0, 0.0);
        assert_eq!(p.calc_light_param(0.0, 0.0), [0x96, 0x94, 0x8c, 0x78]);
        p.rot_rad = Vec3::new(0.1, -0.1, 0.0);
        assert_eq!(p.calc_light_param(0.0, 0.0), [0xca, 0xc8, 0xc0, 0x80]);

        for _ in 0..60 {
            burst.step(1.0 / 30.0, 0.0, &mut rng);
        }
        assert!(burst.particles.iter().any(|q| q.past_apex));
        assert!(burst
            .particles
            .iter()
            .filter(|q| q.past_apex)
            .all(|q| (0.05..=0.50).contains(&q.fall_scale)));
    }
}
