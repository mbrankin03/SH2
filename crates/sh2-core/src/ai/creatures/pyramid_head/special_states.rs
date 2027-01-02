//! Pyramid Head (`chr/red`) stairwell, grab, confuse, leave, and scripted-walk handlers
//! (`SLUS_202.28` `Enemy/en_red.c`).
//!
//! Extracted from `fsm.rs` to keep both files well under the 600 LOC ceiling (`AGENTS.md` §2).

use super::*;

/// Minimum walk animation fixed-point progress (`*(i32*)(work + 0x14) > 47999`, i.e. 20 walk frames
/// at `0x960 = 2400`/frame) before Pyramid Head may initiate another attack in `enREDCanSeePlayer`
/// (`SLUS_202.28` `0x0015f530:1126` / `sh2pc.exe` `0x004bf340`) and `enREDCtrlStair`
/// (`SLUS_202.28` `0x0015e0a0:582`, retail PC `sh2pc.exe` `cmpl $0xbb80, 0x14(%esi)`).
pub(super) const RED_WALK_ATTACK_GATE_PROGRESS: f32 = 47_999.0;

/// Full 30-frame `WALK` loop fixed-point progress (`30 * 0x960 = 72000`, `enAnimeExec` `0x001463e0`).
const RED_WALK_LOOP_PROGRESS: f32 = 30.0 * 2400.0;

/// Base `WALK` fixed-point progress rate at `walk_q12 = 4096` (`144000.0 * (1280.0 / 4096.0) = 45000.0`/s,
/// `enAnimeExec` `SLUS_202.28` `0x001463e0` + `red_anim` `aid 5302` speed `1280` `0x0038c5f0`).
const RED_WALK_PROGRESS_RATE_BASE: f32 = 144_000.0 * (1280.0 / 4096.0);

impl PyramidHeadController {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn step_stairs(
        &mut self,
        target: &PerceivableTarget,
        dist: f32,
        target_dir: f32,
        walk_q12: f32,
        walk_mm_s: f32,
        rot_step: f32,
        player_no_damage: bool,
        dt: f32,
    ) {
        // `enREDCtrlStair` (`SLUS 0x0015e0a0` / `sh2pc 0x004c0010..0x004c037c`):
        // traverses `ap_boss_point[0..3]` and gates stair swings on `47999 < walk_anim_progress`
        // (`cmpl $0xbb80, 0x14(%esi)` at `sh2pc 0x004c0262`) + `!enCheckNoDamageHuman`.
        if target.position.z < -99_400.0 && self.sub_state < 5 {
            self.state = RedState::Chase;
            self.sub_state = 0;
            self.walk_anim_progress = 0.0;
            self.state_timer = 0.0;
            return;
        }
        self.anim_speed_q12 = walk_q12;
        self.advance_walk_progress(walk_q12, dt);
        if self.sub_state < 4
            && !player_no_damage
            && dist < 1500.0
            && normalize_angle(target_dir - self.yaw).abs() < 0.122_173_05
            && self.walk_anim_progress > RED_WALK_ATTACK_GATE_PROGRESS
        {
            // `enREDCtrlStair` (`SLUS 0x0015e0a0:583-590`): swing (`50`) if `attack_count < 3`, else cleave (`51`).
            self.active_attack_id = Some(if self.attack_count >= 3 {
                RED_ATTACK_ID_CLEAVE_PC
            } else {
                RED_ATTACK_ID_SWING_PC
            });
            self.attack_count = self.attack_count.saturating_add(1);
            self.walk_anim_progress = 0.0;
            self.anim_finished = false;
            self.state = RedState::Attack;
            self.sub_state = 0;
            self.state_timer = 0.0;
            return;
        }
        let wp = match self.sub_state {
            0 | 1 => {
                self.sub_state = 1;
                RED_AP_STAIR_POINTS[1]
            }
            2 => RED_AP_STAIR_POINTS[2],
            3 => target.position,
            5 => RED_AP_STAIR_POINTS[1],
            _ => RED_AP_STAIR_POINTS[0],
        };
        let wdx = wp.x - self.position.x;
        let wdz = wp.z - self.position.z;
        let wdist = (wdx * wdx + wdz * wdz).sqrt();
        self.turn_towards(wdx.atan2(wdz), rot_step);
        self.position.x += self.yaw.sin() * walk_mm_s * dt;
        self.position.z += self.yaw.cos() * walk_mm_s * dt;
        if wdist < 50.0 {
            if self.sub_state == 1 {
                self.sub_state = 2;
            } else if self.sub_state == 2 {
                self.sub_state = 3;
            } else if self.sub_state == 5 {
                self.sub_state = 6;
            } else if self.sub_state >= 6 {
                self.state = RedState::Chase;
                self.sub_state = 0;
                self.walk_anim_progress = 0.0;
            }
        }
    }

    pub(super) fn step_grab(&mut self, target: &PerceivableTarget, target_dir: f32, ticks: f32) {
        // `enREDCtrlSeize` (`SLUS 0x0015e7d0` / `sh2pc 0x004c0530`):
        // `sub 1` reach (`0x35`), `sub 2` lift (`CHOKE_LIFT`), `sub 3` choke (`0x36`), `sub 4` release.
        self.active_attack_id = None;
        match self.sub_state {
            0 => {
                self.anim_finished = false;
                self.sub_state = 1;
            }
            1 => {
                self.active_attack_id = Some(RED_ATTACK_ID_SEIZE_PC);
                // Tracks player at 10°/tick (`0.17453292` rad/tick, `0x0015e7d0`).
                self.turn_towards(target_dir, 0.174_532_92 * ticks);
                if self.anim_finished {
                    self.anim_finished = false;
                    self.sub_state = if self.is_hugging_player { 2 } else { 4 };
                }
            }
            2 => {
                self.active_attack_id = Some(RED_ATTACK_ID_CHOKE_PC);
                if !self.is_hugging_player || !target.is_alive {
                    self.anim_finished = false;
                    self.sub_state = 4;
                } else if self.anim_finished {
                    self.anim_finished = false;
                    self.sub_state = 3;
                }
            }
            3 => {
                self.active_attack_id = Some(RED_ATTACK_ID_CHOKE_PC);
                if !self.is_hugging_player || !target.is_alive {
                    self.anim_finished = false;
                    self.sub_state = 4;
                }
            }
            _ => {
                if self.anim_finished {
                    self.anim_finished = false;
                    self.state = RedState::Chase;
                    self.sub_state = 0;
                    self.walk_anim_progress = 0.0;
                    self.state_timer = 0.0;
                }
            }
        }
    }

    pub(super) fn step_confuse(&mut self, difficulty: DifficultyLevel, rot_step: f32, dt: f32) {
        // `enREDCtrlConfuse` (`SLUS 0x0015eb40`): friendly-fire within `|dY| < 250` & `dist_xz < 900`,
        // else stunned for `600 - 90 * mode` ticks -> `Wander`.
        match self.sub_state {
            0 => {
                if let Some(other) = self.confuse_friendly_target {
                    let odx = other.x - self.position.x;
                    let odz = other.z - self.position.z;
                    let odist = (odx * odx + odz * odz).sqrt();
                    if (other.y - self.position.y).abs() < 250.0 && odist < 900.0 {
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
                    self.state = RedState::Wander;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            }
            4 | 5 => {
                self.active_attack_id = Some(RED_ATTACK_ID_SWING_PC);
                if let Some(other) = self.confuse_friendly_target {
                    let odx = other.x - self.position.x;
                    let odz = other.z - self.position.z;
                    self.turn_towards(odx.atan2(odz), rot_step);
                }
                if self.anim_finished {
                    self.anim_finished = false;
                    self.sub_state += 1;
                    if self.sub_state >= 6 {
                        self.confuse_friendly_target = None;
                        self.state = RedState::Wander;
                        self.sub_state = 0;
                    }
                }
            }
            _ => {
                self.state = RedState::Wander;
                self.sub_state = 0;
            }
        }
    }

    pub(super) fn step_leave(
        &mut self,
        target: &PerceivableTarget,
        dist: f32,
        target_dir: f32,
        walk_q12: f32,
        rot_step: f32,
        dt: f32,
    ) {
        // `enREDCtrlBattleEnd` (`SLUS 0x0015eeb0` / `sh2pc 0x004c0a70`):
        // 300-tick stair guard (with sub 2/3 counter-attacks `0x32`/`0x33`) -> walks `ap_boss_end_point[0..6]`.
        self.active_attack_id = None;
        match self.sub_state {
            0 => {
                self.battle_end_started = true;
                self.timer_ticks = 300.0;
                self.sub_state = 1;
            }
            1 => {
                self.turn_towards(target_dir, rot_step);
                if target.position.z > -99_400.0 && dist < 1500.0 {
                    // Retail PC `0x004c0a70`: stair-guard counter-attack sub 2 (swing) vs sub 3 (cleave).
                    self.anim_finished = false;
                    self.sub_state = if dist <= 900.0
                        && target.position.x <= 99_000.0
                        && self.position.x >= 99_000.0
                    {
                        2
                    } else {
                        3
                    };
                    return;
                }
                self.timer_ticks -= dt * 60.0;
                if self.timer_ticks <= 0.0 && target.position.z < -99_400.0 {
                    self.sub_state = if self.position.z < -99_400.0 {
                        4
                    } else if self.position.z < -99_150.0 {
                        5
                    } else {
                        6
                    };
                }
            }
            2 | 3 => {
                self.active_attack_id = Some(if self.sub_state == 2 {
                    RED_ATTACK_ID_SWING_PC
                } else {
                    RED_ATTACK_ID_CLEAVE_PC
                });
                if self.anim_finished && target.position.z <= -99_400.0 {
                    self.anim_finished = false;
                    self.sub_state = 1;
                }
            }
            4..=9 => {
                if self.sub_state <= 6
                    && target.position.z > -100_000.0
                    && self.position.x < 100_000.0
                    && dist < 1500.0
                {
                    // Retail PC `0x004c0a70:516-531`: interrupts stair walk to counter-attack
                    // approaching player (clearing `work+0x10 & 0x10` via transition to `sub 2 | 3`).
                    self.anim_finished = false;
                    self.sub_state = if dist <= 900.0
                        && target.position.x <= 99_000.0
                        && self.position.x >= 99_000.0
                    {
                        2
                    } else {
                        3
                    };
                    return;
                }
                // Retail PC `0x004c0a70:535-538`: `enREDGetWalkSpeed()` with minimum `0x1000`
                // (`4096`, `1.0x`) floor so retreat never crawls at low endurance/Easy/Normal.
                let leave_walk_q12 = walk_q12.max(4096.0);
                self.anim_speed_q12 = leave_walk_q12;
                let leave_walk_mm_s = 340.0 * (leave_walk_q12 / 4096.0);
                let wp_idx = (self.sub_state - 4) as usize;
                let wp = RED_AP_BATTLE_END_POINTS[wp_idx];
                let wdx = wp.x - self.position.x;
                let wdz = wp.z - self.position.z;
                let wdist = (wdx * wdx + wdz * wdz).sqrt();
                // Retail PC `0x004c0a70:542-544` / `SLUS 0x0015eeb0:996`: `enREDGetRotSpeed()`.
                self.turn_towards(wdx.atan2(wdz), rot_step);
                self.position.x += self.yaw.sin() * leave_walk_mm_s * dt;
                self.position.z += self.yaw.cos() * leave_walk_mm_s * dt;
                if self.sub_state == 9 {
                    self.position.y += 500.0 * dt;
                }
                if wdist < 50.0 {
                    if self.sub_state < 9 {
                        self.sub_state += 1;
                    } else {
                        self.battle_end_complete = true;
                    }
                }
            }
            _ => {}
        }
    }

    /// Advance `walk_anim_progress` per `enAnimeExec` (`SLUS_202.28` `0x001463e0`) for `WALK`
    /// (`red_anim` `aid 5302`, 30 frames, base speed `1280`), wrapping at `30 * 2400 = 72000`.
    #[inline]
    pub(super) fn advance_walk_progress(&mut self, walk_q12: f32, dt: f32) {
        let delta = dt * RED_WALK_PROGRESS_RATE_BASE * (walk_q12 / 4096.0).max(0.0);
        self.walk_anim_progress = (self.walk_anim_progress + delta) % RED_WALK_LOOP_PROGRESS;
    }
}
