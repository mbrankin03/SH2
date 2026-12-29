//! Abstract Daddy (`chr/pap`) 10-state FSM implementation (`enPAPCtrlAutomatic` `SLUS 0x0015a2f0`).

use super::*;
use std::f32::consts::FRAC_PI_2;

impl AbstractDaddyController {
    /// Advance Abstract Daddy AI by `dt` seconds with `.cld` walls, forbidden areas, and
    /// `enCheckNoDamageHuman` (`0x001427e0`) state (`enPAPCtrlAutomatic` `SLUS 0x0015a2f0`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update_with_wall_source(
        &mut self,
        target: &PerceivableTarget,
        player_radius_mm: f32,
        player_no_damage: bool,
        wall_source: AiWallSource<'_>,
        forbidden: Option<&RoomForbiddenAreas>,
        path_sway_sample: f32,
        difficulty: DifficultyLevel,
        dt: f32,
    ) {
        if self.state == PapState::Dying || self.is_event_actor {
            return;
        }

        let ticks = dt * 60.0;
        let path_ticks = ticks.round().max(1.0) as i16;
        let idx = difficulty.as_index();
        let rot_step = PAP_ROT_SPEED_MULT_PC[idx] * PAP_ROT_STEP_PC_RAD * ticks;
        let dx = target.position.x - self.position.x;
        let dz = target.position.z - self.position.z;
        let dist = xz_dist(self.position, target.position);
        let player_dir = dx.atan2(dz);
        let see = self.can_see_player_ex(target.position, player_radius_mm, player_no_damage);
        let has_obstacles =
            wall_source_has_geometry(wall_source) || forbidden.is_some_and(|f| !f.rects.is_empty());

        self.active_attack_id = None;

        match self.state {
            PapState::Wander => {
                self.stats.update(dt);
                if see == 2 {
                    self.transition(PapState::Attack);
                    return;
                }
                if see == 1 || dist < 1000.0 {
                    self.transition(PapState::Chase);
                    return;
                }
                if self.sub_state == 0 {
                    self.path.init(self.yaw);
                    self.wander_target = self.position
                        + Vec3::new(self.yaw.sin() * 1500.0, 0.0, self.yaw.cos() * 1500.0);
                    self.sub_state = 1;
                }
                let wdx = self.wander_target.x - self.position.x;
                let wdz = self.wander_target.z - self.position.z;
                if wdx * wdx + wdz * wdz < 750.0 * 750.0 {
                    // `enPAPCtrlWander` (`0x0015a4b0`, `en_pap.c:296-306`): re-project `1500.0` mm (`0x44bb8000`).
                    self.wander_target = self.position
                        + Vec3::new(self.yaw.sin() * 1500.0, 0.0, self.yaw.cos() * 1500.0);
                }
                self.anim_speed_q12 = (self.walk_speed_scale(difficulty) * 4096.0) as i16;
                let steer_dir = if has_obstacles {
                    // `enPAPCtrlWander` (`SLUS_202.28` `0x0015a4b0`, `en_pap.c:309-317`):
                    // steer via `enSetPath` using `self.radius_mm` (`400.0` mm normal), resetting
                    // `lock_timer = 0` and re-projecting `wander_target` `1500.0` mm on block.
                    let radius = self.radius_mm;
                    self.path.cur_angle = self.yaw;
                    let blocked = self.path.set_path(
                        PathEnemyType::AbstractDaddy,
                        self.position,
                        self.wander_target,
                        path_sway_sample,
                        path_ticks,
                        |a, b| {
                            check_path_ray_for_enemy(
                                PathEnemyType::AbstractDaddy,
                                a,
                                b,
                                radius,
                                wall_source,
                                forbidden,
                            )
                        },
                    );
                    if blocked {
                        let ang = self.path.target_angle;
                        self.wander_target =
                            self.position + Vec3::new(ang.sin() * 1500.0, 0.0, ang.cos() * 1500.0);
                        self.path.lock_timer = 0;
                    }
                    self.path.target_angle
                } else {
                    (self.wander_target.x - self.position.x)
                        .atan2(self.wander_target.z - self.position.z)
                };
                self.turn_towards(steer_dir, rot_step);
                self.apply_root_motion();
            }

            PapState::Straight => {
                self.stats.update(dt);
                if see == 2 {
                    self.transition(PapState::Attack);
                    return;
                }
                if self.sub_state == 0 {
                    self.path.init(self.yaw);
                    self.wander_target = self.position
                        + Vec3::new(self.yaw.sin() * 1500.0, 0.0, self.yaw.cos() * 1500.0);
                    self.sub_state = 1;
                }
                self.anim_speed_q12 = (self.walk_speed_scale(difficulty) * 4096.0) as i16;
                if has_obstacles {
                    // `enPAPCtrlStraight` (`SLUS_202.28` `0x0015a8c0`, `en_pap.c:395-404, 437-442`):
                    // steer via `enSetPath` using `self.radius_mm`, clearing `lock_timer = 0` on block
                    // and projecting `wander_target` `1500.0` mm along `target_angle`.
                    let radius = self.radius_mm;
                    self.path.cur_angle = self.yaw;
                    let blocked = self.path.set_path(
                        PathEnemyType::AbstractDaddy,
                        self.position,
                        self.wander_target,
                        path_sway_sample,
                        path_ticks,
                        |a, b| {
                            check_path_ray_for_enemy(
                                PathEnemyType::AbstractDaddy,
                                a,
                                b,
                                radius,
                                wall_source,
                                forbidden,
                            )
                        },
                    );
                    if blocked {
                        self.path.lock_timer = 0;
                    }
                    self.turn_towards(self.path.target_angle, rot_step);
                    let ang = self.path.target_angle;
                    self.wander_target =
                        self.position + Vec3::new(ang.sin() * 1500.0, 0.0, ang.cos() * 1500.0);
                }
                self.apply_root_motion();
            }

            PapState::Chase => {
                // `enPAPCtrlChase` (`SLUS 0x0015ac10` L497-517): runs `enPAPAutoRecovery` and
                // scales walk Q12 by `enCalcSpeedRate` (`0x00143180`).
                self.stats.update(dt);
                self.turn_towards(player_dir, rot_step);
                let speed_rate = Self::calc_speed_rate(self.yaw, player_dir);
                self.anim_speed_q12 =
                    (self.walk_speed_scale(difficulty) * speed_rate * 4096.0) as i16;
                if see == 2 {
                    self.transition(PapState::Attack);
                    return;
                }
                if see == 0 && !self.is_boss && dist > PAP_SIGHT_DIST_MM {
                    self.transition(PapState::Wander);
                    return;
                }
                self.apply_root_motion();
            }

            PapState::Rush => {
                // `enPAPCtrlRush` (`SLUS 0x0015ae80` / `sh2pc 0x004b7390`):
                // `radius = 200`, `timer = 300`, `rush_hit_count = 0`, `5120.0 * enCalcSpeedRate`.
                self.stats.update(dt);
                if self.sub_state == 0 {
                    self.radius_mm = 200.0;
                    self.timer_ticks = PAP_RUSH_DURATION_TICKS;
                    self.rush_hit_count = 0;
                    self.sub_state = 1;
                }
                self.turn_towards(player_dir, rot_step);
                self.timer_ticks -= ticks;
                if self.timer_ticks <= 0.0 {
                    self.radius_mm = 400.0;
                    self.rush_hit_count = 0;
                    self.transition(PapState::Chase);
                    return;
                }
                if see == 2 {
                    self.transition(PapState::Attack);
                    return;
                }
                let speed_rate = Self::calc_speed_rate(self.yaw, player_dir);
                self.anim_speed_q12 =
                    (self.walk_speed_scale(difficulty) * speed_rate * 5120.0) as i16;
                self.apply_root_motion();
            }

            PapState::Attack => {
                // `enPAPCtrlAttack` (`SLUS 0x0015b160` / `sh2pc 0x004b75f0`):
                // - `sub 0`: selects `0x1c` (`LUNGE_GRAB`) vs `0x1f` (`REAR_LUNGE_GRAB`) from
                //   `enCalcAngleDifference(player_dir, player_angle) > FRAC_PI_2`, shrinks cylinder
                //   via `enSetNewSize(150.0)`.
                // - `sub 1`: turns toward player at retail PC `0.02617994` rad/tick (`0x004b76f1`);
                //   while hugging pulls to `player - dir * 150.0` at `4.0 * delta` with `radius = 0`.
                //   Note `enPAPAnimeExec` (`0x0015c9b0` / `0x004b66a0`) does NOT call `enSetTransWalk`
                //   on `0x1c`/`0x1f`, so non-hugging `sub 1` does not translate root XZ.
                self.stats.update(dt);
                match self.sub_state {
                    0 => {
                        let facing_diff = normalize_angle(player_dir - target.yaw).abs();
                        self.is_rear_grab = facing_diff <= FRAC_PI_2;
                        self.radius_mm = 150.0;
                        self.anim_finished = false;
                        self.sub_state = 1;
                    }
                    1 => {
                        self.active_attack_id = Some(PAP_ATTACK_ID_GRAB_PC);
                        self.turn_towards(player_dir, PAP_ROT_STEP_PC_RAD * ticks);
                        if self.is_hugging_player {
                            self.radius_mm = 0.0;
                            let target_pos = Vec3::new(
                                target.position.x - player_dir.sin() * 150.0,
                                self.position.y,
                                target.position.z - player_dir.cos() * 150.0,
                            );
                            let pull = (target_pos - self.position) * 4.0;
                            self.position.x += pull.x * dt;
                            self.position.z += pull.z * dt;
                        }
                        if self.anim_finished {
                            self.anim_finished = false;
                            self.sub_state = if self.is_hugging_player { 2 } else { 4 };
                        }
                    }
                    2 => {
                        self.active_attack_id = Some(PAP_ATTACK_ID_HUG_PC);
                        if !self.is_hugging_player {
                            self.anim_finished = false;
                            self.sub_state = 3;
                        }
                    }
                    3 => {
                        // Recoil at -500.0 mm/s (`enPAPCtrlAttack` `SLUS 0x0015b160`).
                        self.position.x -= self.yaw.sin() * 500.0 * dt;
                        self.position.z -= self.yaw.cos() * 500.0 * dt;
                        if self.anim_finished {
                            self.finish_attack();
                        }
                    }
                    _ => {
                        if self.anim_finished {
                            self.finish_attack();
                        }
                    }
                }
            }

            PapState::Damage => {
                // `enPAPCtrlDamage` (`SLUS 0x0015b640` / `sh2pc 0x004b78f0`):
                // - `enPAPAutoRecovery` does NOT run in `Damage`, so tick only `flinch_timer`.
                // - `sub 3`: 10-tick pause (`timer_ticks`) -> `Chase`
                // - `sub 2`: knockdown fall -> `Down` on `anim_finished`
                // - `sub 1`: flinch -> `Rush` on light hits (`1 | 2`) for boss or Normal+ (`idx > 1`),
                //   else `Chase`.
                if self.stats.flinch_timer > 0.0 {
                    self.stats.flinch_timer = (self.stats.flinch_timer - dt).max(0.0);
                }
                if self.sub_state == 3 {
                    self.timer_ticks -= ticks;
                    if self.timer_ticks <= 0.0 {
                        self.stats.flinch_timer = 0.0;
                        self.transition(PapState::Chase);
                    }
                } else if self.anim_finished {
                    self.anim_finished = false;
                    self.stats.flinch_timer = 0.0;
                    if self.sub_state == 2 {
                        self.transition(PapState::Down);
                    } else if (self.is_boss || idx > 1) && matches!(self.last_damage_kind, 1 | 2) {
                        self.transition(PapState::Rush);
                    } else {
                        self.transition(PapState::Chase);
                    }
                }
            }

            PapState::Confuse => {
                if self.stats.flinch_timer > 0.0 {
                    self.stats.flinch_timer = (self.stats.flinch_timer - dt).max(0.0);
                }
                if self.sub_state == 0 {
                    self.timer_ticks = (600 - 90 * idx as i32) as f32;
                    self.sub_state = 2;
                }
                self.timer_ticks -= ticks;
                if self.timer_ticks <= 0.0 {
                    self.transition(PapState::Wander);
                }
            }

            PapState::Down => {
                if self.stats.flinch_timer > 0.0 {
                    self.stats.flinch_timer = (self.stats.flinch_timer - dt).max(0.0);
                }
                match self.sub_state {
                    0 => {
                        self.radius_mm = 300.0;
                        if self.stats.health <= 0.0 {
                            if self.is_boss {
                                self.transition(PapState::LastMove);
                            } else {
                                self.transition(PapState::Dying);
                            }
                            return;
                        }
                        // `enPAPCtrlDown` (`SLUS 0x0015baf0:914-915` / `sh2pc 0x004b7be0:2745-2746`):
                        // Boss passes `0` to `enSetTimer` (stands back up immediately); regular uses `PAP_REGULAR_DOWN_TICKS`.
                        self.timer_ticks = if self.is_boss {
                            0.0
                        } else {
                            PAP_REGULAR_DOWN_TICKS[idx] as f32
                        };
                        self.sub_state = 1;
                    }
                    1 => {
                        self.timer_ticks -= ticks;
                        if self.timer_ticks <= 0.0 {
                            if idx == 0 && !self.is_boss {
                                // Retail PC `0x004b7be0` Beginner fix (SLUS erroneously wrote 0x0b).
                                self.stats.health = 0.0;
                                self.stats.endurance = 0.0;
                                self.transition(PapState::Dying);
                            } else {
                                // `enPAPCtrlDown` `sub_state 2`: play `slot 0x17` (`GET_UP` `522..=554`) with `NoDamage`.
                                self.anim_finished = false;
                                self.sub_state = 2;
                            }
                        }
                    }
                    _ => {
                        if self.anim_finished {
                            self.radius_mm = 400.0;
                            self.stats.health =
                                (self.stats.health + 100.0).min(self.stats.max_health);
                            self.transition(PapState::Chase);
                        }
                    }
                }
            }

            PapState::LastMove => {
                if self.anim_finished {
                    self.boss_defeated_event = true;
                    self.transition(PapState::Dying);
                }
            }

            PapState::Dying => {}
        }
    }
}
