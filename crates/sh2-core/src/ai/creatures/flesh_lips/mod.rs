//! Flesh Lips (`chr/ike`, kind `0x203`, internal type `0x07`) state machine and AI (1:1 PS2/PC parity).
//!
//! # Ground Truth:
//! - PS2 prototype (`SLUS_202.28`, `docs/decomp/slus/Enemy/en_ike.c`):
//!   - `0x00150b50` `enIKEInitData` — ceiling wait (`y < -2140.0`), active hover (`y = -1640.0`), size `(150, 650, 500, 600)`.
//!   - `0x00150cd0` `enIKECtrlAutomatic` — 11-state dispatch table (`0x002aa3b0`).
//!   - `0x001516a0` `enIKECtrlChase` — 4-quadrant ceiling rail strafe (`yaw + dir_quad * PI/2`, 30-tick switch cooldown).
//!   - `0x001528d0` `enIKECtrlDead` — decrements global alive counter (`_DAT_005524a4`); only the LAST Flesh Lips sets battle-clear flag `0x40000`.
//!   - `0x00152c60` `enIKECheckOther2` — mutual-exclusion preventing simultaneous attacks.
//!   - `0x00153000` `enIKECanSeePlayer2` — gates `Attack2` (`3`) on `enCheckPath > 0.0` (blocked path) and `!enCheckNoDamageHuman`.
//! - Retail PC (`sh2pc.exe`) drift:
//!   - HP/Endurance (retail PC `enIKEInitData`): `[500, 2000, 3000, 5000, 8000]` (SLUS `[1000, 1500, 2000, 4000, 5000]`).
//!   - Attack IDs (`+6` shift): Grab `0x36->0x3c`, Hug `0x37->0x3d`, Lunge `0x38->0x3e`.
//!   - `enIKECanSeePlayer2` (`0x004b8970`): removed `500.0` mm lower bound for `Attack2` (`dist < 1000.0`) while retaining `enCheckPath > 0.0`.
//!   - `enIKECtrlDead` (`0x004b9df0`): adds 10-tick delay before setting battle-clear event flag `0x40000`.

mod fsm;
#[cfg(test)]
mod tests;

use crate::ai::creatures::{xz_dist, CreatureStats};
use crate::ai::pathfinding::{
    check_path_ray_for_enemy, wall_source_has_geometry, EnemyPathState, PathEnemyType,
    RoomForbiddenAreas,
};
use crate::ai::sensory::{normalize_angle, AiWallSource, DifficultyLevel, PerceivableTarget};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

/// Retail PC Flesh Lips HP & endurance table (`enIKEInitData` `SLUS 0x00150b50`, retail PC `sh2pc.exe` rebalance).
pub const IKE_HP_PC: [f32; 5] = [500.0, 2000.0, 3000.0, 5000.0, 8000.0];
/// Flesh Lips move speed multipliers (`SLUS 0x002aa3e0` / `sh2pc 0x004b8a90`).
pub const IKE_MOVE_SPEED_MULT: [f32; 5] = [0.5, 0.8, 1.0, 1.2, 1.5];

/// Ceiling wait threshold Y coordinate (`enIKEInitData` `SLUS 0x00150b50`).
pub const IKE_WAIT_Y_THRESHOLD_MM: f32 = -2140.0;
/// Active ceiling-hang Y coordinate (`enIKECtrlAppearance` `SLUS 0x00150fe0`).
pub const IKE_ACTIVE_Y_MM: f32 = -1640.0;
/// Descent velocity during Appearance (`+250.0` mm/s in Y-down space, `0x00150fe0`).
pub const IKE_DESCENT_VEL_Y: f32 = 250.0;
/// Wait spawn timer (`0x2a30` = `10800` ticks, `enIKECtrlWait` `0x00150d90`).
pub const IKE_WAIT_TIMER_TICKS: f32 = 10_800.0;
/// Appearance forward glide duration (`60` ticks, `enIKECtrlAppearance` `0x00150fe0`).
pub const IKE_APPEAR_GLIDE_TICKS: f32 = 60.0;
/// 4-quadrant strafe switch cooldown in 60 Hz ticks (`0x1e` = `30`, `enIKECtrlChase` `SLUS 0x001516a0`).
pub const IKE_STRAFE_SWITCH_COOLDOWN_TICKS: f32 = 30.0;
/// Forward cone threshold below which `enIKECtrlChase` (`0x001516a0`) resets `dir_quad = 0` (`50°`).
pub const IKE_STRAFE_RESET_ANGLE_RAD: f32 = 0.872_664_63;
/// Quadrant divergence threshold above which `enIKECtrlChase` (`0x001516a0`) picks a new quadrant (`45°` = `0.7853982`).
pub const IKE_STRAFE_SWITCH_ANGLE_RAD: f32 = FRAC_PI_4;
/// Angular steering rate during `enIKECtrlMove` (`0x3c0efa35` = `0.5°/tick`, `SLUS 0x00151160:359`).
pub const IKE_MOVE_TURN_STEP_RAD: f32 = 0.008_726_646;
/// Quadrant turn cooldown after wall deflection in `enIKECtrlMove` (`0x0f` = `15` ticks, `SLUS 0x00151160:353`).
pub const IKE_MOVE_SWITCH_COOLDOWN_TICKS: f32 = 15.0;
/// Angular steering rate during `enIKECtrlChase` (`0x3c8efa35` = `1°/tick`, `SLUS 0x001516a0`).
pub const IKE_CHASE_TURN_STEP_RAD: f32 = 0.017_453_292;

/// Retail PC attack IDs (`+6` over SLUS `0x36..=0x38`).
pub const IKE_ATTACK_ID_GRAB_PC: u16 = 0x3c;
pub const IKE_ATTACK_ID_HUG_PC: u16 = 0x3d;
pub const IKE_ATTACK_ID_LUNGE_PC: u16 = 0x3e;

/// 7 ceiling spawn points `(x, y, z, rot_y)` (`appearance_point[7]` `SLUS 0x002aa300`).
pub const IKE_APPEARANCE_POINTS: [(Vec3, f32); 7] = [
    (Vec3::new(-141_100.0, -3000.0, -20_400.0), FRAC_PI_2),
    (Vec3::new(-141_100.0, -3000.0, -19_800.0), FRAC_PI_2),
    (Vec3::new(-140_200.0, -3000.0, -18_500.0), PI),
    (Vec3::new(-139_600.0, -3000.0, -18_500.0), PI),
    (Vec3::new(-138_900.0, -3000.0, -19_600.0), -FRAC_PI_2),
    (Vec3::new(-138_900.0, -3000.0, -20_400.0), -FRAC_PI_2),
    (Vec3::new(-140_000.0, -3000.0, -21_500.0), 0.0),
];

/// Flesh Lips state machine enum matching `0x002aa3b0` (`enIKECtrlAutomatic` `SLUS 0x00150cd0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[repr(u8)]
pub enum IkeState {
    Wait = 0,
    #[default]
    Appearance = 1,
    Move = 2,
    Chase = 3,
    Kick = 4,
    Swing = 5,
    Attack = 6,
    Attack2 = 7,
    TakePlayer = 8,
    Damage = 9,
    Dead = 10,
}

/// Flesh Lips AI controller (`en_ike.c`, kind `0x203`).
#[derive(Debug, Clone)]
pub struct FleshLipsController {
    pub id: u32,
    pub position: Vec3,
    pub yaw: f32,
    /// Pitch oscillation angle in radians (`enIKECtrlSwing` `0x00151d10`).
    pub pitch: f32,
    pub state: IkeState,
    pub sub_state: u8,
    pub stats: CreatureStats,
    /// Set by animation driver when current clip finishes (`*(i32*)(work + 0x14) == -1`).
    pub anim_finished: bool,
    pub timer_ticks: f32,
    /// Cardinal travel quadrant `0..=3` (`work+0xbc` in `enIKECtrlMove`/`enIKECtrlChase`).
    pub dir_quad: u8,
    /// Active travel heading `yaw + dir_quad * PI/2` (`*(f32*)(work + 0x20)` in `enIKECtrlChase`).
    pub path_yaw: f32,
    /// Obstacle-avoidance pathfinding state (`enInitPath` `0x00144aa0` / `enSetPath` `0x00144ae0`).
    pub path: EnemyPathState,
    /// Swing oscillation phase in radians (`enIKECtrlSwing`).
    pub swing_phase: f32,
    /// Repeated shotgun hit counter (`work+0xbf` in `enIKECtrlDamage` `0x00152670`).
    pub shotgun_hit_cnt: u8,
    pub is_hugging_player: bool,
    /// True when the current `Attack` grab connected (`enIKECtrlAttack` `sub 4` plays `RELEASE`
    /// `aid 5606` if true, else `GRAB_WHIFF` `aid 5604`).
    pub was_grab_hit: bool,
    pub active_attack_id: Option<u16>,
    /// Set ONLY when the last alive Flesh Lips completes its death exit (`_DAT_005524a4 < 1`, `_DAT_01f7a9f8 |= 0x40000`).
    pub battle_cleared_event: bool,
}

impl FleshLipsController {
    /// Construct a new Flesh Lips controller (`enIKEInitData` `SLUS 0x00150b50`, retail PC `sh2pc.exe` HP table).
    pub fn new(id: u32, position: Vec3, yaw: f32, difficulty: DifficultyLevel) -> Self {
        let hp = IKE_HP_PC[difficulty.as_index()];
        let state = if position.y < IKE_WAIT_Y_THRESHOLD_MM {
            IkeState::Wait
        } else {
            IkeState::Appearance
        };
        let norm_yaw = normalize_angle(yaw);
        Self {
            id,
            position,
            yaw: norm_yaw,
            pitch: 0.0,
            state,
            sub_state: 0,
            stats: CreatureStats::new(hp, hp, 0.0),
            anim_finished: false,
            timer_ticks: 0.0,
            dir_quad: 0,
            path_yaw: norm_yaw,
            path: EnemyPathState::new(norm_yaw),
            swing_phase: 0.0,
            shotgun_hit_cnt: 0,
            is_hugging_player: false,
            was_grab_hit: false,
            active_attack_id: None,
            battle_cleared_event: false,
        }
    }

    /// Compute authentic hover movement speed in mm/s (`enIKEGetMoveSpeed` `SLUS 0x00153280`).
    ///
    /// Uses `chara+0x16c` = HP percentage `(hp / max_hp) * 100.0` (`en_common.c:743`), NOT raw HP.
    pub fn move_speed_mm_s(&self, difficulty: DifficultyLevel) -> f32 {
        let hp_pct = if self.stats.max_health > 0.0 {
            (self.stats.health / self.stats.max_health) * 100.0
        } else {
            0.0
        };
        IKE_MOVE_SPEED_MULT[difficulty.as_index()] * (hp_pct / 500.0 + 0.8) * 500.0
    }

    /// Evaluate `enIKECanSeePlayer` (`SLUS 0x00152f50`) with `enIKECheckOther2` (`0x00152c60`)
    /// mutual-exclusion and `enCheckNoDamageHuman` (`0x001427e0`).
    pub fn can_see_player_move(&self, target_pos: Vec3, other_attacking: bool) -> u8 {
        self.can_see_player_move_ex(target_pos, other_attacking, false)
    }

    /// Evaluate `enIKECanSeePlayer` (`SLUS 0x00152f50`) with explicit `player_no_damage` flag.
    pub fn can_see_player_move_ex(
        &self,
        target_pos: Vec3,
        other_attacking: bool,
        player_no_damage: bool,
    ) -> u8 {
        let dist = xz_dist(self.position, target_pos);
        if dist < 50.0 && !other_attacking && !player_no_damage {
            2
        } else if dist <= 1000.0 {
            1
        } else {
            0
        }
    }

    /// Evaluate `enIKECanSeePlayer2` (`SLUS 0x00153000` / `sh2pc 0x004b8970`) assuming an
    /// unobstructed ceiling path (`enCheckPath <= 0.0`).
    pub fn can_see_player_chase(
        &self,
        target_pos: Vec3,
        other_attacking: bool,
        difficulty: DifficultyLevel,
    ) -> u8 {
        self.can_see_player_chase_ex(target_pos, other_attacking, false, false, difficulty)
    }

    /// Evaluate `enIKECanSeePlayer2` (`SLUS 0x00153000:1131-1139` / `sh2pc 0x004b8970`) with
    /// explicit `path_blocked` (`enCheckPath > 0.0`) and `player_no_damage` (`enCheckNoDamageHuman`).
    ///
    /// `Attack2` (return `3`, kick thrash) is ONLY permitted when `path_blocked` (`enCheckPath > 0.0`),
    /// preventing Flesh Lips from spamming kicks in open space instead of closing to `< 50 mm` for
    /// ceiling grabs.
    pub fn can_see_player_chase_ex(
        &self,
        target_pos: Vec3,
        other_attacking: bool,
        player_no_damage: bool,
        path_blocked: bool,
        difficulty: DifficultyLevel,
    ) -> u8 {
        let dx = target_pos.x - self.position.x;
        let dz = target_pos.z - self.position.z;
        let dist = xz_dist(self.position, target_pos);
        if dist < 50.0 && !other_attacking && !player_no_damage {
            return 2;
        }
        if dist > 2500.0 {
            return 0;
        }
        let angle_diff = normalize_angle(dx.atan2(dz) - self.yaw).abs();
        if path_blocked
            && dist < 1000.0
            && difficulty.as_index() > 1
            && !other_attacking
            && !player_no_damage
            && angle_diff < 0.174_532_92
        {
            3
        } else {
            1
        }
    }

    /// Advance Flesh Lips AI by `dt` seconds without `.cld` walls (`enIKECtrlAutomatic` `SLUS 0x00150cd0`).
    pub fn update(
        &mut self,
        target: &PerceivableTarget,
        other_alive_count: usize,
        other_attacking: bool,
        difficulty: DifficultyLevel,
        dt: f32,
    ) {
        self.update_with_wall_source(
            target,
            other_alive_count,
            other_attacking,
            false,
            AiWallSource::Slice(&[]),
            None,
            0.0,
            difficulty,
            dt,
        );
    }

    /// Apply incoming hit (`enIKECtrlDamage` `SLUS 0x00152670`).
    pub fn receive_hit(&mut self, ap: f32, damage_kind: u8, is_spray: bool) {
        if self.state == IkeState::Dead || self.is_hugging_player {
            return;
        }
        if is_spray {
            self.stats.health = 0.0;
            self.stats.endurance = 0.0;
            self.transition(IkeState::Dead);
            return;
        }

        let effective_ap = if damage_kind == 0x11 {
            self.shotgun_hit_cnt = self.shotgun_hit_cnt.saturating_add(1);
            let div = f32::from(self.shotgun_hit_cnt);
            if self.shotgun_hit_cnt > 4 {
                if self.shotgun_hit_cnt > 9 {
                    self.shotgun_hit_cnt = 0;
                }
                self.stats.health = (self.stats.health - ap / div).max(0.0);
                if self.stats.health > 0.0 {
                    self.transition(IkeState::Kick);
                } else {
                    self.transition(IkeState::Dead);
                }
                return;
            }
            ap / div
        } else {
            self.shotgun_hit_cnt = 0;
            ap
        };

        self.stats.health = (self.stats.health - effective_ap).max(0.0);
        self.state = IkeState::Damage;
        self.sub_state = 1;
        self.anim_finished = false;
    }

    /// Quantize relative player angle `rel` in `[-PI, PI]` to nearest cardinal quadrant `0..=3`
    /// (`enIKECtrlChase` `SLUS 0x001516a0:421-428`).
    #[inline]
    pub(crate) fn nearest_dir_quad(rel_angle: f32) -> u8 {
        ((rel_angle / FRAC_PI_2).round() as i32).rem_euclid(4) as u8
    }

    pub(crate) fn check_path_blocked(
        &self,
        target_pos: Vec3,
        wall_source: AiWallSource<'_>,
        forbidden: Option<&RoomForbiddenAreas>,
    ) -> bool {
        if !wall_source_has_geometry(wall_source) && forbidden.is_none_or(|f| f.rects.is_empty()) {
            return false;
        }
        // `enIKEInitData` (`0x00150b50:64, 67`): radius `150.0` mm, `flags |= 0x42` (`+50.0` mm ray Y).
        check_path_ray_for_enemy(
            PathEnemyType::FleshLips,
            self.position,
            target_pos,
            150.0,
            wall_source,
            forbidden,
        ) > 0.0
    }

    pub(crate) fn transition(&mut self, next: IkeState) {
        self.state = next;
        self.sub_state = 0;
        self.anim_finished = false;
    }

    pub(crate) fn turn_towards(&mut self, desired_yaw: f32, max_step: f32) {
        let diff = normalize_angle(desired_yaw - self.yaw);
        let step = diff.clamp(-max_step, max_step);
        self.yaw = normalize_angle(self.yaw + step);
    }
}
