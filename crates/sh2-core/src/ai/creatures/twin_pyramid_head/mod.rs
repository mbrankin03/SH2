//! Twin Pyramid Heads (`chr/oni`, kind `0x209`, internal type `0x05`) paired boss AI (1:1 PS2/PC parity).
//!
//! # Ground Truth:
//! - PS2 prototype (`SLUS_202.28`, `docs/decomp/slus/Enemy/en_oni.c`):
//!   - `0x00228b00` `enONIInitData` — links twin partners (`partner_ptr`, `twin_idx`), sets `variant = 2`.
//!   - `0x00228dd0` `enONICtrlAutomatic` — 11-state dispatch (`0x0034c830`), `+200.0/s` endurance regen after slow timer.
//!   - `0x00229500` `Chase`, `0x002297b0` `BothAttack` (60° flanking pincer at 2500 mm, `6/5` = `1.2x` Q12 speed),
//!     `0x00229cf0` `Wait`, `0x0022a120` `Attack` (`0x31` SLUS / `0x37` PC), `0x0022a2f0` `Attack3` (`0x32` SLUS / `0x38` PC, `((rand>>12)&3)+2` loops),
//!     `0x0022ac80` `Suicide` (`suicide_point[0..1]` -> `_DAT_0112646c |= 8`).
//!   - `0x0022bcd0` `enONIGetWalkSpeed` — computes Q12 animation playback speed (`rate * 4096.0`).
//! - Retail PC (`sh2pc.exe`) drift:
//!   - Attack IDs (`+6` shift): Spear thrust `0x37` (`0x004be330`), Spear spin `0x38` (`0x004be4f0`).
//!   - HP (`0x004bc2e0`): `[1200, 5000, 9000, 20000, 30000]`, Endurance: `[300, 500, 1300, 1500, 2000]`.
//!   - Survival countdown timer (`0x004bc425`): `[60, 180, 300, 3600, 3600]` seconds × pair count.
//!   - Partner separation for `Attack3` spin (`0x004bcb40`): `750.0 -> 1100.0` mm.
//!   - Shared HP overflow (`0x004bc8b0`): `0.5x -> 0.75x`.

mod both_attack;
mod fsm;

use crate::ai::creatures::{xz_dist, CreatureStats};
use crate::ai::pathfinding::EnemyPathState;
use crate::ai::sensory::{normalize_angle, DifficultyLevel};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_PI_4, FRAC_PI_6};

/// Retail PC Twin Pyramid Head HP per twin (`sh2pc 0x004bc2e0`).
pub const ONI_HP_PC: [f32; 5] = [1200.0, 5000.0, 9000.0, 20_000.0, 30_000.0];
/// Retail PC Twin Pyramid Head endurance (`sh2pc 0x004bc2e0`).
pub const ONI_ENDURANCE_PC: [f32; 5] = [300.0, 500.0, 1300.0, 1500.0, 2000.0];
/// Retail PC walk speed multipliers (`sh2pc 0x004bc0a0`).
pub const ONI_WALK_SPEED_MULT_PC: [f32; 5] = [0.6, 0.8, 1.0, 1.0, 1.0];
/// Retail PC rotation speed multipliers (`sh2pc 0x004bc1e0`, × `0.05235988` rad/tick).
pub const ONI_ROT_SPEED_MULT_PC: [f32; 5] = [0.5, 0.7, 1.0, 1.2, 1.5];
/// Retail PC slow-timer ticks before `+200.0/s` endurance recovery (`sh2pc 0x004bc220`).
pub const ONI_SLOW_TIME_PC: [f32; 5] = [180.0, 90.0, 60.0, 40.0, 30.0];
/// Retail PC attack speed multipliers (`enONIGetAttackSpeed` `sh2pc 0x004bc110`).
pub const ONI_ATTACK_SPEED_MULT_PC: [f32; 5] = [0.75, 0.8, 1.0, 1.0, 1.0];
/// Retail PC survival countdown in seconds per twin (`sh2pc 0x004bc425`: 60/180/300/3600/3600 s).
pub const ONI_SURVIVAL_TIMER_SEC_PC: [f32; 5] = [60.0, 180.0, 300.0, 3600.0, 3600.0];

/// Retail PC spear attack IDs (`+6` over SLUS `0x31`/`0x32`).
pub const ONI_ATTACK_ID_SPEAR_THRUST_PC: u16 = 0x37;
pub const ONI_ATTACK_ID_SPEAR_SPIN_PC: u16 = 0x38;
/// Partner separation required for `Attack3` spin (`sh2pc 0x004bcb40`; SLUS was `750.0`).
pub const ONI_SPIN_PARTNER_SEP_PC_MM: f32 = 1100.0;
/// Shared HP overflow transfer ratio to partner (`sh2pc 0x004bc8b0`; SLUS was `0.5`).
pub const ONI_SHARED_OVERFLOW_PC: f32 = 0.75;

/// Twin Pyramid Head suicide center coordinates & target yaws (`suicide_point[2]` `SLUS 0x0034c7b0`).
pub const ONI_SUICIDE_POINTS: [(Vec3, f32); 2] = [
    (Vec3::new(-19_344.45, 0.0, 21_723.15), -FRAC_PI_6),
    (Vec3::new(-19_622.8, 0.0, 22_746.35), FRAC_PI_4),
];

/// Compute authentic spin loop count `2..=5` (`((shRandI() >> 12) & 3) + 2` in `enONICtrlAttack3` `SLUS 0x0022a2f0`).
#[inline]
pub const fn roll_oni_spin_loops(rand_bits: u32) -> u8 {
    (((rand_bits >> 12) & 3) + 2) as u8
}

/// Twin Pyramid Head state enum matching `0x0034c830` (`enONICtrlAutomatic` `SLUS 0x00228dd0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[repr(u8)]
pub enum OniState {
    Wander = 0,
    #[default]
    Chase = 1,
    BothAttack = 2,
    Wait = 3,
    Berserk = 4,
    Attack = 5,
    Attack3 = 6,
    Damage = 7,
    Confuse = 8,
    Suicide = 9,
    Dead = 10,
}

/// Snapshot of partner twin state passed during paired coordination (`partner_ptr` at `work+0xa8`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TwinPartnerSnapshot {
    pub position: Vec3,
    pub state: OniState,
    pub sub_state: u8,
    pub player_dist: f32,
    pub is_dead: bool,
}

/// Twin Pyramid Head AI controller (`en_oni.c`, kind `0x209`).
#[derive(Debug, Clone)]
pub struct TwinPyramidHeadController {
    pub id: u32,
    pub position: Vec3,
    pub yaw: f32,
    /// `0` = first twin, `1` = second twin (`work+0xa0`).
    pub twin_idx: usize,
    /// `0` = normal, `1` = berserk/labyrinth, `2` = twin boss (`work+0x05`).
    pub variant: u8,
    /// `true` for passive `enONICtrlEvent` (`sub_type == 0x0f`, `enONIInitData` `0x00228b00:100-108`).
    pub is_event_actor: bool,
    pub state: OniState,
    pub sub_state: u8,
    pub stats: CreatureStats,
    /// Q12 animation playback speed (`*(i16*)(work + 0xc)`, `4096 = 1.0x`, `enONIGetWalkSpeed` `0x0022bcd0`).
    pub anim_speed_q12: i16,
    /// Set by animation driver when current clip/loop finishes (`*(i32*)(work + 0x14) == -1`).
    pub anim_finished: bool,
    /// Root-motion forward displacement in mm for the current tick.
    pub root_motion_mm: f32,
    pub slow_timer_ticks: f32,
    pub confuse_timer_ticks: f32,
    /// Number of spin loops (`2..=5`) for `Attack3` (`work+0xa4`).
    pub spin_loops_remaining: u8,
    /// Deterministic RNG bits passed into [`roll_oni_spin_loops`] (`enONICtrlAttack3` `0x0022a2f0`).
    pub spin_loop_rand_bits: u32,
    /// Retail PC survival countdown timer (`0x0094e520`).
    pub survival_timer_sec: f32,
    pub active_attack_id: Option<u16>,
    /// Obstacle-avoidance pathfinding state (`enInitPath` `0x00144aa0` / `enSetPath` `0x00144ae0`).
    pub path: EnemyPathState,
    /// Loop count accumulated while waiting in `BothAttack` `sub_state == 4`
    /// (`*(byte*)(work + 0xb)` in `enONICtrlBothAttack` `SLUS_202.28` `0x002297b0`, `en_oni.c:557`).
    pub both_attack_wait_loops: u8,
    /// Set when both twins reach `Suicide` `sub_state == 4` (`_DAT_0112646c |= 8`).
    pub suicide_cutscene_ready: bool,
}

impl TwinPyramidHeadController {
    /// Construct a Twin Pyramid Head controller (`enONIInitData` `SLUS 0x00228b00` / `sh2pc 0x004bc2e0`).
    pub fn new(
        id: u32,
        position: Vec3,
        yaw: f32,
        twin_idx: usize,
        difficulty: DifficultyLevel,
    ) -> Self {
        let idx = difficulty.as_index();
        Self {
            id,
            position,
            yaw: normalize_angle(yaw),
            twin_idx: twin_idx.min(1),
            variant: 2,
            is_event_actor: false,
            state: OniState::Chase,
            sub_state: 0,
            stats: CreatureStats::new(ONI_HP_PC[idx], ONI_ENDURANCE_PC[idx], 200.0),
            anim_speed_q12: 4096,
            anim_finished: false,
            root_motion_mm: 0.0,
            slow_timer_ticks: 0.0,
            confuse_timer_ticks: 0.0,
            spin_loops_remaining: 0,
            spin_loop_rand_bits: 0,
            survival_timer_sec: ONI_SURVIVAL_TIMER_SEC_PC[idx],
            active_attack_id: None,
            path: EnemyPathState::new(yaw),
            both_attack_wait_loops: 0,
            suicide_cutscene_ready: false,
        }
    }

    /// Construct with explicit `enONIInitData` (`SLUS 0x00228b00:76-115`) `sub_type`:
    /// `0x0d` = dead/downed (`OniState::Dead`, `HP = 0`), `6` = Twin boss (`variant = 2`),
    /// `0x0f` = passive event (`is_event_actor = true`, `HP = 1_000_000.0`), other (`0`) =
    /// invincible Labyrinth roaming (`variant = 0`, `OniState::Wander`, `HP = 1_000_000.0`).
    pub fn new_with_subtype(
        id: u32,
        position: Vec3,
        yaw: f32,
        twin_idx: usize,
        sub_type: i16,
        difficulty: DifficultyLevel,
    ) -> Self {
        let mut ctrl = Self::new(id, position, yaw, twin_idx, difficulty);
        let idx = difficulty.as_index();
        match sub_type {
            6 => {}
            0x0d => {
                ctrl.variant = 0;
                ctrl.state = OniState::Dead;
                ctrl.stats = CreatureStats::new(0.0, ONI_ENDURANCE_PC[idx], 0.0);
            }
            0x0f => {
                ctrl.variant = 0;
                ctrl.is_event_actor = true;
                ctrl.state = OniState::Wander;
                ctrl.stats = CreatureStats::new(1_000_000.0, ONI_ENDURANCE_PC[idx], 200.0);
            }
            _ => {
                ctrl.variant = 0;
                ctrl.state = OniState::Wander;
                ctrl.stats = CreatureStats::new(1_000_000.0, ONI_ENDURANCE_PC[idx], 200.0);
            }
        }
        ctrl
    }

    /// Snapshot this twin's state for its partner.
    pub fn snapshot(&self, player_pos: Vec3) -> TwinPartnerSnapshot {
        TwinPartnerSnapshot {
            position: self.position,
            state: self.state,
            sub_state: self.sub_state,
            player_dist: xz_dist(self.position, player_pos),
            is_dead: self.stats.health <= 0.0,
        }
    }

    /// Endurance-modulated speed scale (`enONIGetSpeed` `SLUS 0x0022bc90`): `(end/max)*0.75 + 0.25`.
    pub fn speed_scale(&self) -> f32 {
        let ratio = if self.stats.max_endurance > 0.0 {
            (self.stats.endurance / self.stats.max_endurance).clamp(0.0, 1.0)
        } else {
            1.0
        };
        ratio * 0.75 + 0.25
    }

    /// Evaluate `enONICanSeePlayer` (`SLUS 0x0022b520` / `sh2pc 0x004bcb40`).
    pub fn can_see_player(&self, target_pos: Vec3, partner: Option<TwinPartnerSnapshot>) -> u8 {
        if let Some(p) = partner {
            if matches!(p.state, OniState::Attack | OniState::Attack3) {
                return 1;
            }
        }
        let dx = target_pos.x - self.position.x;
        let dz = target_pos.z - self.position.z;
        let dist = xz_dist(self.position, target_pos);
        let ang = normalize_angle(dx.atan2(dz) - self.yaw).abs();

        let partner_far =
            partner.is_none_or(|p| xz_dist(self.position, p.position) > ONI_SPIN_PARTNER_SEP_PC_MM);
        let in_inner_arena = self.position.x > -22_100.0
            && self.position.x < -17_900.0
            && self.position.z > 19_500.0
            && self.position.z < 24_500.0;

        if self.variant == 2 && dist < 1100.0 && partner_far && in_inner_arena {
            return 4;
        }
        if dist < 1250.0 && ang < 0.174_532_92 {
            return 2;
        }
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::sensory::PerceivableTarget;

    #[test]
    fn test_twin_ph_paired_flanking_spin_roll_and_shared_hp_overflow() {
        assert_eq!(roll_oni_spin_loops(0), 2);
        assert_eq!(roll_oni_spin_loops(3 << 12), 5);

        let mut t0 = TwinPyramidHeadController::new(
            1,
            Vec3::new(-20_000.0, 0.0, 20_000.0),
            0.0,
            0,
            DifficultyLevel::Normal,
        );
        let mut t1 = TwinPyramidHeadController::new(
            2,
            Vec3::new(-20_000.0, 0.0, 23_000.0),
            0.0,
            1,
            DifficultyLevel::Normal,
        );
        let player = PerceivableTarget::new(Vec3::new(-20_000.0, 0.0, 20_800.0), 0.0, true, false);

        let s0 = t0.snapshot(player.position);
        t1.update(&player, Some(s0), DifficultyLevel::Normal, 1.0 / 60.0);
        assert_eq!(t1.state, OniState::BothAttack);

        t0.stats.health = 100.0;
        let overflow = t0.receive_hit(500.0, 0x05, false, 0, DifficultyLevel::Normal);
        assert!((overflow - 300.0).abs() < 1e-3);
    }
}
