//! Mary / Maria Final Boss (`chr/bos`, kind `0x206`, internal type `0x0b`) AI (1:1 PS2/PC parity).
//!
//! # Ground Truth:
//! - PS2 prototype (`SLUS_202.28`, `docs/decomp/slus/Enemy/en_bos.c`):
//!   - `0x0013fa10` `enBOSInitData` — Phase 1 hovering (`state=0`) vs Phase 2 floor (`spawn=0x0d, state=5`),
//!     empty-ammo pity timer (`1800` ticks `<Hard`, `18000` `Hard+`).
//!   - `0x0013fbb0` `enBOSCtrlAutomatic` — 6-state dispatch (`0x002a9ad0`).
//!   - `0x00140df0` `enBOSMoveExec` — vertical hover spring-damper centered at `Y = -17500.0` (`[-17700, -17300]`):
//!     uses `shSway1f(-250.0, 0.1)` when `hover_mode == 0` and `(-17500.0 - y) * 0.2` when `hover_mode >= 1`.
//! - Retail PC (`sh2pc.exe`) drift:
//!   - Attack IDs (`+6` shift): Grab `0x3b->0x41`, Hug `0x3c->0x42`, Tentacle `0x3d->0x43`, Moth grab `0x3e->0x44`, Moth hug `0x3f->0x45`.
//!   - HP (`0x004b4b80`): `[1200, 4000, 8000, 20000, 30000]`.
//!   - MoveSpeed (`0x004b4a20`): `500.0 * [0.6, 0.8, 1.0, 3.0, 4.0]` (`* 1.5` when `sub_state == 2`).
//!   - Approach offset `600.0 -> 550.0` mm, Strangulation min dist `500.0 -> 400.0` mm (`0x004b4790`).
//!   - Floor obstacles (`0x00890050`, `0x00890060`): `bed_pos (58800, -16000, 58700, r=1000)`, `stair_pos (60900, -16000, 55600, r=1000)`.
//!   - Damage `0x15..0x16`: `10.0x -> 2.0x`, `0x0e`/`0x11`: `5.0x` (`0x004b4d90`).

mod fsm;
#[cfg(test)]
mod tests;

use crate::ai::creatures::{xz_dist, CreatureStats};
use crate::ai::sensory::{normalize_angle, DifficultyLevel, PerceivableTarget};
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// Retail PC Mary Boss HP & endurance table (`sh2pc 0x004b4b80`).
pub const BOS_HP_PC: [f32; 5] = [1200.0, 4000.0, 8000.0, 20_000.0, 30_000.0];
/// Retail PC move speed multipliers (`sh2pc 0x004b4a20`, × `500.0` mm/s).
pub const BOS_MOVE_SPEED_MULT_PC: [f32; 5] = [0.6, 0.8, 1.0, 3.0, 4.0];

/// Hover center Y coordinate (`-17500.0` mm) and soft bounds (`[-17700, -17300]`, `enBOSMoveExec` `SLUS 0x00140df0`).
pub const BOS_HOVER_CENTER_Y_MM: f32 = -17_500.0;
pub const BOS_HOVER_MIN_Y_MM: f32 = -17_700.0;
pub const BOS_HOVER_MAX_Y_MM: f32 = -17_300.0;

/// Retail PC approach target offset (`550.0` mm; SLUS was `600.0`).
pub const BOS_APPROACH_OFFSET_PC_MM: f32 = 550.0;
/// Retail PC strangulation min/max distance (`400.0..700.0` mm, `sh2pc 0x004b4790`).
pub const BOS_STRANGLE_MIN_DIST_PC_MM: f32 = 400.0;
pub const BOS_STRANGLE_MAX_DIST_MM: f32 = 700.0;
/// Floor obstacle circles preventing strangulation (`sh2pc 0x00890050`, `0x00890060`).
pub const BOS_BED_OBSTACLE_PC: (Vec3, f32) = (Vec3::new(58_800.0, -16_000.0, 58_700.0), 1000.0);
pub const BOS_STAIR_OBSTACLE_PC: (Vec3, f32) = (Vec3::new(60_900.0, -16_000.0, 55_600.0), 1000.0);

/// Retail PC attack IDs (`+6` over SLUS `0x3b..=0x3f`).
pub const BOS_ATTACK_ID_STRANGLE_GRAB_PC: u16 = 0x41;
pub const BOS_ATTACK_ID_STRANGLE_HUG_PC: u16 = 0x42;
pub const BOS_ATTACK_ID_TENTACLE_PC: u16 = 0x43;
pub const BOS_ATTACK_ID_MOTH_GRAB_PC: u16 = 0x44;
pub const BOS_ATTACK_ID_MOTH_HUG_PC: u16 = 0x45;

/// Mary Final Boss state enum matching `0x002a9ad0` (`enBOSCtrlAutomatic` `SLUS 0x0013fbb0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[repr(u8)]
pub enum BosState {
    #[default]
    Approach = 0,
    Distance = 1,
    Generate = 2,
    Attack = 3,
    Attack2 = 4,
    Dead = 5,
}

/// Mary / Maria Final Boss AI controller (`en_bos.c`, kind `0x206`).
#[derive(Debug, Clone)]
pub struct MaryBossController {
    pub id: u32,
    pub position: Vec3,
    pub yaw: f32,
    pub move_angle: f32,
    /// `false` = Phase 1 hovering combat, `true` = Phase 2 floor execution (`spawn == 0x0d`).
    pub is_phase2_floor: bool,
    pub state: BosState,
    pub sub_state: u8,
    pub stats: CreatureStats,
    /// Set by animation driver when current clip finishes (`*(i32*)(work + 0x14) == -1`).
    pub anim_finished: bool,
    pub cur_horiz_speed: f32,
    pub ang_vel: f32,
    pub vel_y_hover: f32,
    /// `0` = sway (`shSway1f(-250.0, 0.1)`), `1` = leveling/moth, `2` = attack locked (`work+0xcc`).
    pub hover_mode: u8,
    /// Countdown timer in 60 Hz ticks (`Distance`: `120`, Phase 1 `Dead`: `60`, Phase 2 `Dead`: `120`).
    pub timer_ticks: f32,
    /// Empty-ammo pity timer (`1800` ticks `<Hard`, `18000` ticks `Hard+`, `enBOSCheckPlayerLastBullet` `0x00140960`).
    pub last_bullet_timer_ticks: f32,
    pub moth_swarm_active: bool,
    /// Signals [`crate::ai::AiSubsystem`] to force the active moth leader into `InsectState::Escape`
    /// (`pcVar10[3] = 2`, `enBOSCtrlGenerate` `SLUS 0x00140090:328` & `enBOSCheckDamage` `0x00140bc0:707`).
    pub force_moths_escape: bool,
    pub is_hugging_player: bool,
    /// True when the current `Attack` strangle grab connected (`enBOSCtrlAttack` `sub 4` plays
    /// `RELEASE` `aid 5805` if true, else `MISS_RECOVERY` `aid 5806`).
    pub was_grab_hit: bool,
    pub active_attack_id: Option<u16>,
    /// Set on Phase 1 defeat (`_DAT_0112646c |= 0x4000000`).
    pub phase1_cleared_event: bool,
    /// Set on Phase 2 final blow (`_DAT_0112646c |= 0x10000000`).
    pub ending_triggered_event: bool,
}

impl MaryBossController {
    /// Construct a new Mary Final Boss controller (`enBOSInitData` `SLUS 0x0013fa10` / `sh2pc 0x004b4b80`).
    pub fn new(
        id: u32,
        position: Vec3,
        yaw: f32,
        is_phase2_floor: bool,
        difficulty: DifficultyLevel,
    ) -> Self {
        let idx = difficulty.as_index();
        let hp = BOS_HP_PC[idx];
        Self {
            id,
            position,
            yaw: normalize_angle(yaw),
            move_angle: normalize_angle(yaw),
            is_phase2_floor,
            state: if is_phase2_floor {
                BosState::Dead
            } else {
                BosState::Approach
            },
            sub_state: 0,
            stats: CreatureStats::new(hp, hp, 0.0),
            anim_finished: false,
            cur_horiz_speed: 0.0,
            ang_vel: 0.0,
            vel_y_hover: 0.0,
            hover_mode: 0,
            timer_ticks: 0.0,
            last_bullet_timer_ticks: if idx < 3 { 1800.0 } else { 18_000.0 },
            moth_swarm_active: false,
            force_moths_escape: false,
            is_hugging_player: false,
            was_grab_hit: false,
            active_attack_id: None,
            phase1_cleared_event: false,
            ending_triggered_event: false,
        }
    }

    /// Move speed in mm/s (`enBOSGetMoveSpeed` `SLUS 0x00141270` / `sh2pc 0x004b4a20`).
    pub fn move_speed_mm_s(&self, difficulty: DifficultyLevel) -> f32 {
        let base = 500.0 * BOS_MOVE_SPEED_MULT_PC[difficulty.as_index()];
        if self.sub_state == 2 {
            base * 1.5
        } else {
            base
        }
    }

    /// Returns `true` if boss XZ is over the bed or stairwell obstacle (`enBOSCheckFloor` `SLUS 0x00140d10` / `sh2pc 0x00890050`).
    pub fn over_floor_obstacle(&self) -> bool {
        xz_dist(self.position, BOS_BED_OBSTACLE_PC.0) < BOS_BED_OBSTACLE_PC.1
            || xz_dist(self.position, BOS_STAIR_OBSTACLE_PC.0) < BOS_STAIR_OBSTACLE_PC.1
    }

    /// Evaluate `enBOSCanAttackPlayer` (`SLUS 0x00140a20` / `sh2pc 0x004b4790`) without mercy guard
    /// or `enCheckNoDamageHuman` gate.
    pub fn can_attack_player(&self, target: &PerceivableTarget) -> u8 {
        self.can_attack_player_with_guard_and_no_damage(
            target,
            DifficultyLevel::Normal,
            false,
            false,
        )
    }

    /// Evaluate `enBOSCanAttackPlayer` (`SLUS 0x00140a20` / `sh2pc 0x004b4790`), including the
    /// Beginner/Easy mercy guard (`difficulty < Normal && player_melee_swinging` returns `0`
    /// instead of `1`, preventing immediate tentacle whip interrupts mid-swing).
    pub fn can_attack_player_with_guard(
        &self,
        target: &PerceivableTarget,
        difficulty: DifficultyLevel,
        player_melee_swinging: bool,
    ) -> u8 {
        self.can_attack_player_with_guard_and_no_damage(
            target,
            difficulty,
            player_melee_swinging,
            false,
        )
    }

    /// Evaluate `enBOSCanAttackPlayer` (`SLUS 0x00140a20` / `sh2pc 0x004b4790`) with both the
    /// Beginner/Easy mercy guard (`FUN_004a6730`) and `enCheckNoDamageHuman` (`SLUS 0x001427e0` /
    /// `sh2pc 0x004a6450`) gate: when `player_no_damage` is `true`, neither strangle grab (`2`) nor
    /// tentacle whip (`1`) may initiate.
    pub fn can_attack_player_with_guard_and_no_damage(
        &self,
        target: &PerceivableTarget,
        difficulty: DifficultyLevel,
        player_melee_swinging: bool,
        player_no_damage: bool,
    ) -> u8 {
        if player_no_damage {
            return 0;
        }
        let dx = target.position.x - self.position.x;
        let dz = target.position.z - self.position.z;
        let dist = xz_dist(self.position, target.position);
        let ang_to_player = normalize_angle(dx.atan2(dz) - self.yaw).abs();
        if ang_to_player >= 0.087_266_46 {
            return 0;
        }
        let facing_diff = normalize_angle(target.yaw - self.yaw).abs();
        if dist > BOS_STRANGLE_MIN_DIST_PC_MM
            && dist < BOS_STRANGLE_MAX_DIST_MM
            && facing_diff > 1.396_263_4
        {
            2
        } else if dist < 600.0 {
            if difficulty.as_index() < 2 && player_melee_swinging {
                0
            } else {
                1
            }
        } else {
            0
        }
    }

    /// Apply incoming damage (`enBOSCheckDamage` `SLUS 0x00140bc0` / `sh2pc 0x004b4d90`).
    ///
    /// `spray_power` follows signed `enGetSprayPower` (`0x00142e00`) / `FUN_004a67b0`
    /// (`0x004a67b0`): Green `2`, Purple `-1`, White/Yellow `0`.
    pub fn receive_hit(&mut self, ap: f32, damage_kind: u8, is_spray: bool, spray_power: i8) {
        if self.is_hugging_player {
            return;
        }
        if self.is_phase2_floor {
            if self.sub_state == 0 {
                // `enBOSCtrlDead` `SLUS 0x00140820`: Phase 2 fadeout timer `0x78` = `120` ticks.
                self.timer_ticks = 120.0;
                self.sub_state = 1;
            }
            return;
        }
        if self.state == BosState::Dead {
            return;
        }
        if is_spray && spray_power >= 2 {
            self.stats.health = 0.0;
            self.moth_swarm_active = false;
            self.force_moths_escape = true;
            self.transition(BosState::Dead);
            return;
        }

        let mult = match damage_kind {
            0x15 | 0x16 => 2.0,
            0x0e | 0x11 => 5.0,
            _ => 1.0,
        };
        self.stats.health = (self.stats.health - ap * mult).max(0.0);
        if self.stats.health <= 0.0 {
            self.moth_swarm_active = false;
            self.force_moths_escape = true;
            self.transition(BosState::Dead);
        } else if matches!(self.state, BosState::Distance) {
            self.transition(BosState::Approach);
        } else if matches!(self.state, BosState::Attack | BosState::Attack2) {
            self.transition(BosState::Distance);
        }
    }

    pub(super) fn transition(&mut self, next: BosState) {
        self.state = next;
        self.sub_state = 0;
        self.anim_finished = false;
    }
}
