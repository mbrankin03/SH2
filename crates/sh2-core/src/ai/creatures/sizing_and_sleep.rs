//! Stage scaling, collision cylinder sizes, and outdoor sleep culling (`en_common.c`).
//!
//! # Ground Truth & Binary References
//! - **`SLUS_202.28` (`docs/decomp/slus/Enemy/en_common.c`):**
//!   - `enGetPlace` (`0x00141d20`): stage index -> place tier `0..=5`.
//!   - `enSetHP` (`0x001420c0`) / `sh2pc.exe` (`0x004a5fe0`): stage HP/Endurance multipliers.
//!   - `enSetSize` (`0x001426e0`) + `enSetHitColumn` (`0x001440c0`) + `EnBattleCollisionRate` (`0x002a9bf0`).
//!   - `enCheckSleepIn` (`0x00142950`, `15000.0` mm) & `enCheckSleepOut` (`0x001429f0`, `7500.0` mm).

use super::EnemySpecies;
use serde::{Deserialize, Serialize};

/// Outdoor sleep-in culling distance in PS2 world mm (`enCheckSleepIn`, `SLUS_202.28` `0x00142950`).
pub const EN_SLEEP_IN_DIST_MM: f32 = 15_000.0;

/// Outdoor sleep-out wake distance in PS2 world mm (`enCheckSleepOut`, `SLUS_202.28` `0x001429f0`).
pub const EN_SLEEP_OUT_DIST_MM: f32 = 7_500.0;

/// Stage progression tier returned by `enGetPlace` (`SLUS_202.28` `0x00141d20`).
///
/// Maps `stage + 0x24` (`9..=13`) to tiers `1..=5`; all other stages return `0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum StagePlace {
    /// Default / early stages (`enGetPlace() == 0`).
    #[default]
    Default = 0,
    /// Stage 9 (`enGetPlace() == 1`).
    Stage9 = 1,
    /// Stage 10 (`enGetPlace() == 2`): SCU/MKN/NSE HP × 1.5.
    Stage10 = 2,
    /// Stage 11 (`enGetPlace() == 3`): SCU/MKN/NSE HP × 1.5, Endurance × 1.2.
    Stage11 = 3,
    /// Stage 12 (`enGetPlace() == 4`): SCU/MKN/NSE HP × 2.0, Endurance × 1.5.
    Stage12 = 4,
    /// Stage 13 (`enGetPlace() == 5`): SCU/MKN/NSE HP × 2.0, Endurance × 1.5.
    Stage13 = 5,
}

impl StagePlace {
    /// Convert raw `stage + 0x24` stage ID to `StagePlace` (`enGetPlace` `0x00141d20`).
    pub const fn from_stage_id(stage_id: i32) -> Self {
        match stage_id {
            9 => Self::Stage9,
            10 => Self::Stage10,
            11 => Self::Stage11,
            12 => Self::Stage12,
            13 => Self::Stage13,
            _ => Self::Default,
        }
    }
}

/// Apply `enSetHP` (`SLUS_202.28` `0x001420c0` / `sh2pc.exe` `0x004a5fe0`) stage multipliers.
///
/// Only Lying Figure (`SCU`, type 1), Mannequin (`MKN`, type 2), and Bubble Head Nurse (`NSE`, type 6)
/// receive stage scaling:
/// - `Stage10` (`place == 2`): `(hp * 1.5, end)`
/// - `Stage11` (`place == 3`): `(hp * 1.5, end * 1.2)`
/// - `Stage12` / `Stage13` (`place == 4 | 5`): `(hp * 2.0, end * 1.5)`
///
/// Note: Retail PC `sh2pc.exe` (`0x004a5fe0`) additionally applies a small random variance to
/// SCU/MKN/NSE/ARM spawns via `thunk_FUN_00448770`; deterministic base values match both binaries.
pub fn apply_stage_hp_multipliers(
    species: EnemySpecies,
    base_hp: f32,
    base_endurance: f32,
    place: StagePlace,
) -> (f32, f32) {
    if !matches!(
        species,
        EnemySpecies::LyingFigure | EnemySpecies::Mannequin | EnemySpecies::Nurse
    ) {
        return (base_hp, base_endurance);
    }

    match place {
        StagePlace::Stage10 => (base_hp * 1.5, base_endurance),
        StagePlace::Stage11 => (base_hp * 1.5, base_endurance * 1.2),
        StagePlace::Stage12 | StagePlace::Stage13 => (base_hp * 2.0, base_endurance * 1.5),
        StagePlace::Default | StagePlace::Stage9 => (base_hp, base_endurance),
    }
}

/// Authentic collision/eye cylinder dimensions from `enSetSize` (`SLUS_202.28` `0x001426e0`).
///
/// All units are PS2 world millimeters (mm).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EnemySize {
    /// Body collision radius (`work + 0x6c` / `0x70`).
    pub radius: f32,
    /// Cylinder height (`work + 0x74` / `0x78`).
    pub height: f32,
    /// Center Y offset from feet (`work + 0x7c` / `0x80`, written to `chara + 0xa8`).
    pub center_y: f32,
    /// Eye Y offset from feet (`work + 0x84` / `0x88`, written to `chara + 0xa4`).
    pub eye_y: f32,
}

impl EnemySize {
    /// Construct an `EnemySize` matching `enSetSize(radius, height, center_y, eye_y)`.
    pub const fn new(radius: f32, height: f32, center_y: f32, eye_y: f32) -> Self {
        Self {
            radius,
            height,
            center_y,
            eye_y,
        }
    }

    /// Standing / default `enSetSize` table extracted from `SLUS_202.28` `en*InitData`.
    pub const fn standing_for(species: EnemySpecies) -> Self {
        match species {
            // `enSCUInitData` 0x001603b0: 0x43160000, 0x44480000, 0x443b8000, 0x443b8000
            EnemySpecies::LyingFigure => Self::new(150.0, 800.0, 750.0, 750.0),
            // `enMKNInitData` 0x00153410: 0x43160000, 0x44480000, 0x443b8000, 0x443b8000
            EnemySpecies::Mannequin => Self::new(150.0, 800.0, 750.0, 750.0),
            // `enNSEInitData` 0x001577b0: 0x43160000, 0x44480000, 0x443b8000, 0x443b8000
            EnemySpecies::Nurse => Self::new(150.0, 800.0, 750.0, 750.0),
            // `enTYUInitData` 0x00165000: 0x42c80000, 0x43160000, 0x42960000, 0x42c80000
            EnemySpecies::Creeper => Self::new(100.0, 150.0, 75.0, 100.0),
            // `enREDInitData` 0x0015d410: 0x43160000, 0x44610000, 0x44480000, 0x44548000
            EnemySpecies::PyramidHead => Self::new(150.0, 900.0, 800.0, 850.0),
            // `enONIInitData` 0x00228b00: 0x437a0000, 0x44610000, 0x44480000, 0x44548000
            EnemySpecies::TwinPyramidHead => Self::new(250.0, 900.0, 800.0, 850.0),
            // `enPAPInitData` 0x0015a060: 0x43c80000, 0x44228000, 0x44160000, 0x44228000
            EnemySpecies::AbstractDaddy => Self::new(400.0, 650.0, 600.0, 650.0),
            // `enIKEInitData` 0x00150b50: 0x43160000, 0x44228000, 0x43fa0000, 0x44160000
            EnemySpecies::FleshLips => Self::new(150.0, 650.0, 500.0, 600.0),
            // `enARMInitData` 0x002396b0: 0x43960000, 0x43fa0000, 0x44160000, 0x44160000
            EnemySpecies::Mandarin => Self::new(300.0, 500.0, 600.0, 600.0),
            // `enEDBInitData` 0x001494c0: 0x43480000, 0x44548000, 0x443b8000, 0x443b8000
            EnemySpecies::Eddie => Self::new(200.0, 850.0, 750.0, 750.0),
            // `enBOSInitData` 0x0013fa10: 0x437a0000, 0x44480000, 0x42c80000, 0xc3160000
            EnemySpecies::MaryBoss => Self::new(250.0, 800.0, 100.0, -150.0),
            // `enINSInitData`: small moth/insect collision cylinder
            EnemySpecies::RoomInsect => Self::new(100.0, 150.0, 75.0, 100.0),
        }
    }

    /// Downed / prone `enSetNewSize` table extracted from `SLUS_202.28`.
    pub const fn downed_for(species: EnemySpecies) -> Self {
        match species {
            // `en_scu.c` 0x001603b0: 0x437a0000, 0x43480000, 0x42c80000, 0x43480000
            EnemySpecies::LyingFigure => Self::new(250.0, 200.0, 100.0, 200.0),
            // `en_mkn.c` 0x00153410: 0x437a0000, 0x43480000, 0x42c80000, 0x43480000
            EnemySpecies::Mannequin => Self::new(250.0, 200.0, 100.0, 200.0),
            // `en_nse.c` 0x001577b0: 0x43480000, 0x43480000, 0x42c80000, 0x43480000
            EnemySpecies::Nurse => Self::new(200.0, 200.0, 100.0, 200.0),
            // `en_pap.c` 0x0015a060: 0x43960000, 0x437a0000, 0x42fa0000, 0x42fa0000
            EnemySpecies::AbstractDaddy => Self::new(300.0, 250.0, 125.0, 125.0),
            // `en_bos.c` 0x0013fa10: 0x43af0000, 0x437a0000, 0x42fa0000, 0x437a0000
            EnemySpecies::MaryBoss => Self::new(350.0, 250.0, 125.0, 250.0),
            _ => Self::standing_for(species),
        }
    }

    /// `EnBattleCollisionRate` (`SLUS_202.28` `0x002a9bf0`) multiplier applied to `radius`
    /// when registering weapon hit columns (`enSetHitColumn` `0x001440c0` line 2313).
    pub const fn battle_collision_rate(species: EnemySpecies) -> f32 {
        match species {
            EnemySpecies::Creeper => 2.0,
            EnemySpecies::Mandarin => 1.0,
            EnemySpecies::RoomInsect => 1.0,
            _ => 0.8,
        }
    }

    /// Effective weapon-hit cylinder radius (`enSetHitColumn` `0x001440c0` lines 2313–2316).
    ///
    /// Equals `radius * EnBattleCollisionRate[species] * (1.5 if downed else 1.0)`.
    pub fn battle_radius(self, species: EnemySpecies, is_downed: bool) -> f32 {
        let mut r = self.radius * Self::battle_collision_rate(species);
        if is_downed {
            r *= 1.5;
        }
        r
    }
}

/// Evaluate `enCheckSleepIn` (`SLUS_202.28` `0x00142950` / `sh2pc.exe` `0x004a6510`).
///
/// Returns `true` when a living enemy in an outdoor stage exceeds `15000.0` mm from the player
/// (or is not marked active in the room).
pub fn en_check_sleep_in(
    dist_to_player_mm: f32,
    is_outdoor: bool,
    is_dead: bool,
    is_active_in_room: bool,
) -> bool {
    if is_dead {
        return false;
    }
    if is_active_in_room && (!is_outdoor || dist_to_player_mm <= EN_SLEEP_IN_DIST_MM) {
        return false;
    }
    true
}

/// Evaluate `enCheckSleepOut` (`SLUS_202.28` `0x001429f0`).
///
/// Returns `true` when a sleeping enemy should wake up: active in room and either indoor
/// or within `7500.0` mm (`< 7500.0`) of the player.
pub fn en_check_sleep_out(
    dist_to_player_mm: f32,
    is_outdoor: bool,
    is_active_in_room: bool,
) -> bool {
    if !is_active_in_room {
        return false;
    }
    if is_outdoor && dist_to_player_mm >= EN_SLEEP_OUT_DIST_MM {
        return false;
    }
    true
}
