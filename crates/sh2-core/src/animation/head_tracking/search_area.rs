//! Player look & feel search-sphere tables (`SLUS_202.28` `PlayerSetSearchArea` `0x00108390`,
//! `sh2pc.exe` `FUN_0052f670` `0x0052f670..0x0052fa45`) and per-species enemy eye/look-target
//! vertical offsets (`SLUS_202.28` `enSetHitColumn` `0x001440c0`, `enSetSize` `0x001426e0`).

use crate::ai::creatures::EnemySpecies;
use crate::config::ActionDifficulty;

/// Default search-area look radius (`2000.0` mm) when `PlayerSetSearchArea` (`0x00108390`) is active.
pub const DEFAULT_LOOK_SEARCH_RADIUS_MM: f32 = 2000.0;
/// Scale factor (`500.0` mm per search-area unit) applied in `shBattleSetLookArea` (`0x00124de0`)
/// and `shBattleSetFeelArea` (`0x00124e10`, `Chacter/sh_character_status.c:566-583`,
/// `sh2pc.exe` `0x00543230` / `0x00543260`).
pub const SEARCH_AREA_UNIT_MM: f32 = 500.0;

/// Forward look-sphere offset table (`SLUS_202.28` `_1378` at `0x002a8c70`, `PlayerSetSearchArea`
/// `0x00108390`, `Chacter/m3_play.c:1232-1305`; extended to 4 rows in retail `sh2pc.exe`
/// `FUN_0052f670` `0x0052f677..0x0052f716`), indexed by `[lighting_regime][action_difficulty]`
/// and scaled by [`SEARCH_AREA_UNIT_MM`] (`500.0` mm).
///
/// Regimes:
/// - `0`: Daytime (`sh2gfw_Get_NightOrDay() == 0`, James `0x100` & Maria `0x10e`).
/// - `1`: Night + Flashlight ON (James `0x100`).
/// - `2`: Night + Flashlight OFF (James `0x100`).
/// - `3`: Born From a Wish Night (playable Maria `chr_id == 0x10e`, `sh2pc.exe` `0x0052f6ef..0x0052f716`
///   & `0x0052f9ca..0x0052f9f5`).
///
/// Columns: `0..=4` (`DAT_0122b384` / `ds:0x01dbbff4`: Beginner, Easy, Normal, Hard, Extra).
pub const PLAYER_LOOK_OFFSET_TABLE: [[f32; 5]; 4] = [
    [7.0, 7.0, 6.0, 4.5, 4.0],
    [5.0, 5.0, 3.8, 3.0, 2.8],
    [3.0, 3.0, 1.8, 1.5, 1.3],
    // `sh2pc.exe` `0x0052f6ef..0x0052f716` (`0x40c00000`, `0x40c00000`, `0x40a00000`, `0x40800000`, `0x40400000`)
    [6.0, 6.0, 5.0, 4.0, 3.0],
];

/// Forward look-sphere radius table (`SLUS_202.28` `_1379` at `0x002a8cb0`, `PlayerSetSearchArea`
/// `0x00108390`; 4th Maria row in `sh2pc.exe` `FUN_0052f670` `0x0052f7bc..0x0052f7ef`), scaled by
/// [`SEARCH_AREA_UNIT_MM`] (`500.0` mm).
pub const PLAYER_LOOK_RADIUS_TABLE: [[f32; 5]; 4] = [
    [7.0, 7.0, 6.0, 4.5, 4.0],
    [5.0, 5.0, 3.8, 3.0, 2.8],
    [3.0, 3.0, 1.8, 1.5, 1.3],
    // `sh2pc.exe` `0x0052f7bc..0x0052f7ef` (`0x40c00000`, `0x40c00000`, `0x40a00000`, `0x40800000`, `0x40400000`)
    [6.0, 6.0, 5.0, 4.0, 3.0],
];

/// Near feel-sphere forward offset table (`SLUS_202.28` `_1380` at `0x002a8cf0`, `PlayerSetSearchArea`
/// `0x00108390`; 4th Maria row in `sh2pc.exe` `FUN_0052f670` `0x0052f898..0x0052f8c7`), scaled by
/// [`SEARCH_AREA_UNIT_MM`] (`500.0` mm).
pub const PLAYER_FEEL_OFFSET_TABLE: [[f32; 5]; 4] = [
    [0.5, 0.5, 0.5, 0.5, 0.5],
    [0.3, 0.3, 0.3, 0.3, 0.3],
    [0.1, 0.1, 0.1, 0.1, 0.1],
    // `sh2pc.exe` `0x0052f898..0x0052f8c7` (`0x3f000000` x 5)
    [0.5, 0.5, 0.5, 0.5, 0.5],
];

/// Near feel-sphere radius table (`SLUS_202.28` `_1381` at `0x002a8d30`, `PlayerSetSearchArea`
/// `0x00108390`; 4th Maria row in `sh2pc.exe` `FUN_0052f670` `0x0052f953..0x0052f986`), scaled by
/// [`SEARCH_AREA_UNIT_MM`] (`500.0` mm).
pub const PLAYER_FEEL_RADIUS_TABLE: [[f32; 5]; 4] = [
    [6.5, 6.5, 5.0, 3.0, 2.5],
    [4.5, 4.5, 3.8, 3.3, 2.8],
    [3.0, 3.0, 2.3, 2.0, 1.5],
    // `sh2pc.exe` `0x0052f953..0x0052f986` (`0x40a00000`, `0x40a00000`, `0x40800000`, `0x40400000`, `0x40000000`)
    [5.0, 5.0, 4.0, 3.0, 2.0],
];

/// Evaluated player look & feel search spheres (`SLUS_202.28` `PlayerSetSearchArea` `0x00108390`,
/// `shBattleSetLookArea` `0x00124de0`, `shBattleSetFeelArea` `0x00124e10`; `sh2pc.exe`
/// `FUN_0052f670` `0x0052f670`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerSearchArea {
    /// Forward look-sphere center offset along player facing in mm (`*(player + 0x174)`).
    pub look_offset_mm: f32,
    /// Forward look-sphere radius in mm (`*(player + 0x178)`).
    pub look_radius_mm: f32,
    /// Near feel-sphere center offset along player facing in mm (`*(player + 0x17c)`).
    pub feel_offset_mm: f32,
    /// Near feel-sphere radius in mm (`*(player + 0x180)`).
    pub feel_radius_mm: f32,
    /// Whether the player's vision is lit (`SCLightOnNowSwitch`, `(*(player + 4) & 0x200) != 0`:
    /// daytime, flashlight ON, or playable Maria `0x10e`). When `false`, `0x700` item look targets
    /// are suppressed (`shBattleCheckTargetMyArea` `0x00123b20`, `Chacter/sh_character_status.c:115-118`).
    pub light_on: bool,
}

impl Default for PlayerSearchArea {
    fn default() -> Self {
        Self::for_state(false, true, ActionDifficulty::Normal)
    }
}

impl PlayerSearchArea {
    /// Computes exact PS2/PC look & feel sphere parameters for James (`chr_id == 0x100`) given
    /// `(is_night, flashlight_on, difficulty)` (`SLUS_202.28` `PlayerSetSearchArea` `0x00108390`,
    /// `Chacter/m3_play.c:1288-1308`; `sh2pc.exe` `FUN_0052f670` `0x0052f98a..0x0052f9c7`).
    #[must_use]
    pub const fn for_state(
        is_night: bool,
        flashlight_on: bool,
        difficulty: ActionDifficulty,
    ) -> Self {
        let regime = if !is_night {
            0
        } else if flashlight_on {
            1
        } else {
            2
        };
        Self::from_table_row(regime, difficulty, !is_night || flashlight_on)
    }

    /// Computes exact Born From a Wish look & feel sphere parameters for playable Maria
    /// (`chr_id == 0x10e`) given `(is_night, difficulty)` (`sh2pc.exe` `FUN_0052f670`
    /// `0x0052f9ca..0x0052f9fa`).
    ///
    /// Playable Maria has no flashlight toggle: `0x0052f9d2` unconditionally sets
    /// `SCLightOnNowSwitch(player, 1)` (`light_on = true`), selecting row `0` during daytime
    /// (`sh2gfw_Get_NightOrDay() == 0`) and row `3` at night (`0x0052f9f5: mov edi, 0x3`).
    #[must_use]
    pub const fn for_maria(is_night: bool, difficulty: ActionDifficulty) -> Self {
        let regime = if is_night { 3 } else { 0 };
        Self::from_table_row(regime, difficulty, true)
    }

    /// Computes exact PS2/PC look & feel sphere parameters for either playable James (`0x100`)
    /// or Born From a Wish playable Maria (`0x10e`) (`sh2pc.exe` `FUN_0052f670` `0x0052f670`).
    #[must_use]
    pub const fn for_player(
        is_maria: bool,
        is_night: bool,
        flashlight_on: bool,
        difficulty: ActionDifficulty,
    ) -> Self {
        if is_maria {
            Self::for_maria(is_night, difficulty)
        } else {
            Self::for_state(is_night, flashlight_on, difficulty)
        }
    }

    #[must_use]
    const fn from_table_row(regime: usize, difficulty: ActionDifficulty, light_on: bool) -> Self {
        let col = difficulty.to_retail_code() as usize;
        let col = if col < 5 { col } else { 4 };
        Self {
            look_offset_mm: PLAYER_LOOK_OFFSET_TABLE[regime][col] * SEARCH_AREA_UNIT_MM,
            look_radius_mm: PLAYER_LOOK_RADIUS_TABLE[regime][col] * SEARCH_AREA_UNIT_MM,
            feel_offset_mm: PLAYER_FEEL_OFFSET_TABLE[regime][col] * SEARCH_AREA_UNIT_MM,
            feel_radius_mm: PLAYER_FEEL_RADIUS_TABLE[regime][col] * SEARCH_AREA_UNIT_MM,
            light_on,
        }
    }
}

/// Returns the exact PS2 vertical eye/look-target offset (`*(chara + 0xa4) - *(chara + 0x24)`)
/// in SH2 mm (`+Y` down) for an enemy species (`SLUS_202.28` `enSetHitColumn` `0x001440c0`,
/// `Enemy/en_common.c:2260-2261,2291-2292` and per-enemy `enSetSize` `0x001426e0` calls).
#[must_use]
pub const fn enemy_look_target_y_offset_mm(species: EnemySpecies, is_downed: bool) -> f32 {
    match species {
        // `en_scu.c:99` (`0x443b8000` = `750.0` standing) / `en_scu.c:824` (`0x43480000` = `200.0` crawling)
        EnemySpecies::LyingFigure => {
            if is_downed {
                -200.0
            } else {
                -750.0
            }
        }
        // `en_mkn.c:92` (`0x443b8000` = `750.0` standing) / `en_mkn.c:112` (`0x43480000` = `200.0` downed)
        EnemySpecies::Mannequin => {
            if is_downed {
                -200.0
            } else {
                -750.0
            }
        }
        // `en_nse.c:66` (`0x443b8000` = `750.0` standing) / `en_nse.c:94` (`0x43480000` = `200.0` downed)
        EnemySpecies::Nurse => {
            if is_downed {
                -200.0
            } else {
                -750.0
            }
        }
        // `en_tyu.c:100` (`0x42c80000` = `100.0`)
        EnemySpecies::Creeper => -100.0,
        // `en_red.c:66` / `en_oni.c:75` (`0x44548000` = `850.0`)
        EnemySpecies::PyramidHead | EnemySpecies::TwinPyramidHead => -850.0,
        // `en_pap.c:106` (`0x44228000` = `650.0` standing) / `en_pap.c:88` (`0x42fa0000` = `125.0` downed)
        EnemySpecies::AbstractDaddy => {
            if is_downed {
                -125.0
            } else {
                -650.0
            }
        }
        // `en_ike.c:64,67` (`0x44160000` = `600.0`, flag `0x40` ceiling-hanging => `+600.0`)
        EnemySpecies::FleshLips => 600.0,
        // `en_arm.c:53,57` (`0x44160000` = `600.0`, flag `0x40` grate-hanging => `+600.0`)
        EnemySpecies::Mandarin => 600.0,
        // `en_edb.c:101` (`0x443b8000` = `750.0`)
        EnemySpecies::Eddie => -750.0,
        // `en_bos.c:49` (`0xc3160000` = `-150.0` -> `y - (-150.0) = y + 150.0` flying) /
        // `en_bos.c:60` (`0x437a0000` = `250.0` -> `y - 250.0` downed/floor)
        EnemySpecies::MaryBoss => {
            if is_downed {
                -250.0
            } else {
                150.0
            }
        }
        // `en_insect.c:49` (`0.0`)
        EnemySpecies::RoomInsect => 0.0,
    }
}
