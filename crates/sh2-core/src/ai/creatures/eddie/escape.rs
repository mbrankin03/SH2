//! Eddie Dombrowski Boss (`en_edb.c`) `Escape` tactical state handler:
//! - `enEDBCtrlEscape` (`SLUS_202.28` `0x0014a4a0`, `Enemy/en_edb.c:555-762`)
//! - Retail PC `sh2pc.exe` `0x004b2b90..0x004b3204` (adds `enFlagSetCritical` `0x004a6890` /
//!   `enFlagResetCritical` `0x004a68a0` in `sub 0`/`sub 1` and `enSetSize(250.0, 850.0, 750.0, 750.0)`
//!   at `0x004b3088` in `sub 5 -> sub 6`, restoring `200.0` at `0x004b310b` / `0x004b31cd` / `0x004b2bbd`).

use super::away_hidden::EdbTickCtx;
use super::*;

impl EddieController {
    /// `enEDBCtrlEscape` (`SLUS_202.28` `0x0014a4a0`, `Enemy/en_edb.c:555-762` / retail PC
    /// `sh2pc.exe` `0x004b2b90..0x004b3204`):
    /// - `sub 0`: player-relative `±90°` turn-away (`TURN_RIGHT` slot 5 for `0 <= diff < PI/2`,
    ///   `TURN_LEFT` slot 4 for `-PI/2 < diff < 0`, else immediate `RUN` in `sub 2`) + PC critical flag.
    /// - `sub 1`: waits for turn clip completion, clears critical flag (`0x004b2cf3`), initializes
    ///   pathing + clears stall counter + sets `timer = 60` -> `sub 2`.
    /// - `sub 2`: runs to any unmarked Room 2 corner (`< 150 mm`), marking it + adding afford;
    ///   if `ammo == 0` -> reload (`sub 3`), else -> **`sub 4`**.
    /// - `sub 3`: waits for reload clip completion, refills 6 rounds, advances `3 -> 4`.
    /// - `sub 4`: Beginner/Easy (`mode < 2`) exits to `Hidden`; Normal+ (`mode >= 2`) starts
    ///   face-player pivot (`diff > 0 -> TURN_LEFT`, `diff <= 0 -> TURN_RIGHT`), resets
    ///   `escape_turn_count = 0` -> `sub 5`.
    /// - `sub 5`: waits for turn clip; if `(cond & 7) == 3` (James aiming firearm facing Eddie),
    ///   aborts back to `sub 0`; else increments `escape_turn_count` and force-restarts turn clip
    ///   (`enEDBAnimeReset` `slot 4 | 5`) up to 3 turns while `|diff| > 50°` (`0.87266463` rad);
    ///   otherwise enters `sub 6` (`AIM_DRAW`, `radius_mm = 250.0`, `timer = (mode + 3) * 60`).
    /// - `sub 6`: aims at James with `hold_anim_speed_scale` & `radius_mm = 250.0`, gating
    ///   `-> Shoot` on `anim_finished` (`0x004b3151`) AND `(see >= 2 || (cond & 3) == 3)`.
    pub(super) fn step_escape(
        &mut self,
        c: &EdbTickCtx<'_>,
        check_ray: &impl Fn(Vec3, Vec3) -> f32,
    ) {
        match self.sub_state {
            0 => {
                // `SLUS 0x0014a4a0` (`en_edb.c:586-604`) / `sh2pc 0x004b2bf0..0x004b2cd2`:
                let diff = normalize_angle(c.player_dir - self.yaw);
                if (0.0..FRAC_PI_2).contains(&diff) {
                    // `0.0 <= diff < PI/2`: `TURN_RIGHT` (`slot 5`, turns away from James).
                    self.start_in_place_turn(1, false);
                    self.is_critical_flag = true;
                } else if diff > -FRAC_PI_2 && diff < 0.0 {
                    // `-PI/2 < diff < 0.0`: `TURN_LEFT` (`slot 4`, turns away from James).
                    self.start_in_place_turn(1, true);
                    self.is_critical_flag = true;
                } else {
                    // `|diff| >= PI/2`: already facing away -> `RUN` (`slot 3`) in `sub 2`.
                    self.path.init(self.yaw);
                    self.escape_stall_count = 0;
                    self.timer_ticks = 60.0;
                    self.anim_finished = false;
                    self.sub_state = 2;
                }
            }
            1 => {
                // `SLUS en_edb.c:606-614` / `sh2pc 0x004b2cd3..0x004b2d39`:
                if self.step_in_place_turn(c.dt) {
                    self.is_critical_flag = false;
                    self.path.init(self.yaw);
                    self.escape_stall_count = 0;
                    self.timer_ticks = 60.0;
                    self.anim_finished = false;
                    self.sub_state = 2;
                }
            }
            2 => {
                // `SLUS en_edb.c:615-666` / `sh2pc 0x004b2d3a..0x004b2efc`:
                let arrived = EDB_ROOM2_CORNERS
                    .iter()
                    .enumerate()
                    .find(|(i, c_pos)| {
                        !self.check_mark(*i as i8) && xz_dist(self.position, **c_pos) < 150.0
                    })
                    .map(|(i, _)| i);
                if let Some(corner_idx) = arrived {
                    self.target_corner_idx = corner_idx;
                    self.set_mark(corner_idx as i8);
                    self.add_afford(c.idx);
                    if self.ammo == 0 {
                        self.cartridge_eject_fx_event = true;
                        self.anim_finished = false;
                        self.sub_state = 3;
                    } else {
                        self.sub_state = 4;
                    }
                    return;
                }
                let fwd_goal = self.position
                    + Vec3::new(self.yaw.sin() * 1000.0, 0.0, self.yaw.cos() * 1000.0);
                let frame_ticks = (c.ticks.round() as i16).max(1);
                let blocked = self.path.set_path(
                    PathEnemyType::Eddie,
                    self.position,
                    fwd_goal,
                    c.path_sway_sample,
                    frame_ticks,
                    check_ray,
                );
                if blocked {
                    // `en_edb.c:626-638` / `sh2pc 0x004b2de0..0x004b2e52`:
                    self.timer_ticks += 1.0;
                    if self.timer_ticks > 10.0
                        && self.path.last_hit_dist < EDB_AWAY_WALL_THRESHOLD_MM
                    {
                        self.start_in_place_turn(1, self.yaw.abs() >= FRAC_PI_2);
                        return;
                    }
                    self.path.lock_timer = 0;
                } else {
                    self.escape_stall_count = 0;
                }
                // `en_edb.c:643-652` / `sh2pc 0x004b2e5b..0x004b2e9a`:
                if c.dist < 1000.0 {
                    self.timer_ticks -= c.ticks;
                    if self.timer_ticks <= 0.0 {
                        self.transition(EdbState::Punch);
                        return;
                    }
                } else {
                    self.timer_ticks = 60.0;
                }
                let diff = normalize_angle(self.path.target_angle - self.path.cur_angle);
                let step = diff.clamp(-EDB_TURN_STEP_RAD * c.ticks, EDB_TURN_STEP_RAD * c.ticks);
                self.path.cur_angle = normalize_angle(self.path.cur_angle + step);
                self.yaw = self.path.cur_angle;
                self.position.x += self.yaw.sin() * c.run_spd * c.dt;
                self.position.z += self.yaw.cos() * c.run_spd * c.dt;
                if c.see > 1 {
                    self.transition(EdbState::Punch);
                }
            }
            3 => {
                // `SLUS en_edb.c:668-672` / `sh2pc 0x004b2efd..0x004b2f30`:
                if self.anim_finished {
                    self.anim_finished = false;
                    self.ammo = 6;
                    self.sub_state = 4;
                }
            }
            4 => {
                // `SLUS en_edb.c:674-693` / `sh2pc 0x004b2f31..0x004b2fbb`:
                if c.idx < 2 {
                    self.transition(EdbState::Hidden);
                } else {
                    let diff = normalize_angle(c.player_dir - self.yaw);
                    let turn_left = diff > 0.0;
                    self.escape_turn_count = 0;
                    self.start_in_place_turn(5, turn_left);
                }
            }
            5 => {
                // `SLUS en_edb.c:695-728` / `sh2pc 0x004b2fbc..0x004b30de`:
                if self.step_in_place_turn(c.dt) {
                    if (c.cond & 7) == 3 {
                        self.sub_state = 0;
                        self.anim_finished = false;
                        self.turn_elapsed_secs = 0.0;
                        return;
                    }
                    self.escape_turn_count = self.escape_turn_count.saturating_add(1);
                    if self.escape_turn_count < 3 {
                        let diff = normalize_angle(c.player_dir - self.yaw);
                        if diff > EDB_PIVOT_TURN_THRESHOLD_RAD {
                            self.turn_restart_seq = self.turn_restart_seq.wrapping_add(1);
                            self.start_in_place_turn(5, true);
                            return;
                        }
                        if diff < -EDB_PIVOT_TURN_THRESHOLD_RAD {
                            self.turn_restart_seq = self.turn_restart_seq.wrapping_add(1);
                            self.start_in_place_turn(5, false);
                            return;
                        }
                    }
                    // Enter `sub 6` (`AIM_DRAW` slot 6, `enSetSize(250, 850, 750, 750)` at
                    // `sh2pc 0x004b3088`, `timer = (mode + 3) * 60` at `0x004b30b7..0x004b30bf`).
                    self.radius_mm = 250.0;
                    self.path.init(self.yaw);
                    self.timer_ticks = ((c.idx as f32) + 3.0) * 60.0;
                    self.hold_anim_speed_scale =
                        self.compute_hold_speed_scale(c.idx, c.player_weapon, false);
                    self.anim_finished = false;
                    self.sub_state = 6;
                }
            }
            _ => {
                // `sub 6`: `SLUS en_edb.c:730-760` / `sh2pc 0x004b30df..0x004b3201`:
                self.hold_anim_speed_scale =
                    self.compute_hold_speed_scale(c.idx, c.player_weapon, false);
                self.radius_mm = 250.0;
                if c.see == 3 {
                    self.radius_mm = 200.0;
                    self.transition(EdbState::Punch);
                } else {
                    self.timer_ticks -= c.ticks;
                    if self.timer_ticks <= 0.0 || c.dist < 1500.0 {
                        self.radius_mm = 200.0;
                        self.afford = EDB_DEF_AFFORD[c.idx];
                        self.transition(if c.see < 1 {
                            EdbState::Search
                        } else {
                            EdbState::Punch
                        });
                    } else if self.anim_finished && (c.see > 1 || (c.cond & 3) == 3) {
                        self.transition(EdbState::Shoot);
                    } else {
                        let aim_rot = EDB_TURN_STEP_RAD * EDB_AIM_ROT_MULT_PC[c.idx] * c.ticks;
                        self.turn_towards(c.player_dir, aim_rot);
                    }
                }
            }
        }
    }
}
