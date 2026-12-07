//! Room Insects / Mary Moth Swarm (`en_insect.c`, type `0x0f`) & Ambient Fly (`en_fly.c`) (1:1 PS2/PC parity).
//!
//! # Ground Truth:
//! - PS2 prototype (`SLUS_202.28`, `docs/decomp/slus/Enemy/en_insect.c`):
//!   - `0x0027d0b0` `enINSInitData`, `0x0027d210` `enSetInsect`, `0x0027d540` `enINSCtrlMain`.
//!   - `0x0027d640` `enINSCtrlApproach`, `0x0027d800` `enINSCtrlAttack`, `0x0027d8a0` `enINSCtrlEscape`,
//!     `0x0027db00` `enINSCtrlChase`, `0x0027dc70` `enINSCtrlStay`, `0x0027de00` `enINSMove`.
//!   - `0x00375b60` `escape_point[3]` — Mary rooftop escape targets.
//! - PS2 prototype (`SLUS_202.28`, `docs/decomp/slus/Enemy/en_fly.c`) & Retail PC (`sh2pc 0x005b6eb0`):
//!   - `0x001db2a0` `flyInit`, `0x001db3c0` `flyMove` (0% drift on retail PC).
//! - Retail PC (`sh2pc.exe`) drift (`en_insect.c`):
//!   - `enINSMove` (`0x004abc10`): wall check only in `Stay` (`state == 4`).
//!   - Sound `0x49b2` volume `0.6 -> 1.0` (`0x004abf3e`).

use crate::ai::creatures::{xz_dist, CreatureStats};
use crate::ai::sensory::{normalize_angle, PerceivableTarget};
use crate::collision::CollisionWorld;
use glam::{Mat3, Vec3};
use serde::{Deserialize, Serialize};

/// Insect billboard size in PS2 world mm (`enSetSize(0x42480000)` = `50.0` mm in
/// `enINSInitData` `SLUS_202.28 0x0027d0b0` & `enSetInsect` `0x0027d210`).
pub const INSECT_BILLBOARD_SIZE_MM: f32 = 50.0;

/// 4:3 screen aspect multiplier applied to insect billboard height (`enEfctDrawInsect` `SLUS_202.28 0x0014f440`).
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

/// Mary boss rooftop moth escape points (`escape_point[3]` `SLUS 0x00375b60`).
pub const INSECT_ESCAPE_POINTS: [Vec3; 3] = [
    Vec3::new(58_600.0, -16_500.0, 63_600.0),
    Vec3::new(61_400.0, -16_500.0, 63_600.0),
    Vec3::new(58_600.0, -16_500.0, 56_400.0),
];

/// Room insect state enum matching `0x00375b90` (`enINSCtrlMain` `SLUS 0x0027d540`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[repr(u8)]
pub enum InsectState {
    #[default]
    Approach = 0,
    Attack = 1,
    Escape = 2,
    Chase = 3,
    Stay = 4,
}

/// Room Insect / Mary Moth Swarm controller (`en_insect.c`, type `0x0f`).
#[derive(Debug, Clone)]
pub struct RoomInsectController {
    pub id: u32,
    pub position: Vec3,
    pub home_pos: Vec3,
    pub yaw: f32,
    pub state: InsectState,
    pub sub_state: u8,
    pub stats: CreatureStats,
    pub speed_mm_s: f32,
    pub accel_speed: f32,
    pub speed_acc: f32,
    pub vel_y: f32,
    pub ang_vel: f32,
    pub timer_ticks: f32,
    pub escape_idx: usize,
    pub wing_amp: f32,
    pub wing_vel: f32,
    /// 2×2 sprite-sheet animation timer (`+0x14`, period `0x2580`, `enINSAnimeExec` `0x0027e270`).
    pub anim_timer: i32,
    /// Q12 sprite-sheet animation speed (`+0x0c`, default `0x0400`, `enINSInitData` `0x0027d0b0`).
    pub anim_speed_q12: i16,
    /// Current 2×2 `fly1.tbn2` quadrant index `0..=3` (`+0x0a`, `enINSAnimeExec` `0x0027e270`).
    pub anim_frame: u8,
    /// Companion-insect 3D orbit Euler angles in radians (`+0xa0..+0xa8`, `enINSInitData` `0x0027d0b0`).
    pub orbit_angles: Vec3,
    /// Companion-insect 3D orbit angular velocity in rad/s (`+0xb0..+0xb8`, `enINSInitData` `0x0027d0b0`).
    pub orbit_ang_vel: Vec3,
    /// True when the swarm has finished escaping above `Y = -15500.0` (`enINSCtrlEscape` `0x0027d8a0`).
    pub despawn_all: bool,
}

impl RoomInsectController {
    /// Spawn a swarm leader (`is_leader = true` -> `Approach`) or follower (`Chase`) (`enINSInitData` `0x0027d0b0`).
    pub fn new(id: u32, position: Vec3, yaw: f32, is_leader: bool) -> Self {
        // Deterministic per-slot initial phase/orbit seed matching `shRandI` / `shRandV_Scale` ranges
        // in `enINSInitData` (`0x0027d0b0`: `timer % 0x2580`, `orbit_angles ∈ [-π, π]`, `orbit_ang_vel ∈ [-4π, 4π]`).
        let h1 = id.wrapping_mul(2_654_435_761);
        let h2 = h1.wrapping_mul(2_246_822_519);
        let h3 = h2.wrapping_mul(3_266_489_917);
        let unit = |h: u32| ((h as f32) / (u32::MAX as f32)) * 2.0 - 1.0;
        let init_timer = ((h1 >> 4) as i32).rem_euclid(INSECT_ANIM_PERIOD);
        let init_frame = ((init_timer / INSECT_ANIM_FRAME_DIVISOR) & 3) as u8;
        Self {
            id,
            position,
            home_pos: position,
            yaw: normalize_angle(yaw),
            state: if is_leader {
                InsectState::Approach
            } else {
                InsectState::Chase
            },
            sub_state: 0,
            stats: CreatureStats::new(1.0, 1.0, 0.0),
            speed_mm_s: if is_leader { 500.0 } else { 1500.0 },
            accel_speed: 500.0,
            speed_acc: 0.0,
            vel_y: 0.0,
            ang_vel: 0.0,
            timer_ticks: 15.0,
            escape_idx: 0,
            wing_amp: 25.0,
            wing_vel: 0.0,
            anim_timer: init_timer,
            anim_speed_q12: INSECT_ANIM_DEFAULT_SPEED_Q12,
            anim_frame: init_frame,
            orbit_angles: Vec3::new(
                unit(h1) * std::f32::consts::PI,
                unit(h2) * std::f32::consts::PI,
                unit(h3) * std::f32::consts::PI,
            ),
            orbit_ang_vel: Vec3::new(
                unit(h2 ^ 0x5555_aaaa) * 4.0 * std::f32::consts::PI,
                unit(h3 ^ 0xaaaa_5555) * 4.0 * std::f32::consts::PI,
                unit(h1 ^ 0x3333_cccc) * 4.0 * std::f32::consts::PI,
            ),
            despawn_all: false,
        }
    }

    /// Spawn an ambient room moth in `Stay` mode (`enSetInsect` `SLUS 0x0027d210`).
    pub fn new_ambient_stay(id: u32, position: Vec3, yaw: f32) -> Self {
        let mut s = Self::new(id, position, yaw, false);
        s.state = InsectState::Stay;
        s.speed_mm_s = 500.0;
        s
    }

    /// Advance insect AI by `dt` seconds without `.cld` wall collision (`enINSCtrlMain` `SLUS 0x0027d540`).
    pub fn update(
        &mut self,
        target: &PerceivableTarget,
        leader_state_pos: Option<(InsectState, Vec3)>,
        player_spraying: bool,
        dt: f32,
    ) {
        self.update_with_collision(target, leader_state_pos, player_spraying, None, dt);
    }

    /// Advance insect AI by `dt` seconds with optional `.cld` wall collision (`enINSCtrlMain`
    /// `SLUS 0x0027d540`, `enINSCheckWall` `0x0027e0e0`, `enINSAnimeExec` `0x0027e270`,
    /// retail PC `sh2pc.exe` `FUN_004abc10` `0x004abc10` Stay-only wall-check gate).
    pub fn update_with_collision(
        &mut self,
        target: &PerceivableTarget,
        leader_state_pos: Option<(InsectState, Vec3)>,
        player_spraying: bool,
        collision: Option<&CollisionWorld>,
        dt: f32,
    ) {
        let ticks = dt * 60.0;

        match self.state {
            InsectState::Approach => {
                if self.sub_state == 0 {
                    self.speed_mm_s = 500.0;
                    self.accel_speed = 500.0;
                    self.timer_ticks = 15.0;
                    self.sub_state = 1;
                }
                self.accel_speed += dt * 250.0;
                let goal = Vec3::new(target.position.x, -16_800.0, target.position.z);
                let dist_xz = xz_dist(self.position, target.position);
                let target_spd = self.accel_speed * (dist_xz / 500.0).max(0.0).sqrt();
                self.move_spring(0.8, 0.087_266_46, target_spd, goal, dt);

                if dist_xz < 250.0 {
                    if player_spraying {
                        self.state = InsectState::Escape;
                        self.sub_state = 0;
                    } else {
                        self.timer_ticks -= ticks;
                        if self.timer_ticks <= 0.0 {
                            self.state = InsectState::Attack;
                            self.sub_state = 0;
                        }
                    }
                }
            }

            InsectState::Attack => {
                self.move_spring(0.9, 0.087_266_46, 1500.0, target.position, dt);
            }

            InsectState::Escape => match self.sub_state {
                0 => {
                    self.escape_idx = INSECT_ESCAPE_POINTS
                        .iter()
                        .enumerate()
                        .max_by(|(_, a), (_, b)| {
                            a.distance(self.position)
                                .total_cmp(&b.distance(self.position))
                        })
                        .map_or(0, |(i, _)| i);
                    self.sub_state = 1;
                }
                1 => {
                    let pt = INSECT_ESCAPE_POINTS[self.escape_idx];
                    self.move_spring(0.8, 0.087_266_46, 2500.0, pt, dt);
                    if self.position.distance(pt) < 1500.0 {
                        self.sub_state = 2;
                    }
                }
                _ => {
                    let mut pt = INSECT_ESCAPE_POINTS[self.escape_idx];
                    pt.y = -15_000.0;
                    self.move_spring(0.8, 0.087_266_46, 2500.0, pt, dt);
                    if self.position.y > -15_500.0 {
                        self.despawn_all = true;
                    }
                }
            },

            InsectState::Chase => {
                if let Some((l_state, l_pos)) = leader_state_pos {
                    if l_state == InsectState::Attack {
                        self.move_spring(0.8, 0.087_266_46, 1500.0, target.position, dt);
                    } else {
                        let target_spd = (self.position.distance(l_pos) / 500.0) * 1500.0;
                        self.move_spring(0.8, 0.174_532_92, target_spd, l_pos, dt);
                    }
                } else {
                    self.move_spring(0.8, 0.087_266_46, 1500.0, target.position, dt);
                }
            }

            InsectState::Stay => {
                if target.is_flashlight_on {
                    let goal = Vec3::new(
                        target.position.x + target.yaw.sin() * 600.0,
                        self.home_pos.y,
                        target.position.z + target.yaw.cos() * 600.0,
                    );
                    self.move_spring(0.9, 0.174_532_92, 1500.0, goal, dt);
                } else {
                    self.move_spring(0.9, 0.087_266_46, 500.0, self.home_pos, dt);
                }
                // `enINSCtrlStay` `0x0027dc70`: triples vertical velocity (`vel.y *= 3.0`).
                self.position.y += self.vel_y * 2.0 * dt;
            }
        }

        // Retail PC `sh2pc.exe` `FUN_004abc10` (`0x004abc10`, line 8487): gate `enINSCheckWall`
        // (`SLUS 0x0027e0e0` / `sh2pc 0x004aba60`) strictly to `InsectState::Stay` (`state == 4`).
        if self.state == InsectState::Stay {
            if let Some(world) = collision {
                self.check_wall(world);
            }
        }

        // `enINSAnimeExec` (`SLUS 0x0027e270`): advance 2×2 `fly1.tbn2` sprite-sheet frame.
        self.tick_anime(dt);
    }

    /// Advances the 2×2 sprite-sheet frame ticker (`enINSAnimeExec` `SLUS_202.28 0x0027e270`).
    pub fn tick_anime(&mut self, dt: f32) -> u8 {
        self.anim_frame = step_insect_anime(&mut self.anim_timer, self.anim_speed_q12, dt);
        self.anim_frame
    }

    /// Returns the active 2×2 `fly1.tbn2` UV quadrant `[u_min, v_min, u_max, v_max]`
    /// (`enEfctDrawInsect` `SLUS_202.28 0x0014f440`).
    #[must_use]
    pub const fn uv_quadrant(&self) -> [f32; 4] {
        insect_uv_quadrant(self.anim_frame)
    }

    /// Computes the companion insect's world position drawn as the second billboard in
    /// `enEfctDrawInsect` (`SLUS_202.28 0x0014f440`, lines 749–769).
    #[must_use]
    pub fn companion_position(&self) -> Vec3 {
        let rot = Mat3::from_rotation_x(self.orbit_angles.x)
            * Mat3::from_rotation_y(self.orbit_angles.y)
            * Mat3::from_rotation_z(self.orbit_angles.z);
        self.position + rot * Vec3::splat(self.wing_amp)
    }

    /// Raycasts `±500.0` mm along `self.yaw` against `.cld` walls and pushes back `50.0` mm
    /// along the wall normal on hit (`enINSCheckWall` `SLUS_202.28 0x0027e0e0` / `sh2pc 0x004aba60`).
    ///
    /// Returns `true` if the insect was pushed back from a wall.
    pub fn check_wall(&mut self, collision: &CollisionWorld) -> bool {
        let offset = Vec3::new(
            self.yaw.sin() * INSECT_WALL_PROBE_DIST_MM,
            0.0,
            self.yaw.cos() * INSECT_WALL_PROBE_DIST_MM,
        );
        let ray_start = self.position - offset;
        let ray_end = self.position + offset;
        let Some(hit) = collision.check_hit_eyes_only_wall(ray_start, ray_end) else {
            return false;
        };
        let dist_xz = (ray_start.x - hit.point.x).hypot(ray_start.z - hit.point.z);
        if dist_xz - INSECT_WALL_PUSH_DIST_MM >= INSECT_WALL_PROBE_DIST_MM {
            return false;
        }
        let normal = hit.normal.normalize_or_zero();
        if normal.length_squared() <= 1e-6 {
            return false;
        }
        let pushed_pos = hit.point + normal * INSECT_WALL_PUSH_DIST_MM;
        if collision
            .check_hit_eyes_only_wall(self.position, pushed_pos)
            .is_some()
        {
            return false;
        }
        self.position = pushed_pos;
        self.vel_y = 0.0;
        self.speed_mm_s = 0.0;
        true
    }

    /// Spring-damper flight step (`enINSMove` `SLUS 0x0027de00`).
    fn move_spring(
        &mut self,
        damp: f32,
        turn_speed: f32,
        target_speed: f32,
        target_pos: Vec3,
        dt: f32,
    ) {
        let ticks = dt * 60.0;
        let dx = target_pos.x - self.position.x;
        let dz = target_pos.z - self.position.z;
        let dir = dx.atan2(dz);

        self.vel_y = (self.vel_y - (self.position.y - target_pos.y) * 0.05) * 0.95;
        self.ang_vel = normalize_angle(dir - self.yaw) * 0.1 + self.ang_vel * damp;
        let desired = normalize_angle(self.yaw + self.ang_vel);
        let step =
            normalize_angle(desired - self.yaw).clamp(-turn_speed * ticks, turn_speed * ticks);
        self.yaw = normalize_angle(self.yaw + step);

        self.speed_acc = (self.speed_acc - (self.speed_mm_s - target_speed) * 0.1) * 0.98;
        let min_s = target_speed * 0.5;
        let max_s = target_speed * 2.0;
        let next_s = self.speed_mm_s + self.speed_acc;
        if next_s < min_s || next_s > max_s {
            self.speed_mm_s = next_s.clamp(min_s, max_s);
            self.speed_acc = 0.0;
        } else {
            self.speed_mm_s = next_s;
        }

        self.wing_vel = (self.wing_vel - (self.wing_amp - 25.0) * 0.05) * 0.95;
        self.wing_amp += self.wing_vel;

        // `enINSMove` (`0x0027de00`, lines 512–529): advance 3D companion orbit Euler angles.
        self.orbit_angles = Vec3::new(
            normalize_angle(self.orbit_angles.x + self.orbit_ang_vel.x * dt),
            normalize_angle(self.orbit_angles.y + self.orbit_ang_vel.y * dt),
            normalize_angle(self.orbit_angles.z + self.orbit_ang_vel.z * dt),
        );

        self.position.x += self.yaw.sin() * self.speed_mm_s * dt;
        self.position.y += self.vel_y * dt;
        self.position.z += self.yaw.cos() * self.speed_mm_s * dt;
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_assets::formats::cld::HitPolyPlane;

    #[test]
    fn test_room_insect_approach_to_escape_and_ambient_fly() {
        let mut leader = RoomInsectController::new(1, Vec3::new(0.0, -16_800.0, 0.0), 0.0, true);
        let player = PerceivableTarget::new(Vec3::new(0.0, -16_800.0, 100.0), 0.0, false, false);
        leader.update(&player, None, true, 1.0 / 60.0);
        assert_eq!(leader.state, InsectState::Escape);

        let mut fly = AmbientFlyController::new(Vec3::new(0.0, -1000.0, 0.0), 0.0);
        fly.update(10.0, 0.01, 1.0 / 60.0);
        assert!(fly.position.y >= fly.min_y && fly.position.y <= fly.max_y);
        assert!(fly.position.z > 0.0);
    }

    #[test]
    fn test_en_ins_anime_exec_golden_vectors_and_uv_quadrants() {
        // `enINSAnimeExec` (`SLUS 0x0027e270`):
        // At `speed_q12 = 0x0400` (1024) and `dt = 1/60`:
        // `dt_scaled = (144000.0 / 60.0) as i32 = 2400`, `delta = (1024 * 2400) >> 12 = 600`.
        // 4 ticks = 2400 (`0x960`) -> frame 1; 16 ticks = 9600 (`0x2580`) -> wraps to 0 (frame 0).
        let mut timer = 0i32;
        let dt = 1.0 / 60.0;
        for tick in 1..=16 {
            let frame = step_insect_anime(&mut timer, INSECT_ANIM_DEFAULT_SPEED_Q12, dt);
            let expected_timer = (tick * 600) % INSECT_ANIM_PERIOD;
            let expected_frame = ((expected_timer / INSECT_ANIM_FRAME_DIVISOR) & 3) as u8;
            assert_eq!(timer, expected_timer, "tick {tick}");
            assert_eq!(frame, expected_frame, "tick {tick}");
        }
        assert_eq!(timer, 0);

        // `enEfctDrawInsect` (`SLUS 0x0014f440`): 2×2 sprite-sheet UV quadrants.
        assert_eq!(insect_uv_quadrant(0), [0.0, 0.0, 0.5, 0.5]);
        assert_eq!(insect_uv_quadrant(1), [0.5, 0.0, 1.0, 0.5]);
        assert_eq!(insect_uv_quadrant(2), [0.0, 0.5, 0.5, 1.0]);
        assert_eq!(insect_uv_quadrant(3), [0.5, 0.5, 1.0, 1.0]);
        assert_eq!(insect_uv_quadrant(4), insect_uv_quadrant(0));
    }

    #[test]
    fn test_en_ins_check_wall_stay_only_and_pushback() {
        // Vertical wall at Z = 20.0 mm, spanning X ∈ [-1000, 1000], Y ∈ [-5000, 5000].
        let mut world = CollisionWorld::new();
        world.raw_walls.push(HitPolyPlane {
            kind: 1,
            shape: 1,
            weight: 0,
            material: 0,
            flg: 0,
            p: [
                [-1000.0, -5000.0, 20.0, 1.0],
                [1000.0, -5000.0, 20.0, 1.0],
                [1000.0, 5000.0, 20.0, 1.0],
                [-1000.0, 5000.0, 20.0, 1.0],
            ],
        });

        // Insect at (0, -1000, 0) heading +Z (yaw = 0.0) is 20 mm from wall (< 50 mm threshold).
        let mut stay_bug =
            RoomInsectController::new_ambient_stay(10, Vec3::new(0.0, -1000.0, 0.0), 0.0);
        assert!(stay_bug.check_wall(&world));
        // Pushed back 50 mm along wall normal (0, 0, -1) from hit point (0, -1000, 20) -> Z = -30 mm.
        assert!(
            (stay_bug.position.z - (-30.0)).abs() < 1e-2,
            "got z={}",
            stay_bug.position.z
        );

        // Non-Stay insect (`Approach`) must NOT invoke `enINSCheckWall` per retail PC `sh2pc 0x004abc10`.
        let mut approach_bug =
            RoomInsectController::new(11, Vec3::new(0.0, -1000.0, 0.0), 0.0, true);
        let player = PerceivableTarget::new(Vec3::new(0.0, -1000.0, 5000.0), 0.0, false, false);
        approach_bug.update_with_collision(&player, None, false, Some(&world), 1.0 / 60.0);
        assert!(
            approach_bug.position.z > 0.0,
            "Approach insect must not be pushed back by Stay-only wall check"
        );
    }
}
