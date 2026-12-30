//! Creeper 9-state FSM (`enTYUCtrlAutomatic` `SLUS_202.28` `0x00165220`).

use std::f32::consts::{FRAC_PI_2, PI};

use glam::Vec3;

use crate::ai::creatures::anim::{CreatureAnimStateKind, CreeperAnimClips};
use crate::ai::pathfinding::RoomForbiddenAreas;
use crate::ai::sensory::{normalize_angle, AiWallSource, PerceivableTarget};

use super::{
    CreeperController, TyuState, TYU_ATTACK_TIME_TICKS, TYU_ROT_SPEED_RAD_PER_TICK,
    TYU_SPEED_SCALE, TYU_WALL_PROBE_HALF_LEN_MM,
};

/// `enCalcSpeedRate` (`SLUS_202.28` `0x00143180`, `Enemy/en_common.c:1582`).
#[inline]
fn calc_speed_rate(cur_yaw: f32, self_pos: Vec3, goal_pos: Vec3) -> f32 {
    let dir = (goal_pos.x - self_pos.x).atan2(goal_pos.z - self_pos.z);
    let diff = normalize_angle(dir - cur_yaw).abs();
    ((PI - diff) / PI) * 0.5 + 0.5
}

impl CreeperController {
    /// Steps one tick of `enTYUCtrlAutomatic` (`SLUS_202.28` `0x00165220`) without `.cld` walls.
    pub fn update(&mut self, target: &PerceivableTarget, dt: f32) {
        self.update_with_wall_source(target, AiWallSource::Slice(&[]), dt);
    }

    /// Steps one tick of `enTYUCtrlAutomatic` (`SLUS_202.28` `0x00165220`) with `.cld` wall probing
    /// (`enTYUCheckNearWall` `0x00167090` & `enTYUCheckWall` `0x001675f0`).
    pub fn update_with_wall_source(
        &mut self,
        target: &PerceivableTarget,
        wall_source: AiWallSource<'_>,
        dt: f32,
    ) {
        self.update_with_context(target, wall_source, None, 0.0, dt);
    }

    /// Full live-pipeline step wired from `ActiveEnemy::update_with_context` (`enTYUCtrlAutomatic`
    /// `0x00165220`), forwarding `.cld` walls, room forbidden rects, and `enSetPath` sway.
    pub fn update_with_context(
        &mut self,
        target: &PerceivableTarget,
        wall_source: AiWallSource<'_>,
        forbidden_areas: Option<&RoomForbiddenAreas>,
        sway_sample: f32,
        dt: f32,
    ) {
        if self.state == TyuState::Dead {
            return;
        }

        let ticks = dt * 60.0;
        let max_turn = TYU_ROT_SPEED_RAD_PER_TICK * ticks;
        let dx = target.position.x - self.position.x;
        let dz = target.position.z - self.position.z;
        let player_dir = dx.atan2(dz);
        let mut anim_speed_scale = TYU_SPEED_SCALE[self.difficulty.as_index()];

        match self.state {
            TyuState::Straight => {
                // `enTYUCtrlStraight` (`0x001653f0`)
                if self.sub_state == 0 {
                    self.path.init(self.yaw);
                    self.sub_state = 1;
                }
                if self.gather_target.is_some() {
                    self.state = TyuState::Gathering;
                    self.sub_state = 0;
                } else {
                    // `enTYUCtrlStraight` (`0x001653f0`, `en_tyu.c:289-303`): update desired path
                    // heading (`work + 0x20` = `path.target_angle`) and steer smoothly via
                    // `enMoveAngle(0.08726646)` rather than snapping `self.yaw`.
                    if self.next_rand_f() < 0.003 {
                        let delta = (self.next_rand_f() * PI) / 3.0;
                        self.path.target_angle = normalize_angle(self.path.target_angle + delta);
                    }
                    let probe_ang = self.path.target_angle;
                    let probe_to = Vec3::new(
                        self.position.x + probe_ang.sin() * TYU_WALL_PROBE_HALF_LEN_MM,
                        self.position.y,
                        self.position.z + probe_ang.cos() * TYU_WALL_PROBE_HALF_LEN_MM,
                    );
                    self.steer_with_path(
                        probe_to,
                        wall_source,
                        forbidden_areas,
                        sway_sample,
                        max_turn,
                    );
                    self.position.x += self.yaw.sin() * self.speed * dt;
                    self.position.z += self.yaw.cos() * self.speed * dt;
                    match self.can_see_player(target) {
                        2 => {
                            self.state = TyuState::Attack;
                            self.sub_state = 0;
                        }
                        1 => {
                            self.state = TyuState::Chase;
                            self.sub_state = 0;
                        }
                        _ => {}
                    }
                    self.check_wall(wall_source, false);
                }
            }

            TyuState::Chase => {
                // `enTYUCtrlChase` (`0x00165760`)
                if self.sub_state == 0 {
                    self.path.init(player_dir);
                    self.sub_state = 1;
                }
                self.steer_with_path(
                    target.position,
                    wall_source,
                    forbidden_areas,
                    sway_sample,
                    max_turn,
                );
                let speed_rate = calc_speed_rate(self.yaw, self.position, target.position);
                anim_speed_scale *= speed_rate;
                self.position.x += self.yaw.sin() * self.speed * speed_rate * dt;
                self.position.z += self.yaw.cos() * self.speed * speed_rate * dt;
                match self.can_see_player(target) {
                    2 => {
                        self.state = TyuState::Attack;
                        self.sub_state = 0;
                    }
                    0 => {
                        self.state = TyuState::Straight;
                        self.sub_state = 0;
                    }
                    _ => {}
                }
                self.check_wall(wall_source, false);
            }

            TyuState::Gathering => {
                // `enTYUCtrlGathering` (`0x00165930`)
                if let Some(goal) = self.gather_target {
                    if self.sub_state == 0 {
                        self.path.init(self.yaw);
                        self.sub_state = 1;
                    }
                    self.steer_with_path(goal, wall_source, forbidden_areas, sway_sample, max_turn);
                    let speed_rate = calc_speed_rate(self.yaw, self.position, goal);
                    anim_speed_scale *= speed_rate;
                    self.position.x += self.yaw.sin() * self.speed * speed_rate * dt;
                    self.position.z += self.yaw.cos() * self.speed * speed_rate * dt;
                    match self.can_see_player(target) {
                        2 => {
                            self.state = TyuState::Attack;
                            self.sub_state = 0;
                        }
                        1 => {
                            self.state = TyuState::Chase;
                            self.sub_state = 0;
                        }
                        _ => {}
                    }
                    self.check_wall(wall_source, false);
                } else {
                    self.state = TyuState::Straight;
                    self.sub_state = 0;
                }
            }

            TyuState::Escape => {
                // `enTYUCtrlEscape` (`0x00165b10` lines 521-543): flee orthogonal (`player_dir + PI/2`)
                if self.sub_state == 0 {
                    self.path.init(self.yaw);
                    self.sub_state = 1;
                }
                let escape_dir = normalize_angle(player_dir + FRAC_PI_2);
                let escape_to = Vec3::new(
                    self.position.x + escape_dir.sin() * TYU_WALL_PROBE_HALF_LEN_MM,
                    self.position.y,
                    self.position.z + escape_dir.cos() * TYU_WALL_PROBE_HALF_LEN_MM,
                );
                self.steer_with_path(
                    escape_to,
                    wall_source,
                    forbidden_areas,
                    sway_sample,
                    max_turn,
                );
                self.position.x += self.yaw.sin() * self.speed * dt;
                self.position.z += self.yaw.cos() * self.speed * dt;
                if self.can_see_player(target) == 0 {
                    self.state = TyuState::Straight;
                    self.sub_state = 0;
                }
                self.check_wall(wall_source, false);
            }

            TyuState::OnWall => {
                // `enTYUCtrlOnWall` (`0x00165d80` lines 597-657)
                if self.sub_state == 0 {
                    if self.probe_near_wall(wall_source) || wall_source.is_empty() {
                        self.sub_state = 1;
                    } else if self.subtype == 3 {
                        self.subtype = 2;
                        self.state = TyuState::Straight;
                        self.sub_state = 0;
                    }
                }
                if self.position.y < target.position.y - 2000.0 {
                    self.yaw = PI;
                }
                self.position.y += self.yaw.cos() * self.speed * dt;
                if self.position.y >= target.position.y {
                    self.position.y = target.position.y;
                    self.yaw = normalize_angle(PI - self.wall_rot_z);
                    self.wall_rot_z = 0.0;
                    self.subtype = 2;
                    self.state = TyuState::Straight;
                    self.sub_state = 0;
                } else if self.sub_state == 1 {
                    self.check_under_wall(wall_source);
                }
            }

            TyuState::OnCeiling => {
                // `enTYUCtrlOnCeiling` (`0x00166050`)
                if self.sub_state == 0 {
                    self.path.init(self.yaw);
                    self.sub_state = 1;
                }
                // `enTYUCtrlOnCeiling` (`0x00166050`, `en_tyu.c:694-705`): update desired path
                // heading (`work + 0x20`) and turn smoothly via `enMoveAngle(0.08726646)`.
                if self.next_rand_f() < 0.01 {
                    let delta = (self.next_rand_f() * PI) / 3.0;
                    self.path.target_angle = normalize_angle(self.path.target_angle + delta);
                }
                let probe_ang = self.path.target_angle;
                let probe_to = Vec3::new(
                    self.position.x + probe_ang.sin() * TYU_WALL_PROBE_HALF_LEN_MM,
                    self.position.y,
                    self.position.z + probe_ang.cos() * TYU_WALL_PROBE_HALF_LEN_MM,
                );
                self.steer_with_path(
                    probe_to,
                    wall_source,
                    forbidden_areas,
                    sway_sample,
                    max_turn,
                );
                self.position.x += self.yaw.sin() * self.speed * dt;
                self.position.z += self.yaw.cos() * self.speed * dt;
                self.check_wall(wall_source, true);
            }

            TyuState::Attack => {
                // `enTYUCtrlAttack` (`0x00166200` lines 735-763)
                if self.sub_state == 0 {
                    self.timer_ticks = TYU_ATTACK_TIME_TICKS[self.difficulty.as_index()] as f32;
                    self.sub_state = 1;
                }
                self.timer_ticks -= ticks;
                if self.timer_ticks <= 0.0 {
                    match self.can_see_player(target) {
                        2 => {
                            if self.attack_repeat_roll < 0.1 {
                                self.sub_state = 0;
                            } else {
                                self.state = TyuState::Escape;
                                self.sub_state = 0;
                            }
                        }
                        1 => {
                            self.state = TyuState::Chase;
                            self.sub_state = 0;
                        }
                        _ => {
                            self.state = TyuState::Straight;
                            self.sub_state = 0;
                        }
                    }
                }
            }

            TyuState::Down => {
                // `enTYUCtrlDown` (`0x00166330`)
                if self.sub_state < 0 {
                    self.position.y += 1500.0 * dt;
                    if self.position.y >= target.position.y {
                        self.position.y = target.position.y;
                        self.wall_rot_z = 0.0;
                        self.subtype = if self.subtype == 3 { 2 } else { 0 };
                        self.sub_state = if self.sub_state == -1 { 2 } else { 1 };
                    }
                } else {
                    self.timer_ticks -= ticks;
                    if self.timer_ticks <= 0.0 {
                        if self.sub_state == 2 {
                            self.state = TyuState::Dead;
                            self.sub_state = 0;
                        } else if self.stats.endurance <= 0.0 {
                            self.stats.health =
                                (self.stats.health + 100.0).min(self.stats.max_health);
                            self.stats.endurance = self.stats.max_endurance;
                            self.state = TyuState::Escape;
                            self.sub_state = 0;
                        } else {
                            self.state = TyuState::Chase;
                            self.sub_state = 0;
                        }
                    }
                }
            }

            TyuState::Dead => {}
        }

        let anim_active = match self.state {
            TyuState::Straight
            | TyuState::Chase
            | TyuState::Gathering
            | TyuState::Escape
            | TyuState::OnWall
            | TyuState::OnCeiling
            | TyuState::Attack => true,
            TyuState::Down => self.sub_state < 0,
            TyuState::Dead => false,
        };
        if anim_active {
            self.anim.transition_to(
                CreatureAnimStateKind::Locomotion,
                CreeperAnimClips::SCUTTLE,
                CreeperAnimClips::SCUTTLE_ROOT_MOTION_PER_FRAME,
                None,
                None,
            );
            self.anim.set_playback_rate_scale(anim_speed_scale);
            self.anim.update(dt, self.yaw);
        }
    }
}
