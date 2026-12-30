//! Eddie Dombrowski Boss (`en_edb.c`) `Away` & `Hidden` tactical state handlers:
//! - `enEDBCtrlAway` (`SLUS_202.28` `0x00149970` / `sh2pc.exe` `0x004b14f0`)
//! - `enEDBCtrlHidden` (`SLUS_202.28` `0x00149e30` / `sh2pc.exe` `0x004b2700`)
//! - `enEDBGetNearMeat` (`SLUS_202.28` `0x0014c880` / `sh2pc.exe` `0x004b1ad0`)

use super::*;

/// Duration of `TURN_LEFT`/`TURN_RIGHT` (`EnEDBAnime[4..=5]`, 20 frames @ 30 fps = `20/30 s`).
const EDB_TURN_CLIP_SECS: f32 = 20.0 / 30.0;

/// Per-tick spatial & player context shared by Eddie's tactical sub-handlers.
pub(super) struct EdbTickCtx<'a> {
    pub target: &'a PerceivableTarget,
    pub idx: usize,
    pub dist: f32,
    pub player_dir: f32,
    pub see: u8,
    pub cond: u8,
    pub walk_spd: f32,
    pub run_spd: f32,
    pub hp_pct: f32,
    pub ticks: f32,
    pub dt: f32,
    pub path_sway_sample: f32,
    pub search_sway_sample: f32,
    pub search_rand_f32: f32,
    pub player_weapon: WeaponGrip,
    pub has_walls: bool,
    /// `enCheckIntoScreen` (`sh2pc FUN_004b0ed0` Room 1 bypass + `FUN_004a6cb0` two-point frustum).
    pub in_screen: bool,
}

impl EddieController {
    /// Steps in-place 90°/180° turn yaw rotation (`enEDBAnimeExec` `SLUS_202.28` `0x0014d1d0`,
    /// `en_edb.c:1973-1982`: `slot 4` `+240°/s`, `slot 5` `-240°/s` after `0x41a0` = frame `7`).
    /// Returns `true` when the turn clip has completed.
    pub(super) fn step_in_place_turn(&mut self, dt: f32) -> bool {
        let eff_dt = dt * self.speed_scale;
        self.turn_elapsed_secs += eff_dt;
        if self.turn_elapsed_secs >= EDB_TURN_ROTATE_START_SECS {
            let sign = if self.turn_dir_left { 1.0 } else { -1.0 };
            self.yaw = normalize_angle(self.yaw + sign * EDB_IN_PLACE_TURN_RATE_RAD_S * eff_dt);
        }
        self.anim_finished || self.turn_elapsed_secs >= EDB_TURN_CLIP_SECS
    }

    /// Starts an in-place turn (`slot 4` `TURN_LEFT` if `turn_left`, else `slot 5` `TURN_RIGHT`).
    pub(super) fn start_in_place_turn(&mut self, next_sub_state: u8, turn_left: bool) {
        self.turn_dir_left = turn_left;
        self.turn_elapsed_secs = 0.0;
        self.anim_finished = false;
        self.sub_state = next_sub_state;
    }

    /// Selects the nearest unmarked hanging meat carcass (`0..11`) offering cover `500 mm` behind
    /// the slab at `>= 2000 mm` from James (`enEDBGetNearMeat` `SLUS_202.28` `0x0014c880` /
    /// `sh2pc.exe` `0x004b1ad0`, `en_edb.c:1572-1627`).
    pub fn get_near_meat(
        &mut self,
        player_pos: Vec3,
        check_ray: &impl Fn(Vec3, Vec3) -> f32,
    ) -> Option<usize> {
        let mut best_dist = f32::MAX;
        let mut best_idx: Option<usize> = None;
        let mut best_pos = Vec3::ZERO;

        for (i, &meat) in NIK_MEAT_POSITIONS_MM.iter().enumerate() {
            let mark_id = (i as i8) + 6;
            if self.check_mark(mark_id) {
                continue;
            }
            // Offset `500.0 mm` (`0x43fa0000`) along vector from James through the meat slab.
            let dir_from_player = (meat.x - player_pos.x).atan2(meat.z - player_pos.z);
            let cover_pos = Vec3::new(
                meat.x + dir_from_player.sin() * EDB_MEAT_COVER_OFFSET_MM,
                self.position.y,
                meat.z + dir_from_player.cos() * EDB_MEAT_COVER_OFFSET_MM,
            );
            let path_res = check_ray(self.position, cover_pos);
            if path_res < 0.0
                && xz_dist(cover_pos, player_pos) >= EDB_MEAT_MIN_PLAYER_DIST_MM
                && -path_res < best_dist
            {
                best_dist = -path_res;
                best_idx = Some(i);
                best_pos = cover_pos;
            }
        }

        if let Some(i) = best_idx {
            self.target_meat_idx = Some(i);
            self.target_meat_pos = best_pos;
            self.set_mark((i as i8) + 6);
        }
        best_idx
    }

    /// `enEDBCtrlAway` (`SLUS_202.28` `0x00149970` / `sh2pc.exe` `0x004b14f0`, `en_edb.c:314-437`):
    /// backs away from James using `enSetPath`, executes 90° lateral clearance probes + escape
    /// turns whenever a wall lies within `< 500 mm`, and pivots back into combat on exit.
    pub(super) fn step_away(&mut self, c: &EdbTickCtx<'_>, check_ray: &impl Fn(Vec3, Vec3) -> f32) {
        if self.non_stagger_hit_pending {
            self.non_stagger_hit_pending = false;
            // `enEDBCtrlAway` (`SLUS 0x00149970:334`, `sh2pc 0x004b151b..0x004b155d`):
            // non-stagger hit counters with `Shoot` if `dist > 750 && Hard+` or facing > 90° away.
            let facing_away = normalize_angle(self.yaw - c.player_dir).abs() > FRAC_PI_2;
            if (c.dist > 750.0 && c.idx > 2) || facing_away {
                self.transition(EdbState::Shoot);
                return;
            }
        }

        match self.sub_state {
            2 => {
                // `enEDBCtrlAway sub 2` (`SLUS_202.28` `0x00149970:342-356` / `sh2pc.exe`
                // `0x004b1587..0x004b160f`): wait for 90° escape turn clip (neither binary calls
                // `enReduceTimer` during `sub 2`), then call `enCheckPath(pos, sin_cos(yaw, 500))`.
                // Note: Team Silent passes the un-translated `500 mm` vector (near world origin),
                // so in Room 1 (`ps189` at ~`100k, -100k`) the ray hits the room wall (`>= 0.0`)
                // and exits to `EdbState::Approach` after a single blocked 90° corner turn.
                if self.step_in_place_turn(c.dt) {
                    let fwd_probe = Vec3::new(
                        self.yaw.sin() * EDB_AWAY_FWD_PROBE_MM,
                        self.position.y,
                        self.yaw.cos() * EDB_AWAY_FWD_PROBE_MM,
                    );
                    if check_ray(self.position, fwd_probe) < 0.0 {
                        self.path.init(self.yaw);
                        self.sub_state = 1;
                        self.anim_finished = false;
                    } else {
                        self.transition(EdbState::Approach);
                    }
                }
            }
            _ => {
                if self.sub_state == 0 {
                    // `enEDBCtrlAway` `0x00149970:360-363`: `enInitPath(yaw)`, timer `0x78` = `120` ticks.
                    self.path.init(self.yaw);
                    self.timer_ticks = 120.0;
                    self.sub_state = 1;
                }
                let away_goal = Vec3::new(
                    self.position.x - c.player_dir.sin() * 1000.0,
                    self.position.y,
                    self.position.z - c.player_dir.cos() * 1000.0,
                );
                self.timer_ticks -= c.ticks;
                let frame_ticks = (c.ticks.round() as i16).max(1);
                let blocked = self.path.set_path(
                    PathEnemyType::Eddie,
                    self.position,
                    away_goal,
                    c.path_sway_sample,
                    frame_ticks,
                    check_ray,
                );

                // `enEDBCtrlAway` `0x00149970:369-396` / `sh2pc 0x004b16bc..0x004b175c`:
                if (blocked || !c.has_walls) && self.timer_ticks <= 0.0 {
                    if c.dist > 600.0 {
                        if Self::is_player_firearm(c.player_weapon) || c.dist > 1500.0 {
                            if normalize_angle(self.yaw - c.player_dir).abs() < 1.396_263_4 {
                                self.transition(EdbState::Shoot);
                                return;
                            } else if self.stats.endurance <= self.stats.max_endurance * 0.5 {
                                self.transition(EdbState::Punch);
                                return;
                            } else {
                                // Forces the `< 500 mm` 90° escape turn immediately below.
                                self.path.last_hit_dist = 0.0;
                            }
                        } else {
                            self.transition(EdbState::Approach);
                            return;
                        }
                    } else if c.player_weapon != WeaponGrip::GreatKnife {
                        self.transition(EdbState::Punch);
                        return;
                    }
                }

                // `enEDBCtrlAway` `0x00149970:397-423` / retail PC `sh2pc.exe` `0x004b175c..0x004b18bb`:
                // Wall within `< 500 mm` -> probe `400 mm` at `yaw - PI/2` (right) & `yaw + PI/2` (left).
                // Retail PC drift (`0x004b1770..0x004b1786`): adds `endurance > max_endurance * 0.5`
                // gate (`0x62fe1c` = `0.5`); `SLUS_202.28` lacked this endurance guard.
                if self.path.last_hit_dist < EDB_AWAY_WALL_THRESHOLD_MM
                    && self.stats.endurance > self.stats.max_endurance * 0.5
                {
                    let right_angle = self.yaw - FRAC_PI_2;
                    let side_vec = Vec3::new(
                        right_angle.sin() * EDB_AWAY_SIDE_PROBE_MM,
                        0.0,
                        right_angle.cos() * EDB_AWAY_SIDE_PROBE_MM,
                    );
                    let d_right = check_ray(self.position, self.position + side_vec);
                    let d_left = check_ray(self.position, self.position - side_vec);
                    // `slot 4` (`TURN_LEFT`, `turn_left = true`) vs `slot 5` (`TURN_RIGHT`, `turn_left = false`).
                    let turn_left = if d_right < 0.0 {
                        d_left < d_right
                    } else {
                        d_left < 0.0 || d_right < d_left
                    };
                    self.start_in_place_turn(2, turn_left);
                } else {
                    let diff = normalize_angle(self.path.target_angle - self.path.cur_angle);
                    let step =
                        diff.clamp(-EDB_TURN_STEP_RAD * c.ticks, EDB_TURN_STEP_RAD * c.ticks);
                    self.path.cur_angle = normalize_angle(self.path.cur_angle + step);
                    self.yaw = self.path.cur_angle;
                    self.position.x += self.yaw.sin() * c.walk_spd * c.dt;
                    self.position.z += self.yaw.cos() * c.walk_spd * c.dt;
                }
            }
        }
    }

    /// `enEDBCtrlHidden` (`SLUS_202.28` `0x00149e30` / `sh2pc.exe` `0x004b2700`, `en_edb.c:441-591`):
    /// runs behind an unmarked Room 2 hanging meat slab (`enEDBGetNearMeat`), reloads if empty,
    /// and peeks/repositions if James flanks (`< 120°`) or aims with clear LOS.
    pub(super) fn step_hidden(
        &mut self,
        c: &EdbTickCtx<'_>,
        check_ray: &impl Fn(Vec3, Vec3) -> f32,
    ) {
        if self.sub_state == 0 {
            if self.get_near_meat(c.target.position, check_ray).is_none() {
                self.transition(EdbState::Escape);
                return;
            }
            // `enEDBCtrlHidden` `0x00149e30:462`: timer `0x3c` = `60` ticks.
            self.path.init(self.yaw);
            self.timer_ticks = 60.0;
            self.sub_state = 1;
        }

        match self.sub_state {
            1 => {
                if c.dist < 1000.0 {
                    self.transition(EdbState::Punch);
                    return;
                }
                if xz_dist(self.position, self.target_meat_pos) < 150.0 {
                    self.sub_state = 3;
                    return;
                }
                let frame_ticks = (c.ticks.round() as i16).max(1);
                self.path.set_path(
                    PathEnemyType::Eddie,
                    self.position,
                    self.target_meat_pos,
                    c.path_sway_sample,
                    frame_ticks,
                    check_ray,
                );
                self.timer_ticks -= c.ticks;
                if self.timer_ticks <= 0.0 {
                    let ang_diff = normalize_angle(self.path.target_angle - self.yaw);
                    if ang_diff > EDB_PIVOT_TURN_THRESHOLD_RAD {
                        self.start_in_place_turn(2, true);
                        return;
                    }
                    if ang_diff < -EDB_PIVOT_TURN_THRESHOLD_RAD {
                        self.start_in_place_turn(2, false);
                        return;
                    }
                }
                let diff = normalize_angle(self.path.target_angle - self.path.cur_angle);
                let step = diff.clamp(-EDB_TURN_STEP_RAD * c.ticks, EDB_TURN_STEP_RAD * c.ticks);
                self.path.cur_angle = normalize_angle(self.path.cur_angle + step);
                self.yaw = self.path.cur_angle;
                self.position.x += self.yaw.sin() * c.run_spd * c.dt;
                self.position.z += self.yaw.cos() * c.run_spd * c.dt;
            }
            2 => {
                if self.step_in_place_turn(c.dt) {
                    self.path.init(self.yaw);
                    self.timer_ticks = 60.0;
                    self.sub_state = 1;
                    self.anim_finished = false;
                }
            }
            3 => {
                self.add_afford(c.idx);
                if self.ammo == 0 {
                    self.cartridge_eject_fx_event = true;
                    self.anim_finished = false;
                    self.sub_state = 4;
                } else {
                    self.timer_ticks = 600.0;
                    self.sub_state = 5;
                }
            }
            4 => {
                if self.anim_finished {
                    self.anim_finished = false;
                    self.ammo = 6;
                    self.timer_ticks = 600.0;
                    self.sub_state = 5;
                }
            }
            _ => {
                // Retail PC `sh2pc.exe` `0x004b297e..0x004b29b4`: on Hard+ if James aims Rifle
                // directly at Eddie (`angle_diff(player_dir, player_yaw) > 2.6179938` = 150°), rush.
                if c.idx > 2
                    && c.player_weapon == WeaponGrip::HuntingRifle
                    && normalize_angle(c.player_dir - c.target.yaw).abs() > 2.617_993_8
                {
                    self.transition(EdbState::Punch);
                    return;
                }
                self.timer_ticks -= c.ticks;
                if self.timer_ticks <= 0.0 {
                    if self.get_near_meat(c.target.position, check_ray).is_none() {
                        self.transition(EdbState::Search);
                    } else {
                        self.path.init(self.yaw);
                        self.timer_ticks = 60.0;
                        self.sub_state = 1;
                    }
                    return;
                }
                match c.see {
                    3 => self.transition(EdbState::Punch),
                    2 => self.transition(EdbState::Shoot),
                    1 => self.turn_towards(c.player_dir, EDB_TURN_STEP_RAD * c.ticks),
                    _ => {
                        if c.dist < 1500.0 {
                            if self.get_near_meat(c.target.position, check_ray).is_none() {
                                self.transition(EdbState::Escape);
                            } else {
                                self.path.init(self.yaw);
                                self.timer_ticks = 60.0;
                                self.sub_state = 1;
                            }
                        } else if (c.cond & 3) == 3
                            && check_ray(self.position, c.target.position) < 0.0
                        {
                            self.sub_state = 0;
                        } else if let Some(mi) = self.target_meat_idx {
                            let meat = NIK_MEAT_POSITIONS_MM[mi];
                            let ang_eddie =
                                (self.position.x - meat.x).atan2(self.position.z - meat.z);
                            let ang_player =
                                (c.target.position.x - meat.x).atan2(c.target.position.z - meat.z);
                            if normalize_angle(ang_eddie - ang_player).abs()
                                < EDB_MEAT_FLANK_ANGLE_RAD
                            {
                                self.sub_state = 0;
                            }
                        }
                    }
                }
            }
        }
    }
}
