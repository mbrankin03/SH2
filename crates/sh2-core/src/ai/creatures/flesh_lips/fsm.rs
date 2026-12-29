//! Flesh Lips (`chr/ike`) 11-state FSM implementation (`enIKECtrlAutomatic` `SLUS 0x00150cd0`).

use super::*;

impl FleshLipsController {
    /// Advance Flesh Lips AI by `dt` seconds with `.cld` walls & forbidden areas
    /// (`enIKECtrlAutomatic` `SLUS 0x00150cd0`).
    ///
    /// - `other_alive_count`: number of OTHER living Flesh Lips (`_DAT_005524a4` in `enIKECtrlDead` `0x001528d0`).
    /// - `other_attacking`: whether another Flesh Lips is currently attacking (`enIKECheckOther2` `0x00152c60`).
    /// - `player_no_damage`: whether James is hurt/held/invulnerable (`enCheckNoDamageHuman` `0x001427e0`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update_with_wall_source(
        &mut self,
        target: &PerceivableTarget,
        other_alive_count: usize,
        other_attacking: bool,
        player_no_damage: bool,
        wall_source: AiWallSource<'_>,
        forbidden: Option<&RoomForbiddenAreas>,
        path_sway_sample: f32,
        difficulty: DifficultyLevel,
        dt: f32,
    ) {
        let ticks = dt * 60.0;
        let path_ticks = ticks.round().max(1.0) as i16;
        let speed = self.move_speed_mm_s(difficulty);
        let dx = target.position.x - self.position.x;
        let dz = target.position.z - self.position.z;
        let dist = xz_dist(self.position, target.position);
        let player_dir = dx.atan2(dz);
        let has_obstacles =
            wall_source_has_geometry(wall_source) || forbidden.is_some_and(|f| !f.rects.is_empty());

        if self.state != IkeState::Dead {
            // `en_ike.c` has no `AutoRecovery` (`endurance_recovery_rate == 0.0`), so this only
            // decays `flinch_timer` across active states (unblocking follow-up grapples).
            self.stats.update(dt);
        }
        self.active_attack_id = None;

        match self.state {
            IkeState::Wait => {
                if self.sub_state == 0 {
                    self.timer_ticks = IKE_WAIT_TIMER_TICKS;
                    self.sub_state = 1;
                }
                self.timer_ticks -= ticks;
                if other_alive_count == 0 || self.timer_ticks <= 0.0 {
                    if let Some((pt, ang)) =
                        IKE_APPEARANCE_POINTS.iter().max_by(|(a, _), (b, _)| {
                            xz_dist(*a, target.position).total_cmp(&xz_dist(*b, target.position))
                        })
                    {
                        self.position = *pt;
                        self.yaw = *ang;
                    }
                    self.transition(IkeState::Appearance);
                }
            }

            IkeState::Appearance => match self.sub_state {
                0 => {
                    if self.position.y >= IKE_ACTIVE_Y_MM {
                        self.transition(IkeState::Move);
                    } else {
                        self.sub_state = 1;
                    }
                }
                1 => {
                    self.position.y += IKE_DESCENT_VEL_Y * dt;
                    if self.position.y >= IKE_ACTIVE_Y_MM {
                        self.position.y = IKE_ACTIVE_Y_MM;
                        self.timer_ticks = IKE_APPEAR_GLIDE_TICKS;
                        self.sub_state = 2;
                    }
                }
                _ => {
                    self.position.x += self.yaw.sin() * speed * dt;
                    self.position.z += self.yaw.cos() * speed * dt;
                    self.timer_ticks -= ticks;
                    if self.timer_ticks <= 0.0 {
                        self.transition(IkeState::Move);
                    }
                }
            },

            IkeState::Move => {
                // `enIKECtrlMove` (`SLUS_202.28` `0x00151160`, `en_ike.c:336-363`):
                // project `1000.0` mm (`0x447a0000`) along `path_yaw`, steer via `enSetPath`
                // (`flags |= 0x42` -> `+50.0` mm Y, `150.0` mm radius).
                if self.sub_state == 0 {
                    self.path_yaw =
                        normalize_angle(self.yaw + f32::from(self.dir_quad) * FRAC_PI_2);
                    self.path.init(self.path_yaw);
                    self.sub_state = 1;
                }
                if has_obstacles {
                    let goal = self.position
                        + Vec3::new(
                            self.path_yaw.sin() * 1000.0,
                            0.0,
                            self.path_yaw.cos() * 1000.0,
                        );
                    self.path.cur_angle = self.path_yaw;
                    let blocked = self.path.set_path(
                        PathEnemyType::FleshLips,
                        self.position,
                        goal,
                        path_sway_sample,
                        path_ticks,
                        |a, b| {
                            check_path_ray_for_enemy(
                                PathEnemyType::FleshLips,
                                a,
                                b,
                                150.0,
                                wall_source,
                                forbidden,
                            )
                        },
                    );
                    if self.timer_ticks <= 0.0 {
                        let diff = normalize_angle(self.path.target_angle - self.path_yaw);
                        if blocked && diff.abs() > IKE_STRAFE_SWITCH_ANGLE_RAD {
                            let step_q: i32 = if diff >= 0.0 { 1 } else { -1 };
                            self.dir_quad = (i32::from(self.dir_quad) + step_q).rem_euclid(4) as u8;
                            self.path_yaw =
                                normalize_angle(self.yaw + f32::from(self.dir_quad) * FRAC_PI_2);
                            self.path.init(self.path_yaw);
                            self.timer_ticks = IKE_MOVE_SWITCH_COOLDOWN_TICKS;
                        }
                    } else {
                        self.timer_ticks = (self.timer_ticks - ticks).max(0.0);
                    }
                    let diff = normalize_angle(self.path.target_angle - self.path_yaw);
                    let turn_step = IKE_MOVE_TURN_STEP_RAD * ticks;
                    self.path_yaw =
                        normalize_angle(self.path_yaw + diff.clamp(-turn_step, turn_step));
                    self.yaw =
                        normalize_angle(self.path_yaw - f32::from(self.dir_quad) * FRAC_PI_2);
                } else {
                    self.path_yaw =
                        normalize_angle(self.yaw + f32::from(self.dir_quad) * FRAC_PI_2);
                }
                self.position.x += self.path_yaw.sin() * speed * dt;
                self.position.z += self.path_yaw.cos() * speed * dt;
                // Keep Flesh Lips inside the `hp37` Examination Room ceiling grid when spawned in
                // `hp37` (`enIKECtrlMove` `SLUS_202.28` `0x00151160`, matching `appearance_point[7]`
                // `0x002aa300`: `x in [-141100, -138900]`, `z in [-21500, -18500]`).
                if self.position.x < -100_000.0 {
                    if self.position.x < -141_100.0 || self.position.x > -138_900.0 {
                        self.position.x = self.position.x.clamp(-141_100.0, -138_900.0);
                        self.dir_quad = (self.dir_quad + 2) & 3;
                    }
                    if self.position.z < -21_500.0 || self.position.z > -18_500.0 {
                        self.position.z = self.position.z.clamp(-21_500.0, -18_500.0);
                        self.dir_quad = (self.dir_quad + 2) & 3;
                    }
                }

                match self.can_see_player_move_ex(
                    target.position,
                    other_attacking,
                    player_no_damage,
                ) {
                    2 => self.transition(IkeState::Attack),
                    1 => self.transition(IkeState::Chase),
                    _ => {}
                }
            }

            IkeState::Chase => {
                // Exact `enIKECtrlChase` (`SLUS_202.28` `0x001516a0:415-485`):
                // 4-quadrant ceiling rail strafe (`path_yaw = yaw + dir_quad * PI/2`) with 30-tick
                // switch cooldown so Flesh Lips slides directly over James (`< 50 mm`) instead of
                // orbiting on a wide `1°/tick` turn radius.
                let rel = normalize_angle(player_dir - self.yaw);
                if self.sub_state == 0 {
                    self.dir_quad = Self::nearest_dir_quad(rel);
                    self.path_yaw =
                        normalize_angle(self.yaw + f32::from(self.dir_quad) * FRAC_PI_2);
                    self.path.init(self.path_yaw);
                    self.timer_ticks = IKE_STRAFE_SWITCH_COOLDOWN_TICKS;
                    self.sub_state = 1;
                } else if self.timer_ticks <= 0.0 {
                    if rel.abs() < IKE_STRAFE_RESET_ANGLE_RAD {
                        if self.dir_quad != 0 {
                            self.dir_quad = 0;
                            self.path_yaw = self.yaw;
                            self.path.init(self.path_yaw);
                            self.timer_ticks = IKE_STRAFE_SWITCH_COOLDOWN_TICKS;
                        }
                    } else {
                        let quad_angle = f32::from(self.dir_quad) * FRAC_PI_2;
                        let quad_err = normalize_angle(rel - quad_angle).abs();
                        if quad_err > IKE_STRAFE_SWITCH_ANGLE_RAD {
                            self.dir_quad = Self::nearest_dir_quad(rel);
                            self.path_yaw =
                                normalize_angle(self.yaw + f32::from(self.dir_quad) * FRAC_PI_2);
                            self.path.init(self.path_yaw);
                            self.timer_ticks = IKE_STRAFE_SWITCH_COOLDOWN_TICKS;
                        }
                    }
                } else {
                    self.timer_ticks = (self.timer_ticks - ticks).max(0.0);
                }

                // `enIKECtrlChase` (`0x001516a0:461`) + `enMoveAngle(0x3c8efa35, work + 0x20)`.
                let steer_dir = if has_obstacles {
                    self.path.cur_angle = self.path_yaw;
                    self.path.set_path(
                        PathEnemyType::FleshLips,
                        self.position,
                        target.position,
                        path_sway_sample,
                        path_ticks,
                        |a, b| {
                            check_path_ray_for_enemy(
                                PathEnemyType::FleshLips,
                                a,
                                b,
                                150.0,
                                wall_source,
                                forbidden,
                            )
                        },
                    );
                    self.path.target_angle
                } else {
                    player_dir
                };
                let path_diff = normalize_angle(steer_dir - self.path_yaw);
                let path_step = IKE_CHASE_TURN_STEP_RAD * ticks;
                self.path_yaw =
                    normalize_angle(self.path_yaw + path_diff.clamp(-path_step, path_step));
                self.yaw = normalize_angle(self.path_yaw - f32::from(self.dir_quad) * FRAC_PI_2);

                // `shSinCosV_Scale(work+0x20, speed, work+0x30)` moves along `path_yaw`.
                self.position.x += self.path_yaw.sin() * speed * dt;
                self.position.z += self.path_yaw.cos() * speed * dt;
                if self.position.x < -100_000.0 {
                    self.position.x = self.position.x.clamp(-141_100.0, -138_900.0);
                    self.position.z = self.position.z.clamp(-21_500.0, -18_500.0);
                }

                let path_blocked = self.check_path_blocked(target.position, wall_source, forbidden);
                match self.can_see_player_chase_ex(
                    target.position,
                    other_attacking,
                    player_no_damage,
                    path_blocked,
                    difficulty,
                ) {
                    3 => self.transition(IkeState::Attack2),
                    2 => self.transition(IkeState::Attack),
                    0 => self.transition(IkeState::Move),
                    _ => {}
                }
            }

            IkeState::Kick => {
                // Hover-position at 750.0 mm from player (`enIKECtrlKick` `0x00151b90`).
                self.turn_towards(player_dir, IKE_CHASE_TURN_STEP_RAD * ticks);
                let vel = 750.0 - dist;
                self.position.x += self.yaw.sin() * vel * dt;
                self.position.z += self.yaw.cos() * vel * dt;

                let path_blocked = self.check_path_blocked(target.position, wall_source, forbidden);
                match self.can_see_player_chase_ex(
                    target.position,
                    other_attacking,
                    player_no_damage,
                    path_blocked,
                    difficulty,
                ) {
                    3 => self.transition(IkeState::Attack2),
                    2 => self.transition(IkeState::Attack),
                    _ if dist > 1000.0 => self.transition(IkeState::Move),
                    _ => {}
                }
            }

            IkeState::Swing => {
                if self.sub_state == 0 {
                    self.swing_phase = 0.0;
                    self.sub_state = 1;
                }
                self.swing_phase += dt * PI;
                match self.sub_state {
                    1 => {
                        self.pitch = (self.swing_phase * 2.0).sin() * 0.174_532_92;
                        if self.swing_phase > FRAC_PI_2 {
                            self.swing_phase -= FRAC_PI_2;
                            self.sub_state = 2;
                        }
                    }
                    2 => {
                        self.pitch = -self.swing_phase.sin() * 0.698_131_7;
                        if self.swing_phase > PI {
                            self.swing_phase -= PI;
                            self.sub_state = 3;
                        }
                    }
                    3 => {
                        self.pitch = self.swing_phase.sin() * 0.698_131_7;
                        if self.swing_phase > PI {
                            self.swing_phase -= PI;
                            self.sub_state = 4;
                        }
                    }
                    _ => {
                        self.pitch = -(self.swing_phase * 2.0).sin() * 0.174_532_92;
                        if self.swing_phase > FRAC_PI_2 {
                            self.pitch = 0.0;
                            self.transition(IkeState::Move);
                        }
                    }
                }
            }

            IkeState::Attack => match self.sub_state {
                0 => {
                    self.was_grab_hit = false;
                    self.anim_finished = false;
                    self.sub_state = 1;
                }
                1 => {
                    self.active_attack_id = Some(IKE_ATTACK_ID_GRAB_PC);
                    if self.anim_finished {
                        self.anim_finished = false;
                        self.shotgun_hit_cnt = 0;
                        if self.is_hugging_player {
                            self.was_grab_hit = true;
                            // `enIKECtrlAttack` `sub 2`: grab latch (`slot 3`, `55..=69` @ 15 fps).
                            self.sub_state = 2;
                        } else {
                            self.sub_state = 4;
                        }
                    }
                }
                2 => {
                    self.active_attack_id = Some(IKE_ATTACK_ID_HUG_PC);
                    if !self.is_hugging_player {
                        self.anim_finished = false;
                        self.sub_state = 4;
                    } else if self.anim_finished {
                        self.anim_finished = false;
                        self.sub_state = 3;
                    }
                }
                3 => {
                    self.active_attack_id = Some(IKE_ATTACK_ID_HUG_PC);
                    if !self.is_hugging_player {
                        self.anim_finished = false;
                        self.sub_state = 4;
                    }
                }
                _ => {
                    if self.anim_finished {
                        self.transition(IkeState::Move);
                    }
                }
            },

            IkeState::Attack2 => {
                self.active_attack_id = Some(IKE_ATTACK_ID_LUNGE_PC);
                if self.anim_finished {
                    self.shotgun_hit_cnt = 0;
                    self.transition(IkeState::Move);
                }
            }

            IkeState::TakePlayer => {
                self.active_attack_id = Some(IKE_ATTACK_ID_HUG_PC);
                match self.sub_state {
                    0 | 1 => {
                        self.sub_state = 1;
                        self.position.z -= 500.0 * dt;
                        if self.position.z < -21_450.0 {
                            self.position.z = -21_500.0;
                            self.sub_state = 2;
                        }
                    }
                    _ => {
                        self.position.y -= 500.0 * dt;
                    }
                }
            }

            IkeState::Damage => {
                if self.anim_finished {
                    self.anim_finished = false;
                    self.stats.flinch_timer = 0.0;
                    self.position.y = IKE_ACTIVE_Y_MM;
                    if self.stats.health <= 0.0 {
                        self.transition(IkeState::Dead);
                    } else {
                        self.transition(IkeState::Chase);
                    }
                }
            }

            IkeState::Dead => match self.sub_state {
                0 => {
                    // `enIKECtrlDead` `SLUS 0x001528d0`: sub 2 if last alive (`other_alive_count == 0`), else sub 1.
                    self.sub_state = if other_alive_count == 0 { 2 } else { 1 };
                }
                1 | 2 => {
                    let outside = self.position.x < -140_500.0
                        || self.position.x > -139_300.0
                        || self.position.z < -20_500.0
                        || self.position.z > -19_300.0;
                    if outside {
                        self.anim_finished = false;
                        // `sub 3` = earlier Flesh Lips `FALL_DEATH`, `sub 4` = last Flesh Lips `FALL_DEATH` -> 10-tick delay.
                        self.sub_state = if self.sub_state == 2 { 4 } else { 3 };
                    } else {
                        let move_yaw = self.yaw + f32::from(self.dir_quad) * FRAC_PI_2;
                        self.position.x += move_yaw.sin() * speed * dt;
                        self.position.z += move_yaw.cos() * speed * dt;
                    }
                }
                3 => {
                    if self.anim_finished {
                        self.sub_state = 5;
                    }
                }
                4 => {
                    if self.anim_finished {
                        // Retail PC `0x004b9df0`: 10-tick delay for the LAST Flesh Lips before setting `0x40000`.
                        self.timer_ticks = 10.0;
                        self.sub_state = 6;
                    }
                }
                6 => {
                    self.timer_ticks -= ticks;
                    if self.timer_ticks <= 0.0 {
                        self.battle_cleared_event = true;
                        self.sub_state = 7;
                    }
                }
                _ => {}
            },
        }
    }
}
