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

        // Flashlight beam & proximity wake-up from STAY (`enMKNCtrlMannequin` `SLUS_202.28`
        // `0x001539e0`, `enMKNCanSeePlayer2` `0x00156ae0`): reject vertical separation > `500.0` mm
        // and cast `enCheckPath2` (`0x00145440` / `sh2pc.exe` `0x004a9d20`) at `self.position.y - 750.0` mm.
        let los_clear = (target.position.y - self.position.y).abs() <= 500.0
            && (!wall_source.has_geometry()
                || check_path2_ray(
                    PathEnemyType::Mannequin,
                    self.position,
                    target.position,
                    wall_source,
                ) < 0.0);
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
                    // `enMKNCtrlMannequin` (`SLUS_202.28` `0x001539e0`, `en_mkn.c:380-399`):
                    // Only `enMKNCanSeePlayer2 == 2` (`SensoryNotice::InAttackRange`, inside the
                    // forward attack cone) transitions straight to `Attack`; all other wakes enter
                    // `Precaution` (`0.80s` `EnMKNAnime[2]` reaction window).
                    if notice == SensoryNotice::InAttackRange {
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
                // `enMKNCtrlWander` (`SLUS_202.28` `0x00154a10` lines 770-855):
                // 5000mm leash with 300-tick return timer; direct Attack (`2`), Chase (`1`), or Precaution (`< feel_range`).
                if self.sub_state == 0 {
                    self.path_state.init(self.yaw);
                    self.wander_target = self.position
                        + Vec3::new(self.yaw.sin() * 1500.0, 0.0, self.yaw.cos() * 1500.0);
                    self.sub_state = 1;
                }
                let odx = self.position.x - self.origin_pos.x;
                let odz = self.position.z - self.origin_pos.z;
                if odx * odx + odz * odz > 5000.0 * 5000.0 {
                    self.wander_target = self.origin_pos;
                    if self.state_timer >= MKN_WANDER_RETURN_TICKS / 60.0 {
                        self.origin_pos = self.position;
                        self.state_timer = 0.0;
                    }
                } else {
                    let wdx = self.wander_target.x - self.position.x;
                    let wdz = self.wander_target.z - self.position.z;
                    if wdx * wdx + wdz * wdz < 600.0 * 600.0 {
                        // `enMKNCtrlWander` (`0x00154a10:783-793`): re-project goal `1500.0` mm ahead (`0x44bb8000`).
                        self.wander_target = self.position
                            + Vec3::new(self.yaw.sin() * 1500.0, 0.0, self.yaw.cos() * 1500.0);
                    }
                }

                if wall_source_has_geometry(wall_source)
                    || forbidden.is_some_and(|f| !f.rects.is_empty())
                {
                    // `enMKNCtrlWander` (`0x00154a10:828-835`): steer via `enSetPath` using standing
                    // `150.0` mm radius (`enMKNInitData` `0x00153410`), updating `work+0xb0` on block.
                    let ticks = (dt * 60.0).round().max(1.0) as i16;
                    self.path_state.cur_angle = self.yaw;
                    let blocked = self.path_state.set_path(
                        PathEnemyType::Mannequin,
                        self.position,
                        self.wander_target,
                        path_sway_sample,
                        ticks,
                        |a, b| {
                            check_path_ray_for_enemy(
                                PathEnemyType::Mannequin,
                                a,
                                b,
                                150.0,
                                wall_source,
                                forbidden,
                            )
                        },
                    );
                    if blocked {
                        let ang = self.path_state.target_angle;
                        self.wander_target =
                            self.position + Vec3::new(ang.sin() * 1500.0, 0.0, ang.cos() * 1500.0);
                    }
                    self.turn_towards(self.path_state.target_angle, rot_speed_rad_s * dt);
                } else if odx * odx + odz * odz > 5000.0 * 5000.0 {
                    self.turn_towards((-odx).atan2(-odz), rot_speed_rad_s * dt);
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
                self.step_precaution(
                    notice,
                    dist,
                    target_dir,
                    difficulty,
                    feel_range,
                    rot_speed_rad_s,
                    dt,
                );
            }

            MknState::Chase => {
                self.step_chase(
                    target,
                    notice,
                    dist,
                    target_dir,
                    diff_idx,
                    difficulty,
                    feel_range,
                    rot_speed_rad_s,
                    wall_source,
                    forbidden,
                    path_sway_sample,
                    dt,
                );
            }

            MknState::Circle => {
                self.step_circle(
                    target,
                    notice,
                    dist,
                    target_dir,
                    difficulty,
                    feel_range,
                    rot_speed_rad_s,
                    wall_source,
                    forbidden,
                    path_sway_sample,
                    dt,
                );
            }

            MknState::Attack => {
                self.step_attack(
                    notice,
                    dist,
                    target_dir,
                    diff_idx,
                    difficulty,
                    rot_speed_rad_s,
                    wall_source,
                    dt,
                );
            }

            MknState::Damage => {}

            MknState::Event => {
                // `enMKNCtrlMannequin2` (`SLUS_202.28` `0x00153e40`, `en_mkn.c:415-459`):
                // - `0`: `enMKNAnimeSet(0x1b)` (prone face-up frame 355) + `enFlagSetDead` -> `sub_state = 1`.
                // - `1`: dormant & radio-silent until `enEventDriven(2)` (`event_triggered`) ->
                //        `enMKNAnimeSet(0x17)` (get-up `471..=514`), `enFlagSetNoDamage`, `enFlagResetDead`, `sub_state = 2`.
                // - `2`: waits for stand-up clip completion -> `enFlagResetNoDamage`, `Precaution`.
                match self.sub_state {
                    0 | 1 => {
                        self.event_dead_flag = true;
                        self.sub_state = 1;
                        if self.event_triggered {
                            self.event_dead_flag = false;
                            self.stats.no_damage = true;
                            self.anim_finished = false;
                            self.sub_state = 2;
                            // `enMKNCtrlMannequin2` (`SLUS_202.28` `0x00153e40`, `en_mkn.c:440-441`):
                            // `enSoundCall(1.0, (int)(shRandF() * 4.0) + 0x30d9, pos)` (`0x30d9..=0x30dc`).
                            let variant = ((self.attack_roll.clamp(0.0, 0.9999) * 4.0) as u32) & 3;
                            self.pending_wake_sfx = Some(0x30d9 + variant);
                        }
                    }
                    _ => {
                        if self.anim_finished
                            || (self.anim.state() == CreatureAnimStateKind::Recovery
                                && self.anim.is_clip_finished())
                        {
                            self.stats.no_damage = false;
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
                    2 => {
                        self.timer_ticks -= dt * 60.0;
                        if self.timer_ticks <= 0.0 && self.anim.is_clip_finished() {
                            // `enMKNCtrlWaitFall` (`0x00154010` L499-506): stand-up `slot 0x17`.
                            self.stats.health =
                                (self.stats.health + 100.0).min(self.stats.max_health);
                            self.anim_finished = false;
                            self.sub_state = 3;
                        }
                    }
                    _ => {
                        if self.anim_finished || self.anim.is_clip_finished() {
                            self.anim_finished = false;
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
                    2 => {
                        self.timer_ticks -= dt * 60.0;
                        if self.timer_ticks <= 0.0 && self.anim.is_clip_finished() {
                            // `enMKNCtrlWaitFall` (`0x00154010` L499-506): stand-up `slot 0x17`.
                            self.stats.health =
                                (self.stats.health + 100.0).min(self.stats.max_health);
                            self.anim_finished = false;
                            self.sub_state = 3;
                        }
                    }
                    _ => {
                        if self.anim_finished || self.anim.is_clip_finished() {
                            self.anim_finished = false;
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
