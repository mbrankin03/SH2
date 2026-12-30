//! Shared `en_common.c` enemy runtime primitives (1:1 PS2/PC parity).
//!
//! # Ground Truth & Binary References
//! - **`SLUS_202.28` (`docs/decomp/slus/Enemy/en_common.c`):**
//!   - `enReduceHP` (`0x00142200`) / `sh2pc.exe` (`0x004a6160`): AP reduces BOTH HP and Endurance.
//!   - `enAddHP` (`0x00142290`) / `sh2pc.exe` (`0x004a61d0`): heal + clamp endurance to HP.
//!   - `enAddEnduranceDT` (`0x00142310`) / `sh2pc.exe` (`0x004a6270`): `min(max_endurance, health)` cap.
//!   - `enCheckDamage` (`0x001423a0`): multi-hit division `damage / hit_count`, stomp/spray/no-damage gates.
//!   - `enSetHitBack` (`0x00142630`) + `enMoveExec` (`0x00143aa0`) / `sh2pc.exe` `FUN_004aa2f0` (`0x004aa2f0`): `sp * 2.0` impulse, `* 0.5` decay at 30 Hz.
//!   - `enGetPlace` (`0x00141d20`), `enSetHP` (`0x001420c0`), `enSetSize` (`0x001426e0`), `enCheckSleepIn`/`Out` (`0x00142950`/`0x001429f0`): extracted to [`super::sizing_and_sleep`].
//!   - `enSetCommunication` (`0x00146d80`) & `enCommunicateTribe` (`0x00146e40`): extracted to [`super::tribe_comm`].

pub use super::sizing_and_sleep::{
    apply_stage_hp_multipliers, en_check_sleep_in, en_check_sleep_out, EnemySize, StagePlace,
    EN_SLEEP_IN_DIST_MM, EN_SLEEP_OUT_DIST_MM,
};
pub use super::tribe_comm::{TribeAlert, TribeCommunicationBus, MAX_TRIBE_COMM_SLOTS};

use super::EnemySpecies;
use crate::combat::attack_list::HyperSprayColor;
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// Native PS2/PC enemy task update rate in Hz.
///
/// - PS2 `enMoveExec` (`SLUS_202.28` `0x00143aa0`) computes `shGetDT() * 30.0`; `enExecTask`
///   (`0x001413f0`) has no `30.0` literal — its 30 Hz cadence comes from `shSetDF(2)` (`0x00220170`,
///   `gamemain.c:61,74`).
/// - Retail PC `FUN_004aa2f0` (`0x004aa2f0`) calls `FUN_00447830()` `* 30.0` (not `shGetDT()`);
///   its 30 Hz gameplay limiter is `FUN_004f6ce0` (`0x004f6ce0`, `docs/04_PROTOTYPE_ROSETTA_STONE.md`).
pub const PS2_ENEMY_TICK_HZ: f32 = 30.0;

/// Dynamic combat and health statistics for an enemy creature (`en_common.c`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreatureStats {
    /// Current HP (`chara + 0x164` / `sh2pc +0x13c`).
    pub health: f32,
    /// Maximum HP (`chara + 0x168` / `sh2pc +0x140`).
    pub max_health: f32,
    /// Cached HP percentage `0.0..=100.0` (`chara + 0x16c` / `sh2pc +0x144`), used for walk speed scaling.
    pub hp_rate: f32,
    /// Current stagger endurance (`work + 0x40` / `sh2pc +0x44`).
    pub endurance: f32,
    /// Maximum stagger endurance (`work + 0x44` / `sh2pc +0x48`).
    pub max_endurance: f32,
    /// Rate at which endurance recovers per second (`enAddEnduranceDT` `0x00142310`).
    pub endurance_recovery_rate: f32,
    /// Downed duration counter (seconds remaining).
    pub down_timer: f32,
    /// Flinch stagger timer (seconds remaining), derived from the resolved flinch or breakout
    /// `AnimationClip::duration_seconds()`.
    /// On PS2 (`en{SCU,MKN,NSE}CtrlDamage` `0x00162bf0`/`0x001558a0`/`0x00158750`,
    /// `enPAPCtrlDamage` `0x0015b640`), `Damage` exits on
    /// `*(int *)(work + 0x14) == -1 && hitback_speed == 0.0` (`work + 0x50` on PS2 `SLUS_202.28`
    /// vs `work + 0x54` on retail PC `sh2pc.exe` `FUN_004b78f0` `0x004b78f0`, `+0x04` offset shift).
    pub flinch_timer: f32,
    /// Consecutive-frame hit counter for multi-hit damage division (`work + 0x08` in `enCheckDamage` `0x001423a0`).
    pub multi_hit_count: u8,
    /// Last attack ID that damaged this enemy (`work + 0x09` in `enCheckDamage` `0x001423a0`).
    pub last_damage_attack_id: u16,
    /// Invulnerability / no-damage flag (`chara + 0x170 & 0x40`, `enFlagSetNoDamage` `0x00142fb0`).
    pub no_damage: bool,
    /// Normalized XZ hitback impulse direction (`work + 0x48`, `work + 0x4c` in `enSetHitBack` `0x00142630`).
    pub hitback_dir: [f32; 2],
    /// Remaining hitback impulse speed in mm (`work + 0x50` in `enSetHitBack` `0x00142630`, `sp * 2.0`).
    pub hitback_speed: f32,
}

impl CreatureStats {
    /// Create a new `CreatureStats` (`enSetHP` `0x001420c0`).
    pub fn new(health: f32, endurance: f32, endurance_recovery_rate: f32) -> Self {
        Self {
            health,
            max_health: health,
            hp_rate: if health > 0.0 { 100.0 } else { 0.0 },
            endurance,
            max_endurance: endurance,
            endurance_recovery_rate,
            down_timer: 0.0,
            flinch_timer: 0.0,
            multi_hit_count: 0,
            last_damage_attack_id: 0,
            no_damage: false,
            hitback_dir: [0.0, 0.0],
            hitback_speed: 0.0,
        }
    }

    /// Create a new `CreatureStats` applying `enSetHP` (`0x001420c0`) stage multipliers for `species`.
    pub fn new_for_stage(
        species: EnemySpecies,
        base_health: f32,
        base_endurance: f32,
        endurance_recovery_rate: f32,
        place: StagePlace,
    ) -> Self {
        let (hp, end) = apply_stage_hp_multipliers(species, base_health, base_endurance, place);
        Self::new(hp, end, endurance_recovery_rate)
    }

    /// Recompute `hp_rate = (health / max_health) * 100.0` (`enReduceHP` `0x00142200`).
    #[inline]
    fn refresh_hp_rate(&mut self) {
        self.hp_rate = if self.max_health > 0.0 {
            (self.health / self.max_health) * 100.0
        } else {
            0.0
        };
    }

    /// Recover endurance by `rate * dt`, clamped to `min(max_endurance, health)`
    /// (`enAddEnduranceDT`, `SLUS_202.28` `0x00142310` / `sh2pc.exe` `0x004a6270`).
    pub fn add_endurance_dt(&mut self, rate: f32, dt: f32) {
        let next = (self.endurance + rate * dt)
            .min(self.max_endurance)
            .min(self.health);
        self.endurance = next.max(0.0);
    }

    /// Heal enemy HP and reset endurance to `min(max_endurance, health)`
    /// (`enAddHP`, `SLUS_202.28` `0x00142290` / `sh2pc.exe` `0x004a61d0`).
    pub fn add_hp(&mut self, delta: f32) -> f32 {
        self.health = (self.health + delta).min(self.max_health).max(0.0);
        self.endurance = self.max_endurance.min(self.health);
        self.refresh_hp_rate();
        self.health
    }

    /// Update recovery and stagger timers (`enAddEnduranceDT` `0x00142310`).
    pub fn update(&mut self, dt: f32) {
        if self.health <= 0.0 {
            return;
        }

        if self.flinch_timer > 0.0 {
            self.flinch_timer = (self.flinch_timer - dt).max(0.0);
        }

        if self.down_timer > 0.0 {
            self.down_timer = (self.down_timer - dt).max(0.0);
        } else if self.endurance_recovery_rate > 0.0 {
            self.add_endurance_dt(self.endurance_recovery_rate, dt);
        }
    }

    /// Reset consecutive-frame multi-hit counter when a frame has no incoming damage
    /// (`enCheckDamage` `SLUS_202.28` `0x001423a0` line 806).
    #[inline]
    pub fn reset_multi_hit_if_idle(&mut self) {
        self.multi_hit_count = 0;
    }

    /// Validate and scale incoming attack damage per `enCheckDamage` (`SLUS_202.28` `0x001423a0`).
    ///
    /// - Returns `None` if `raw_ap <= 0.0`, `no_damage` is set, a stomp/kick (`31..=40` retail)
    ///   targets a standing enemy, or White/Yellow Hyper Spray (`8 | 9`) hits a boss.
    /// - Otherwise increments `multi_hit_count` (`work + 0x08`) and returns
    ///   `Some(raw_ap / multi_hit_count as f32)` so multi-frame weapons (Chainsaw, Great Knife)
    ///   diminish per consecutive hit frame exactly as on PS2/PC.
    pub fn check_damage(
        &mut self,
        species: EnemySpecies,
        attack_id: u16,
        raw_ap: f32,
        is_downed: bool,
        spray_color: Option<HyperSprayColor>,
    ) -> Option<f32> {
        if raw_ap <= 0.0 {
            self.multi_hit_count = 0;
            return None;
        }
        if self.no_damage {
            return None;
        }

        // Retail PC `sh2_attack_list` finish kicks/stomps are IDs 31..=40 (`0x1f..=0x28`,
        // shifted +6 from prototype `0x19..=0x22`, `sh2pc.exe` `0x004a6330`).
        let is_finish_attack = (31..=40).contains(&attack_id);
        if is_finish_attack && !is_downed {
            return None;
        }

        // Friendly-fire species immunities (`enCheckDamage` `SLUS_202.28` `0x001423a0` lines 812–813 /
        // `sh2pc.exe` `0x004a92ee` lines 6915–6916):
        // - Lying Figure (`type 1`, SCU) is immune to acid spray (`0x24` proto / `0x2a` = `42` retail).
        // - Creeper (`type 3`, TYU) is immune to creeper bite (`0x33` proto / `0x39` = `57` retail).
        if (species == EnemySpecies::LyingFigure && attack_id == 42)
            || (species == EnemySpecies::Creeper && attack_id == 57)
        {
            return None;
        }

        // Hyper Spray (`8 | 9`) vs bosses: White (0) and Yellow (1) have no effect
        // (`enCheckDamage` `0x001423a0` lines 814–822).
        if matches!(attack_id, 8 | 9) {
            let is_regular = matches!(
                species,
                EnemySpecies::LyingFigure
                    | EnemySpecies::Mannequin
                    | EnemySpecies::Nurse
                    | EnemySpecies::Creeper
                    | EnemySpecies::RoomInsect
                    | EnemySpecies::AbstractDaddy
            );
            if !is_regular {
                if let Some(color) = spray_color {
                    if !color.affects_bosses() {
                        return None;
                    }
                }
            }
        }

        self.multi_hit_count = self.multi_hit_count.saturating_add(1).max(1);
        self.last_damage_attack_id = attack_id;
        Some(raw_ap / f32::from(self.multi_hit_count))
    }

    /// Apply validated damage to BOTH HP and Endurance (`enReduceHP` `SLUS_202.28` `0x00142200` /
    /// `sh2pc.exe` `0x004a6160`).
    ///
    /// Returns remaining endurance.
    pub fn reduce_hp(&mut self, damage: f32) -> f32 {
        self.health = (self.health - damage).max(0.0);
        self.endurance = (self.endurance - damage).max(0.0);
        self.refresh_hp_rate();
        self.endurance
    }

    /// Initialize knockback impulse from attack `sp` (`sh2_attack_list +0x08`) and attack vector
    /// (`enSetHitBack`, `SLUS_202.28` `0x00142630`).
    ///
    /// Normalizes `(attack_dir.x, attack_dir.z)` and sets `hitback_speed = sp * 2.0`.
    pub fn set_hit_back(&mut self, attack_dir_xz: [f32; 2], sp: f32) {
        let len =
            (attack_dir_xz[0] * attack_dir_xz[0] + attack_dir_xz[1] * attack_dir_xz[1]).sqrt();
        if len > 1e-4 {
            self.hitback_dir = [attack_dir_xz[0] / len, attack_dir_xz[1] / len];
        } else {
            self.hitback_dir = [0.0, 0.0];
        }
        self.hitback_speed = (sp * 2.0).max(0.0);
    }

    /// Advance hitback impulse by `dt` seconds at the PS2 30 Hz decay rate (`enMoveExec`,
    /// `SLUS_202.28` `0x00143aa0` lines 2113–2140), returning XZ displacement in mm.
    ///
    /// Uses exact telescoping `prev - next` (`next = prev * 0.5_f32.powf(steps)`, `steps = dt * 30.0`),
    /// clamped to `(body_radius_mm - 50.0).max(0.0) * steps` (note: pre-existing `.max(0.0)` guard is
    /// not present in `SLUS_202.28` `enMoveExec`), zeroing once `< 1.0`.
    /// - **PC drift (`sh2pc.exe` `FUN_004aa2f0` `0x004aa2f0` lines 7704–7720):** keeps `*= 0.5` and
    ///   `< 1.0` zeroing (`7714–7719`) at 30 Hz, but removes the `(body_radius_mm - 50.0)` per-tick
    ///   hitback clamp (`FUN_004a7460` `0x004a7460`, lines 5275–5311, called at 7748/7768, is PC's
    ///   general post-movement raycast wall check at 7721–7777 replacing PS2 `enSetHitColumn`, not
    ///   solely a hitback-clamp replacement).
    /// - **Sub-step edge cases:** Let `M = (body_radius_mm - 50.0).max(0.0)`.
    ///   - Intermediate clamp: for `v0 ∈ (1.7071*M, 2.4142*M)`, only the first 60 Hz half-step clamps
    ///     (up to `~8.6%` less at `2.0*M`; both unclamped and fully clamped match 1×30 Hz).
    ///   - Lag-spike overshoot: e.g. `dt = 2/30`, `v0 = 250.0`, `M = 100.0` moves `187.5` mm vs PS2
    ///     2×30 Hz `162.5` mm (`+15.4%`).
    ///   - Tail cutoff: for `1.0 <= v0 < 2^(30/hz)`, a sub-step drops `< 1.0` early (worst-case tail
    ///     loss `0.293` mm at 60 Hz, `0.405` at 120 Hz, `0.422` at 144 Hz, `0.455` at 240 Hz).
    pub fn step_hit_back(&mut self, body_radius_mm: f32, dt: f32) -> Vec3 {
        if self.hitback_speed <= 0.0 || !dt.is_finite() || dt <= 0.0 {
            return Vec3::ZERO;
        }
        let steps = (dt * PS2_ENEMY_TICK_HZ).max(0.0);
        if !steps.is_finite() {
            return Vec3::ZERO;
        }
        let prev = self.hitback_speed;
        self.hitback_speed *= 0.5_f32.powf(steps);
        let raw_step = prev - self.hitback_speed;
        let max_step = (body_radius_mm - 50.0).max(0.0) * steps;
        let step = raw_step.min(max_step);
        let disp = Vec3::new(self.hitback_dir[0] * step, 0.0, self.hitback_dir[1] * step);
        if self.hitback_speed < 1.0 {
            self.hitback_speed = 0.0;
        }
        disp
    }

    /// Process incoming attack (`ap` reduces BOTH HP & Endurance per `enReduceHP` `0x00142200`;
    /// `sp` drives hitback `sp * 2.0` per `enSetHitBack` `0x00142630`).
    ///
    /// Returns `true` if the blow knocks the creature down or kills it.
    pub fn take_damage(&mut self, ap: f32, sp: f32, random_roll: f32) -> bool {
        self.take_damage_directed(ap, sp, [0.0, 0.0], random_roll)
    }

    /// Authentic PS2 probabilistic knockdown check (`enSCUCtrlDamage` `0x00162bf0`,
    /// `enMKNCtrlDamage` `0x001558a0`, `enNSECtrlDamage` `0x00158750`):
    /// `endurance <= 0.0 || (endurance < 100.0 && random_roll > endurance * 0.002 + 0.8)`.
    #[inline]
    pub fn should_knockdown(&self, random_roll: f32) -> bool {
        self.endurance <= 0.0
            || (self.endurance < 100.0 && random_roll > self.endurance * 0.002 + 0.8)
    }

    /// Directed variant of [`Self::take_damage`] recording knockback direction for `enSetHitBack`.
    ///
    /// Callers must initialize `flinch_timer` from their species' resolved flinch
    /// `AnimationClip::duration_seconds()` when this returns `false` and `health > 0.0`.
    pub fn take_damage_directed(
        &mut self,
        ap: f32,
        sp: f32,
        attack_dir_xz: [f32; 2],
        random_roll: f32,
    ) -> bool {
        self.reduce_hp(ap);
        if sp > 0.0 {
            self.set_hit_back(attack_dir_xz, sp);
        }

        if self.health <= 0.0 {
            return true;
        }

        // PS2 knockdown check: `endurance <= 0.0 || (endurance < 100.0 && roll > endurance * 0.002 + 0.8)`
        // (`enSCUCtrlDamage` `0x00162bf0`, `enMKNCtrlDamage` `0x001558a0`, `enNSECtrlDamage` `0x00158750`).
        if self.should_knockdown(random_roll) {
            self.down_timer = 8.0;
            true
        } else {
            false
        }
    }
}
