use super::*;

impl NurseController {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn step_fsm(
        &mut self,
        target: &PerceivableTarget,
        lighting: RoomLighting,
        difficulty: DifficultyLevel,
        wall_source: AiWallSource<'_>,
        forbidden: Option<&RoomForbiddenAreas>,
        path_sway_sample: f32,
        dt: f32,
    ) {
        if self.state == NseState::Dying {
            return;
        }

        self.stats.update(dt);
        self.state_timer += dt;
        self.twitch_timer += dt;

        // Downed recovery check (`enNSECtrlDown` `SLUS 0x00158ad0`).
        // Evaluated before the standing `health <= 0.0` check so a standing knockdown at 0 HP
        // (`enNSECtrlDamage` `0x00158750`, `en_nse.c:559-601`) stays `Down` (writhing/stompable)
        // until finished by a ground hit/stomp or `Beginner` down-timer expiry.
        if self.state == NseState::Down {
            if self.sub_state == 2 {
                // Case 2 (`en_nse.c:761-768`): playing get-up clip `0x16 + lie_dir` with `no_damage`.
                if self.anim.state() == CreatureAnimStateKind::Recovery
                    && self.anim.is_clip_finished()
                {
                    self.stats.no_damage = false;
                    self.state = NseState::Precaution;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            } else if self.stats.down_timer <= 0.0 {
                if difficulty == DifficultyLevel::Beginner {
                    // Beginner mode dies when down timer expires (`enNSECtrlDown` `0x00158ad0` L696-703).
                    self.stats.health = 0.0;
                    self.stats.endurance = 0.0;
                    self.state = NseState::Dying;
                    self.sub_state = 0;
                    return;
                }
                // `enAddHP(50.0)` (`0x00142290`, `en_nse.c:710`): restores HP and resets endurance.
                self.stats.add_hp(50.0);
                self.stats.no_damage = true;
                self.sub_state = 2;
                self.state_timer = 0.0;
                let getup_clip = nse_clip_for_slot(0x16 + u8::from(self.lie_face_up));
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
            self.state = NseState::Dying;
            self.sub_state = 0;
            return;
        }

        // Damage flinch check (`enNSECtrlDamage` `0x00158750` L567):
        // Exits when flinch clip finishes AND `hitback_speed == 0.0` -> `Precaution`.
        if self.state == NseState::Damage || self.stats.flinch_timer > 0.0 {
            self.state = NseState::Damage;
            if self.anim.state() == CreatureAnimStateKind::Flinch
                && self.anim.is_clip_finished()
                && self.stats.hitback_speed == 0.0
            {
                self.stats.flinch_timer = 0.0;
                self.state = NseState::Precaution;
                self.sub_state = 0;
                self.state_timer = 0.0;
            }
            return;
        }

        let dx = target.position.x - self.position.x;
        let dz = target.position.z - self.position.z;
        let dist = (dx * dx + dz * dz).sqrt();
        let target_dir = dx.atan2(dz);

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

        let diff_idx = difficulty.as_index();
        let feel_range = NSE_FEEL_RANGE_MM[diff_idx];
        let rot_speed_rad_s = NSE_ROT_SPEED_SCALE[diff_idx] * NSE_ROT_BASE_RAD_PER_TICK * 60.0;

        match self.state {
            NseState::Wander => {
                // `enNSECtrlWander` (`SLUS_202.28` `0x00157bf0` lines 234-312):
                // Direct Attack if in attack/lunge range; Chase if seen; Precaution if within feel_range or sound.
                if matches!(
                    notice,
                    SensoryNotice::InAttackRange | SensoryNotice::InLungeRange
                ) {
                    self.state = NseState::Attack;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    self.attack_combo_count = 0;
                } else if notice == SensoryNotice::VisualContact {
                    self.state = NseState::Chase;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    self.path_state.init(self.yaw);
                } else if dist < feel_range || notice == SensoryNotice::AuditoryContact {
                    self.state = NseState::Precaution;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    self.path_state.init(self.yaw);
                } else {
                    // `enNSECtrlWander` (`SLUS_202.28` `0x00157bf0:293-304`): steer along `1000.0` mm
                    // forward lookahead (`0x447a0000`) via `enSetPath` (`150.0` mm radius), clearing
                    // `lock_timer` when blocked so tight hospital corridors turn immediately.
                    if wall_source_has_geometry(wall_source)
                        || forbidden.is_some_and(|f| !f.rects.is_empty())
                    {
                        let goal = self.position
                            + Vec3::new(self.yaw.sin() * 1000.0, 0.0, self.yaw.cos() * 1000.0);
                        let ticks = (dt * 60.0).round().max(1.0) as i16;
                        self.path_state.cur_angle = self.yaw;
                        let blocked = self.path_state.set_path(
                            PathEnemyType::Nurse,
                            self.position,
                            goal,
                            path_sway_sample,
                            ticks,
                            |a, b| {
                                check_path_ray_for_enemy(
                                    PathEnemyType::Nurse,
                                    a,
                                    b,
                                    150.0,
                                    wall_source,
                                    forbidden,
                                )
                            },
                        );
                        if blocked {
                            self.path_state.lock_timer = 0;
                        }
                        self.turn_towards(self.path_state.target_angle, rot_speed_rad_s * dt);
                    }
                    // Speed ramp `±0.01/tick` (`enNSECtrlWander` `0x00157bf0:282-291`)
                    let step =
                        (self.speed_target - self.speed_mod).clamp(-0.01, 0.01) * (dt * 60.0);
                    self.speed_mod = (self.speed_mod + step).clamp(1.0, 1.5);
                    let walk_speed = NSE_WALK_BASE_SPEED_MM_S
                        * self.speed_mod
                        * nse_walk_speed_scale(difficulty, self.stats.hp_rate);
                    self.position.x += self.yaw.sin() * walk_speed * dt;
                    self.position.z += self.yaw.cos() * walk_speed * dt;
                }
            }

            NseState::Precaution => {
                // `enNSECtrlPrecaution` (`SLUS_202.28` `0x00157fd0` lines 340-368):
                // Immediate transitions on `enNSECanSeePlayer` (`>=2` -> Attack, `1` -> Chase, `dist > feel_range` -> Wander).
                self.turn_towards(target_dir, rot_speed_rad_s * dt);
                if matches!(
                    notice,
                    SensoryNotice::InAttackRange | SensoryNotice::InLungeRange
                ) {
                    self.state = NseState::Attack;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    self.attack_combo_count = 0;
                } else if notice == SensoryNotice::VisualContact {
                    self.state = NseState::Chase;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    self.path_state.init(self.yaw);
                } else if dist > feel_range && notice == SensoryNotice::None {
                    self.state = NseState::Wander;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            }

            NseState::Chase => {
                // `enNSECtrlChase` (`SLUS_202.28` `0x00158140` lines 394-436)
                if matches!(
                    notice,
                    SensoryNotice::InAttackRange | SensoryNotice::InLungeRange
                ) || (wall_source.is_empty() && dist <= self.sensory.attack_ranges[diff_idx])
                {
                    self.state = NseState::Attack;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    self.attack_combo_count = 0;
                    return;
                }
                if notice == SensoryNotice::None && dist > feel_range {
                    self.state = NseState::Wander;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    return;
                }

                let steer_dir = if wall_source_has_geometry(wall_source)
                    || forbidden.is_some_and(|f| !f.rects.is_empty())
                {
                    let ticks = (dt * 60.0).round().max(1.0) as i16;
                    self.path_state.cur_angle = self.yaw;
                    self.path_state.set_path(
                        PathEnemyType::Nurse,
                        self.position,
                        target.position,
                        path_sway_sample,
                        ticks,
                        |a, b| {
                            check_path_ray_for_enemy(
                                PathEnemyType::Nurse,
                                a,
                                b,
                                150.0,
                                wall_source,
                                forbidden,
                            )
                        },
                    );
                    self.path_state.target_angle
                } else {
                    target_dir
                };
                self.turn_towards(steer_dir, rot_speed_rad_s * dt);

                // `enCalcSpeedRate` + `±0.01/tick` ramp + `enNSEGetWalkSpeed` (`0x00158140:418-431`)
                self.speed_target = normalize_angle(target_dir - self.yaw)
                    .cos()
                    .clamp(0.25, 1.0);
                let step = (self.speed_target - self.speed_mod).clamp(-0.01, 0.01) * (dt * 60.0);
                self.speed_mod = (self.speed_mod + step).clamp(0.25, 1.0);
                let speed_scale = nse_walk_speed_scale(difficulty, self.stats.hp_rate);
                let walk_speed = NSE_WALK_BASE_SPEED_MM_S * self.speed_mod * speed_scale;
                self.position.x += self.yaw.sin() * walk_speed * dt;
                self.position.z += self.yaw.cos() * walk_speed * dt;
            }

            NseState::Attack => {
                // `enNSECtrlAttack` (`SLUS_202.28` `0x001583a0` lines 457-531):
                // - `sub_state == 0`: roll against `NSE_ATTACK_PROBABILITY[mode]` (`0x2aa740`).
                //   If `< prob`, select close strike (`anime 3`, `is_lunge_attack = false`, `51..=82`) vs
                //   lunge (`anime 4`, `is_lunge_attack = true`, `83..=116` when `InLungeRange` &&
                //   (`dist > 900.0` || roll < 0.5)), apply `enNSEGetAttackSpeed` (`0x00159c70`), and
                //   advance to `sub_state = 1`. Otherwise hesitation (`anime 2`) -> `sub_state = 2`.
                // - `sub_state == 1`: active strike (`46/47` normal, `48/49` dark); tracks player on
                //   Hard (`mode > 2`) or close strike (`!is_lunge_attack`). Advances on authentic `.anm`
                //   completion (`*(int *)(work + 0x14) == -1`, `en_nse.c:494`).
                // - `sub_state == 2`: hesitation wait (`EnNSEAnime[2]` `5501`, 17 frames @ 30 fps = `0.5667s`).
                let in_strike_range = matches!(
                    notice,
                    SensoryNotice::InAttackRange | SensoryNotice::InLungeRange
                ) || (wall_source.is_empty()
                    && dist <= self.sensory.attack_ranges[diff_idx]);

                match self.sub_state {
                    0 => {
                        if self.attack_roll < NSE_ATTACK_PROBABILITY[diff_idx] {
                            self.is_lunge_attack = notice == SensoryNotice::InLungeRange
                                && (dist > 900.0 || self.attack_roll < 0.5);
                            let (anim_kind, mut clip, hit_window) = if self.is_lunge_attack {
                                (
                                    CreatureAnimStateKind::AttackSecondary,
                                    NurseAnimClips::LUNGE_SWING,
                                    (
                                        NurseAnimClips::LUNGE_SWING_HIT_START,
                                        NurseAnimClips::LUNGE_SWING_HIT_END,
                                    ),
                                )
                            } else {
                                (
                                    CreatureAnimStateKind::AttackPrimary,
                                    NurseAnimClips::PIPE_SWING,
                                    (
                                        NurseAnimClips::PIPE_SWING_HIT_START,
                                        NurseAnimClips::PIPE_SWING_HIT_END,
                                    ),
                                )
                            };
                            clip.fps *= self.attack_speed_scale(difficulty);
                            self.anim.restart_transition_to(
                                anim_kind,
                                clip,
                                0.0,
                                Some(hit_window),
                                None,
                            );
                            self.sub_state = 1;
                            self.state_timer = 0.0;
                            self.attack_combo_count = self.attack_combo_count.saturating_add(1);
                        } else {
                            self.sub_state = 2;
                            self.state_timer = 0.0;
                        }
                    }
                    1 => {
                        if difficulty == DifficultyLevel::Hard || !self.is_lunge_attack {
                            self.turn_towards(target_dir, rot_speed_rad_s * dt);
                        }
                        let is_attack_clip = matches!(
                            self.anim.state(),
                            CreatureAnimStateKind::AttackPrimary
                                | CreatureAnimStateKind::AttackSecondary
                        );
                        if is_attack_clip && self.anim.is_clip_finished() {
                            if in_strike_range {
                                // Loop back to sub_state 0 for combo continuation (`en_nse.c:503`)
                                self.sub_state = 0;
                                self.state_timer = 0.0;
                            } else {
                                self.state = NseState::Chase;
                                self.sub_state = 0;
                                self.state_timer = 0.0;
                            }
                        }
                    }
                    _ => {
                        if self.state_timer >= NSE_HESITATION_DURATION_SECS {
                            if in_strike_range {
                                self.sub_state = 0;
                                self.state_timer = 0.0;
                            } else {
                                self.state = NseState::Chase;
                                self.sub_state = 0;
                                self.state_timer = 0.0;
                            }
                        }
                    }
                }
            }

            NseState::Confuse => {
                // `enNSECtrlConfuse` (`SLUS 0x001589a0` / `sh2pc 0x004bb250`):
                // stunned for `600 - 90 * mode` ticks, then transitions to Precaution.
                if self.sub_state == 0 {
                    self.confuse_timer_ticks = (600 - 90 * difficulty.as_index() as i32) as f32;
                    self.sub_state = 2;
                }
                self.confuse_timer_ticks -= dt * 60.0;
                if self.confuse_timer_ticks <= 0.0 {
                    self.state = NseState::Precaution;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            }

            NseState::Damage | NseState::Down | NseState::Dying => {}
        }
    }
}
