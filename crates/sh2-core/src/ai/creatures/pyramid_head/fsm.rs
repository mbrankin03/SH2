use super::*;

impl PyramidHeadController {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update_with_wall_source(
        &mut self,
        target: &PerceivableTarget,
        lighting: RoomLighting,
        difficulty: DifficultyLevel,
        wall_source: AiWallSource<'_>,
        forbidden: Option<&RoomForbiddenAreas>,
        path_sway_sample: f32,
        dt: f32,
    ) {
        // `enREDCtrlAutomatic` (`SLUS_202.28` `0x0015d6d0` L168-176):
        // Decrement `slow_timer_ticks`; once `<= 0`, regenerate endurance at `+200.0/s`.
        let ticks = dt * 60.0;
        let idx = difficulty.as_index();
        if self.slow_timer_ticks > 0.0 {
            self.slow_timer_ticks = (self.slow_timer_ticks - ticks).max(0.0);
        } else {
            self.stats.endurance =
                (self.stats.endurance + dt * 200.0).min(self.stats.max_endurance);
        }
        self.stats.update(dt);
        self.state_timer += dt;

        // `enREDInitData` (`SLUS_202.28` `0x0015d410:71-82`): `sub_type == 0x0c | 0x0f` dispatches
        // `enREDCtrlEvent` (motionless behind bars in Stage 7 `ap50`), never chasing or attacking.
        if self.is_event_actor {
            self.active_attack_id = None;
            return;
        }

        // `enREDGetSpeed` (`0x0015ff60`): `(endurance / max_endurance) * 0.75 + 0.25`.
        let end_ratio = if self.stats.max_endurance > 0.0 {
            (self.stats.endurance / self.stats.max_endurance).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let speed_scale = end_ratio * 0.75 + 0.25;
        let walk_q12 = RED_WALK_SPEED_MULT[idx] * speed_scale * 4096.0;
        let rot_step = RED_ROT_SPEED_MULT[idx] * 0.052_359_88 * ticks;
        let walk_mm_s = 340.0 * RED_WALK_SPEED_MULT[idx] * speed_scale;

        // `enREDCtrlAutomatic` (`SLUS_202.28` `0x0015d6d0`):
        // When `variant == 2` (`is_boss_encounter`) and `state != Leave` (`7`), decrement `work+0xa4`
        // by `shGetDF()` (`dt * 60.0`); on expiry (`< 1`), transition to `Leave` and scale max HP by `1.5`.
        if self.is_boss_encounter && self.state != RedState::Leave {
            self.stairwell_timer_ticks -= dt * 60.0;
            if self.stairwell_timer_ticks <= 0.0 {
                self.stairwell_timer_ticks = 0.0;
                self.state = RedState::Leave;
                self.sub_state = 0;
                self.stats.max_health *= 1.5;
                self.active_attack_id = None;
            }
        }

        let dx = target.position.x - self.position.x;
        let dz = target.position.z - self.position.z;
        let dist = (dx * dx + dz * dz).sqrt();
        let target_dir = dx.atan2(dz);

        let (notice, _) = evaluate_sensory_with_wall_source(
            &self.sensory,
            self.position,
            self.yaw,
            0.0,
            target,
            lighting,
            difficulty,
            wall_source,
            dt,
        );

        match self.state {
            RedState::Wander => {
                // Relentless slow march (280 units/s)
                self.position.x += self.yaw.sin() * 280.0 * dt;
                self.position.z += self.yaw.cos() * 280.0 * dt;

                if notice != SensoryNotice::None {
                    self.state = RedState::Chase;
                    self.state_timer = 0.0;
                    self.path_state.init(self.yaw);
                }
            }

            RedState::Chase => {
                let steer_dir =
                    if !wall_source.is_empty() || forbidden.is_some_and(|f| !f.rects.is_empty()) {
                        let ticks = (dt * 60.0).round().max(1.0) as i16;
                        self.path_state.cur_angle = self.yaw;
                        self.path_state.set_path(
                            PathEnemyType::PyramidHead,
                            self.position,
                            target.position,
                            path_sway_sample,
                            ticks,
                            |a, b| check_path_ray_with_source(a, b, 150.0, wall_source, forbidden),
                        );
                        self.path_state.target_angle
                    } else {
                        target_dir
                    };
                self.turn_towards(steer_dir, rot_step);
                self.anim_speed_q12 = walk_q12;

                // Exact `enREDCanSeePlayer` (`SLUS_202.28` `0x0015f530` / `sh2pc 0x004bf340`):
                // Never attack through a wall (`enCheckPath2` must be clear):
                // - Seize (`5`): boss stairwell && `dist < 500.0` && `|angle| < 30°` (`0.5235988`)
                // - Shove (`4`, `0x34`): `dist < 500.0` && `-40° < signed_angle < +30°`
                // - Cleave (`2`, `0x33`): `attack_count >= 3` && `dist < 1500.0` && `|angle| < 7°` (`0.12217305`)
                // - Swing (`3`, `0x32`): `dist < 900.0` && `|angle| < 10°` (`0.17453292`)
                let los_clear = wall_source.is_empty()
                    || check_path_ray_with_source(
                        self.position,
                        target.position,
                        150.0,
                        wall_source,
                        forbidden,
                    ) < 0.0;
                if los_clear {
                    let signed_angle = normalize_angle(target_dir - self.yaw);
                    let angle_diff = signed_angle.abs();
                    if self.is_boss_encounter
                        && dist < 500.0
                        && angle_diff < std::f32::consts::FRAC_PI_6
                    {
                        self.active_attack_id = Some(RED_ATTACK_ID_SEIZE_PC);
                        self.state = RedState::Grab;
                        self.sub_state = 0;
                        self.state_timer = 0.0;
                        return;
                    }
                    if dist < 500.0
                        && signed_angle > -0.698_131_7
                        && signed_angle < std::f32::consts::FRAC_PI_6
                    {
                        self.active_attack_id = Some(RED_ATTACK_ID_SHOVE_PC);
                        self.attack_count = self.attack_count.saturating_add(1);
                        self.anim_finished = false;
                        self.state = RedState::Attack;
                        self.sub_state = 0;
                        self.state_timer = 0.0;
                        return;
                    }
                    if self.attack_count >= 3 && dist < 1500.0 && angle_diff < 0.122_173_05 {
                        self.active_attack_id = Some(RED_ATTACK_ID_CLEAVE_PC);
                        self.attack_count = self.attack_count.saturating_add(1);
                        self.anim_finished = false;
                        self.state = RedState::Attack;
                        self.sub_state = 0;
                        self.state_timer = 0.0;
                        return;
                    }
                    if dist < 900.0 && angle_diff < 0.174_532_92 {
                        self.active_attack_id = Some(RED_ATTACK_ID_SWING_PC);
                        self.attack_count = self.attack_count.saturating_add(1);
                        self.anim_finished = false;
                        self.state = RedState::Attack;
                        self.sub_state = 0;
                        self.state_timer = 0.0;
                        return;
                    }
                }

                // Exact `enREDCtrlChase` (`SLUS_202.28` `0x0015dbc0:390-408`): follow James onto/off
                // the Blue Creek stairwell landing (`z > -99300.0`).
                if self.is_boss_encounter {
                    if target.position.z > -99_300.0 {
                        self.state = RedState::Stairs;
                        self.sub_state = 0;
                        self.state_timer = 0.0;
                        return;
                    }
                    if self.position.z > -99_300.0 && target.position.z < -99_300.0 {
                        self.state = RedState::Stairs;
                        self.sub_state = if self.position.x > 99_200.0 { 5 } else { 6 };
                        self.state_timer = 0.0;
                        return;
                    }
                }

                self.position.x += self.yaw.sin() * walk_mm_s * dt;
                self.position.z += self.yaw.cos() * walk_mm_s * dt;
            }

            RedState::Attack => {
                self.anim_speed_q12 = RED_ATTACK_SPEED_MULT_PC[idx] * speed_scale * 4096.0;
                // Retail PC `0x004c03a0:222-234`: Cleave tracks at `1°/tick` on Hard; non-cleave
                // swings (`50`/`52`) track at `enREDGetRotSpeed()` on all difficulties.
                if self.active_attack_id == Some(RED_ATTACK_ID_CLEAVE_PC) {
                    if difficulty == DifficultyLevel::Hard {
                        self.turn_towards(target_dir, 0.017_453_292 * ticks);
                    }
                } else {
                    self.turn_towards(target_dir, rot_step);
                }
                // `enREDCtrlAttack` (`SLUS_202.28` `0x0015e590:648-651`): completes on `anim_finished`,
                // transitioning to `Leave` if boss HP reached `0.0` mid-swing.
                // Safety ceiling `18.0s` (120f cleave at min `0.25×` endurance speed = `16.0s`).
                if self.anim_finished || self.state_timer >= 18.0 {
                    self.anim_finished = false;
                    self.active_attack_id = None;
                    self.state = if self.is_boss_encounter && self.stats.health <= 0.0 {
                        RedState::Leave
                    } else {
                        RedState::Chase
                    };
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            }

            RedState::Hunt => {
                // `enREDCtrlBerserk` (`SLUS 0x0015deb0`): approaches to 250 mm offset from target, then attacks.
                let goal = if dist < 250.0 {
                    target.position
                } else {
                    target.position + (self.position - target.position) * (250.0 / dist)
                };
                let gdx = goal.x - self.position.x;
                let gdz = goal.z - self.position.z;
                self.turn_towards(gdx.atan2(gdz), 1.8 * dt);
                if dist <= 1250.0 && normalize_angle(target_dir - self.yaw).abs() < 0.174_532_92 {
                    self.state = RedState::Attack;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    return;
                }
                self.position.x += self.yaw.sin() * 340.0 * dt;
                self.position.z += self.yaw.cos() * 340.0 * dt;
            }

            RedState::Stairs => {
                // `enREDCtrlStair` (`SLUS 0x0015e0a0`): traverses `ap_boss_point[0..3]`.
                if target.position.z < -99_400.0 && self.sub_state < 5 {
                    self.state = RedState::Chase;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    return;
                }
                if self.sub_state < 4
                    && dist < 1500.0
                    && normalize_angle(target_dir - self.yaw).abs() < 0.122_173_05
                {
                    // `enREDCtrlStair` (`SLUS 0x0015e0a0`): swing (`50`) if `attack_count < 3`, else cleave (`51`).
                    self.active_attack_id = Some(if self.attack_count >= 3 {
                        RED_ATTACK_ID_CLEAVE_PC
                    } else {
                        RED_ATTACK_ID_SWING_PC
                    });
                    self.attack_count = self.attack_count.saturating_add(1);
                    self.anim_finished = false;
                    self.state = RedState::Attack;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    return;
                }
                let wp = match self.sub_state {
                    0 | 1 => {
                        self.sub_state = 1;
                        RED_AP_STAIR_POINTS[1]
                    }
                    2 => RED_AP_STAIR_POINTS[2],
                    3 => target.position,
                    5 => RED_AP_STAIR_POINTS[1],
                    _ => RED_AP_STAIR_POINTS[0],
                };
                let wdx = wp.x - self.position.x;
                let wdz = wp.z - self.position.z;
                let wdist = (wdx * wdx + wdz * wdz).sqrt();
                self.turn_towards(wdx.atan2(wdz), 1.8 * dt);
                self.position.x += self.yaw.sin() * 340.0 * dt;
                self.position.z += self.yaw.cos() * 340.0 * dt;
                if wdist < 50.0 {
                    if self.sub_state == 1 {
                        self.sub_state = 2;
                    } else if self.sub_state == 2 {
                        self.sub_state = 3;
                    } else if self.sub_state == 5 {
                        self.sub_state = 6;
                    } else if self.sub_state >= 6 {
                        self.state = RedState::Chase;
                        self.sub_state = 0;
                    }
                }
            }

            RedState::Grab => {
                // `enREDCtrlSeize` (`SLUS 0x0015e7d0` / `sh2pc 0x004c0530`):
                // `sub 1` reach (`0x35`), `sub 2` lift (`CHOKE_LIFT`), `sub 3` choke (`0x36`), `sub 4` release.
                self.active_attack_id = None;
                match self.sub_state {
                    0 => {
                        self.anim_finished = false;
                        self.sub_state = 1;
                    }
                    1 => {
                        self.active_attack_id = Some(RED_ATTACK_ID_SEIZE_PC);
                        // Tracks player at 10°/tick (`0.17453292` rad/tick, `0x0015e7d0`).
                        self.turn_towards(target_dir, 0.174_532_92 * ticks);
                        if self.anim_finished {
                            self.anim_finished = false;
                            self.sub_state = if self.is_hugging_player { 2 } else { 4 };
                        }
                    }
                    2 => {
                        self.active_attack_id = Some(RED_ATTACK_ID_CHOKE_PC);
                        if !self.is_hugging_player || !target.is_alive {
                            self.anim_finished = false;
                            self.sub_state = 4;
                        } else if self.anim_finished {
                            self.anim_finished = false;
                            self.sub_state = 3;
                        }
                    }
                    3 => {
                        self.active_attack_id = Some(RED_ATTACK_ID_CHOKE_PC);
                        if !self.is_hugging_player || !target.is_alive {
                            self.anim_finished = false;
                            self.sub_state = 4;
                        }
                    }
                    _ => {
                        if self.anim_finished {
                            self.anim_finished = false;
                            self.state = RedState::Chase;
                            self.sub_state = 0;
                            self.state_timer = 0.0;
                        }
                    }
                }
            }

            RedState::Confuse => {
                // `enREDCtrlConfuse` (`SLUS 0x0015eb40`): friendly-fire within `|dY| < 250` & `dist_xz < 900`,
                // else stunned for `600 - 90 * mode` ticks -> `Wander`.
                match self.sub_state {
                    0 => {
                        if let Some(other) = self.confuse_friendly_target {
                            let odx = other.x - self.position.x;
                            let odz = other.z - self.position.z;
                            let odist = (odx * odx + odz * odz).sqrt();
                            if (other.y - self.position.y).abs() < 250.0 && odist < 900.0 {
                                self.anim_finished = false;
                                self.sub_state = 4;
                                return;
                            }
                        }
                        self.timer_ticks = (600 - 90 * difficulty.as_index() as i32) as f32;
                        self.sub_state = 2;
                    }
                    2 => {
                        self.timer_ticks -= dt * 60.0;
                        if self.timer_ticks <= 0.0 {
                            self.state = RedState::Wander;
                            self.sub_state = 0;
                            self.state_timer = 0.0;
                        }
                    }
                    4 | 5 => {
                        self.active_attack_id = Some(RED_ATTACK_ID_SWING_PC);
                        if let Some(other) = self.confuse_friendly_target {
                            let odx = other.x - self.position.x;
                            let odz = other.z - self.position.z;
                            self.turn_towards(odx.atan2(odz), rot_step);
                        }
                        if self.anim_finished {
                            self.anim_finished = false;
                            self.sub_state += 1;
                            if self.sub_state >= 6 {
                                self.confuse_friendly_target = None;
                                self.state = RedState::Wander;
                                self.sub_state = 0;
                            }
                        }
                    }
                    _ => {
                        self.state = RedState::Wander;
                        self.sub_state = 0;
                    }
                }
            }

            RedState::Leave => {
                // `enREDCtrlBattleEnd` (`SLUS 0x0015eeb0` / `sh2pc 0x004c0a70`):
                // 300-tick stair guard (with sub 2/3 counter-attacks `0x32`/`0x33`) -> walks `ap_boss_end_point[0..6]`.
                self.active_attack_id = None;
                match self.sub_state {
                    0 => {
                        self.battle_end_started = true;
                        self.timer_ticks = 300.0;
                        self.sub_state = 1;
                    }
                    1 => {
                        self.turn_towards(target_dir, rot_step);
                        if target.position.z > -99_400.0 && dist < 1500.0 {
                            // Retail PC `0x004c0a70`: stair-guard counter-attack sub 2 (swing) vs sub 3 (cleave).
                            self.anim_finished = false;
                            self.sub_state = if dist <= 900.0
                                && target.position.x <= 99_000.0
                                && self.position.x >= 99_000.0
                            {
                                2
                            } else {
                                3
                            };
                            return;
                        }
                        self.timer_ticks -= dt * 60.0;
                        if self.timer_ticks <= 0.0 && target.position.z < -99_400.0 {
                            self.sub_state = if self.position.z < -99_400.0 {
                                4
                            } else if self.position.z < -99_150.0 {
                                5
                            } else {
                                6
                            };
                        }
                    }
                    2 | 3 => {
                        self.active_attack_id = Some(if self.sub_state == 2 {
                            RED_ATTACK_ID_SWING_PC
                        } else {
                            RED_ATTACK_ID_CLEAVE_PC
                        });
                        if self.anim_finished && target.position.z <= -99_400.0 {
                            self.anim_finished = false;
                            self.sub_state = 1;
                        }
                    }
                    4..=9 => {
                        if self.sub_state <= 6
                            && target.position.z > -100_000.0
                            && self.position.x < 100_000.0
                            && dist < 1500.0
                        {
                            // Retail PC `0x004c0a70`: interrupts stair walk to counter-attack approaching player.
                            self.anim_finished = false;
                            self.sub_state = if dist <= 900.0 { 2 } else { 3 };
                            return;
                        }
                        let wp_idx = (self.sub_state - 4) as usize;
                        let wp = RED_AP_BATTLE_END_POINTS[wp_idx];
                        let wdx = wp.x - self.position.x;
                        let wdz = wp.z - self.position.z;
                        let wdist = (wdx * wdx + wdz * wdz).sqrt();
                        self.turn_towards(wdx.atan2(wdz), 1.8 * dt);
                        self.position.x += self.yaw.sin() * 340.0 * dt;
                        self.position.z += self.yaw.cos() * 340.0 * dt;
                        if self.sub_state == 9 {
                            self.position.y += 500.0 * dt;
                        }
                        if wdist < 50.0 {
                            if self.sub_state < 9 {
                                self.sub_state += 1;
                            } else {
                                self.battle_end_complete = true;
                            }
                        }
                    }
                    _ => {}
                }
            }

            RedState::Stand => {
                // `enREDCtrlOnlyWalk` (`SLUS 0x0015f3a0` / `sh2pc 0x004c0f50`): scripted walk-only.
                self.position.x += self.yaw.sin() * 280.0 * dt;
                self.position.z += self.yaw.cos() * 280.0 * dt;
            }
        }
    }
}
