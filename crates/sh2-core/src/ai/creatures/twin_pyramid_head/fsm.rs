//! Twin Pyramid Head state machine & damage handling (`enONICtrlAutomatic` `SLUS 0x00228dd0`,
//! `enONISetDamage` `SLUS 0x0022b370` / `sh2pc 0x004bc8b0`).

use super::{
    roll_oni_spin_loops, OniState, TwinPartnerSnapshot, TwinPyramidHeadController,
    ONI_ATTACK_ID_SPEAR_SPIN_PC, ONI_ATTACK_ID_SPEAR_THRUST_PC, ONI_ROT_SPEED_MULT_PC,
    ONI_SHARED_OVERFLOW_PC, ONI_SLOW_TIME_PC, ONI_SPIN_PARTNER_SEP_PC_MM, ONI_SUICIDE_POINTS,
    ONI_WALK_SPEED_MULT_PC,
};
use crate::ai::creatures::xz_dist;
use crate::ai::sensory::{normalize_angle, DifficultyLevel, PerceivableTarget};
use glam::Vec3;
use std::f32::consts::FRAC_PI_3;

impl TwinPyramidHeadController {
    /// Advance Twin Pyramid Head AI by `dt` seconds (`enONICtrlAutomatic` `SLUS 0x00228dd0`).
    pub fn update(
        &mut self,
        target: &PerceivableTarget,
        partner: Option<TwinPartnerSnapshot>,
        difficulty: DifficultyLevel,
        dt: f32,
    ) {
        if self.state == OniState::Dead || self.is_event_actor {
            return;
        }

        let ticks = dt * 60.0;
        let idx = difficulty.as_index();
        self.active_attack_id = None;

        if self.slow_timer_ticks > 0.0 {
            self.slow_timer_ticks = (self.slow_timer_ticks - ticks).max(0.0);
        } else {
            self.stats.endurance =
                (self.stats.endurance + dt * 200.0).min(self.stats.max_endurance);
        }

        if self.variant == 2 && self.state != OniState::Suicide {
            self.survival_timer_sec = (self.survival_timer_sec - dt).max(0.0);
            if self.survival_timer_sec <= 0.0
                || partner.is_some_and(|p| p.state == OniState::Suicide)
                || (self.stats.health <= 0.0 && partner.is_none_or(|p| p.is_dead))
            {
                self.transition(OniState::Suicide);
                return;
            }
        }

        let dx = target.position.x - self.position.x;
        let dz = target.position.z - self.position.z;
        let dist = xz_dist(self.position, target.position);
        let player_dir = dx.atan2(dz);
        let rot_step = 0.052_359_88 * ONI_ROT_SPEED_MULT_PC[idx] * ticks;
        let base_q12 = self.speed_scale() * ONI_WALK_SPEED_MULT_PC[idx] * 4096.0;
        let see = self.can_see_player(target.position, partner);

        match self.state {
            OniState::Wander => {
                self.anim_speed_q12 = base_q12 as i16;
                self.apply_root_motion();
                if see >= 2 {
                    self.transition(OniState::Attack);
                } else if see == 1 {
                    self.transition(OniState::Chase);
                }
            }

            OniState::Chase => {
                self.turn_towards(player_dir, rot_step);
                if see == 4 {
                    self.transition(OniState::Attack3);
                    return;
                }
                if see == 2 {
                    self.transition(OniState::Attack);
                    return;
                }
                if let Some(p) = partner {
                    if p.state == OniState::Chase && p.player_dist < dist {
                        self.transition(OniState::BothAttack);
                        return;
                    }
                }
                // `enONICtrlChase` `SLUS 0x00229500`: `3/2` (`1.5x`) sprint when aligned within `5°` on Normal+.
                let mut q12 = base_q12 as i16;
                if self.variant == 2
                    && idx > 1
                    && normalize_angle(self.yaw - player_dir).abs() < 0.087_266_46
                {
                    q12 = (i32::from(q12) * 3 / 2) as i16;
                }
                self.anim_speed_q12 = q12;
                self.apply_root_motion();
            }

            OniState::BothAttack => {
                if see == 4 {
                    self.transition(OniState::Attack3);
                    return;
                }
                if see == 2 {
                    let partner_far = partner.is_none_or(|p| {
                        xz_dist(self.position, p.position) > ONI_SPIN_PARTNER_SEP_PC_MM
                    });
                    self.transition(if partner_far {
                        OniState::Attack3
                    } else {
                        OniState::Attack
                    });
                    return;
                }
                if dist > 4000.0 || partner.is_some_and(|p| dist < p.player_dist) {
                    self.transition(OniState::Chase);
                    return;
                }

                // Flanking pincer: 60° (`FRAC_PI_3`) off partner's angle at 2500 mm, `6/5` (`1.2x`) speed (`0x002297b0`).
                let flank_goal = if let Some(p) = partner {
                    let partner_dir =
                        (target.position.x - p.position.x).atan2(target.position.z - p.position.z);
                    let ang_diff = normalize_angle(player_dir - partner_dir);
                    let sign = if ang_diff >= 0.0 { 1.0 } else { -1.0 };
                    let flank_ang = normalize_angle(partner_dir - sign * FRAC_PI_3);
                    Vec3::new(
                        target.position.x + flank_ang.sin() * 2500.0,
                        self.position.y,
                        target.position.z + flank_ang.cos() * 2500.0,
                    )
                } else {
                    target.position
                };
                let fdx = flank_goal.x - self.position.x;
                let fdz = flank_goal.z - self.position.z;
                self.turn_towards(fdx.atan2(fdz), rot_step);
                self.anim_speed_q12 = (base_q12 * 1.2) as i16;
                self.apply_root_motion();
            }

            OniState::Wait => {
                self.turn_towards(player_dir, rot_step);
                if see == 4 {
                    self.transition(OniState::Attack3);
                } else if see == 2 {
                    self.transition(OniState::Attack);
                } else if dist > 2500.0 {
                    self.transition(OniState::Chase);
                }
            }

            OniState::Berserk => {
                self.turn_towards(player_dir, rot_step);
                if see >= 2 {
                    self.transition(OniState::Attack);
                    return;
                }
                self.anim_speed_q12 = (base_q12 * 1.5) as i16;
                self.apply_root_motion();
            }

            OniState::Attack => {
                self.active_attack_id = Some(ONI_ATTACK_ID_SPEAR_THRUST_PC);
                self.anim_speed_q12 =
                    (self.speed_scale() * super::ONI_ATTACK_SPEED_MULT_PC[idx] * 4096.0) as i16;
                if idx > 2 || dist < 500.0 {
                    self.turn_towards(player_dir, rot_step);
                }
                if self.anim_finished {
                    self.transition(if partner.is_some() && see > 1 {
                        OniState::Wait
                    } else {
                        OniState::Chase
                    });
                }
            }

            OniState::Attack3 => {
                self.anim_speed_q12 =
                    (self.speed_scale() * super::ONI_ATTACK_SPEED_MULT_PC[idx] * 4096.0) as i16;
                match self.sub_state {
                    0 => {
                        self.anim_finished = false;
                        self.sub_state = 1;
                    }
                    1 => {
                        if self.anim_finished {
                            self.anim_finished = false;
                            self.spin_loops_remaining =
                                roll_oni_spin_loops(self.spin_loop_rand_bits);
                            self.sub_state = 2;
                        }
                    }
                    2 => {
                        self.active_attack_id = Some(ONI_ATTACK_ID_SPEAR_SPIN_PC);
                        if self.anim_finished {
                            self.anim_finished = false;
                            self.spin_loops_remaining = self.spin_loops_remaining.saturating_sub(1);
                            if self.spin_loops_remaining == 0 || dist > 2500.0 {
                                self.sub_state = 3;
                            }
                        }
                    }
                    _ => {
                        if self.anim_finished {
                            self.transition(OniState::Chase);
                        }
                    }
                }
            }

            OniState::Damage => {
                if self.anim_finished {
                    if self.variant == 2
                        && self.stats.health <= 0.0
                        && partner.is_none_or(|p| p.is_dead)
                    {
                        self.transition(OniState::Suicide);
                    } else {
                        self.transition(OniState::Chase);
                    }
                }
            }

            OniState::Confuse => {
                if self.sub_state == 0 {
                    self.confuse_timer_ticks = (600 - 90 * idx as i32) as f32;
                    self.sub_state = 2;
                }
                self.confuse_timer_ticks -= ticks;
                if self.confuse_timer_ticks <= 0.0 {
                    self.transition(OniState::Wander);
                }
            }

            OniState::Suicide => {
                let (goal_pos, goal_yaw) = ONI_SUICIDE_POINTS[self.twin_idx];
                match self.sub_state {
                    0 | 1 => {
                        self.sub_state = 1;
                        let gdx = goal_pos.x - self.position.x;
                        let gdz = goal_pos.z - self.position.z;
                        // `enONICtrlSuicide` (`SLUS 0x0022ac80`): thrust if player blocks path.
                        if dist < 1250.0
                            && normalize_angle(player_dir - self.yaw).abs() < 0.174_532_92
                        {
                            self.anim_finished = false;
                            self.sub_state = 2;
                        } else if xz_dist(self.position, goal_pos) < 50.0 {
                            self.position = goal_pos;
                            self.sub_state = 3;
                        } else {
                            self.turn_towards(gdx.atan2(gdz), rot_step);
                            self.anim_speed_q12 = 4096;
                            self.apply_root_motion();
                        }
                    }
                    2 => {
                        self.active_attack_id = Some(ONI_ATTACK_ID_SPEAR_THRUST_PC);
                        if self.anim_finished {
                            self.anim_finished = false;
                            self.sub_state = 1;
                        }
                    }
                    3 => {
                        self.turn_towards(goal_yaw, rot_step);
                        if normalize_angle(goal_yaw - self.yaw).abs() < 0.02 {
                            self.yaw = goal_yaw;
                            self.sub_state = 4;
                        }
                    }
                    _ => {
                        if partner.is_none_or(|p| p.state == OniState::Suicide && p.sub_state == 4)
                        {
                            self.suicide_cutscene_ready = true;
                        }
                    }
                }
            }

            OniState::Dead => {}
        }
    }

    /// Apply incoming damage (`enONISetDamage` `SLUS 0x0022b370` / `sh2pc 0x004bc8b0`).
    ///
    /// Returns the overflow damage (`* 0.75` on retail PC) to apply to the partner twin if HP drops below `0.0`.
    pub fn receive_hit(
        &mut self,
        ap: f32,
        damage_kind: u8,
        is_spray: bool,
        spray_power: u8,
        difficulty: DifficultyLevel,
    ) -> f32 {
        if matches!(self.state, OniState::Suicide | OniState::Dead) {
            return 0.0;
        }
        if matches!(damage_kind, 0x37 | 0x38) {
            return 0.0;
        }
        let idx = difficulty.as_index();

        if is_spray {
            if spray_power >= 2 {
                self.stats.health = 0.0;
                return 0.0;
            }
            self.transition(OniState::Confuse);
            return 0.0;
        }

        let mult = match damage_kind {
            0x06 => 1.5,
            0x11 | 0x12 => 5.0,
            _ => 1.0,
        };
        let dmg = ap * mult;
        let next_hp = self.stats.health - dmg;
        let overflow = if next_hp < 0.0 {
            self.stats.health = 0.0;
            self.stats.endurance = 0.0;
            (-next_hp) * ONI_SHARED_OVERFLOW_PC
        } else {
            self.stats.health = next_hp;
            if matches!(damage_kind, 0x0e | 0x11) {
                self.stats.endurance = 0.0;
            } else {
                self.stats.endurance = (self.stats.endurance - dmg).max(0.0);
            }
            0.0
        };

        if self.stats.health <= 0.0 {
            self.state = OniState::Damage;
            self.sub_state = 1;
            self.anim_finished = false;
        } else if !matches!(damage_kind, 1 | 2 | 0x0c | 0x0d) {
            self.slow_timer_ticks = ONI_SLOW_TIME_PC[idx];
            if self.stats.endurance <= 0.0 && self.state != OniState::Attack3 {
                self.stats.endurance = self.stats.max_endurance;
                self.state = OniState::Damage;
                self.sub_state = 1;
                self.anim_finished = false;
            }
        }
        overflow
    }

    fn apply_root_motion(&mut self) {
        if self.root_motion_mm != 0.0 {
            self.position.x += self.yaw.sin() * self.root_motion_mm;
            self.position.z += self.yaw.cos() * self.root_motion_mm;
            self.root_motion_mm = 0.0;
        }
    }

    fn transition(&mut self, next: OniState) {
        self.state = next;
        self.sub_state = 0;
        self.anim_finished = false;
    }

    fn turn_towards(&mut self, desired_yaw: f32, max_step: f32) {
        let diff = normalize_angle(desired_yaw - self.yaw);
        let step = diff.clamp(-max_step, max_step);
        self.yaw = normalize_angle(self.yaw + step);
    }
}
