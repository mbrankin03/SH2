//! Eddie Dombrowski Boss (`en_edb.c`) `Search` & `Shoot` state handlers:
//! - `enEDBCtrlSearch` (`SLUS_202.28` `0x0014ac80` / retail PC `sh2pc.exe` `0x004b3220`)
//! - `enEDBCtrlShoot` (`SLUS_202.28` `0x0014af50` / retail PC `sh2pc.exe` `FUN_004b34a0` `0x004b34a0`)

use super::away_hidden::EdbTickCtx;
use super::*;

impl EddieController {
    /// `enEDBCtrlSearch` (`SLUS_202.28` `0x0014ac80` / retail PC `sh2pc.exe` `0x004b3220`):
    /// wanders using a damped `shSway1f(-1 deg, 0.02)` probe `1000 mm` ahead at
    /// `yaw + search_sway_ang`, resetting sway angle/velocity when blocked and updating sway
    /// post-`enSetPath` when clear (`0x004b33f6..0x004b3442`).
    ///
    /// Retail PC drift (`0x004b3220..0x004b349d`) vs `SLUS_202.28` (`0x0014ac80`):
    /// - Non-stagger hit counter-shot (`0x004b324b..0x004b3299`): `dist > 750.0 && idx >= 2 &&
    ///   |angle_diff(yaw, player_dir)| > PI/2 -> Shoot`.
    /// - `sub 0` initializes `timer_ticks = 600` (`0x258`, `0x004b32d8`) and resets
    ///   `punch_count = 0` (`0x004b330d`).
    /// - Close-range blind rush (`dist < 1500.0 -> Punch`) is gated by `timer_ticks < 450`
    ///   (`0x1c2`, `0x004b337d`) and also reachable when `see == 1` at `punch_count >= limit`.
    /// - Post-`enSetPath` `!blocked` sway uses `ang * 0.001` (`0x0063cff0`, `0x004b3428`).
    /// - Decrements `timer_ticks` at end of tick (`0x004b347b`): `timer_ticks <= 0 -> Punch`.
    pub(super) fn step_search(
        &mut self,
        c: &EdbTickCtx<'_>,
        check_ray: &impl Fn(Vec3, Vec3) -> f32,
    ) {
        if self.non_stagger_hit_pending {
            self.non_stagger_hit_pending = false;
            // Retail PC `sh2pc.exe` `0x004b324b..0x004b3299`: non-stagger hit from behind
            // (`|angle_diff(yaw, player_dir)| > PI/2` at `0x006a14e4`) on Normal+ (`idx >= 2`
            // at `0x004b3263`) beyond `750.0 mm` (`0x006a8478`) counters with `Shoot`.
            if c.dist > 750.0
                && c.idx >= 2
                && normalize_angle(self.yaw - c.player_dir).abs() > FRAC_PI_2
            {
                self.transition(EdbState::Shoot);
                return;
            }
        }

        if self.sub_state == 0 {
            self.path.init(self.yaw);
            self.timer_ticks = EDB_SEARCH_TIMER_PC_TICKS;
            self.mark_ring = [-1, -1, -1];
            self.mark_idx = 0;
            self.search_sway_vel = 0.0;
            self.search_sway_ang = 0.0;
            self.punch_count = 0;
            self.sub_state = 1;
        }

        // Retail PC `sh2pc.exe` `0x004b3316..0x004b3393`:
        // `see == 1` with `punch_count >= limit` falls through to the `0.001` random `Shoot`
        // and `dist < 1500.0 && timer_ticks < 450` `Punch` checks alongside `see == 0`.
        match c.see {
            1 if self.punch_count < EDB_PUNCH_LIMIT_PC[c.idx] => {
                self.transition(EdbState::Punch);
                return;
            }
            2 => {
                self.transition(EdbState::Shoot);
                return;
            }
            3 => {
                self.transition(EdbState::Punch);
                return;
            }
            _ => {
                if c.search_rand_f32 < 0.001 {
                    self.transition(EdbState::Shoot);
                    return;
                }
                if c.dist < 1500.0 && self.timer_ticks < EDB_SEARCH_CLOSE_PUNCH_GATE_TICKS {
                    self.transition(EdbState::Punch);
                    return;
                }
            }
        }

        let probe_ang = self.yaw + self.search_sway_ang;
        let probe_goal =
            self.position + Vec3::new(probe_ang.sin() * 1000.0, 0.0, probe_ang.cos() * 1000.0);
        let frame_ticks = (c.ticks.round() as i16).max(1);
        let blocked = self.path.set_path(
            PathEnemyType::Eddie,
            self.position,
            probe_goal,
            c.path_sway_sample,
            frame_ticks,
            check_ray,
        );
        if blocked {
            // `enEDBCtrlSearch` (`SLUS_202.28` `0x0014ac80`, `en_edb.c:843-848` / `sh2pc.exe`
            // `0x004b33f6..0x004b3408`): clear `lock_timer` (`work+0x2e` / PC `+0x32`) so
            // Eddie immediately re-probes instead of walking into walls during lockout.
            self.path.lock_timer = 0;
            self.search_sway_vel = 0.0;
            self.search_sway_ang = 0.0;
        } else {
            // Retail PC `sh2pc.exe` `0x004b340a..0x004b3442`:
            // `vel = ((vel + sway) - ang * 0.001) * 0.9; ang += vel;` (runs post-`enSetPath`
            // only when `!blocked`; `0x0063cff0` = `0.001f`, `0x0069f3a8` = `0.9f`).
            let s = c.dt * crate::ai::creatures::PS2_ENEMY_TICK_HZ;
            let next_vel = ((self.search_sway_vel + c.search_sway_sample * s.sqrt())
                - self.search_sway_ang * 0.001 * s)
                * 0.9_f32.powf(s);
            self.search_sway_vel = next_vel;
            self.search_sway_ang += next_vel * s;
        }
        let diff = normalize_angle(self.path.target_angle - self.path.cur_angle);
        let step = diff.clamp(-EDB_TURN_STEP_RAD * c.ticks, EDB_TURN_STEP_RAD * c.ticks);
        self.path.cur_angle = normalize_angle(self.path.cur_angle + step);
        self.yaw = self.path.cur_angle;
        self.position.x += self.yaw.sin() * 1000.0 * c.dt;
        self.position.z += self.yaw.cos() * 1000.0 * c.dt;

        // Retail PC `sh2pc.exe` `0x004b347a..0x004b348e`: `enReduceTimer` -> `timer <= 0 -> Punch`.
        self.timer_ticks -= c.ticks;
        if self.timer_ticks <= 0.0 {
            self.transition(EdbState::Punch);
        }
    }

    /// `enEDBCtrlShoot` (`SLUS_202.28` `0x0014af50` / retail PC `sh2pc.exe` `FUN_004b34a0`):
    /// handles reload (`sub 5`), off-screen turn (`sub 6`), in-place 90-deg turn (`sub 1 -> 7`),
    /// first-aim draw + Phase 2 LOS abort (`sub 2`), firing (`sub 3`), and 300-tick (5.0s) Phase 2
    /// aim-hold cooldown between consecutive shots (`sub 4`).
    pub(super) fn step_shoot(&mut self, c: &EdbTickCtx<'_>) {
        match self.sub_state {
            0 => {
                if self.ammo == 0 {
                    self.cartridge_eject_fx_event = true;
                    self.anim_finished = false;
                    self.sub_state = 5;
                    return;
                }
                // `enEDBCtrlShoot sub 0` (`SLUS 0x0014af50:883-889` / `sh2pc 0x004b34a0:1273-1279`):
                // if off-screen in Room 2, enter `sub 6` (`STAND`, `timer = 150` = `0x96`).
                if !c.in_screen {
                    self.timer_ticks = 150.0;
                    self.sub_state = 6;
                    return;
                }
                let ang_diff = normalize_angle(c.player_dir - self.yaw).abs();
                if self.phase == 1
                    && ang_diff > FRAC_PI_2
                    && self.punch_count < EDB_PUNCH_LIMIT_PC[c.idx]
                {
                    self.transition(EdbState::Search);
                    return;
                }
                // Fall straight into `sub 1` turn/raise selection (`sh2pc FUN_004b34a0:1287-1315`).
                self.sub_state = 1;
                self.step_shoot_sub1(c);
            }
            1 => self.step_shoot_sub1(c),
            2 => {
                // Retail PC `0x004b34a0:1317-1324`: `enEDBGetHoldSpeed` + 1/3x full-HP slowdown
                // strictly gated to `difficulty < DifficultyLevel::Hard` (`idx < 3`).
                self.hold_anim_speed_scale = self.compute_hold_speed_scale(
                    c.idx,
                    c.player_weapon,
                    self.stats.health >= self.stats.max_health,
                );
                self.radius_mm = 250.0;
                let aim_rot = EDB_TURN_STEP_RAD * EDB_AIM_ROT_MULT_PC[c.idx] * c.ticks;
                self.turn_towards(c.player_dir, aim_rot);

                // `sh2pc FUN_004b34a0:1324-1333`: abort aim in Phase 2 if LOS lost (`see != 2`).
                if c.see != 2 && self.phase != 0 {
                    self.radius_mm = 200.0;
                    if self.punch_count < 3 {
                        self.transition(EdbState::Punch);
                    } else {
                        self.transition(EdbState::Search);
                    }
                    return;
                }
                if self.anim_finished {
                    self.anim_finished = false;
                    self.radius_mm = 200.0;
                    self.ammo = self.ammo.saturating_sub(1);
                    self.punch_count = 0;
                    // Unify `active_attack_id` with `gun_fire_fx_event` on the exact firing tick
                    // so `shBattleAttackByEnemyShot` (`SLUS 0x00122eb0` / `sh2pc 0x00544c20`)
                    // samples bone `0x1f` from the un-recoiled `AIM_DRAW` `f=121` pose (`+0.28°`)
                    // rather than `SHOOT_REVOLVER` recoil (`f=122` `+25.22°` / `f=123` `+70.76°`).
                    self.active_attack_id = Some(EDB_ATTACK_ID_SHOOT_PC);
                    self.gun_fire_fx_event = true;
                    self.sub_state = 3;
                }
            }
            3 => {
                self.active_attack_id = Some(EDB_ATTACK_ID_SHOOT_PC);
                if self.anim_finished {
                    self.anim_finished = false;
                    self.add_afford(c.idx);
                    if self.phase == 0 {
                        self.transition(EdbState::Approach);
                    } else if self.afford <= 0
                        || self.ammo == 0
                        || !c.in_screen
                        || c.see < 2
                        || (c.cond & 1) != 0
                    {
                        self.transition(if c.hp_pct < EDB_LOW_HP_HIDE_PCT_PC {
                            EdbState::Hidden
                        } else {
                            EdbState::Search
                        });
                    } else {
                        // `sh2pc FUN_004b34a0:1369-1375`: 300-tick (5.0s) Phase 2 aim-hold cooldown.
                        self.timer_ticks = 300.0;
                        self.sub_state = 4;
                    }
                }
            }
            4 => {
                self.hold_anim_speed_scale =
                    self.compute_hold_speed_scale(c.idx, c.player_weapon, false);
                self.radius_mm = 250.0;
                let aim_rot = EDB_TURN_STEP_RAD * EDB_AIM_ROT_MULT_PC[c.idx] * c.ticks;
                self.turn_towards(c.player_dir, aim_rot);
                self.timer_ticks -= c.ticks;
                if self.anim_finished {
                    if self.timer_ticks <= 0.0 || (c.cond & 2) != 0 || c.see == 3 {
                        self.radius_mm = 200.0;
                        // `enEDBCtrlShoot sub 4` (`SLUS 0x0014af50:981-992` / `sh2pc 0x004b34a0:1394-1410`):
                        // restore `radius_mm = 200.0`; if off-screen, abort shot and rush (`Punch`).
                        if !c.in_screen {
                            self.transition(EdbState::Punch);
                            return;
                        }
                        self.anim_finished = false;
                        self.ammo = self.ammo.saturating_sub(1);
                        self.punch_count = 0;
                        // Unify `active_attack_id` with `gun_fire_fx_event` on the exact firing tick
                        // so bone `0x1f` samples the un-recoiled `AIM_DRAW` `f=121` pose.
                        self.active_attack_id = Some(EDB_ATTACK_ID_SHOOT_PC);
                        self.gun_fire_fx_event = true;
                        self.sub_state = 3;
                    }
                } else if c.see == 0 {
                    self.radius_mm = 200.0;
                    self.transition(if c.hp_pct < EDB_LOW_HP_HIDE_PCT_PC {
                        EdbState::Hidden
                    } else {
                        EdbState::Search
                    });
                } else if c.see == 3 {
                    self.radius_mm = 200.0;
                    self.transition(EdbState::Punch);
                }
            }
            5 => {
                if self.anim_finished {
                    self.anim_finished = false;
                    self.ammo = 6;
                    self.sub_state = 1;
                }
            }
            6 => {
                // `enEDBCtrlShoot sub 6` (`SLUS 0x0014af50:1019-1041` / `sh2pc 0x004b34a0:1443-1465`):
                // off-screen turn (150-tick timeout); once back on-screen, Room 1 -> `sub 1`,
                // Room 2 -> `Search`.
                self.turn_towards(c.player_dir, EDB_TURN_STEP_RAD * c.ticks);
                if c.see == 3 {
                    self.transition(EdbState::Punch);
                } else if c.see == 2 {
                    self.sub_state = 1;
                } else if !c.in_screen {
                    self.timer_ticks -= c.ticks;
                    if self.timer_ticks <= 0.0 {
                        self.sub_state = 1;
                    }
                } else if self.phase == 0 {
                    self.sub_state = 1;
                } else {
                    self.transition(EdbState::Search);
                }
            }
            7 => {
                if self.step_in_place_turn(c.dt) {
                    self.anim_finished = false;
                    self.sub_state = 1;
                }
            }
            _ => self.sub_state = 1,
        }
    }

    fn step_shoot_sub1(&mut self, c: &EdbTickCtx<'_>) {
        let diff = normalize_angle(c.player_dir - self.yaw);
        if diff < -FRAC_PI_2 {
            self.start_in_place_turn(7, false);
        } else if diff > FRAC_PI_2 {
            self.start_in_place_turn(7, true);
        } else {
            self.add_afford(c.idx);
            self.path.init(self.yaw);
            self.anim_finished = false;
            self.hold_anim_speed_scale = self.compute_hold_speed_scale(
                c.idx,
                c.player_weapon,
                self.stats.health >= self.stats.max_health,
            );
            self.sub_state = 2;
        }
    }
}
