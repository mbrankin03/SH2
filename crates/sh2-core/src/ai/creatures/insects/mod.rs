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

mod ambient_fly;
mod constants;

pub use ambient_fly::{sh_sway_1f, AmbientFlyController};
pub use constants::*;

use crate::ai::creatures::{xz_dist, CreatureStats};
use crate::ai::sensory::{normalize_angle, DifficultyLevel, PerceivableTarget};
use crate::collision::CollisionWorld;
use glam::{Mat3, Vec3};
use serde::{Deserialize, Serialize};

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
    /// Previous fixed-tick primary position for high-refresh render interpolation (`SH2-362`).
    pub prev_position: Vec3,
    /// Previous fixed-tick companion position for high-refresh render interpolation (`SH2-362`).
    pub prev_companion_position: Vec3,
    pub home_pos: Vec3,
    pub yaw: f32,
    pub state: InsectState,
    pub sub_state: u8,
    pub stats: CreatureStats,
    pub speed_mm_s: f32,
    pub accel_speed: f32,
    pub speed_acc: f32,
    pub vel_y: f32,
    /// Per-frame world velocity integrated by `enMoveExec` (`+0x30..+0x3c`, zeroed by
    /// `enINSCheckWall` `0x0027e0e0` / `0x004aba60` without zeroing `speed_mm_s`).
    pub frame_vel: Vec3,
    pub ang_vel: f32,
    pub timer_ticks: f32,
    /// Retail PC `enINSCtrlApproach` pursuit timeout countdown in 60 Hz ticks before escaping
    /// (`sh2pc.exe` `0x004abef4..0x004ac056`: `300 / 300 / 300 / 400 / 600` ticks).
    pub approach_timeout_ticks: f32,
    pub escape_idx: usize,
    pub wing_amp: f32,
    pub wing_vel: f32,
    /// Deterministic per-moth LCG seed for `shSway1f` (`SLUS_202.28` `0x0016f080` / `sh2pc` `0x00448770`).
    pub rng_seed: u32,
    /// Accumulator normalizing the 30 Hz `enINSMove` spring recurrence when stepped at 60 Hz (`SH2-362`).
    spring_accum_secs: f32,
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
        let orbit_angles = Vec3::new(
            unit(h1) * std::f32::consts::PI,
            unit(h2) * std::f32::consts::PI,
            unit(h3) * std::f32::consts::PI,
        );
        let wing_amp = 25.0;
        let init_rot = Mat3::from_rotation_x(orbit_angles.x)
            * Mat3::from_rotation_y(orbit_angles.y)
            * Mat3::from_rotation_z(orbit_angles.z);
        let init_companion = position + init_rot * Vec3::splat(wing_amp);
        Self {
            id,
            position,
            prev_position: position,
            prev_companion_position: init_companion,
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
            frame_vel: Vec3::ZERO,
            ang_vel: 0.0,
            timer_ticks: 15.0,
            approach_timeout_ticks: INSECT_APPROACH_TIMEOUT_TICKS_PC[2],
            escape_idx: 0,
            wing_amp,
            wing_vel: 0.0,
            rng_seed: (h1 ^ h2 ^ h3 ^ 0x1357_9bdf) & 0x7fff_ffff,
            spring_accum_secs: INSECT_SPRING_TICK_SECS,
            anim_timer: init_timer,
            anim_speed_q12: INSECT_ANIM_DEFAULT_SPEED_Q12,
            anim_frame: init_frame,
            orbit_angles,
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
        Self::new_ambient_stay_at(id, position, position, yaw)
    }

    /// Spawn an ambient room moth in `Stay` mode with an explicit unscattered `home_pos`
    /// (`enSetInsect` `SLUS_202.28 0x0027d210` lines 100–112, `sh2pc.exe 0x004ab941..0x004ab9a0`:
    /// `pos = stay_pos + shRandV_Scale(500.0)`, `home_pos = stay_pos`).
    pub fn new_ambient_stay_at(id: u32, position: Vec3, home_pos: Vec3, yaw: f32) -> Self {
        let mut s = Self::new(id, position, yaw, false);
        s.home_pos = home_pos;
        s.state = InsectState::Stay;
        s.speed_mm_s = 500.0;
        s
    }

    /// Spawns `count` ambient `Stay` room moths matching `enSetInsect(stay_pos, count)`
    /// (`SLUS_202.28` `0x0027d210`, retail PC `sh2pc.exe` `0x004ab8c0`): each moth starts at
    /// `stay_pos + scatter` (`scatter ∈ [-500.0, +500.0]^3` mm) with `home_pos = stay_pos`.
    #[must_use]
    pub fn spawn_en_set_insect_swarm(base_id: u32, stay_pos: Vec3, count: usize) -> Vec<Self> {
        (0..count)
            .map(|idx| {
                let id = base_id.wrapping_add(idx as u32);
                let hx = id.wrapping_mul(2_654_435_761).wrapping_add(0x9e37_79b9);
                let hy = hx.wrapping_mul(2_246_822_519).wrapping_add(0x85eb_ca6b);
                let hz = hy.wrapping_mul(3_266_489_917).wrapping_add(0xc2b2_ae35);
                let unit = |h: u32| ((h as f32) / (u32::MAX as f32)) * 2.0 - 1.0;
                let scatter = Vec3::new(
                    unit(hx) * EN_SET_INSECT_SCATTER_MM,
                    unit(hy) * EN_SET_INSECT_SCATTER_MM,
                    unit(hz) * EN_SET_INSECT_SCATTER_MM,
                );
                let yaw = unit(hx ^ hz) * std::f32::consts::PI;
                Self::new_ambient_stay_at(id, stay_pos + scatter, stay_pos, yaw)
            })
            .collect()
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
        self.update_with_difficulty_and_collision(
            target,
            leader_state_pos,
            player_spraying,
            DifficultyLevel::Normal,
            collision,
            dt,
        );
    }

    /// Advance insect AI by `dt` seconds with explicit [`DifficultyLevel`] (`enINSCtrlApproach`
    /// retail PC timeout `[300, 300, 300, 400, 600]` & speed multiplier `[0.4, 0.6, 1.0, 1.0, 1.5]`,
    /// `sh2pc.exe` `0x004abec0..0x004ac080`) and optional `.cld` wall collision.
    pub fn update_with_difficulty_and_collision(
        &mut self,
        target: &PerceivableTarget,
        leader_state_pos: Option<(InsectState, Vec3)>,
        player_spraying: bool,
        difficulty: DifficultyLevel,
        collision: Option<&CollisionWorld>,
        dt: f32,
    ) {
        self.prev_position = self.position;
        self.prev_companion_position = self.companion_position();
        let ticks = dt * 60.0;
        let diff_idx = difficulty.as_index();
        // `SLUS_202.28` `enINSCtrlApproach` (`0x0027d640`) / `enINSCtrlAttack` (`0x0027d800`) /
        // `enINSCtrlChase` (`0x0027db00`) & `sh2pc.exe` `0x004abfd1` / `0x004ac0b9` / `0x004ac343`:
        // overwrite player target Y with exact `0xc6834000` (`-16800.0` mm, chest/body height).
        let rooftop_target = Vec3::new(
            target.position.x,
            INSECT_ROOFTOP_ATTACK_TARGET_Y_MM,
            target.position.z,
        );

        match self.state {
            InsectState::Approach => {
                if self.sub_state == 0 {
                    self.speed_mm_s = 500.0;
                    self.accel_speed = 500.0;
                    self.timer_ticks = 15.0;
                    self.approach_timeout_ticks = INSECT_APPROACH_TIMEOUT_TICKS_PC[diff_idx];
                    self.sub_state = 1;
                }
                self.accel_speed += dt * 250.0;
                let dist_xz = xz_dist(self.position, target.position);
                let target_spd = self.accel_speed
                    * (dist_xz / 500.0).max(0.0).sqrt()
                    * INSECT_APPROACH_SPEED_MULT_PC[diff_idx];
                self.move_spring(0.8, 0.087_266_46, target_spd, rooftop_target, dt);

                self.approach_timeout_ticks -= ticks;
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
                } else if self.approach_timeout_ticks <= 0.0 {
                    self.state = InsectState::Escape;
                    self.sub_state = 0;
                }
            }

            InsectState::Attack => {
                self.move_spring(0.9, 0.087_266_46, 1500.0, rooftop_target, dt);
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
                        self.move_spring(0.8, 0.087_266_46, 1500.0, rooftop_target, dt);
                    } else {
                        let target_spd = (self.position.distance(l_pos) / 500.0) * 1500.0;
                        self.move_spring(0.8, 0.174_532_92, target_spd, l_pos, dt);
                    }
                } else {
                    self.move_spring(0.8, 0.087_266_46, 1500.0, rooftop_target, dt);
                }
            }

            InsectState::Stay => {
                // `enINSCtrlStay` (`SLUS_202.28` `0x0027dc70` lines 445–464): only fly toward
                // `player_pos + forward * 600mm` when the flashlight is on AND `enCheckHitEyes`
                // (`0x00145540`) reports unobstructed line-of-sight (`< 0.0`, no wall hit).
                let has_los = collision.is_none_or(|world| {
                    world
                        .check_hit_eyes_only_wall(self.position, target.position)
                        .is_none()
                });
                if target.is_flashlight_on && has_los {
                    let goal = Vec3::new(
                        target.position.x + target.yaw.sin() * 600.0,
                        self.home_pos.y,
                        target.position.z + target.yaw.cos() * 600.0,
                    );
                    self.move_spring(0.9, 0.174_532_92, 1500.0, goal, dt);
                } else {
                    self.move_spring(0.9, 0.087_266_46, 500.0, self.home_pos, dt);
                }
            }
        }

        // Retail PC `sh2pc.exe` `FUN_004abc10` (`0x004abc10`, line 8487): `enINSCheckWall`
        // (`SLUS 0x0027e0e0` / `sh2pc 0x004aba60`) runs inside `enINSMove` BEFORE `enMoveExec`
        // (`SLUS 0x0027d540` line 246) and is gated strictly to `InsectState::Stay` (`state == 4`).
        if self.state == InsectState::Stay {
            if let Some(world) = collision {
                self.check_wall(world);
            }
            // `enINSCtrlStay` (`SLUS 0x0027dc70` line 466): triples vertical frame velocity
            // (`vel.y *= 3.0`) after `enINSMove` / `enINSCheckWall` and before `enMoveExec`.
            self.frame_vel.y *= 3.0;
        }

        // `enINSAnimeExec` (`SLUS 0x0027e270`): advance 2×2 `fly1.tbn2` sprite-sheet frame.
        self.tick_anime(dt);

        // `enMoveExec` (`SLUS 0x0027d540` line 246): integrate position from `frame_vel` (`+0x30..+0x3c`).
        self.position += self.frame_vel * dt;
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

    /// Returns `(primary_pos, companion_pos)` linearly interpolated between the previous and
    /// current fixed simulation tick by `alpha ∈ [0, 1]` for jitter-free high-refresh rendering
    /// (`SH2-362`).
    #[must_use]
    pub fn interpolated_positions(&self, alpha: f32) -> (Vec3, Vec3) {
        let t = alpha.clamp(0.0, 1.0);
        (
            self.prev_position.lerp(self.position, t),
            self.prev_companion_position
                .lerp(self.companion_position(), t),
        )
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
        // `enINSCheckWall` (`SLUS 0x0027e0e0` lines 606–609 / `sh2pc 0x004aba60` lines 8393–8396):
        // zeroes the frame velocity vector (`+0x30..+0x3c`) before `enMoveExec`, leaving
        // `speed_mm_s` (`+0xc8`) intact so the next tick does not snap from `0` to `min_s`.
        self.frame_vel = Vec3::ZERO;
        true
    }

    /// Spring-damper flight step (`enINSMove` `SLUS 0x0027de00` / `sh2pc 0x004abc10`).
    ///
    /// Steps the 30 Hz discrete spring recurrences (with all 3 `shSway1f` turbulence terms) at
    /// [`INSECT_SPRING_TICK_SECS`] (`1/30 s`) and writes `self.frame_vel` (`+0x30..+0x3c`) for
    /// `enMoveExec` (`SLUS 0x0027d540` line 246).
    fn move_spring(
        &mut self,
        damp: f32,
        turn_speed: f32,
        target_speed: f32,
        target_pos: Vec3,
        dt: f32,
    ) {
        self.spring_accum_secs += dt.max(0.0);
        let mut ran_step = false;
        while self.spring_accum_secs >= INSECT_SPRING_TICK_SECS {
            self.spring_accum_secs -= INSECT_SPRING_TICK_SECS;
            ran_step = true;

            let dx = target_pos.x - self.position.x;
            let dz = target_pos.z - self.position.z;
            let dir = dx.atan2(dz);

            // `enINSMove` line 485 (`sh2pc` line 8421): `shSway1f(-250.0, 0.1)` on `vel_y`.
            let sway_y = sh_sway_1f(
                &mut self.rng_seed,
                INSECT_SWAY_VEL_AMP,
                INSECT_SWAY_SHARPNESS,
            );
            self.vel_y = ((self.vel_y + sway_y) - (self.position.y - target_pos.y) * 0.05) * 0.95;

            // `enINSMove` lines 490–494 + `enMoveAngle` (`0x00143980`: `turn_speed * 60.0 * dt`).
            self.ang_vel = normalize_angle(dir - self.yaw) * 0.1 + self.ang_vel * damp;
            let desired = normalize_angle(self.yaw + self.ang_vel);
            let max_turn = turn_speed * 60.0 * INSECT_SPRING_TICK_SECS;
            let step = normalize_angle(desired - self.yaw).clamp(-max_turn, max_turn);
            self.yaw = normalize_angle(self.yaw + step);

            // `enINSMove` line 495 (`sh2pc` line 8439): `shSway1f(-250.0, 0.1)` on `speed_acc`.
            let sway_spd = sh_sway_1f(
                &mut self.rng_seed,
                INSECT_SWAY_VEL_AMP,
                INSECT_SWAY_SHARPNESS,
            );
            self.speed_acc =
                ((self.speed_acc + sway_spd) - (self.speed_mm_s - target_speed) * 0.1) * 0.98;
            let min_s = target_speed * 0.5;
            let max_s = target_speed * 2.0;
            let next_s = self.speed_mm_s + self.speed_acc;
            if next_s < min_s || next_s > max_s {
                self.speed_mm_s = next_s.clamp(min_s, max_s);
                self.speed_acc = 0.0;
            } else {
                self.speed_mm_s = next_s;
            }

            // `enINSMove` line 530 (`sh2pc` line 8482): `shSway1f(-5.0, 0.1)` on `wing_vel`.
            let sway_wing = sh_sway_1f(
                &mut self.rng_seed,
                INSECT_SWAY_WING_AMP,
                INSECT_SWAY_SHARPNESS,
            );
            self.wing_vel = ((self.wing_vel + sway_wing) - (self.wing_amp - 25.0) * 0.05) * 0.95;
            self.wing_amp += self.wing_vel;
        }

        // Refresh `frame_vel` (`+0x30..+0x3c`) so `enMoveExec` integrates smoothly every tick.
        if ran_step || self.frame_vel == Vec3::ZERO {
            self.frame_vel = Vec3::new(
                self.yaw.sin() * self.speed_mm_s,
                self.vel_y,
                self.yaw.cos() * self.speed_mm_s,
            );
        } else {
            // Keep `frame_vel.y` un-tripled before `Stay` applies `* 3.0`.
            self.frame_vel.y = self.vel_y;
        }

        // `enINSMove` (`0x0027de00`, lines 512–529): advance 3D companion orbit Euler angles.
        self.orbit_angles = Vec3::new(
            normalize_angle(self.orbit_angles.x + self.orbit_ang_vel.x * dt),
            normalize_angle(self.orbit_angles.y + self.orbit_ang_vel.y * dt),
            normalize_angle(self.orbit_angles.z + self.orbit_ang_vel.z * dt),
        );
    }
}

#[cfg(test)]
mod tests;
