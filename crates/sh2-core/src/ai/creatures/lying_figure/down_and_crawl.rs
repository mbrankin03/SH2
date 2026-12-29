use super::*;

impl LyingFigureController {
    /// Downed recovery & 1 Hz early-crawl state machine (`enSCUCtrlDown`, `SLUS_202.28`
    /// `0x00163010`, `en_scu.c:1350-1630`).
    ///
    /// - `sub_state == 1` (default): counts down `down_timer`; at each 1 Hz boundary
    ///   (`enReduceTimer` `0x00143540`, `en_common.c:1761-1763` bit `0x2000`), a living
    ///   face-down Lying Figure rolls `recovery_roll < SCU_CRAWL_PROBABILITY` (`0.8`) to break
    ///   out early into `Crawl` (via a 60-tick `sub_state = 5` transition if writhing in slot
    ///   `0x18`, or immediately otherwise, `en_scu.c:1423-1437`).
    /// - `sub_state == 2`: playing get-up clip `0x16 + lie_dir` with `no_damage` (`en_scu.c:1486-1500`).
    /// - `sub_state == 3`: downed-hit recovery (`en_scu.c:1398-1399, 1501-1539`); after
    ///   `hitback_speed == 0.0` and `90`-tick (`0x5a`) timer expiry, dies on Beginner or if
    ///   overhead-blocked, else restores `50.0` HP and enters get-up (`sub_state = 2`).
    /// - `sub_state == 5`: 60-tick (`0x3c`) writhe-to-crawl transition (`en_scu.c:1600-1608`).
    pub(super) fn step_down(
        &mut self,
        prev_down_timer: f32,
        target: &PerceivableTarget,
        lighting: RoomLighting,
        difficulty: DifficultyLevel,
        wall_source: AiWallSource<'_>,
    ) {
        match self.sub_state {
            0 => {
                // `enSCUCtrlDamage` `case 2` (`0x00162bf0`, `en_scu.c:1241-1255`) + `enSCUCtrlDown`
                // `case 0` (`0x00163010`, `en_scu.c:1362-1375`): finish the collapse fall clip
                // (`0x0e..=0x15`) before entering `sub_state = 1` (1 Hz early-crawl rolls).
                if self.anim.state() != CreatureAnimStateKind::Knockdown
                    || self.anim.is_clip_finished()
                {
                    self.sub_state = 1;
                }
            }
            2 => {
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
            }
            3 => {
                // Case 3 (`en_scu.c:1501-1539`): hit while downed; wait for hitback & `0x5a` (90-tick) timer.
                if self.stats.hitback_speed == 0.0 && self.stats.down_timer <= 0.0 {
                    if difficulty == DifficultyLevel::Beginner || self.overhead_blocked {
                        self.stats.health = 0.0;
                        self.stats.endurance = 0.0;
                        self.state = ScuState::Dying;
                        if self.is_first_tunnel_scu {
                            self.first_tunnel_defeated_event = true;
                        }
                        self.sub_state = 0;
                        self.state_timer = 0.0;
                    } else {
                        // `enAddHP(50.0)` (`0x42480000`, `en_scu.c:1522`) -> get-up clip `0x16 + lie_dir`.
                        self.stats.add_hp(50.0);
                        self.enter_getup_substate();
                    }
                }
            }
            5 => {
                // Case 5 (`en_scu.c:1600-1608`): 60-tick (`0x3c`) transition from writhe `0x18` to `Crawl`.
                if self.stats.down_timer <= 0.0 {
                    self.enter_crawl_state();
                }
            }
            _ => {
                if self.stats.down_timer > 0.0 {
                    // `enReduceTimer` (`0x00143540`, `en_common.c:1761-1763`) bit `0x2000`:
                    // fires when `floor(new_timer) < floor(old_timer)` (each 60-tick 1 Hz boundary).
                    let crossed_1hz = prev_down_timer > 0.0
                        && self.stats.down_timer.floor() < prev_down_timer.floor();
                    if crossed_1hz
                        && self.stats.health > 0.0
                        && !self.lie_face_up
                        && self.recovery_roll < SCU_CRAWL_PROBABILITY
                    {
                        if self.anim.current_clip() == LyingFigureAnimClips::WRITHING {
                            // `en_scu.c:1427-1431`: reset to static prone `0x1a` for `0x3c` ticks, then crawl.
                            self.anim.restart_transition_to(
                                CreatureAnimStateKind::Knockdown,
                                LyingFigureAnimClips::DEAD,
                                0.0,
                                None,
                                None,
                            );
                            self.stats.down_timer = SCU_WRITHE_TO_CRAWL_TICKS / 60.0;
                            self.sub_state = 5;
                            self.state_timer = 0.0;
                        } else {
                            // `en_scu.c:1433-1435`: immediate transition to `Crawl`.
                            self.enter_crawl_state();
                        }
                    }
                } else {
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
                        self.enter_crawl_state();
                    } else {
                        self.enter_getup_substate();
                    }
                }
            }
        }
    }

    /// High-speed prone crawl state (`enSCUCtrlCrawl`, `SLUS_202.28` `0x00161c20`,
    /// `en_scu.c:913-1004`) with `enSetPath` (`0x00144ae0`) obstacle avoidance (`en_scu.c:978-993`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn step_crawl(
        &mut self,
        target: &PerceivableTarget,
        target_dir: f32,
        diff_idx: usize,
        difficulty: DifficultyLevel,
        rot_speed_rad_s: f32,
        wall_source: AiWallSource<'_>,
        forbidden: Option<&RoomForbiddenAreas>,
        path_sway_sample: f32,
        dt: f32,
    ) {
        let steer_dir = if wall_source_has_geometry(wall_source)
            || forbidden.is_some_and(|f| !f.rects.is_empty())
        {
            // `enSCUCtrlCrawl` (`0x00161c20:978-993`): steer via `enSetPath` using the
            // `250.0` mm prone cylinder (`enSetNewSize(250.0, 200.0, 100.0, 200.0)`).
            let ticks = (dt * 60.0).round().max(1.0) as i16;
            self.path_state.cur_angle = self.yaw;
            self.path_state.set_path(
                PathEnemyType::LyingFigure,
                self.position,
                target.position,
                path_sway_sample,
                ticks,
                |a, b| {
                    check_path_ray_for_enemy(
                        PathEnemyType::LyingFigure,
                        a,
                        b,
                        250.0,
                        wall_source,
                        forbidden,
                    )
                },
            );
            self.path_state.target_angle
        } else {
            target_dir
        };

        let crawl_speed =
            1500.0 * SCU_CRAWL_SPEED_SCALE[diff_idx] * (self.stats.hp_rate / 400.0 + 0.75);
        self.turn_towards(steer_dir, rot_speed_rad_s * dt);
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

    fn enter_crawl_state(&mut self) {
        self.is_crawling = true;
        self.state = ScuState::Crawl;
        self.sub_state = 0;
        self.state_timer = 0.0;
        self.path_state.init(self.yaw);
    }

    fn enter_getup_substate(&mut self) {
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
