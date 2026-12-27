//! Act 2 Lakeview Hotel Otherworld (`Stages 43..=47`) `ev_prog` table.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

use crate::campaign::ScriptedEnemySpawn;

use super::super::{StaticItemGetSpec, StaticItemUseSpec, StaticProgSpec};

/// Stage 44 (`stage_hotel_1f_b`) Mary's Letter item ID removed by `ev_prog[1]`
/// (`sh2pc.exe` `0x00575f5c`: `push 0x15; call 0x49e970`).
pub const STG44_ITEM_MARYS_LETTER: u8 = 0x15;

/// Stage 44 (`stage_hotel_1f_b`) `flag(483)` (`0x01e3`) set by `enONICtrlSuicide`
/// (`sh2pc.exe` `0x004bc737`: `or eax, 0x8` into `0x01f7aa1c`), triggering `ev[8]` -> `ev_prog[2]`.
pub const STG44_FLAG_TWIN_PH_SUICIDE_READY: usize = 483;

/// Stage 44 (`stage_hotel_1f_b`) `flag(484)` (`0x01e4`) completion flag of `ev[8]` / `ev_prog[2]`
/// (`demo_no = 85` `red_ceo.dds`).
pub const STG44_FLAG_TWIN_PH_DEFEATED: usize = 484;

/// Stage 44 Twin Pyramid Head character kind ID (`0x0209`, `sh2pc.exe` `0x00575f27`/`0x00575f41`).
pub const STG44_TWIN_PH_KIND: i16 = 0x0209;

/// Stage 44 Twin Pyramid Head slot IDs (`0x0f` / `0x10`, `sh2pc.exe` `0x00575f25`/`0x00575f3f`).
pub const STG44_TWIN_PH_ID_LEFT: i16 = 0x0f;
/// Second Twin Pyramid Head slot ID (`0x10`).
pub const STG44_TWIN_PH_ID_RIGHT: i16 = 0x10;

/// Stage 44 Lobby (`ru25`) post-intro James pose after `demo_no = 84` (`red_taiketsu.dds`),
/// extracted 1:1 from `sh2pc.exe` `ev_prog[1]` (`0x00575edc..0x00575f22`, vector `0x008c8370`).
pub const STG44_TWIN_PH_POST_INTRO_JAMES_POSE: ([f32; 3], f32) =
    ([-20_022.0, -25.0, 21_740.25], 0.0);

/// Stage 44 post-intro Twin Pyramid Head boss spawns (`sub_type = 6`, `sh2pc.exe` `ev_prog[1]`
/// `0x00575f2c`/`0x00575f46`, vectors `0x008c8380..0x008c83b0`).
pub const STG44_TWIN_PH_BOSS_SPAWNS: [ScriptedEnemySpawn; 2] = [
    ScriptedEnemySpawn {
        kind: STG44_TWIN_PH_KIND,
        id: STG44_TWIN_PH_ID_LEFT,
        position_mm: [-21_322.65, -25.0, 22_699.85],
        yaw_rad: 2.748_893_7,
        sub_type: 6,
    },
    ScriptedEnemySpawn {
        kind: STG44_TWIN_PH_KIND,
        id: STG44_TWIN_PH_ID_RIGHT,
        position_mm: [-18_625.65, -25.0, 22_746.05],
        yaw_rad: -2.748_893_7,
        sub_type: 6,
    },
];

/// Stage 44 post-`red_ceo` (`demo_no = 85`) dead Twin Pyramid Head corpse spawns (`sub_type = 13`,
/// `sh2pc.exe` `ev_prog[2]` `0x005760ba`/`0x005760d4`, vectors `0x008c83ec`/`0x008c83fc`, zero rot).
pub const STG44_TWIN_PH_DEAD_SPAWNS: [ScriptedEnemySpawn; 2] = [
    ScriptedEnemySpawn {
        kind: STG44_TWIN_PH_KIND,
        id: STG44_TWIN_PH_ID_LEFT,
        position_mm: [-19_348.7, -25.0, 21_754.8],
        yaw_rad: 0.0,
        sub_type: 13,
    },
    ScriptedEnemySpawn {
        kind: STG44_TWIN_PH_KIND,
        id: STG44_TWIN_PH_ID_RIGHT,
        position_mm: [-19_590.95, -25.0, 22_748.75],
        yaw_rad: 0.0,
        sub_type: 13,
    },
];

/// Binary-verified `sh2pc.exe` `ev_prog` descriptors for Act 2 Lakeview Hotel Otherworld (`Stages 43..=47`).
pub const HOTEL_OTHERWORLD_SPECS: &[StaticProgSpec] = &[
    StaticProgSpec {
        stage: 43,
        prog_no: 1,
        va: 0x00577620,
        se_ids: &[0x4a43],
        flags_set: &[478],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 43,
        prog_no: 2,
        va: 0x00577420,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 44,
        prog_no: 1,
        va: 0x00575e80,
        demo_no: Some(84),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 44,
        prog_no: 2,
        va: 0x00576030,
        demo_no: Some(85),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 44,
        prog_no: 3,
        va: 0x005761a0,
        msg_id: Some(43),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 44,
        prog_no: 4,
        va: 0x00576270,
        msg_id: Some(43),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 44,
        prog_no: 5,
        va: 0x005768c0,
        msg_id: Some(1),
        se_ids: &[0x44c7],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 44,
        prog_no: 6,
        va: 0x00576490,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 45,
        prog_no: 1,
        va: 0x005759b0,
        demo_no: Some(86),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 45,
        prog_no: 2,
        va: 0x00575aa0,
        msg_id: Some(2),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 75,
            and_anim: false,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 46,
        prog_no: 1,
        va: 0x00575910,
        msg_id: Some(3),
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: 25,
            se_id: 17008,
            lock_player: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 47,
        prog_no: 1,
        va: 0x00575460,
        demo_no: Some(83),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 47,
        prog_no: 2,
        va: 0x00575580,
        ..StaticProgSpec::BASE
    },
];
