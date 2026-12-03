use super::*;

impl MannequinController {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn step_fsm(
        &mut self,
        target: &PerceivableTarget,
        lighting: RoomLighting,
        difficulty: DifficultyLevel,
        wall_source: AiWallSource<'_>,
        forbidden: Option<&RoomForbiddenAreas>,
        tribe_alert_pos: Option<Vec3>,
        path_sway_sample: f32,
        dt: f32,
    ) {
        if self.state == MknState::Dying {
            return;
        }

        self.stats.update(dt);
        self.state_timer += dt;

        // Downed recovery check (`enMKNCtrlDown` `SLUS 0x00155e70`).
        // Evaluated before the standing `health <= 0.0` check so a standing knockdown at 0 HP
        // (`enMKNCtrlDamage` `0x001558a0`, `en_mkn.c:1147-1193`) stays `Down` (writhing/stompable)
        // until finished by a ground hit/stomp or `Beginner` down-timer expiry.
        if self.state == MknState::Down {
            if self.sub_state == 2 {
                // Case 2: playing get-up clip `0x16 + lie_dir` with `no_damage`.
                if self.anim.state() == CreatureAnimStateKind::Recovery
                    && self.anim.is_clip_finished()
                {
                    self.stats.no_damage = false;
                    self.state = MknState::Precaution;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            } else if self.stats.down_timer <= 0.0 {
                if difficulty == DifficultyLevel::Beginner {
                    // Beginner mode dies when down timer expires (`enMKNCtrlDown` `0x00155e70` L1350-1356).
                    self.stats.health = 0.0;
                    self.stats.endurance = 0.0;
                    self.state = MknState::Dying;
                    self.sub_state = 0;
                    return;
                }
                // `enAddHP(50.0)` (`0x00142290`, `en_mkn.c:1364`): restores HP and resets endurance.
                self.stats.add_hp(50.0);
                self.stats.no_damage = true;
                self.sub_state = 2;
                self.state_timer = 0.0;
                let getup_clip = mkn_clip_for_slot(0x16 + u8::from(self.lie_face_up));
                self.anim.restart_transition_to(
                    CreatureAnimStateKind::Recovery,
                    getup_clip,
                    0.0,
                    None,
                    None,
                );
            }
            return;
        }

        if self.stats.health <= 0.0 {
            self.state = MknState::Dying;
            self.sub_state = 0;
            return;
        }

        // Damage flinch check (`enMKNCtrlDamage` `0x001558a0` L1159):
        // Exits when flinch clip finishes AND `hitback_speed == 0.0` -> `Precaution`.
        if self.state == MknState::Damage || self.stats.flinch_timer > 0.0 {
            self.state = MknState::Damage;
            if self.anim.state() == CreatureAnimStateKind::Flinch
                && self.anim.is_clip_finished()
                && self.stats.hitback_speed == 0.0
            {
                self.stats.flinch_timer = 0.0;
                self.state = MknState::Precaution;
                self.sub_state = 0;
                self.state_timer = 0.0;
            }
            return;
        }

        let dx = target.position.x - self.position.x;
        let dz = target.position.z - self.position.z;
        let dist = (dx * dx + dz * dz).sqrt();
        let target_dir = dx.atan2(dz);

        // Flashlight beam detection for waking up from STAY (`0x4c0eb0`), gated by `.cld` wall LOS
        let los_clear = wall_source.is_empty()
            || wall_source.check_hit_eyes(self.position, target.position) < 0.0;
        let lit_by_player = los_clear
            && is_lit_by_flashlight(
                self.position,
                target.position,
                target.yaw,
                target.is_flashlight_on,
            );

        let diff_idx = difficulty.as_index();
        let feel_range = MKN_FEEL_RANGE_MM[diff_idx];
        let rot_speed_rad_s = MKN_ROT_SPEED_SCALE[diff_idx] * MKN_ROT_BASE_RAD_PER_TICK * 60.0;
        let (notice, alert) = evaluate_sensory_with_wall_source(
            &self.sensory,
            self.position,
            self.yaw,
            self.alert_timer,
            target,
            lighting,
            difficulty,
            wall_source,
            dt,
        );
        self.alert_timer = alert;

        match self.state {
            MknState::Stay => {
                // Mannequin stands completely still like a prop until:
                // 1) Flashlight shines directly on it within 2,250 units (unoccluded)
                // 2) Player approaches within 900 units (unoccluded)
                // 3) Nearby Mannequin broadcasts tribe alert (`enCommunicateTribe(2)`, `en_mkn.c:395`)
                if (lit_by_player && dist < 2250.0)
                    || (los_clear && dist < 900.0)
                    || tribe_alert_pos.is_some()
                {
                    if los_clear && dist <= 1000.0 {
                        self.state = MknState::Attack;
                    } else {
                        self.state = MknState::Precaution;
                    }
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    self.path_state.init(self.yaw);
                }
            }

            MknState::Wander => {
                // `enMKNCtrlWander` (`SLUS_202.28` `0x00154a10` lines 780-855):
                // 5000mm leash with 300-tick return timer; direct Attack (`2`), Chase (`1`), or Precaution (`< feel_range`).
                let odx = self.position.x - self.origin_pos.x;
                let odz = self.position.z - self.origin_pos.z;
                if odx * odx + odz * odz > 5000.0 * 5000.0 {
                    self.turn_towards((-odx).atan2(-odz), rot_speed_rad_s * dt);
                    if self.state_timer >= MKN_WANDER_RETURN_TICKS / 60.0 {
                        self.origin_pos = self.position;
                        self.state_timer = 0.0;
                    }
                }

                let walk_speed = 576.0 * mkn_walk_speed_scale(difficulty, self.stats.hp_rate);
                self.position.x += self.yaw.sin() * walk_speed * dt;
                self.position.z += self.yaw.cos() * walk_speed * dt;

                if notice == SensoryNotice::InAttackRange {
                    self.state = MknState::Attack;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                } else if notice == SensoryNotice::VisualContact {
                    self.state = MknState::Chase;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    self.path_state.init(self.yaw);
                } else if dist < feel_range || tribe_alert_pos.is_some() {
                    self.state = MknState::Precaution;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    self.path_state.init(self.yaw);
                }
            }

            MknState::Precaution => {
                // `enMKNCtrlPrecaution` (`SLUS_202.28` `0x00155040` lines 877-899):
                // Turns at `enMKNGetRotSpeed`; Attack if `2`, Chase if `1 && dist > 350.0`, Wander if `dist > feel_range`.
                self.turn_towards(target_dir, rot_speed_rad_s * dt);
                if notice == SensoryNotice::InAttackRange {
                    self.state = MknState::Attack;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                } else if notice == SensoryNotice::VisualContact && dist > 350.0 {
                    self.state = MknState::Chase;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    self.path_state.init(self.yaw);
                } else if dist > feel_range
                    && notice == SensoryNotice::None
                    // Transitional clip-end stand-in (`0.5s`): `enMKNCtrlPrecaution` (`0x00155040`)
                    // checks `.anm` completion (`*(short *)(work + 0x14) == -1`) once animation
                    // playback state is plumbed into `update()`.
                    && self.state_timer >= 0.5
                {
                    self.state = MknState::Wander;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            }

            MknState::Chase => {
                // `enMKNCtrlChase` (`SLUS_202.28` `0x001551a0` lines 928-965)
                let steer_dir =
                    if !wall_source.is_empty() || forbidden.is_some_and(|f| !f.rects.is_empty()) {
                        let ticks = (dt * 60.0).round().max(1.0) as i16;
                        self.path_state.cur_angle = self.yaw;
                        self.path_state.set_path(
                            PathEnemyType::Mannequin,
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
                self.turn_towards(steer_dir, rot_speed_rad_s * dt);

                let angle_diff = (normalize_angle(target_dir - self.yaw)).abs();
                if notice == SensoryNotice::InAttackRange
                    || (wall_source.is_empty()
                        && dist <= self.sensory.attack_ranges[diff_idx]
                        && angle_diff <= self.sensory.attack_half_angles[diff_idx])
                {
                    self.state = MknState::Attack;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    return;
                }

                // HP-scaled walk speed (`enMKNGetWalkSpeed` `0x00157290` × `enCalcSpeedRate`)
                let speed_rate = normalize_angle(target_dir - self.yaw)
                    .cos()
                    .clamp(0.25, 1.0);
                let walk_speed =
                    576.0 * mkn_walk_speed_scale(difficulty, self.stats.hp_rate) * speed_rate;
                self.position.x += self.yaw.sin() * walk_speed * dt;
                self.position.z += self.yaw.cos() * walk_speed * dt;

                // `enMKNCtrlChase` (`0x001551a0:948-963`):
                // If lost sight & `dist > feel_range`: `Circle` (`Around`) on Normal/Hard, else `Wander`.
                if notice == SensoryNotice::None && dist > feel_range {
                    self.state =
                        if matches!(difficulty, DifficultyLevel::Normal | DifficultyLevel::Hard) {
                            MknState::Circle
                        } else {
                            MknState::Wander
                        };
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                } else if dist < 350.0 {
                    self.state = MknState::Precaution;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            }

            MknState::Circle => {
                // `enMKNCtrlAround` (`SLUS_202.28` `0x001553d0` lines 997-1037):
                // Flank point 1000mm away at `±120°` (`2.0943952` rad) from player's facing.
                let rel = normalize_angle(target_dir - target.yaw);
                let flank_angle = if rel < 0.0 {
                    target.yaw + 2.094_395_2
                } else {
                    target.yaw - 2.094_395_2
                };
                let flank_goal = Vec3::new(
                    target.position.x + flank_angle.sin() * 1000.0,
                    target.position.y,
                    target.position.z + flank_angle.cos() * 1000.0,
                );
                let fdx = flank_goal.x - self.position.x;
                let fdz = flank_goal.z - self.position.z;
                let fdist = (fdx * fdx + fdz * fdz).sqrt();
                self.turn_towards(fdx.atan2(fdz), rot_speed_rad_s * dt);

                let walk_speed = 576.0 * mkn_walk_speed_scale(difficulty, self.stats.hp_rate);
                self.position.x += self.yaw.sin() * walk_speed * dt;
                self.position.z += self.yaw.cos() * walk_speed * dt;

                if notice == SensoryNotice::InAttackRange {
                    self.state = MknState::Attack;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                } else if fdist < 500.0 || dist < feel_range {
                    self.state = MknState::Chase;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                } else if dist > 3500.0 {
                    self.state = MknState::Wander;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            }

            MknState::Attack => {
                // `enMKNCtrlAttack` (`SLUS_202.28` `0x00155620` lines 1064-1122):
                // - `sub_state == 0`: roll against `MKN_ATTACK_PROBABILITY[mode]` (`0x2aa580`).
                //   Commit -> restart `ARM_SWING`/`KICK` (`sub_state = 1`); else hesitate (`sub_state = 2`).
                // - `sub_state == 1`: wait for `.anm` completion; flip `is_kick_next`; repeat if
                //   `roll < MKN_REPEAT_ATTACK_PROBABILITY[mode]` && in attack range, else `Chase`.
                // - `sub_state == 2`: hesitation (`STAY`) before re-evaluating range.
                self.turn_towards(target_dir, rot_speed_rad_s * dt);
                let in_range = notice == SensoryNotice::InAttackRange
                    || (wall_source.is_empty()
                        && dist <= self.sensory.attack_ranges[diff_idx]
                        && normalize_angle(target_dir - self.yaw).abs()
                            <= self.sensory.attack_half_angles[diff_idx]);
                match self.sub_state {
                    0 => {
                        if self.attack_roll < MKN_ATTACK_PROBABILITY[diff_idx] {
                            let atk_speed = self.attack_speed_scale(difficulty);
                            if self.is_kick_next {
                                let mut clip = MannequinAnimClips::KICK;
                                clip.fps *= atk_speed;
                                self.anim.restart_transition_to(
                                    CreatureAnimStateKind::AttackSecondary,
                                    clip,
                                    0.0,
                                    Some((
                                        MannequinAnimClips::KICK_HIT_START,
                                        MannequinAnimClips::KICK_HIT_END,
                                    )),
                                    None,
                                );
                            } else {
                                let mut clip = MannequinAnimClips::ARM_SWING;
                                clip.fps *= atk_speed;
                                self.anim.restart_transition_to(
                                    CreatureAnimStateKind::AttackPrimary,
                                    clip,
                                    0.0,
                                    Some((
                                        MannequinAnimClips::ARM_SWING_HIT_START,
                                        MannequinAnimClips::ARM_SWING_HIT_END,
                                    )),
                                    None,
                                );
                            }
                            self.sub_state = 1;
                            self.state_timer = 0.0;
                        } else {
                            self.sub_state = 2;
                            self.state_timer = 0.0;
                        }
                    }
                    1 => {
                        let is_attack_clip = matches!(
                            self.anim.state(),
                            CreatureAnimStateKind::AttackPrimary
                                | CreatureAnimStateKind::AttackSecondary
                        );
                        if is_attack_clip && self.anim.is_clip_finished() {
                            self.is_kick_next = !self.is_kick_next;
                            if self.repeat_attack_roll < MKN_REPEAT_ATTACK_PROBABILITY[diff_idx]
                                && in_range
                            {
                                self.sub_state = 0;
                                self.state_timer = 0.0;
                            } else {
                                self.state = MknState::Chase;
                                self.sub_state = 0;
                                self.state_timer = 0.0;
                            }
                        }
                    }
                    _ => {
                        if self.state_timer >= MKN_HESITATION_DURATION_SECS {
                            if in_range {
                                self.sub_state = 0;
                                self.state_timer = 0.0;
                            } else {
                                self.state = MknState::Chase;
                                self.sub_state = 0;
                                self.state_timer = 0.0;
                            }
                        }
                    }
                }
            }

            MknState::Damage => {}

            MknState::Event => {
                // `enMKNCtrlMannequin2` (`SLUS 0x00153e40`): lies still until `enEventDriven(2)` triggers stand-up.
                match self.sub_state {
                    0 | 1 => {
                        self.sub_state = 1;
                        if self.event_triggered {
                            self.anim_finished = false;
                            self.sub_state = 2;
                        }
                    }
                    _ => {
                        if self.anim_finished {
                            self.anim_finished = false;
                            self.state = MknState::Precaution;
                            self.sub_state = 0;
                            self.state_timer = 0.0;
                        }
                    }
                }
            }

            MknState::Fall => {
                // `enMKNCtrlWaitFall` (`SLUS 0x00154010`): drops when player enters 3000 mm,
                // aims 1000 mm ahead of player (capped at 2500 mm/s XZ), gravity 9800 mm/s² (Y-down).
                match self.sub_state {
                    0 => {
                        if dist < 3000.0 {
                            self.vel_y = 0.0;
                            self.sub_state = 1;
                        }
                    }
                    1 => {
                        let drop_x = target.position.x + target.yaw.sin() * 1000.0;
                        let drop_z = target.position.z + target.yaw.cos() * 1000.0;
                        let ddx = drop_x - self.position.x;
                        let ddz = drop_z - self.position.z;
                        let dlen = (ddx * ddx + ddz * ddz).sqrt();
                        if dist >= 550.0 && dlen > 1e-3 {
                            let step_spd = dlen.min(2500.0);
                            self.position.x += (ddx / dlen) * step_spd * dt;
                            self.position.z += (ddz / dlen) * step_spd * dt;
                        }
                        self.vel_y += dt * 9800.0;
                        self.position.y += self.vel_y * dt;
                        if self.position.y >= target.position.y {
                            self.position.y = target.position.y;
                            self.vel_y = 0.0;
                            self.timer_ticks = 30.0;
                            self.sub_state = 2;
                        }
                    }
                    _ => {
                        self.timer_ticks -= dt * 60.0;
                        if self.timer_ticks <= 0.0 {
                            self.stats.health =
                                (self.stats.health + 100.0).min(self.stats.max_health);
                            self.state = MknState::Chase;
                            self.sub_state = 0;
                            self.state_timer = 0.0;
                        }
                    }
                }
            }

            MknState::Fall2 => {
                // `enMKNCtrlWaitJump` (`SLUS 0x00154590`): parabolic leap (`vel_y = -7500` mm/s, fwd `2000` mm/s, gravity `9800` mm/s²).
                match self.sub_state {
                    0 => {
                        if dist < 3000.0 {
                            self.vel_y = -7500.0;
                            self.sub_state = 1;
                        }
                    }
                    1 => {
                        self.position.x += self.yaw.sin() * 2000.0 * dt;
                        self.position.z += self.yaw.cos() * 2000.0 * dt;
                        self.vel_y += dt * 9800.0;
                        self.position.y += self.vel_y * dt;
                        if self.vel_y >= 0.0 && self.position.y >= target.position.y {
                            self.position.y = target.position.y;
                            self.vel_y = 0.0;
                            self.timer_ticks = 30.0;
                            self.sub_state = 2;
                        }
                    }
                    _ => {
                        self.timer_ticks -= dt * 60.0;
                        if self.timer_ticks <= 0.0 {
                            self.stats.health =
                                (self.stats.health + 100.0).min(self.stats.max_health);
                            self.state = MknState::Chase;
                            self.sub_state = 0;
                            self.state_timer = 0.0;
                        }
                    }
                }
            }

            MknState::Confuse => {
                // `enMKNCtrlConfuse` (`SLUS 0x00155b20`): Hyper Spray friendly-fire if another enemy
                // is within `|dY| < 250` & `dist_xz < 1100` (2 swings), else stunned `600 - 90 * mode` ticks.
                match self.sub_state {
                    0 => {
                        if let Some(other) = self.confuse_friendly_target {
                            let odx = other.x - self.position.x;
                            let odz = other.z - self.position.z;
                            let odist = (odx * odx + odz * odz).sqrt();
                            if (other.y - self.position.y).abs() < 250.0 && odist < 1100.0 {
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
                            self.state = MknState::Precaution;
                            self.sub_state = 0;
                            self.state_timer = 0.0;
                        }
                    }
                    4 | 5 => {
                        if let Some(other) = self.confuse_friendly_target {
                            let odx = other.x - self.position.x;
                            let odz = other.z - self.position.z;
                            self.turn_towards(odx.atan2(odz), 3.5 * dt);
                        }
                        if self.anim_finished {
                            self.anim_finished = false;
                            self.sub_state += 1;
                            self.is_kick_next = !self.is_kick_next;
                            if self.sub_state >= 6 {
                                self.confuse_friendly_target = None;
                                self.state = MknState::Precaution;
                                self.sub_state = 0;
                                self.state_timer = 0.0;
                            }
                        }
                    }
                    _ => {
                        self.state = MknState::Precaution;
                        self.sub_state = 0;
                    }
                }
            }

            MknState::Down | MknState::Dying => {}
        }
    }
}
