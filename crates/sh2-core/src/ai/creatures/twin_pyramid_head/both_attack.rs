//! Twin Pyramid Head paired pincer flanking state handler (`enONICtrlBothAttack`,
//! `SLUS_202.28` `0x002297b0`, `docs/decomp/slus/Enemy/en_oni.c:550-628`).
//!
//! Extracted from `fsm.rs` to keep both modules concise (`AGENTS.md` §2).

use super::{OniState, TwinPartnerSnapshot, TwinPyramidHeadController, ONI_SPIN_PARTNER_SEP_PC_MM};
use crate::ai::creatures::xz_dist;
use crate::ai::pathfinding::{check_path_ray_for_enemy, PathEnemyType, RoomForbiddenAreas};
use crate::ai::sensory::{normalize_angle, AiWallSource, PerceivableTarget};
use glam::Vec3;
use std::f32::consts::FRAC_PI_3;

/// Standing body radius from `enONIInitData` (`SLUS_202.28` `0x00228b00:75`, `0x437a0000` = `250.0` mm).
pub(super) const ONI_BODY_RADIUS_MM: f32 = 250.0;

/// Close-range threshold (`0x43fa0000` = `500.0` mm) used across `enONICtrlBothAttack` `sub_state`
/// `0, 2, 3, 4` (`SLUS_202.28` `0x002297b0`, `en_oni.c:557, 568, 575, 588, 596`).
const BOTH_ATTACK_NEAR_DIST_MM: f32 = 500.0;

/// Flanking orbit / re-engage threshold (`0x451c4000` = `2500.0` mm) in `enONICtrlBothAttack`
/// `sub_state` `1, 3` (`SLUS_202.28` `0x002297b0`, `en_oni.c:565, 610`).
const BOTH_ATTACK_FLANK_DIST_MM: f32 = 2500.0;

/// Angle separation threshold (`100°` = `1.7453293` rad) advancing `BothAttack` `sub_state` `1 -> 2`
/// (`SLUS_202.28` `0x002297b0`, `en_oni.c:621`).
const BOTH_ATTACK_APPROACH_ANGLE_RAD: f32 = 1.745_329_3;

impl TwinPyramidHeadController {
    /// Execute one tick of `OniState::BothAttack` (`enONICtrlBothAttack` `SLUS_202.28` `0x002297b0`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn step_both_attack(
        &mut self,
        target: &PerceivableTarget,
        partner: Option<TwinPartnerSnapshot>,
        wall_source: AiWallSource<'_>,
        forbidden: Option<&RoomForbiddenAreas>,
        has_obstacles: bool,
        path_sway_sample: f32,
        path_ticks: i16,
        dist: f32,
        player_dir: f32,
        see: u8,
        rot_step: f32,
        base_q12: f32,
    ) {
        if see == 4 {
            self.transition(OniState::Attack3);
            return;
        }
        if see == 2 {
            let partner_far = partner
                .is_none_or(|p| xz_dist(self.position, p.position) > ONI_SPIN_PARTNER_SEP_PC_MM);
            self.transition(if partner_far {
                OniState::Attack3
            } else {
                OniState::Attack
            });
            return;
        }
        if dist > 4000.0 || partner.is_some_and(|p| dist < p.player_dist) {
            self.transition(OniState::Chase);
            return;
        }

        let partner_dir = partner.map_or(player_dir, |p| {
            (target.position.x - p.position.x).atan2(target.position.z - p.position.z)
        });
        let ang_diff = normalize_angle(player_dir - partner_dir);

        // `sub_state == 0` initialization (`en_oni.c:591-604`).
        if self.sub_state == 0 {
            self.path.init(self.yaw);
            if dist < BOTH_ATTACK_NEAR_DIST_MM {
                self.sub_state = 4;
                self.both_attack_wait_loops = 0;
                self.anim_finished = false;
                return;
            }
            self.anim_speed_q12 = base_q12 as i16;
            self.sub_state = 1;
        }

        match self.sub_state {
            // `sub_state == 4`: wait facing player until `dist > 500.0 && loops > 1` (`en_oni.c:554-562`).
            4 => {
                self.turn_towards(player_dir, rot_step);
                if self.anim_finished {
                    self.anim_finished = false;
                    self.both_attack_wait_loops = self.both_attack_wait_loops.saturating_add(1);
                }
                if dist > BOTH_ATTACK_NEAR_DIST_MM && self.both_attack_wait_loops > 1 {
                    self.sub_state = 1;
                    self.both_attack_wait_loops = 0;
                }
            }
            // `sub_state == 3`: hold facing player after blocked/close approach (`en_oni.c:563-574`).
            3 => {
                self.turn_towards(player_dir, rot_step);
                if dist > BOTH_ATTACK_FLANK_DIST_MM {
                    self.sub_state = 1;
                } else if dist < BOTH_ATTACK_NEAR_DIST_MM {
                    self.sub_state = 4;
                    self.both_attack_wait_loops = 0;
                    self.anim_finished = false;
                }
            }
            // `sub_state == 2`: close to `500.0` mm (`0x43fa0000`) opposite partner (`en_oni.c:575-590`).
            2 => {
                let approach_goal = if partner.is_some() {
                    Vec3::new(
                        target.position.x + partner_dir.sin() * BOTH_ATTACK_NEAR_DIST_MM,
                        self.position.y,
                        target.position.z + partner_dir.cos() * BOTH_ATTACK_NEAR_DIST_MM,
                    )
                } else {
                    target.position
                };
                let (steer_dir, blocked) = self.steer_goal(
                    approach_goal,
                    wall_source,
                    forbidden,
                    has_obstacles,
                    path_sway_sample,
                    path_ticks,
                );
                if blocked || dist < BOTH_ATTACK_NEAR_DIST_MM {
                    self.sub_state = 3;
                }
                self.turn_towards(steer_dir, rot_step);
                self.anim_speed_q12 = (base_q12 * 1.2) as i16;
                self.apply_root_motion();
            }
            // `sub_state == 1`: flank `60°` off partner at `2500.0` mm (`en_oni.c:605-623`).
            // Note: in `SLUS_202.28` `0x00229a68..0x00229a7c`, `c.eq.s $f8,$f20` + `bc1tl 0x229a80`
            // has `c.olt.s $f8,$f8` (`0x229a70`) in its delay slot: when `fVar6 == 0.0` (`bc1tl`
            // taken), `0x229a70` evaluates `false` and branches straight to `0x229a80` (`$f8 = 0.0`),
            // bypassing `0x229a74..0x229a7c`; when `fVar6 != 0.0` (`bc1tl` not taken), `0x229a70` is
            // nullified (and `$f8 < $f8` is `false` regardless), leaving `FPcc == false` at `0x229a78`
            // (`bc1tl 0x229a80`) so its delay slot `0x229a7c` (`neg.s $f8,$f8`) is also nullified —
            // making `0x229a7c` unreachable in both cases. `SLPM_123.45` `0x00233510..0x00233534`
            // preserves the intended `c.olt.s $f1,$f8` sign check; we keep signed flanking (`sign = ±1`)
            // so twins separate around the player.
            _ => {
                let flank_goal = if partner.is_some() {
                    let sign = if ang_diff >= 0.0 { 1.0 } else { -1.0 };
                    let flank_ang = normalize_angle(partner_dir - sign * FRAC_PI_3);
                    Vec3::new(
                        target.position.x + flank_ang.sin() * BOTH_ATTACK_FLANK_DIST_MM,
                        self.position.y,
                        target.position.z + flank_ang.cos() * BOTH_ATTACK_FLANK_DIST_MM,
                    )
                } else {
                    target.position
                };
                let (steer_dir, _) = self.steer_goal(
                    flank_goal,
                    wall_source,
                    forbidden,
                    has_obstacles,
                    path_sway_sample,
                    path_ticks,
                );
                self.turn_towards(steer_dir, rot_step);
                self.anim_speed_q12 = (base_q12 * 1.2) as i16;
                self.apply_root_motion();
                if ang_diff.abs() > BOTH_ATTACK_APPROACH_ANGLE_RAD {
                    self.sub_state = 2;
                }
            }
        }
    }

    fn steer_goal(
        &mut self,
        goal: Vec3,
        wall_source: AiWallSource<'_>,
        forbidden: Option<&RoomForbiddenAreas>,
        has_obstacles: bool,
        path_sway_sample: f32,
        path_ticks: i16,
    ) -> (f32, bool) {
        if has_obstacles {
            self.path.cur_angle = self.yaw;
            let blocked = self.path.set_path(
                PathEnemyType::TwinPyramidHead,
                self.position,
                goal,
                path_sway_sample,
                path_ticks,
                |a, b| {
                    check_path_ray_for_enemy(
                        PathEnemyType::TwinPyramidHead,
                        a,
                        b,
                        ONI_BODY_RADIUS_MM,
                        wall_source,
                        forbidden,
                    )
                },
            );
            (self.path.target_angle, blocked)
        } else {
            (
                (goal.x - self.position.x).atan2(goal.z - self.position.z),
                false,
            )
        }
    }
}
