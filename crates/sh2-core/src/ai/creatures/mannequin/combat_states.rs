use super::*;

impl MannequinController {
    /// Alert/hesitation state (`enMKNCtrlPrecaution`, `SLUS_202.28` `0x00155040`, `en_mkn.c:862-908`).
    ///
    /// Turns toward the player at `enMKNGetRotSpeed` (`0x00157500`) and waits for
    /// `enMKNSetMoveCount` (`0x001575c0` / `sh2pc.exe` `FUN_004c1890`) + `enSetAnimeCount`
    /// (`0x00146b40` / `sh2pc.exe` `FUN_004a80e0`) cycles of `EnMKNAnime[2]` (`mkn_anim[1]` @
    /// `0x0038ae7c`: 24 frames @ 30 fps = `0.80s` per cycle, `[2.40s, 2.00s, 2.00s, 2.00s]`)
    /// to complete (`*(i32*)(work + 0x14) == -1`, `en_mkn.c:877`) before evaluating
    /// `enMKNCanSeePlayer` -> `Attack` / `Chase` / `Wander` / reset (`en_mkn.c:878-896`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn step_precaution(
        &mut self,
        notice: SensoryNotice,
        dist: f32,
        target_dir: f32,
        difficulty: DifficultyLevel,
        feel_range: f32,
        rot_speed_rad_s: f32,
        dt: f32,
    ) {
        if self.sub_state == 0 {
            self.sub_state = 1;
        }
        self.turn_towards(target_dir, rot_speed_rad_s * dt);
        if self.state_timer >= mkn_hesitation_duration_secs(difficulty) {
            if notice == SensoryNotice::InAttackRange {
                self.state = MknState::Attack;
                self.sub_state = 0;
                self.state_timer = 0.0;
            } else if notice == SensoryNotice::VisualContact && dist > 350.0 {
                self.state = MknState::Chase;
                self.sub_state = 0;
                self.state_timer = 0.0;
                self.path_state.init(self.yaw);
            } else if dist > feel_range {
                self.state = MknState::Wander;
                self.sub_state = 0;
                self.state_timer = 0.0;
            } else {
                // `enMKNAnimeReset(param_1, 2)` (`en_mkn.c:890`): hold another `enMKNSetMoveCount` cycle.
                self.state_timer = 0.0;
            }
        }
    }

    /// Pursuit state (`enMKNCtrlChase`, `SLUS_202.28` `0x001551a0`, `en_mkn.c:915-971`).
    ///
    /// Both `Chase -> Attack` (`en_mkn.c:944`) and `Chase -> Precaution` (`dist < 350.0`,
    /// `en_mkn.c:951`) require `*(char *)(work + 0xb) != 0` (`walk_loop_completed == true`,
    /// at least one full 31-frame `EnMKNAnime[1]` walk cycle).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn step_chase(
        &mut self,
        target: &PerceivableTarget,
        notice: SensoryNotice,
        dist: f32,
        target_dir: f32,
        diff_idx: usize,
        difficulty: DifficultyLevel,
        feel_range: f32,
        rot_speed_rad_s: f32,
        wall_source: AiWallSource<'_>,
        forbidden: Option<&RoomForbiddenAreas>,
        path_sway_sample: f32,
        dt: f32,
    ) {
        if self.sub_state == 0 {
            self.walk_loop_completed = false;
            self.sub_state = 1;
        }
        let walk_scale = mkn_walk_speed_scale(difficulty, self.stats.hp_rate);
        let walk_cycle_secs = MKN_WALK_CYCLE_FRAMES / (30.0 * walk_scale.max(0.01));
        if self.state_timer >= walk_cycle_secs {
            self.walk_loop_completed = true;
        }

        let steer_dir = if wall_source_has_geometry(wall_source)
            || forbidden.is_some_and(|f| !f.rects.is_empty())
        {
            let ticks = (dt * 60.0).round().max(1.0) as i16;
            self.path_state.cur_angle = self.yaw;
            self.path_state.set_path(
                PathEnemyType::Mannequin,
                self.position,
                target.position,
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
            self.path_state.target_angle
        } else {
            target_dir
        };
        self.turn_towards(steer_dir, rot_speed_rad_s * dt);

        let angle_diff = (normalize_angle(target_dir - self.yaw)).abs();
        if self.walk_loop_completed
            && (notice == SensoryNotice::InAttackRange
                || (wall_source.is_empty()
                    && dist <= self.sensory.attack_ranges[diff_idx]
                    && angle_diff <= self.sensory.attack_half_angles[diff_idx]))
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
        let walk_speed = 576.0 * walk_scale * speed_rate;
        self.position.x += self.yaw.sin() * walk_speed * dt;
        self.position.z += self.yaw.cos() * walk_speed * dt;

        // `enMKNCtrlChase` (`0x001551a0:948-963`):
        // If lost sight & `dist > feel_range`: `Circle` (`Around`) on Normal/Hard, else `Wander`.
        if notice == SensoryNotice::None && dist > feel_range {
            self.state = if matches!(difficulty, DifficultyLevel::Normal | DifficultyLevel::Hard) {
                MknState::Circle
            } else {
                MknState::Wander
            };
            self.sub_state = 0;
            self.state_timer = 0.0;
        } else if self.walk_loop_completed && dist < 350.0 {
            self.state = MknState::Precaution;
            self.sub_state = 0;
            self.state_timer = 0.0;
        }
    }

    /// Flanking state (`enMKNCtrlAround`, `SLUS_202.28` `0x001553d0`, `en_mkn.c:976-1044`).
    ///
    /// Flanks to a point 1000 mm away at `±120°` (`2.0943952` rad) from player's facing.
    /// `Circle -> Attack` (`en_mkn.c:1022`) also requires `walk_loop_completed == true`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn step_circle(
        &mut self,
        target: &PerceivableTarget,
        notice: SensoryNotice,
        dist: f32,
        target_dir: f32,
        difficulty: DifficultyLevel,
        feel_range: f32,
        rot_speed_rad_s: f32,
        wall_source: AiWallSource<'_>,
        forbidden: Option<&RoomForbiddenAreas>,
        path_sway_sample: f32,
        dt: f32,
    ) {
        if self.sub_state == 0 {
            self.walk_loop_completed = false;
            self.sub_state = 1;
        }
        let walk_scale = mkn_walk_speed_scale(difficulty, self.stats.hp_rate);
        let walk_cycle_secs = MKN_WALK_CYCLE_FRAMES / (30.0 * walk_scale.max(0.01));
        if self.state_timer >= walk_cycle_secs {
            self.walk_loop_completed = true;
        }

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
        let (steer_dir, path_near_blocked) = if wall_source_has_geometry(wall_source)
            || forbidden.is_some_and(|f| !f.rects.is_empty())
        {
            // `enMKNCtrlAround` (`SLUS_202.28` `0x001553d0`, `en_mkn.c:1012-1016`):
            // steer via `enSetPath` with standing `150.0` mm radius; return to `Chase` if `|last_hit_dist| < 500.0`.
            let ticks = (dt * 60.0).round().max(1.0) as i16;
            self.path_state.cur_angle = self.yaw;
            self.path_state.set_path(
                PathEnemyType::Mannequin,
                self.position,
                flank_goal,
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
            (
                self.path_state.target_angle,
                self.path_state.last_hit_dist.abs() < 500.0,
            )
        } else {
            (fdx.atan2(fdz), fdist < 500.0)
        };
        self.turn_towards(steer_dir, rot_speed_rad_s * dt);

        let walk_speed = 576.0 * walk_scale;
        self.position.x += self.yaw.sin() * walk_speed * dt;
        self.position.z += self.yaw.cos() * walk_speed * dt;

        if self.walk_loop_completed && notice == SensoryNotice::InAttackRange {
            self.state = MknState::Attack;
            self.sub_state = 0;
            self.state_timer = 0.0;
        } else if path_near_blocked || dist < feel_range {
            self.state = MknState::Chase;
            self.sub_state = 0;
            self.state_timer = 0.0;
        } else if dist > 3500.0 {
            self.state = MknState::Wander;
            self.sub_state = 0;
            self.state_timer = 0.0;
        }
    }

    /// Melee attack & hesitation state (`enMKNCtrlAttack`, `SLUS_202.28` `0x00155620`,
    /// `en_mkn.c:1049-1129`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn step_attack(
        &mut self,
        notice: SensoryNotice,
        dist: f32,
        target_dir: f32,
        diff_idx: usize,
        difficulty: DifficultyLevel,
        rot_speed_rad_s: f32,
        wall_source: AiWallSource<'_>,
        dt: f32,
    ) {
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
                    CreatureAnimStateKind::AttackPrimary | CreatureAnimStateKind::AttackSecondary
                );
                if is_attack_clip && self.anim.is_clip_finished() {
                    self.is_kick_next = !self.is_kick_next;
                    if self.repeat_attack_roll < MKN_REPEAT_ATTACK_PROBABILITY[diff_idx] && in_range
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
                // `enMKNCtrlAttack` (`SLUS_202.28` `0x00155620`, `en_mkn.c:1116` -> `enMKNAnimeSet(work, 2)`
                // -> `enMKNSetMoveCount` `0x001575c0`): wait for hesitation cycles to complete.
                if self.state_timer >= mkn_hesitation_duration_secs(difficulty) {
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
}
