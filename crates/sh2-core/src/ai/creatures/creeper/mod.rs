//! Creeper cockroach swarm AI (`chr/tyu`, kind `0x202`) — 1:1 `SLUS_202.28` `Enemy/en_tyu.c`.
//!
//! # Ground Truth (`SLUS_202.28` `Enemy/en_tyu.c`):
//! - `enTYUInitData` (`0x00165000`): HP `[1.0, 250.0, 400.0, 600.0]` (`0x2ab2a0`),
//!   Endurance `[1.0, 100.0, 150.0, 240.0]` (`0x2ab2c0`), initial state by subtype (`0/2 => Straight`,
//!   `1/3 => OnWall`, `4 => OnCeiling`, `5 => Dead`).
//! - `enTYUCtrlAutomatic` (`0x00165220`): 9-state FSM (see `fsm`).
//! - `enTYUCheckNearWall` (`0x00167090`), `enTYUCheckWall` (`0x001675f0`), and
//!   `enTYUCheckUnderWall` (`0x00167880`) (see `wall_avoid`).
//! - `enTYUCanSeePlayer` (`0x001679c0`): Beginner (`mode == 0`) returns `0`; `dist < 150.0 &&
//!   angle < PI/3` (`1.0471976`) returns `2` (Attack); else `dist <= TYU_SEE_RANGE[mode]`
//!   (`[0.0, 500.0, 600.0, 750.0]`, `0x2ab330`) returns `1` (Chase).
//! - `enTYUGetSpeed` (`0x00167bf0`): `[0.8, 0.9, 1.0, 1.1] * 1250.0` mm/s (`0x2ab350`).
//! - `enTYUSetAttackTime` (`0x00167c50`, `0x2ab368`): `[60, 40, 30, 20]` ticks.
//! - `enTYUSetStopTime` (`0x00167cb0`, `0x2ab378`): `[60, 40, 30, 20]` ticks.
//! - `enTYUSetDownTime` (`0x00167d10`, `0x2ab388`): `[600, 500, 400, 300]` ticks.
//! - `enTYUCtrlDown` (`0x00166330`): reduces HP/endurance rather than insta-killing; on death waits
//!   `300` ticks unless instant-death; on recovery adds `+100.0` HP (`0x42c80000`) and enters
//!   `Escape` if endurance `<= 0` else `Chase`.

mod fsm;
mod wall_avoid;

#[cfg(test)]
mod tests;

use crate::ai::creatures::anim::CreatureAnimationController;
use crate::ai::creatures::CreatureStats;
use crate::ai::pathfinding::EnemyPathState;
use crate::ai::sensory::{normalize_angle, DifficultyLevel, PerceivableTarget};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_3, PI};

/// Sight detection ranges by difficulty (`enTYUCanSeePlayer` `SLUS_202.28` `0x001679c0`, `0x2ab330`).
pub const TYU_SEE_RANGE_MM: [f32; 4] = [0.0, 500.0, 600.0, 750.0];

/// Base HP by difficulty (`enTYUInitData` `SLUS_202.28` `0x00165000`, `0x2ab2a0`).
pub const TYU_HP: [f32; 4] = [1.0, 250.0, 400.0, 600.0];

/// Base Endurance by difficulty (`enTYUInitData` `SLUS_202.28` `0x00165000`, `0x2ab2c0`).
pub const TYU_ENDURANCE: [f32; 4] = [1.0, 100.0, 150.0, 240.0];

/// Speed scale by difficulty (`enTYUGetSpeed` `SLUS_202.28` `0x00167bf0`, `0x2ab350`).
pub const TYU_SPEED_SCALE: [f32; 4] = [0.8, 0.9, 1.0, 1.1];

/// Base movement speed in mm/s (`enTYUGetSpeed` `SLUS_202.28` `0x00167bf0`).
pub const TYU_BASE_SPEED_MM_S: f32 = 1250.0;

/// Body collision radius in mm (`enTYUInitData` `SLUS_202.28` `0x00165000`: `enSetSize(0x42c80000, ...)` = `100.0`).
pub const TYU_BODY_RADIUS_MM: f32 = 100.0;

/// Attack duration in 60 Hz ticks (`enTYUSetAttackTime` `SLUS_202.28` `0x00167c50`, `0x2ab368`).
pub const TYU_ATTACK_TIME_TICKS: [i16; 4] = [60, 40, 30, 20];

/// Hit-stop duration in 60 Hz ticks when endurance > 0 (`enTYUSetStopTime` `SLUS_202.28` `0x00167cb0`, `0x2ab378`).
pub const TYU_STOP_TIME_TICKS: [i16; 4] = [60, 40, 30, 20];

/// Knockdown duration in 60 Hz ticks when endurance <= 0 (`enTYUSetDownTime` `SLUS_202.28` `0x00167d10`, `0x2ab388`).
pub const TYU_DOWN_TIME_TICKS: [i16; 4] = [600, 500, 400, 300];

/// Death fade timer in 60 Hz ticks when not instant-death (`enTYUCtrlDown` `0x00166330` lines 804, 825, 887).
pub const TYU_DEATH_TIMER_TICKS: i16 = 300;

/// Angular turn speed per 60 Hz tick (`0x3db2b8c2 = 0.08726646` rad = 5°/tick in `enTYUCtrlStraight`/`Chase`/`Escape`).
pub const TYU_ROT_SPEED_RAD_PER_TICK: f32 = 0.087_266_46;

/// Melee attack trigger range in mm (`enTYUCanSeePlayer` `0x001679c0` line 1587).
pub const TYU_ATTACK_RANGE_MM: f32 = 150.0;

/// Melee attack half-angle cone in radians (`PI / 3 = 1.0471976`, `enTYUCanSeePlayer` `0x001679c0` line 1587).
pub const TYU_ATTACK_HALF_ANGLE_RAD: f32 = FRAC_PI_3;

/// Wall-probe ray half-length (`0x43fa0000 = 500.0` mm, `enTYUCheckNearWall` `SLUS 0x00167090:1217`
/// & `enTYUCheckWall` `0x001675f0`).
pub const TYU_WALL_PROBE_HALF_LEN_MM: f32 = 500.0;

/// Wall surface standoff distance (`0x42480000 = 50.0` mm, `enTYUCheckNearWall` `SLUS 0x00167090:1240`).
pub const TYU_WALL_OFFSET_MM: f32 = 50.0;

/// Wall bounce/pushback clearance distance (`0x42c80000 = 100.0` mm, `enTYUCheckWall` `SLUS_202.28` `0x001675f0`).
pub const TYU_WALL_PUSH_DIST_MM: f32 = 100.0;

/// Vertical ray offset used by `enTYUCheckWall` (`SLUS_202.28` `0x001675f0`: `-50.0` floor, `+50.0` ceiling).
pub const TYU_CHECK_WALL_Y_OFFSET_MM: f32 = 50.0;

/// Authentic 9-state Creeper FSM (`enTYUCtrlAutomatic` `SLUS_202.28` `0x00165220`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum TyuState {
    /// `0`: `enTYUCtrlStraight` (`0x001653f0`) — floor wander / straight crawl.
    #[default]
    Straight = 0,
    /// `1`: `enTYUCtrlChase` (`0x00165760`) — actively pursuing player.
    Chase = 1,
    /// `2`: `enTYUCtrlGathering` (`0x00165930`) — converging on tribe alert (`enCommunicateTribe(3)`).
    Gathering = 2,
    /// `3`: `enTYUCtrlEscape` (`0x00165b10`) — orthogonal escape (`player_dir + PI/2`) after attack or knockdown.
    Escape = 3,
    /// `4`: `enTYUCtrlOnWall` (`0x00165d80`) — crawling on vertical wall (`height <= player_y - 2000.0`).
    OnWall = 4,
    /// `5`: `enTYUCtrlOnCeiling` (`0x00166050`) — crawling inverted on ceiling (`rot_z = PI`).
    OnCeiling = 5,
    /// `6`: `enTYUCtrlAttack` (`0x00166200`) — ankle bite (retail attack ID `57`, proto `0x33`).
    Attack = 6,
    /// `7`: `enTYUCtrlDown` (`0x00166330`) — hit-stop, floor knockdown, or dying countdown.
    Down = 7,
    /// `8`: `enTYUCtrlDead` (`0x00166870`) — permanently dead.
    Dead = 8,
}

#[derive(Debug, Clone)]
pub struct CreeperController {
    pub id: u32,
    pub position: Vec3,
    pub yaw: f32,
    /// Wall roll angle `chara->rot[2]` (`PI - atan2(wall_nx, wall_nz)`) computed by
    /// `enTYUCheckNearWall` (`SLUS_202.28` `0x00167090:1383-1385`) when clinging to a vertical wall.
    pub wall_rot_z: f32,
    pub state: TyuState,
    /// Sub-state byte (`*(i8*)(work + 4)` in `en_tyu.c`).
    pub sub_state: i8,
    /// Placement subtype (`*(u8*)(work + 5)`: `0/2` floor, `1/3` wall, `4` ceiling, `5` dead).
    pub subtype: u8,
    /// Countdown timer in 60 Hz ticks (`work + 0x94`).
    pub timer_ticks: f32,
    /// Optional tribe gathering position (`enCommunicateTribe(3)`).
    pub gather_target: Option<Vec3>,
    /// Deterministic RNG roll `[0.0, 1.0)` for `enTYUCtrlAttack` `0.1` repeat check.
    pub attack_repeat_roll: f32,
    /// Persistent pathfinding state (`enInitPath` / `enSetPath` in `en_tyu.c`).
    pub path: EnemyPathState,
    /// Deterministic ANSI-LCG state backing `shRandF()` wander turns (`0x001653f0` / `0x00166050`).
    pub(crate) rng_state: u32,
    pub difficulty: DifficultyLevel,
    pub stats: CreatureStats,
    pub speed: f32,
    pub anim: CreatureAnimationController,
}

impl CreeperController {
    /// Create a Creeper (`TYU`, `0x202`) at Normal difficulty (`enTYUInitData` `SLUS_202.28` `0x00165000`).
    pub fn new(id: u32, position: Vec3, yaw: f32) -> Self {
        Self::new_with_difficulty(id, position, yaw, DifficultyLevel::Normal)
    }

    /// Create a Creeper (`TYU`) with exact `SLUS_202.28` difficulty tables and subtype (`0..=5`).
    pub fn new_with_subtype(
        id: u32,
        position: Vec3,
        yaw: f32,
        difficulty: DifficultyLevel,
        subtype: u8,
    ) -> Self {
        let idx = difficulty.as_index();
        let initial_state = match subtype {
            5 => TyuState::Dead,
            4 => TyuState::OnCeiling,
            1 | 3 => TyuState::OnWall,
            _ => TyuState::Straight,
        };
        let anim = if subtype == 5 {
            // `enTYUInitData` (`0x00165000` L82-85): `subtype == 5` enters `Dead` immediately
            // without calling `enTYUAnimeSet(work, 1)`, staying paused on frame `0`.
            CreatureAnimationController::new_creeper_dead()
        } else {
            // `enTYUInitData` (`0x00165000` L103): `enTYUAnimeSet(work, 1)` (`SCUTTLE` `5202`).
            CreatureAnimationController::new_creeper()
        };
        Self {
            id,
            position,
            yaw,
            wall_rot_z: 0.0,
            state: initial_state,
            sub_state: 0,
            subtype,
            timer_ticks: 0.0,
            gather_target: None,
            attack_repeat_roll: 0.5,
            path: EnemyPathState::new(yaw),
            rng_state: 0x2020_0001u32.wrapping_add(id.wrapping_mul(2654435761)),
            difficulty,
            stats: CreatureStats::new(TYU_HP[idx], TYU_ENDURANCE[idx], 0.0),
            speed: TYU_SPEED_SCALE[idx] * TYU_BASE_SPEED_MM_S,
            anim,
        }
    }

    /// Create a Creeper (`TYU`) with exact `SLUS_202.28` difficulty tables (`enTYUInitData` `0x00165000`).
    pub fn new_with_difficulty(
        id: u32,
        position: Vec3,
        yaw: f32,
        difficulty: DifficultyLevel,
    ) -> Self {
        Self::new_with_subtype(id, position, yaw, difficulty, 0)
    }

    /// Create a Creeper for retail `Enemy_List::kind` (`0x202` `enTYUInitData` `0x00165000`,
    /// `0x20c` `enTY2InitData` `0x00167ee0` with `HP/END = 1.0`, `0x20d` `enTY3InitData`
    /// `0x001683e0` with `HP/END = 8.0`) and `subtype`.
    pub fn new_for_kind_and_subtype(
        id: u32,
        position: Vec3,
        yaw: f32,
        difficulty: DifficultyLevel,
        kind: i16,
        subtype: u8,
    ) -> Self {
        let mut ctrl = Self::new_with_subtype(id, position, yaw, difficulty, subtype);
        match kind {
            0x020c => {
                let hp = if subtype == 5 { 0.0 } else { 1.0 };
                ctrl.stats = CreatureStats::new(hp, hp, 0.0);
            }
            0x020d => {
                ctrl.stats = CreatureStats::new(8.0, 8.0, 0.0);
            }
            _ => {}
        }
        ctrl
    }

    /// Authentic PS2 pitch (`rot_x`) and roll (`rot_z`) orientation in radians for wall/ceiling
    /// states (`enTYUCheckNearWall` `0x00167090:1380-1385`, `enTYUCtrlOnCeiling` `0x00166050:687-690`,
    /// `enTYUCtrlDown` `0x00166330:901-902`).
    #[must_use]
    pub fn orientation_xz(&self) -> (f32, f32) {
        match self.state {
            TyuState::OnWall => (FRAC_PI_2, self.wall_rot_z),
            TyuState::OnCeiling => (0.0, PI),
            TyuState::Down if self.sub_state < 0 => (FRAC_PI_2, PI),
            _ => (0.0, 0.0),
        }
    }

    /// Evaluates `enTYUCanSeePlayer` (`SLUS_202.28` `0x001679c0` lines 1561-1600):
    /// - `0`: not detected (always `0` on Beginner `mode == 0`)
    /// - `1`: within `TYU_SEE_RANGE_MM[mode]` -> `Chase`
    /// - `2`: within `150.0` mm and `angle_diff < PI/3` (`1.0471976`) -> `Attack`
    #[must_use]
    pub fn can_see_player(&self, target: &PerceivableTarget) -> u8 {
        if self.difficulty == DifficultyLevel::Beginner {
            return 0;
        }
        let dx = target.position.x - self.position.x;
        let dz = target.position.z - self.position.z;
        let dist = (dx * dx + dz * dz).sqrt();
        let player_dir = dx.atan2(dz);
        let angle_diff = normalize_angle(player_dir - self.yaw).abs();
        if dist < TYU_ATTACK_RANGE_MM && angle_diff < TYU_ATTACK_HALF_ANGLE_RAD {
            2
        } else if dist <= TYU_SEE_RANGE_MM[self.difficulty.as_index()] {
            1
        } else {
            0
        }
    }

    pub(crate) fn next_rand_f(&mut self) -> f32 {
        self.rng_state = self
            .rng_state
            .wrapping_mul(1_103_515_245)
            .wrapping_add(12_345);
        (((self.rng_state >> 16) & 0x7fff) as f32) / 32_768.0
    }

    pub(crate) fn turn_towards(&mut self, desired_yaw: f32, max_step: f32) {
        let diff = normalize_angle(desired_yaw - self.yaw);
        let step = diff.clamp(-max_step, max_step);
        self.yaw = normalize_angle(self.yaw + step);
        self.path.cur_angle = self.yaw;
    }

    /// Applies post-damage FSM state transitions (`enTYUCtrlDown` `SLUS_202.28` `0x00166330`
    /// lines 857–904) assuming `self.stats.health` and `self.stats.endurance` have already been
    /// reduced by the caller.
    pub fn apply_post_damage_fsm(&mut self, instant_death: bool) {
        if self.state == TyuState::Dead {
            return;
        }
        let was_elevated = matches!(self.state, TyuState::OnWall | TyuState::OnCeiling);

        if self.stats.health <= 0.0 {
            if instant_death {
                self.state = TyuState::Dead;
                self.sub_state = 0;
            } else {
                self.state = TyuState::Down;
                self.sub_state = if was_elevated { -1 } else { 2 };
                self.timer_ticks = TYU_DEATH_TIMER_TICKS as f32;
            }
            return;
        }

        let idx = self.difficulty.as_index();
        self.state = TyuState::Down;
        self.timer_ticks = if self.stats.endurance <= 0.0 {
            TYU_DOWN_TIME_TICKS[idx] as f32
        } else {
            TYU_STOP_TIME_TICKS[idx] as f32
        };
        self.sub_state = if was_elevated { -2 } else { 1 };
    }

    /// Applies weapon damage matching `enTYUCtrlDown` (`SLUS_202.28` `0x00166330` lines 857-904):
    /// reduces HP and Endurance rather than insta-killing!
    pub fn receive_damage(&mut self, ap: f32, sp: f32, instant_death: bool) {
        if self.state == TyuState::Dead {
            return;
        }
        self.stats.health = (self.stats.health - ap).max(0.0);
        self.stats.endurance = (self.stats.endurance - sp).max(0.0);
        self.stats.hp_rate = if self.stats.max_health > 0.0 {
            (self.stats.health / self.stats.max_health) * 100.0
        } else {
            0.0
        };
        self.apply_post_damage_fsm(instant_death);
    }

    /// Convenience wrapper applying a standard melee stomp/hit (`ap = 100.0, sp = 100.0`).
    pub fn receive_hit(&mut self) {
        self.receive_damage(100.0, 100.0, false);
    }
}
