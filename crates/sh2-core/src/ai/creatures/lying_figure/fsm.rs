use super::*;

impl LyingFigureController {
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
        if self.state == ScuState::Dying {
            return;
        }
        if self.is_event_actor {
            // `SLUS_202.28` `enSCUCtrlEvent` (`0x00160980`, `en_scu.c:290-296`) ->
            // `enSCUAnimeExec` (`0x001642f0`) + `enMoveExec`:
            // `sub_type == 0x11` (`*(work + 5) = 0x21`, Stage 5 `cb05` blood-trail silhouette)
            // keeps `EnSCUAnime[1]` (Walk) and translates forward along `yaw` via `enSetTransWalk`
            // (`402.0 mm/s` base walk speed, `SH2-227`). `sub_type == 0x0f` stays stationary (`0x1f`).
            if self.is_event_walk_actor {
                let walk_speed = 402.0;
                self.position.x += self.yaw.sin() * walk_speed * dt;
                self.position.z += self.yaw.cos() * walk_speed * dt;
            }
            return;
        }

        self.stats.update(dt);
        if self.attack_cooldown > 0.0 {
            self.attack_cooldown = (self.attack_cooldown - dt).max(0.0);
        }
        self.state_timer += dt;

        // Downed recovery check (`enSCUCtrlDown` `SLUS 0x00163010` / `sh2pc 0x004c6d90`).
        // Evaluated before the standing `health <= 0.0` check so a standing knockdown at 0 HP
        // (`enSCUCtrlDamage` `0x00162bf0`, `en_scu.c:1241-1255`) stays `Down` (writhing/stompable)
        // until finished by a ground hit/stomp or `Beginner` down-timer expiry.
        if self.state == ScuState::Down {
            if self.sub_state == 2 {
                // Case 2 (`en_scu.c:1486-1500`): playing get-up clip `0x16 + lie_dir` with `no_damage`.
                if self.anim.state() == CreatureAnimStateKind::Recovery
                    && self.anim.is_clip_finished()
                {
                    self.stats.no_damage = false;
                    let (notice, _) = evaluate_sensory_with_wall_source(
                        &self.sensory,
                        self.position,
                        self.yaw,
                        self.alert_timer,
                        target,
                        lighting,
                        difficulty,
                        wall_source,
                        0.0,
                    );
                    self.state = if notice == SensoryNotice::None {
                        ScuState::Precaution
                    } else {
                        ScuState::Chase
                    };
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            } else if self.stats.down_timer <= 0.0 {
                if difficulty == DifficultyLevel::Beginner {
                    // Beginner mode dies when down timer expires (`enSCUCtrlDown` `0x00163010` L1455-1462).
                    self.stats.health = 0.0;
                    self.stats.endurance = 0.0;
                    self.state = ScuState::Dying;
                    if self.is_first_tunnel_scu {
                        self.first_tunnel_defeated_event = true;
                    }
                    self.sub_state = 0;
                    return;
                }
                // `enAddHP(50.0)` (`0x00142290`, `en_scu.c:1464`): restores HP and resets endurance.
                self.stats.add_hp(50.0);
                // 80% crawl (`SCU_CRAWL_PROBABILITY = 0.8` `0x002ab280`) when face-down, or forced crawl if overhead blocked (`enSCUCheckUpper` `0x00164070`).
                let should_crawl = (!self.lie_face_up
                    && self.recovery_roll < SCU_CRAWL_PROBABILITY)
                    || self.overhead_blocked;
                if should_crawl {
                    self.is_crawling = true;
                    self.state = ScuState::Crawl;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                } else {
                    self.is_crawling = false;
                    self.stats.no_damage = true;
                    self.sub_state = 2;
                    self.state_timer = 0.0;
                    let getup_clip = scu_clip_for_slot(0x16 + u8::from(self.lie_face_up));
                    self.anim.restart_transition_to(
                        CreatureAnimStateKind::Recovery,
                        getup_clip,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            return;
        }

        // Death check
        if self.stats.health <= 0.0 {
            self.state = ScuState::Dying;
            if self.is_first_tunnel_scu {
                self.first_tunnel_defeated_event = true;
            }
            self.sub_state = 0;
            return;
        }

        // Damage flinch check (`enSCUCtrlDamage` `0x00162bf0` L1259):
        // Exits when flinch clip finishes AND `hitback_speed == 0.0` -> `Precaution`.
        if self.state == ScuState::Damage || self.stats.flinch_timer > 0.0 {
            self.state = ScuState::Damage;
            if self.anim.state() == CreatureAnimStateKind::Flinch
                && self.anim.is_clip_finished()
                && self.stats.hitback_speed == 0.0
            {
                self.stats.flinch_timer = 0.0;
                self.state = ScuState::Precaution;
                self.sub_state = 0;
                self.state_timer = 0.0;
            }
            return;
        }

        // Sensory evaluation with `.cld` wall LOS (`enCheckHitEyes2` `0x00145770`)
        let (notice, new_alert) = evaluate_sensory_with_wall_source(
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
        self.alert_timer = new_alert;
        if let Some(alert_pos) = tribe_alert_pos {
            self.tribe_alert_target = Some(alert_pos);
        }

        let dx = target.position.x - self.position.x;
        let dz = target.position.z - self.position.z;
        let dist = (dx * dx + dz * dz).sqrt();
        let target_dir = dx.atan2(dz);

        let diff_idx = difficulty.as_index();
        let feel_range = SCU_FEEL_RANGE_MM[diff_idx];
        let rot_speed_rad_s = SCU_ROT_SPEED_SCALE[diff_idx] * SCU_ROT_BASE_RAD_PER_TICK * 60.0;

        match self.state {
            ScuState::Wander => {
                // `enSCUCtrlWander` (`SLUS_202.28` `0x001609d0` lines 343-482):
                // Tribe alert, sound, or `dist < feel_range` (non-Beginner) -> Precaution;
                // Direct sight -> Attack (`2`) or Chase (`1`); leash `3500.0` mm with `300`-tick return.
                if tribe_alert_pos.is_some()
                    || notice == SensoryNotice::AuditoryContact
                    || (dist < feel_range && difficulty != DifficultyLevel::Beginner)
                {
                    self.state = ScuState::Precaution;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    self.path_state.init(self.yaw);
                    return;
                }
                if notice == SensoryNotice::InAttackRange {
                    self.state = ScuState::Attack;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    return;
                }
                if notice == SensoryNotice::VisualContact {
                    self.state = ScuState::Chase;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    self.path_state.init(self.yaw);
                    return;
                }

                let odx = self.position.x - self.origin_pos.x;
                let odz = self.position.z - self.origin_pos.z;
                if odx * odx + odz * odz > 3500.0 * 3500.0 {
                    self.turn_towards((-odx).atan2(-odz), rot_speed_rad_s * dt);
                    if self.state_timer >= SCU_WANDER_RETURN_TICKS / 60.0 {
                        // `enSCUCtrlWander` (`0x001609d0:372-383`): reset wander origin after 300 ticks
                        self.origin_pos = self.position;
                        self.state_timer = 0.0;
                    }
                }
                self.position.x += self.yaw.sin() * 402.0 * dt;
                self.position.z += self.yaw.cos() * 402.0 * dt;
            }

            ScuState::Precaution => {
                // `enSCUCtrlPrecaution` (`SLUS_202.28` `0x00160fe0` lines 508-533):
                // Turns at `enSCUGetRotSpeed`; transitions on `enSCUCanSeePlayer` (`2`->Attack,
                // `1` && `dist > 500.0` -> Chase, else `dist > attack_range` -> Wander).
                let aim_dir = if notice == SensoryNotice::None {
                    self.tribe_alert_target.map_or(target_dir, |p| {
                        (p.x - self.position.x).atan2(p.z - self.position.z)
                    })
                } else {
                    target_dir
                };
                self.turn_towards(aim_dir, rot_speed_rad_s * dt);
                if notice == SensoryNotice::InAttackRange {
                    self.state = ScuState::Attack;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                } else if notice == SensoryNotice::VisualContact && dist > 500.0 {
                    self.state = ScuState::Chase;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    self.path_state.init(self.yaw);
                } else if notice == SensoryNotice::None
                    && tribe_alert_pos.is_none()
                    && dist > self.sensory.attack_ranges[diff_idx]
                    // Transitional clip-end stand-in (`0.5s`): `enSCUCtrlPrecaution` (`0x00160fe0`)
                    // checks `.anm` completion (`*(short *)(work + 0x14) == -1`) once animation
                    // playback state is plumbed into `update()`.
                    && self.state_timer >= 0.5
                {
                    self.state = ScuState::Wander;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            }

            ScuState::Chase => {
                // `enSCUCtrlChase` (`SLUS_202.28` `0x00161190` lines 566-613):
                // `sub_state == 0` starts `EnSCUAnime[1]` (31-frame walk loop @ 30 fps) and clears
                // `*(char *)(work + 0xb)` (`walk_loop_completed`). Both `Chase -> Attack` (`L588`)
                // and `Chase -> Backward` (`L595-597`) require `walk_loop_completed == true`.
                if self.sub_state == 0 {
                    self.walk_loop_completed = false;
                    self.sub_state = 1;
                }
                let walk_scale = scu_walk_speed_scale(difficulty, self.stats.hp_rate);
                let walk_cycle_secs = SCU_WALK_CYCLE_FRAMES / (30.0 * walk_scale.max(0.01));
                if self.state_timer >= walk_cycle_secs {
                    self.walk_loop_completed = true;
                }

                let steer_dir =
                    if !wall_source.is_empty() || forbidden.is_some_and(|f| !f.rects.is_empty()) {
                        let ticks = (dt * 60.0).round().max(1.0) as i16;
                        self.path_state.cur_angle = self.yaw;
                        self.path_state.set_path(
                            PathEnemyType::LyingFigure,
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

                // `enSCUCtrlChase` (`SLUS_202.28` `0x00161190`, `en_scu.c:588-600`):
                // Check `Chase -> Attack` FIRST (`lVar1 == 2 && *(char *)(work + 0xb) != 0`),
                // then `Chase -> Backward` in the `else if` branch (`dist < 750.0 &&
                // *(char *)(work + 0xb) != 0 && difficulty != Beginner`).
                let angle_diff = (normalize_angle(target_dir - self.yaw)).abs();
                if self.walk_loop_completed
                    && (notice == SensoryNotice::InAttackRange
                        || (wall_source.is_empty()
                            && dist <= self.sensory.attack_ranges[diff_idx]
                            && angle_diff <= self.sensory.attack_half_angles[diff_idx]))
                {
                    self.state = ScuState::Attack;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    return;
                }

                if self.walk_loop_completed
                    && dist < 750.0
                    && difficulty != DifficultyLevel::Beginner
                {
                    self.state = ScuState::Backward;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    return;
                }

                // HP-scaled walk speed (`enSCUGetWalkSpeed` `0x001646a0`)
                let speed_rate = normalize_angle(target_dir - self.yaw)
                    .cos()
                    .clamp(0.25, 1.0);
                let walk_speed = 402.0 * walk_scale * speed_rate;
                self.position.x += self.yaw.sin() * walk_speed * dt;
                self.position.z += self.yaw.cos() * walk_speed * dt;

                // Lost contact (`enSCUCtrlChase` `0x00161190:592-612`): immediate return when `notice == None && dist > feel_range`
                if notice == SensoryNotice::None && dist > feel_range {
                    self.state = if tribe_alert_pos.is_some() {
                        ScuState::Precaution
                    } else {
                        ScuState::Wander
                    };
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            }

            ScuState::Backward => {
                // `enSCUCtrlBackward` (`SLUS_202.28` `0x00161420`)
                self.turn_towards(target_dir, rot_speed_rad_s * dt);
                let walk_speed = 402.0 * scu_walk_speed_scale(difficulty, self.stats.hp_rate);
                self.position.x -= self.yaw.sin() * walk_speed * dt;
                self.position.z -= self.yaw.cos() * walk_speed * dt;

                if dist >= 750.0 {
                    self.state = ScuState::Chase;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            }

            ScuState::Crawl => {
                // `enSCUCtrlCrawl` (`SLUS_202.28` `0x00161c20` lines 913-975) +
                // `enSCUGetCrawlSpeed` (`0x00164740`, table `0x002ab130`):
                // `1500.0 * SCU_CRAWL_SPEED_SCALE[mode] * (hp_rate / 400.0 + 0.75)` mm/s.
                // Crawl timer is centered at `180` ticks (`3.0` s) and never resets on proximity;
                // on expiry: Beginner dies (`en_scu.c:957-964`), other modes call `enAddHP(10.0)`
                // (`0x41200000`) and play get-up clip `0x16` with `no_damage` (`en_scu.c:966-973`).
                let crawl_speed =
                    1500.0 * SCU_CRAWL_SPEED_SCALE[diff_idx] * (self.stats.hp_rate / 400.0 + 0.75);
                self.turn_towards(target_dir, rot_speed_rad_s * dt);
                self.position.x += self.yaw.sin() * crawl_speed * dt;
                self.position.z += self.yaw.cos() * crawl_speed * dt;

                if self.state_timer >= 180.0 / 60.0 {
                    self.is_crawling = false;
                    self.overhead_blocked = false;
                    if difficulty == DifficultyLevel::Beginner {
                        self.stats.health = 0.0;
                        self.stats.endurance = 0.0;
                        self.state = ScuState::Dying;
                        self.sub_state = 0;
                        self.state_timer = 0.0;
                    } else {
                        self.stats.add_hp(10.0);
                        self.stats.no_damage = true;
                        self.state = ScuState::Down;
                        self.sub_state = 2;
                        self.state_timer = 0.0;
                        let getup_clip = scu_clip_for_slot(0x16);
                        self.anim.restart_transition_to(
                            CreatureAnimStateKind::Recovery,
                            getup_clip,
                            0.0,
                            None,
                            None,
                        );
                    }
                }
            }

            ScuState::Attack => {
                // `enSCUCtrlAttack` (`SLUS_202.28` `0x00162910` lines 1158-1208):
                // - `sub_state == 0`: roll against `SCU_ATTACK_PROBABILITY[mode]` (`0x2ab1b0`).
                //   Commit -> restart `ACID_SPRAY` (`sub_state = 1`); else hesitate (`sub_state = 2`).
                // - `sub_state == 1`: aim at player (`enSCUGetAimingSpeed`), wait for `.anm` end;
                //   on finish, repeat if `roll < SCU_REPEAT_ATTACK_PROBABILITY[mode]` && still in
                //   attack range, else retreat `Backward` when `dist < 750.0` (non-Beginner) or `Chase`.
                // - `sub_state == 2`: hesitation (`STAND`) before re-evaluating range.
                match self.sub_state {
                    0 => {
                        if self.attack_roll < SCU_ATTACK_PROBABILITY[diff_idx] {
                            let mut clip = LyingFigureAnimClips::ACID_SPRAY;
                            clip.fps *= self.attack_speed_scale(difficulty);
                            self.anim.restart_transition_to(
                                CreatureAnimStateKind::AttackPrimary,
                                clip,
                                0.0,
                                Some((
                                    LyingFigureAnimClips::ACID_SPRAY_DAMAGE_FRAME_START,
                                    LyingFigureAnimClips::ACID_SPRAY_DAMAGE_FRAME_END,
                                )),
                                Some((
                                    LyingFigureAnimClips::ACID_SPRAY_SPAWN_FRAME_START,
                                    LyingFigureAnimClips::ACID_SPRAY_SPAWN_FRAME_END,
                                )),
                            );
                            self.sub_state = 1;
                            self.state_timer = 0.0;
                        } else {
                            self.sub_state = 2;
                            self.state_timer = 0.0;
                        }
                    }
                    1 => {
                        self.turn_towards(target_dir, rot_speed_rad_s * dt);
                        if self.anim.state() == CreatureAnimStateKind::AttackPrimary
                            && self.anim.is_clip_finished()
                        {
                            let in_range = notice == SensoryNotice::InAttackRange
                                || (wall_source.is_empty()
                                    && dist <= self.sensory.attack_ranges[diff_idx]
                                    && normalize_angle(target_dir - self.yaw).abs()
                                        <= self.sensory.attack_half_angles[diff_idx]);
                            if self.repeat_attack_roll < SCU_REPEAT_ATTACK_PROBABILITY[diff_idx]
                                && in_range
                            {
                                self.sub_state = 0;
                                self.state_timer = 0.0;
                            } else if dist < 750.0 && difficulty != DifficultyLevel::Beginner {
                                self.state = ScuState::Backward;
                                self.sub_state = 0;
                                self.state_timer = 0.0;
                            } else {
                                self.state = ScuState::Chase;
                                self.sub_state = 0;
                                self.state_timer = 0.0;
                            }
                        }
                    }
                    _ => {
                        // `enSCUCtrlAttack` (`SLUS_202.28` `0x00162910`, `en_scu.c:1139-1156`):
                        // wait for `enSCUSetMoveCount` (`0x00164cd0`) Stand loops to complete, then
                        // only re-roll Attack immediately when `dist < 750.0` mm; otherwise return
                        // to `Chase` (requiring a full 31-frame walk cycle before attacking again).
                        if self.state_timer >= scu_hesitation_duration_secs(difficulty) {
                            if dist < 750.0 {
                                self.sub_state = 0;
                                self.state_timer = 0.0;
                            } else {
                                self.state = ScuState::Chase;
                                self.sub_state = 0;
                                self.state_timer = 0.0;
                            }
                        }
                    }
                }
            }

            ScuState::Damage => {}

            ScuState::Ambush => {
                // `enSCUCtrlAmbush` (`SLUS 0x00161600` / `sh2pc 0x004c57f0`).
                if let Some(entry) = self.active_ambush {
                    let adx = entry.pos_x - self.position.x;
                    let adz = entry.pos_z - self.position.z;
                    let adist = (adx * adx + adz * adz).sqrt();
                    if self.sub_state < 3 {
                        if adist < 50.0 {
                            self.position.x = entry.pos_x;
                            self.position.z = entry.pos_z;
                            self.sub_state = 3;
                        } else if adist > 1250.0 {
                            self.active_ambush = None;
                            self.state = ScuState::Wander;
                            self.sub_state = 0;
                            self.state_timer = 0.0;
                        } else {
                            self.turn_towards(adx.atan2(adz), 3.0 * dt);
                            self.position.x += self.yaw.sin() * 402.0 * dt;
                            self.position.z += self.yaw.cos() * 402.0 * dt;
                            if notice == SensoryNotice::VisualContact {
                                self.state = ScuState::Chase;
                                self.sub_state = 0;
                                self.state_timer = 0.0;
                            }
                        }
                    } else {
                        // Sub 3: wait at ambush point, facing halfway between `entry.angle_rad` and `player_dir`.
                        let half_yaw = normalize_angle(
                            entry.angle_rad + normalize_angle(target_dir - entry.angle_rad) * 0.5,
                        );
                        self.turn_towards(half_yaw, 3.0 * dt);
                        if notice == SensoryNotice::InAttackRange {
                            self.state = ScuState::Attack;
                            self.sub_state = 0;
                            self.state_timer = 0.0;
                        }
                    }
                } else {
                    self.state = ScuState::Wander;
                    self.sub_state = 0;
                }
            }

            ScuState::WaitCar => {
                // `enSCUCtrlWaitCar` (`SLUS 0x00161b20` / `sh2pc 0x004c5bd0`):
                // lies under car until player enters 2000.0 mm, then faces player and enters Crawl.
                if dist < 2000.0 {
                    self.yaw = target_dir;
                    self.under_vehicle_collision_bit = false;
                    self.is_crawling = true;
                    self.state = ScuState::Crawl;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            }

            ScuState::Confuse => {
                // `enSCUCtrlConfuse` (`SLUS 0x00162ee0` / `sh2pc 0x004c6cd0`):
                // stunned for `600 - 90 * mode` ticks, then transitions to Precaution.
                if self.sub_state == 0 {
                    self.confuse_timer_ticks = (600 - 90 * difficulty.as_index() as i32) as f32;
                    self.sub_state = 2;
                }
                self.confuse_timer_ticks -= dt * 60.0;
                if self.confuse_timer_ticks <= 0.0 {
                    self.state = ScuState::Precaution;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            }

            ScuState::Down | ScuState::Dying => {}
        }
    }
}
