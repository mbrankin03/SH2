//! Per-tick Maria companion FSM execution, `.cld` wall sliding, and floor Y probing
//! (`MariaUpdateStatusInitial` `0x00226cd0`, `MariaSetHeight` `0x00226760`, `MariaSetHitColumn` `0x00226910`).

use crate::ai::sensory::normalize_angle;
use crate::collision::{CollisionConfig, CollisionWorld};
use glam::Vec3;

use super::{
    MariaCompanionController, MariaMainState, MariaState, MariaSubState, MARIA_COL_RADIUS_MM,
    MARIA_FATIGUE_TRIGGER_TICKS, MARIA_IDLE_THRESHOLD_SECS, MARIA_INVULN_SECS,
    MARIA_RELAX_CYCLE_SECS, MARIA_RUN_SPEED_PARAM, MARIA_WALK_SPEED_PARAM,
};

impl MariaCompanionController {
    /// Smooth yaw convergence (`MariaBodyAngleCloseToTarget` `0x00223cb0`: `dt * 15.0 * (diff / 3.0915928)`).
    fn turn_towards_maria(&mut self, target_yaw: f32, dt: f32) {
        let diff = normalize_angle(self.yaw - target_yaw);
        let step = dt * 15.0 * (diff / 3.091_592_8);
        if (diff >= 0.0 && diff - step <= 0.0) || (diff < 0.0 && diff - step >= 0.0) {
            self.yaw = target_yaw;
        } else {
            self.yaw = normalize_angle(self.yaw - step);
        }
    }

    /// Decelerates `speed_param` to `0.0` (`MariaSpeedDownToStand` `0x00223e30`).
    fn speed_down_to_stand(&mut self, dt: f32) {
        let rate = if self.sub_state == MariaSubState::Run {
            10.0
        } else {
            8.0
        };
        self.speed_param = (self.speed_param - dt * rate).max(0.0);
    }

    /// Maps `(main_state, sub_state)` to [`MariaState`] for skeletal animation sync.
    fn sync_high_level_state(&mut self) {
        if self.death_anim_finished {
            self.state = MariaState::Dead;
            return;
        }
        self.state = match self.sub_state {
            MariaSubState::Damage => MariaState::Downed,
            MariaSubState::Afraid => MariaState::Panic,
            MariaSubState::Run => MariaState::Run,
            MariaSubState::Walk => MariaState::Walk,
            MariaSubState::Stand
            | MariaSubState::Relax
            | MariaSubState::RelaxOff
            | MariaSubState::Tired
            | MariaSubState::OneStep => MariaState::Stand,
        };
    }

    /// Update Maria's 7-main / 9-sub FSM without `.cld` collision (`MariaUpdateStatusInitial` `0x00226cd0`).
    pub fn update(
        &mut self,
        player_pos: Vec3,
        player_yaw: f32,
        hostile_enemy_positions: &[Vec3],
        dt: f32,
    ) {
        self.update_with_collision(player_pos, player_yaw, hostile_enemy_positions, None, dt);
    }

    /// Update Maria's 7-main / 9-sub FSM with optional `.cld` [`CollisionWorld`] wall sliding
    /// (`MariaSetHitColumn` `0x00226910`) and floor height probing (`MariaSetHeight` `0x00226760`).
    pub fn update_with_collision(
        &mut self,
        player_pos: Vec3,
        player_yaw: f32,
        hostile_enemy_positions: &[Vec3],
        collision: Option<&CollisionWorld>,
        dt: f32,
    ) {
        self.bumped_this_tick = false;
        if !self.is_present || self.death_anim_finished || self.state == MariaState::Dead {
            return;
        }
        self.prev_position = self.position;
        self.prev_yaw = self.yaw;

        let dt_ticks = (dt * 60.0).round().max(1.0) as i32;
        if self.invuln_timer > 0.0 {
            self.invuln_timer = (self.invuln_timer - dt).max(0.0);
        }
        // Passive health regeneration (`MariaCheckDamage` `0x002270d0:2051`: `hp += _dtf`)
        self.health = (self.health + dt).min(self.max_health);

        let dx = player_pos.x - self.position.x;
        let dz = player_pos.z - self.position.z;
        self.distance_to_james = (dx * dx + dz * dz).sqrt();

        // Line-of-sight check (`MariaCheckJamesLook` `0x00225920` & `JamesCheckMariaLook`
        // `0x00225990`, `Chacter/m3_maria_sub.c:1295-1307`: `clCheckHitEyes` at `y - 100.0` mm).
        if let Some(world) = collision {
            let maria_eye = Vec3::new(self.position.x, self.position.y - 100.0, self.position.z);
            let james_eye = Vec3::new(player_pos.x, player_pos.y - 100.0, player_pos.z);
            self.has_los_to_james = world
                .check_hit_eyes_only_wall(maria_eye, james_eye)
                .is_none()
                && world
                    .check_hit_eyes_only_wall(james_eye, maria_eye)
                    .is_none();
        }

        let mut nearest_enemy_dist_sq = f32::MAX;
        for &ep in hostile_enemy_positions {
            let edx = ep.x - self.position.x;
            let edz = ep.z - self.position.z;
            let d2 = edx * edx + edz * edz;
            if d2 < nearest_enemy_dist_sq {
                nearest_enemy_dist_sq = d2;
            }
        }
        let enemy_nearby = nearest_enemy_dist_sq.sqrt() < self.panic_distance;

        // Phase 1: Select Main State (`MariaUpdateStatusExecPhase1` `SLUS_202.28` `0x00226e40:1901-1933`
        // / `sh2pc.exe` `FUN_0052bc80` `0x0052bc80`).
        // Priority order:
        // 1. `Damaged` hold (`DAT_011b6e35` / `DAT_011b6e3d`)
        // 2. `CloseTo` (`dist > 1000.0 || !has_los`; retail PC `FUN_0052bc80` `0x0052bca3..0x0052bcba`
        //    also uses `>` `1000.0` via `test ah, 0x41; jp`, plus `NaN` entering `CloseTo`, gates on
        //    `DAT_01fb0f50 >> 8 >= 3` vs `SLUS` `>= 2`, and checks `DAT_01fb0d7e` stand override
        //    and `DAT_01fb0d7c` main state `7`)
        // 3. `Recover` (`399 < fatigue`; retail PC `FUN_0052bc80` also checks `hp_pct < 50.0`)
        // 4. `Alert` (`enemy_nearby && idle_timer >= 6.0`)
        // 5. `Discover` (`_DAT_011b6e04` — unmodeled; `mar_main_discover` `0x00224d60` is a no-op)
        // 6. `Boredom` (`idle_timer >= 6.0`)
        // 7. `Stand`
        if self.main_state == MariaMainState::Damaged {
            // `mar_sub_damage` (`SLUS_202.28` `0x00225690:1125-1135` / `sh2pc.exe` `0x0052cc66`):
            // stay in `Damaged` until the damage animation finishes. If `DAT_011b6e36` /
            // `DAT_01fb0f4c` (`fatal_damage_latched`) is set, mark `DAT_003c8410 = 2`
            // (`death_anim_finished = true`) without arming `invuln_timer`; otherwise return to
            // `Stand` where `mar_muteki_set` (`0x002249c0:600` / `0x0052a60c`) arms `2.0s` invuln.
            if self.anim.is_clip_finished() {
                if self.fatal_damage_latched {
                    self.death_anim_finished = true;
                    self.state = MariaState::Dead;
                    return;
                }
                self.main_state = MariaMainState::Stand;
                self.sub_state = MariaSubState::Stand;
                self.invuln_timer = MARIA_INVULN_SECS;
            }
        } else if self.distance_to_james > self.walk_distance || !self.has_los_to_james {
            self.main_state = MariaMainState::CloseTo;
        } else if self.fatigue_ticks >= MARIA_FATIGUE_TRIGGER_TICKS {
            self.main_state = MariaMainState::Recover;
        } else if enemy_nearby && self.idle_timer >= MARIA_IDLE_THRESHOLD_SECS {
            self.main_state = MariaMainState::Alert;
        } else if self.idle_timer >= MARIA_IDLE_THRESHOLD_SECS {
            self.main_state = MariaMainState::Boredom;
        } else {
            self.main_state = MariaMainState::Stand;
        }

        // `mar_sub_relax` (`SLUS_202.28` `0x00224f70`, `m3_maria_sub.c:867-870` / `sh2pc.exe`
        // `0x0052aa86-0x0052aa9e`): reset `relax_phase` when leaving `Boredom`.
        if self.main_state != MariaMainState::Boredom {
            self.relax_phase = 0;
            self.relax_timer = 0.0;
        }

        // Phase 2: Resolve Sub State (`mar_main_*` `0x00224b40..0x00224e90`)
        match self.main_state {
            MariaMainState::Stand => {
                if self.sub_state == MariaSubState::Relax {
                    self.sub_state = MariaSubState::RelaxOff;
                } else {
                    self.sub_state = MariaSubState::Stand;
                }
            }
            MariaMainState::CloseTo => {
                if self.sub_state == MariaSubState::Relax {
                    self.sub_state = MariaSubState::RelaxOff;
                } else if self.distance_to_james >= self.run_distance {
                    self.sub_state = MariaSubState::Run;
                } else if self.distance_to_james >= self.walk_distance || !self.has_los_to_james {
                    self.sub_state = MariaSubState::Walk;
                } else {
                    self.sub_state = MariaSubState::Stand;
                }
            }
            MariaMainState::Alert => self.sub_state = MariaSubState::Afraid,
            MariaMainState::Discover => self.sub_state = MariaSubState::Stand,
            MariaMainState::Recover => self.sub_state = MariaSubState::Tired,
            MariaMainState::Boredom => self.sub_state = MariaSubState::Relax,
            MariaMainState::Damaged => self.sub_state = MariaSubState::Damage,
        }

        // Sub-state execution (`mar_sub_*` `0x00224ef0..0x00225690`).
        // `SLUS_202.28` `mar_sub_walk` (`0x002253b0`, `m3_maria_sub.c:987-996`) & `mar_sub_run`
        // (`0x00225540`, `m3_maria_sub.c:1023-1032`): when `DAT_011b6e3c != 0` (`has_los_to_james`),
        // steer directly toward James and prune stale trail breadcrumbs; only follow recorded
        // waypoints when line-of-sight is obstructed (`SH2-260`).
        let target_goal = if self.has_los_to_james {
            self.trail.clear();
            player_pos
        } else {
            self.record_breadcrumb(player_pos, player_yaw);
            if let Some(&first) = self.trail.front() {
                let tdx = first.position.x - self.position.x;
                let tdz = first.position.z - self.position.z;
                if tdx * tdx + tdz * tdz < 300.0 * 300.0 {
                    self.trail.pop_front();
                }
                first.position
            } else {
                player_pos
            }
        };

        let mut desired_pos = self.position;
        match self.sub_state {
            MariaSubState::Stand | MariaSubState::RelaxOff | MariaSubState::OneStep => {
                self.idle_timer += dt;
                self.move_timer = 0.0;
                self.relax_timer = 0.0;
                self.fatigue_ticks = (self.fatigue_ticks - dt_ticks).max(0);
                self.speed_down_to_stand(dt);
                self.turn_towards_maria(dx.atan2(dz), dt);
            }
            MariaSubState::Relax => {
                self.idle_timer += dt;
                self.relax_timer += dt;
                self.fatigue_ticks = (self.fatigue_ticks - dt_ticks).max(0);
                self.speed_down_to_stand(dt);
                if self.relax_phase == 1 && self.relax_timer >= MARIA_RELAX_CYCLE_SECS {
                    self.relax_phase = 2;
                    self.relax_timer = 0.0;
                } else if self.relax_phase == 0 {
                    self.relax_phase = 1;
                }
            }
            MariaSubState::Afraid => {
                // `mar_sub_afraid` (`SLUS_202.28` `0x002251a0:899-912` / `sh2pc.exe` `FUN_0052ab20`
                // `0x0052ab20`) + `mar_timer_set(2)` (`0x00224a00:621-626`). Retail PC `FUN_0052ab20`
                // (`sh2pc_00520000.c:5811-5813`) also zeroes `_DAT_01fb0f20` when `DAT_01fb7dac == 0x46`.
                self.idle_timer += dt;
                self.move_timer = 0.0;
                self.relax_timer = 0.0;
                self.fatigue_ticks = (self.fatigue_ticks - dt_ticks).max(0);
                self.speed_down_to_stand(dt);
                self.turn_towards_maria(dx.atan2(dz), dt);
                // When the non-looping `COWER_PANIC` clip finishes (`_DAT_011b6bf4 & 1`),
                // reset `idle_timer` (`_DAT_011b6e10 = 0.0`) so Phase 1 returns to `Stand`.
                if self.state == MariaState::Panic && self.anim.is_clip_finished() {
                    self.idle_timer = 0.0;
                }
            }
            MariaSubState::Tired => {
                self.idle_timer += dt;
                self.fatigue_ticks = (self.fatigue_ticks - dt_ticks).max(0);
                self.speed_down_to_stand(dt);
                if self.fatigue_ticks < self.max_fatigue_ticks / 2 {
                    self.main_state = MariaMainState::Stand;
                    self.sub_state = MariaSubState::Stand;
                }
            }
            MariaSubState::Walk => {
                self.idle_timer = 0.0;
                self.move_timer += dt;
                if self.speed_param > MARIA_WALK_SPEED_PARAM {
                    self.speed_param = (self.speed_param - dt * 4.0).max(MARIA_WALK_SPEED_PARAM);
                } else {
                    self.speed_param = (self.speed_param + dt * 2.0).min(MARIA_WALK_SPEED_PARAM);
                }
                let gdx = target_goal.x - self.position.x;
                let gdz = target_goal.z - self.position.z;
                let gdist = (gdx * gdx + gdz * gdz).sqrt();
                if gdist > 1.0 {
                    self.turn_towards_maria(gdx.atan2(gdz), dt);
                    // `SLUS_202.28` `Chacter/m3_maria_sub.c:2286, 2297, 2303-2305`:
                    // `delta_mm = speed_param * dt * 500.0` (`SH2_WORLD_UNIT_SCALE`).
                    let step = (self.speed_param * crate::locomotion::SH2_WORLD_UNIT_SCALE) * dt;
                    if step >= gdist {
                        desired_pos = target_goal;
                    } else {
                        desired_pos.x += (gdx / gdist) * step;
                        desired_pos.z += (gdz / gdist) * step;
                    }
                }
            }
            MariaSubState::Run => {
                self.idle_timer = 0.0;
                self.move_timer += dt;
                self.fatigue_ticks = (self.fatigue_ticks + dt_ticks).min(self.max_fatigue_ticks);
                self.speed_param = (self.speed_param + dt * 3.0).min(MARIA_RUN_SPEED_PARAM);
                let gdx = target_goal.x - self.position.x;
                let gdz = target_goal.z - self.position.z;
                let gdist = (gdx * gdx + gdz * gdz).sqrt();
                if gdist > 1.0 {
                    self.turn_towards_maria(gdx.atan2(gdz), dt);
                    // `SLUS_202.28` `Chacter/m3_maria_sub.c:2286, 2297, 2303-2305`:
                    // `delta_mm = speed_param * dt * 500.0` (`SH2_WORLD_UNIT_SCALE`).
                    let step = (self.speed_param * crate::locomotion::SH2_WORLD_UNIT_SCALE) * dt;
                    if step >= gdist {
                        desired_pos = target_goal;
                    } else {
                        desired_pos.x += (gdx / gdist) * step;
                        desired_pos.z += (gdz / gdist) * step;
                    }
                }
            }
            MariaSubState::Damage => {
                self.speed_down_to_stand(dt);
            }
        }

        // Apply `.cld` wall sliding (`MariaSetHitColumn` `0x00226910`) & floor Y probing (`MariaSetHeight` `0x00226760`).
        if let Some(world) = collision {
            let col_cfg = CollisionConfig {
                radius: MARIA_COL_RADIUS_MM,
                ..CollisionConfig::default()
            };
            // Note: original `MariaSetHeight` (`m3_maria_sub.c:1765` / `sh2pc_00520000.c:6150`)
            // compared `maria.pos.y + 100.0` against James's floor global (`_DAT_003c7f04` /
            // `DAT_01fb7c98`) rather than Maria's `_DAT_011b6b54`; here we use Maria's `floor_y`.
            desired_pos = world.resolve_character_movement_with_timer(
                self.position,
                desired_pos,
                &col_cfg,
                &mut self.post_flag_timer,
            );
            // `MariaSetHeight` (`SLUS_202.28` `0x00226760`) -> `clCheckHitEyesOnlyFloor`:
            // probe floor using the same `max_step_up` (`250.0`) & `PLAYER_HEIGHT_RAY_DOWN_NORMAL`
            // (`1000.0`) bounds as `SimulationCore::step_fixed` (`simulation/mod.rs:236-237`).
            if let Some(floor_hit) = world.sample_floor_surface(
                desired_pos.x,
                desired_pos.z,
                desired_pos.y,
                col_cfg.max_step_up,
                crate::collision::PLAYER_HEIGHT_RAY_DOWN_NORMAL,
            ) {
                desired_pos.y = floor_hit.height_y;
            }
        }
        self.position = desired_pos;

        self.sync_high_level_state();
        self.anim.sync_maria(self.state);
        self.anim.update(dt, self.yaw);
    }
}
