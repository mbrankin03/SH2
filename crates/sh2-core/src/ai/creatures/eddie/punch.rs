//! Eddie Dombrowski Boss (`en_edb.c`) `Punch` state handler (`enEDBCtrlPunch` `SLUS_202.28`
//! `0x0014b6a0` / `sh2pc.exe` `0x004b3af0`, `en_edb.c:1061-1279`).

use super::away_hidden::EdbTickCtx;
use super::*;

impl EddieController {
    /// `enEDBCtrlPunch` (`SLUS_202.28` `0x0014b6a0` / retail PC `sh2pc.exe` `0x004b3af0`):
    /// melee rush with Great Knife caution, unconditional `enReduceTimer` in both phases
    /// (`phase 0 -> Away`, `phase 1 -> Shoot`), circling breakout
    /// (`|angle_diff(yaw, player_dir)| > PI/2 && timer_ticks < 180 -> Shoot`, replacing `SLUS`'s
    /// removed `< 30°` facing-angle abort), non-stagger firearm counter-shot (`dist > 750.0` on
    /// all sub-states except `3 | 4`), reload-if-empty (`sub 4`), and Room 2 post-punch ±50°
    /// evasion turn + run (`sub 5/6/7`).
    pub(super) fn step_punch(
        &mut self,
        c: &EdbTickCtx<'_>,
        check_ray: &impl Fn(Vec3, Vec3) -> f32,
    ) {
        if self.non_stagger_hit_pending {
            self.non_stagger_hit_pending = false;
            // Retail PC `sh2pc.exe` `0x004b3b3c..0x004b3b8c`: non-stagger firearm counter-shot
            // (`enCheckPlayerWeapon() != 0` at `0x004a66c0`, `dist > 750.0` at `0x006a8478`)
            // applies on all `Punch` sub-states except `3` (punching) and `4` (reloading).
            // (`SLUS_202.28` `0x0014b6a0:1085` only checked `sub 6` and `weapon != 0`.)
            if !matches!(self.sub_state, 3 | 4)
                && c.dist > 750.0
                && Self::is_player_firearm(c.player_weapon)
            {
                self.transition(EdbState::Shoot);
                return;
            }
        }

        match self.sub_state {
            0 => {
                if self.punch_count >= EDB_PUNCH_LIMIT_PC[c.idx] {
                    self.transition(EdbState::Shoot);
                } else if c.see == 3 {
                    self.anim_finished = false;
                    self.sub_state = 3;
                } else {
                    self.path.init(self.yaw);
                    self.timer_ticks = EDB_PUNCH_TIMER_PC_TICKS;
                    self.sub_state = if c.player_weapon == WeaponGrip::GreatKnife {
                        2
                    } else {
                        1
                    };
                }
            }
            1 | 2 => {
                if c.see == 3 {
                    self.anim_finished = false;
                    self.sub_state = 3;
                } else {
                    let frame_ticks = (c.ticks.round() as i16).max(1);
                    self.path.set_path(
                        PathEnemyType::Eddie,
                        self.position,
                        c.target.position,
                        c.path_sway_sample,
                        frame_ticks,
                        check_ray,
                    );
                    let diff = normalize_angle(self.path.target_angle - self.path.cur_angle);
                    let step =
                        diff.clamp(-EDB_TURN_STEP_RAD * c.ticks, EDB_TURN_STEP_RAD * c.ticks);
                    self.path.cur_angle = normalize_angle(self.path.cur_angle + step);
                    self.yaw = self.path.cur_angle;
                    let spd = if self.sub_state == 1 {
                        c.run_spd
                    } else {
                        c.walk_spd
                    };
                    self.position.x += self.yaw.sin() * spd * c.dt;
                    self.position.z += self.yaw.cos() * spd * c.dt;
                }

                // Retail PC `sh2pc.exe` `0x004b3d80..0x004b3e05`:
                // 1. Removed `SLUS_202.28` `0x0014b6a0:1158-1170` `< 30°` facing-angle abort.
                // 2. Unconditionally decrements `timer_ticks` (`enReduceTimer` `0x004a7070`) in
                //    BOTH phases: `phase 0` timeout -> `Away`, `phase 1` timeout -> `Shoot`.
                // 3. While `timer_ticks > 0`, if `|angle_diff(yaw, player_dir)| > PI/2`
                //    (`0x006a14e4`) and `timer_ticks < 180` (`0xb4` at `0x004b3de6`), break out
                //    of circling into `Shoot`.
                self.timer_ticks -= c.ticks;
                if self.timer_ticks <= 0.0 {
                    if self.phase == 0 {
                        self.transition(EdbState::Away);
                    } else {
                        self.transition(EdbState::Shoot);
                    }
                } else if normalize_angle(self.yaw - c.player_dir).abs() > FRAC_PI_2
                    && self.timer_ticks < EDB_PUNCH_CIRCLING_BREAKOUT_TICKS
                {
                    self.transition(EdbState::Shoot);
                }
            }
            3 => {
                self.turn_towards(c.player_dir, EDB_TURN_STEP_RAD * c.ticks);
                self.active_attack_id = Some(EDB_ATTACK_ID_PUNCH_PC);
                if self.anim_finished {
                    self.anim_finished = false;
                    self.punch_count = self.punch_count.saturating_add(1);
                    self.add_afford(c.idx);
                    if self.ammo == 0 {
                        self.cartridge_eject_fx_event = true;
                        self.sub_state = 4;
                    } else if self.phase == 0 {
                        self.transition(EdbState::Away);
                    } else if self.afford <= 0 {
                        self.transition(EdbState::Escape);
                    } else {
                        self.sub_state = 5;
                    }
                }
            }
            4 => {
                if self.anim_finished {
                    self.anim_finished = false;
                    self.ammo = 6;
                    if self.phase == 0 {
                        self.transition(EdbState::Away);
                    } else if self.afford <= 0 {
                        self.transition(EdbState::Escape);
                    } else if c.see > 1 {
                        self.transition(EdbState::Shoot);
                    } else {
                        self.sub_state = 5;
                    }
                }
            }
            5 => {
                // `enEDBCtrlPunch sub 5` (`0x0014b6a0:1203-1237`): probe `1000 mm` at `yaw ± 50°`.
                let left_ang = self.yaw + EDB_PIVOT_TURN_THRESHOLD_RAD;
                let right_ang = self.yaw - EDB_PIVOT_TURN_THRESHOLD_RAD;
                let p_left = self.position
                    + Vec3::new(left_ang.sin() * 1000.0, 0.0, left_ang.cos() * 1000.0);
                let p_right = self.position
                    + Vec3::new(right_ang.sin() * 1000.0, 0.0, right_ang.cos() * 1000.0);
                let d_left = check_ray(self.position, p_left);
                let d_right = check_ray(self.position, p_right);
                let turn_left = if d_left >= 0.0 || d_right >= 0.0 {
                    d_left < 0.0 || !(d_right < 0.0 || d_left < d_right)
                } else {
                    normalize_angle(c.player_dir - self.yaw) < 0.0
                };
                self.start_in_place_turn(6, turn_left);
            }
            6 => {
                if self.step_in_place_turn(c.dt) {
                    self.path.init(self.yaw);
                    self.timer_ticks = 300.0;
                    self.sub_state = 7;
                    self.anim_finished = false;
                }
            }
            _ => {
                // `enEDBCtrlPunch sub 7` (`0x0014b6a0:1248-1275`, `sh2pc 0x004b4118..0x004b41f4`).
                let fwd_goal = self.position
                    + Vec3::new(self.yaw.sin() * 1000.0, 0.0, self.yaw.cos() * 1000.0);
                let frame_ticks = (c.ticks.round() as i16).max(1);
                self.path.set_path(
                    PathEnemyType::Eddie,
                    self.position,
                    fwd_goal,
                    c.path_sway_sample,
                    frame_ticks,
                    check_ray,
                );
                let diff = normalize_angle(self.path.target_angle - self.path.cur_angle);
                let step = diff.clamp(-EDB_TURN_STEP_RAD * c.ticks, EDB_TURN_STEP_RAD * c.ticks);
                self.path.cur_angle = normalize_angle(self.path.cur_angle + step);
                self.yaw = self.path.cur_angle;
                self.position.x += self.yaw.sin() * c.run_spd * c.dt;
                self.position.z += self.yaw.cos() * c.run_spd * c.dt;

                if c.hp_pct < EDB_LOW_HP_HIDE_PCT_PC {
                    if c.dist > 1500.0 {
                        self.transition(EdbState::Hidden);
                    } else {
                        self.timer_ticks -= c.ticks;
                        if self.timer_ticks <= 0.0 {
                            self.transition(EdbState::Escape);
                        }
                    }
                } else {
                    self.transition(EdbState::Shoot);
                }
            }
        }
    }
}
