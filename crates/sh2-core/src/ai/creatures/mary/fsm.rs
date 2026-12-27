//! Mary / Maria Final Boss (`en_bos.c`) per-tick state machine & hover kinematics
//! (`enBOSCtrlAutomatic` `SLUS 0x0013fbb0`, `enBOSCtrlGenerate` `0x00140090` / `sh2pc 0x004b5350`,
//! `enBOSMoveExec` `0x00140df0`).

use crate::ai::creatures::insects::InsectState;
use crate::ai::creatures::xz_dist;
use crate::ai::sensory::{normalize_angle, DifficultyLevel, PerceivableTarget};
use glam::Vec3;

use super::*;

impl MaryBossController {
    /// Advance Mary Boss AI by `dt` seconds without an external moth-leader snapshot.
    ///
    /// - `sway_y_sample`: deterministic sample in `[-250.0, 250.0]` matching `shSway1f(-250.0, 0.1)` (`enBOSMoveExec` `0x00140df0`).
    pub fn update(
        &mut self,
        target: &PerceivableTarget,
        player_ammo_empty: bool,
        sway_y_sample: f32,
        difficulty: DifficultyLevel,
        dt: f32,
    ) {
        self.update_with_leader(
            target,
            player_ammo_empty,
            sway_y_sample,
            None,
            difficulty,
            dt,
        );
    }

    /// Advance Mary Boss AI by `dt` seconds with live moth-swarm leader state (`enBOSCtrlAutomatic`
    /// `SLUS_202.28` `0x0013fbb0`, `enBOSCtrlGenerate` `0x00140090` / `sh2pc.exe` `0x004b5350`).
    pub fn update_with_leader(
        &mut self,
        target: &PerceivableTarget,
        player_ammo_empty: bool,
        sway_y_sample: f32,
        insect_leader_state: Option<InsectState>,
        difficulty: DifficultyLevel,
        dt: f32,
    ) {
        self.update_with_leader_and_melee(
            target,
            player_ammo_empty,
            sway_y_sample,
            insect_leader_state,
            false,
            difficulty,
            dt,
        );
    }

    /// Advance Mary Boss AI with live moth-swarm leader state and `FUN_004a6730` melee-swinging
    /// flag (`sh2pc.exe` `FUN_004b4940` descent gate & `FUN_004b4790` mercy guard).
    #[allow(clippy::too_many_arguments)]
    pub fn update_with_leader_and_melee(
        &mut self,
        target: &PerceivableTarget,
        player_ammo_empty: bool,
        sway_y_sample: f32,
        insect_leader_state: Option<InsectState>,
        player_melee_swinging: bool,
        difficulty: DifficultyLevel,
        dt: f32,
    ) {
        let ticks = dt * 60.0;
        self.active_attack_id = None;

        // Empty-ammo pity timer (`enBOSCheckPlayerLastBullet` `0x00140960` / `sh2pc 0x004b4740`).
        if !self.is_phase2_floor && self.state != BosState::Dead && player_ammo_empty {
            self.last_bullet_timer_ticks -= ticks;
            if self.last_bullet_timer_ticks <= 0.0 {
                self.moth_swarm_active = false;
                self.force_moths_escape = true;
                self.phase1_cleared_event = true;
                self.transition(BosState::Dead);
                return;
            }
        }

        let dx = target.position.x - self.position.x;
        let dz = target.position.z - self.position.z;
        let dist = xz_dist(self.position, target.position);
        let player_dir = dx.atan2(dz);
        let mut ang_accel = 0.0_f32;

        match self.state {
            BosState::Approach => {
                self.hover_mode = 0;
                // `enBOSCtrlApproach` (`SLUS 0x0013fcb0` L183-190): `enCheckPlayerHitEyes` flips
                // target behind James when he looks directly at Mary.
                let dir_from_player = (-dx).atan2(-dz);
                let looking_at_mary = normalize_angle(target.yaw - dir_from_player).cos() >= 0.0;
                let offset = if looking_at_mary {
                    -BOS_APPROACH_OFFSET_PC_MM
                } else {
                    BOS_APPROACH_OFFSET_PC_MM
                };
                let goal = Vec3::new(
                    target.position.x + target.yaw.sin() * offset,
                    self.position.y,
                    target.position.z + target.yaw.cos() * offset,
                );
                let gdir = (goal.x - self.position.x).atan2(goal.z - self.position.z);
                ang_accel = normalize_angle(gdir - self.move_angle) * 0.05;

                // Exact `sh2pc.exe` `FUN_004b4940` (`0x004b4940`): descend ONLY when within
                // `enCheckNearPlayer(200.0)` OR `(player_melee_swinging && dist < 750.0)`.
                if (dist <= 200.0 || (player_melee_swinging && dist < 750.0))
                    && self.position.y < -16_950.0
                {
                    self.vel_y_hover = 500.0;
                }

                match self.can_attack_player_with_guard(target, difficulty, player_melee_swinging) {
                    2 => {
                        self.transition(if self.over_floor_obstacle() {
                            BosState::Attack2
                        } else {
                            BosState::Attack
                        });
                        return;
                    }
                    1 => {
                        self.transition(BosState::Attack2);
                        return;
                    }
                    _ if dist >= 1500.0 && !self.moth_swarm_active => {
                        self.transition(BosState::Generate);
                        return;
                    }
                    _ => {}
                }
            }

            BosState::Distance => {
                if self.sub_state == 0 {
                    // `enBOSCtrlDistance` `SLUS 0x0013ff00`: timer `0x78` = `120` ticks.
                    self.timer_ticks = 120.0;
                    self.sub_state = 1;
                }
                let retreat = Vec3::new(
                    target.position.x - player_dir.sin() * 1500.0,
                    self.position.y,
                    target.position.z - player_dir.cos() * 1500.0,
                );
                let rdir = (retreat.x - self.position.x).atan2(retreat.z - self.position.z);
                ang_accel = normalize_angle(rdir - self.move_angle) * 0.05;

                self.timer_ticks -= ticks;
                if self.timer_ticks <= 0.0
                    || self.can_attack_player_with_guard(target, difficulty, player_melee_swinging)
                        != 0
                {
                    self.transition(BosState::Approach);
                }
            }

            BosState::Generate => {
                // `enBOSCtrlGenerate` (`SLUS_202.28` `0x00140090:302-425`, `sh2pc.exe` `0x004b5350`):
                match self.sub_state {
                    0 => {
                        self.moth_swarm_active = true;
                        self.hover_mode = 1;
                        self.sub_state = 1;
                    }
                    1 => {
                        if insect_leader_state == Some(InsectState::Attack) {
                            self.active_attack_id = Some(BOS_ATTACK_ID_MOTH_GRAB_PC);
                            if self.is_hugging_player {
                                self.sub_state = 2;
                            }
                        } else if insect_leader_state == Some(InsectState::Escape) {
                            self.transition(BosState::Distance);
                        }
                    }
                    2 => {
                        self.active_attack_id = Some(BOS_ATTACK_ID_MOTH_HUG_PC);
                        if !self.is_hugging_player {
                            self.force_moths_escape = true;
                            self.sub_state = 3;
                        }
                    }
                    3 => {
                        if self.can_attack_player_with_guard(
                            target,
                            difficulty,
                            player_melee_swinging,
                        ) == 2
                        {
                            self.transition(if self.over_floor_obstacle() {
                                BosState::Attack2
                            } else {
                                BosState::Attack
                            });
                            return;
                        }
                    }
                    _ => self.transition(BosState::Approach),
                }

                // Exact steering toward `player ± 550 mm` (`SLUS 0x00140090:397-423`, `sh2pc 0x004b5490`)
                // so Mary orbits the player instead of flying off the rooftop in a straight line.
                let dir_from_player = (-dx).atan2(-dz);
                let looking_at_mary = normalize_angle(target.yaw - dir_from_player).cos() >= 0.0;
                let offset = if looking_at_mary {
                    -BOS_APPROACH_OFFSET_PC_MM
                } else {
                    BOS_APPROACH_OFFSET_PC_MM
                };
                let goal = Vec3::new(
                    target.position.x + target.yaw.sin() * offset,
                    self.position.y,
                    target.position.z + target.yaw.cos() * offset,
                );
                let gdir = (goal.x - self.position.x).atan2(goal.z - self.position.z);
                ang_accel = normalize_angle(gdir - self.move_angle) * 0.05;

                // Leader despawned (`*pcVar10 == 0` at `0x00140090:417`): return to `Approach`.
                if !self.moth_swarm_active {
                    self.hover_mode = 0;
                    self.transition(BosState::Approach);
                }
                // Exact `sh2pc.exe` `FUN_004b4940` (`0x004b4940`): descend ONLY when within
                // `enCheckNearPlayer(200.0)` OR `(player_melee_swinging && dist < 750.0)`.
                if (dist <= 200.0 || (player_melee_swinging && dist < 750.0))
                    && self.position.y < -16_950.0
                {
                    self.vel_y_hover = 500.0;
                }
            }

            BosState::Attack => match self.sub_state {
                0 => {
                    self.was_grab_hit = false;
                    self.hover_mode = 2;
                    self.anim_finished = false;
                    self.sub_state = 1;
                }
                1 => {
                    self.active_attack_id = Some(BOS_ATTACK_ID_STRANGLE_GRAB_PC);
                    let lunge = Vec3::new(
                        target.position.x + target.yaw.sin() * BOS_APPROACH_OFFSET_PC_MM,
                        self.position.y,
                        target.position.z + target.yaw.cos() * BOS_APPROACH_OFFSET_PC_MM,
                    );
                    self.position.x += (lunge.x - self.position.x) * (dt * 4.0).min(1.0);
                    self.position.z += (lunge.z - self.position.z) * (dt * 4.0).min(1.0);
                    if self.anim_finished {
                        self.anim_finished = false;
                        if self.is_hugging_player {
                            self.was_grab_hit = true;
                            // `enBOSCtrlAttack` `sub 2`: lift/carry (`slot 3`, `74..=88` @ PC 22.5 fps).
                            self.sub_state = 2;
                        } else {
                            self.sub_state = 4;
                        }
                    }
                }
                2 => {
                    self.active_attack_id = Some(BOS_ATTACK_ID_STRANGLE_HUG_PC);
                    if !self.is_hugging_player {
                        self.anim_finished = false;
                        self.sub_state = 4;
                    } else if self.anim_finished {
                        self.anim_finished = false;
                        self.sub_state = 3;
                    }
                }
                3 => {
                    self.active_attack_id = Some(BOS_ATTACK_ID_STRANGLE_HUG_PC);
                    if !self.is_hugging_player {
                        self.anim_finished = false;
                        self.sub_state = 4;
                    }
                }
                _ => {
                    if self.anim_finished {
                        // `enBOSResetSpeed` (`SLUS 0x00140ba0`): zero all hover kinematics.
                        self.hover_mode = 0;
                        self.cur_horiz_speed = 0.0;
                        self.vel_y_hover = 0.0;
                        self.ang_vel = 0.0;
                        self.transition(BosState::Distance);
                    }
                }
            },

            BosState::Attack2 => {
                self.active_attack_id = Some(BOS_ATTACK_ID_TENTACLE_PC);
                if self.anim_finished {
                    self.transition(BosState::Approach);
                }
            }

            BosState::Dead => {
                if self.is_phase2_floor {
                    if self.sub_state == 1 {
                        self.timer_ticks -= ticks;
                        if self.timer_ticks <= 0.0 {
                            self.ending_triggered_event = true;
                            self.sub_state = 2;
                        }
                    }
                } else {
                    if self.sub_state == 0 {
                        // `enBOSCtrlDead` `SLUS 0x00140820`: Phase 1 blur timer `0x3c` = `60` ticks.
                        self.timer_ticks = 60.0;
                        self.sub_state = 1;
                    }
                    self.timer_ticks -= ticks;
                    if self.timer_ticks <= 0.0 {
                        self.phase1_cleared_event = true;
                        self.sub_state = 2;
                    }
                }
                return;
            }
        }

        // Hover physics (`enBOSMoveExec` `SLUS 0x00140df0`).
        if self.hover_mode < 2 {
            self.ang_vel = self.ang_vel * 0.95 + ang_accel;
            let desired_move = normalize_angle(self.move_angle + self.ang_vel);
            let mstep = normalize_angle(desired_move - self.move_angle)
                .clamp(-0.034_906_585 * ticks, 0.034_906_585 * ticks);
            self.move_angle = normalize_angle(self.move_angle + mstep);

            let max_spd = self.move_speed_mm_s(difficulty);
            self.cur_horiz_speed = (self.cur_horiz_speed + dt * 250.0).min(max_spd);
            self.position.x += self.move_angle.sin() * self.cur_horiz_speed * dt;
            self.position.z += self.move_angle.cos() * self.cur_horiz_speed * dt;
        }

        // Facing yaw tracks player at 1°/tick (`0.017453292` rad/tick, skipped during strangle loop).
        if !(self.state == BosState::Attack && self.sub_state == 3) {
            let ystep = normalize_angle(player_dir - self.yaw)
                .clamp(-0.017_453_292 * ticks, 0.017_453_292 * ticks);
            self.yaw = normalize_angle(self.yaw + ystep);
        }

        // Vertical spring-damper hover (`enBOSMoveExec` `SLUS 0x00140df0` / `sh2pc 0x004b4a70`)
        // with 30 Hz-invariant SDE scaling (`s = dt * 30.0`, `force = sway * sqrt(s)`,
        // damping `0.98^s`, soft brake `0.5^s`) so 60/120/240 Hz match PS2 30 Hz variance.
        let s = dt * 30.0;
        let force = if self.hover_mode == 0 {
            sway_y_sample.clamp(-250.0, 250.0) * s.sqrt()
        } else {
            (BOS_HOVER_CENTER_Y_MM - self.position.y) * 0.2 * s
        };
        let spring = (self.position.y - BOS_HOVER_CENTER_Y_MM) * 0.01 * s;
        self.vel_y_hover = ((self.vel_y_hover + force) - spring) * 0.98_f32.powf(s);
        if (self.position.y < BOS_HOVER_MIN_Y_MM && self.vel_y_hover < 0.0)
            || (self.position.y >= BOS_HOVER_MAX_Y_MM && self.vel_y_hover > 0.0)
        {
            self.vel_y_hover *= 0.5_f32.powf(s);
        }
        if self.position.y <= BOS_HOVER_MAX_Y_MM || self.vel_y_hover < 0.0 {
            self.position.y += self.vel_y_hover * dt;
        }
    }
}
