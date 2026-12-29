//! Curated Boss Fights QA Tour catalog (`SH2-379`).
//!
//! Drops James directly into every boss encounter with stage-appropriate weapons, ammo,
//! healing items, story flags, and binary-verified boss spawns from `sh2-core::events::stage_programs`.

use sh2_core::campaign::ScriptedEnemySpawn;
use sh2_core::events::stage_programs::act1_bowling_hospital::STAGE22_FLESH_LIPS_SPAWNS;
use sh2_core::events::stage_programs::act2_hotel::{
    STG44_TWIN_PH_BOSS_SPAWNS, STG44_TWIN_PH_POST_INTRO_JAMES_POSE,
};
use sh2_core::events::stage_programs::act2_labyrinth_lake::eddie_lake::{
    EDDIE_R1_POST_INTRO_JAMES_POSE, EDDIE_R1_SPAWN_POS_MM, EDDIE_R1_SPAWN_YAW_RAD,
    EDDIE_R2_POST_INTRO_JAMES_POSE, EDDIE_R2_SPAWN_POS_MM, EDDIE_R2_SPAWN_YAW_RAD,
};
use sh2_core::events::stage_programs::act2_labyrinth_lake::labyrinth::{
    ABSTRACT_DADDY_POST_INTRO_JAMES_POSE, ABSTRACT_DADDY_SPAWN_POS_MM, ABSTRACT_DADDY_SPAWN_YAW_RAD,
};

use crate::dev_console::checkpoints::act_flags::{
    FLAGS_POST_ROOM312_TAPE, FLAG_INTRO_TENBOU_DONE, FLAG_INTRO_TOILET_DONE,
    FLAG_MET_MARIA_ROSEWATER, FLAG_TENBOU_BGM_SWITCH, FLAG_TENBOU_POST_A, FLAG_TENBOU_POST_B,
    FLAG_WOODSIDE_FLASHLIGHT_PICKUP, GEAR_APARTMENTS, GEAR_HOSPITAL, GEAR_LATE_GAME, ITEM_HANDGUN,
    ITEM_HUNTING_RIFLE, ITEM_SHOTGUN,
};

use super::QaTourStop;

/// Blue Creek Stairwell Pyramid Head Boss (`0x0208`, `id = 8`, `sub_type = 6`,
/// `sh2pc.exe` `0x00596396` despawn & `0x008df310` spawn pose, `SH2-451`).
const BOSS_PH_STAIRWELL_SPAWNS: &[ScriptedEnemySpawn] = &[ScriptedEnemySpawn {
    kind: 0x0208,
    id: 8,
    position_mm: [99_846.15, -2_202.74, -100_531.95],
    yaw_rad: -1.374_44,
    sub_type: 6,
}];

/// Blue Creek Stairwell Pyramid Head Boss active flags (`FLAGS_POST_WOODSIDE_FLASHLIGHT` +
/// `flag(143)` so door `[0]` (`flag(1699)`) cannot re-trigger `ACT1_APART_STAIR_EVENT_LIST[7]`
/// `demo 19` + `flag(529)` which arms the `Act1StageId::ApartStair` boss theme/siren in
/// `EvBgmControl` `sh2pc.exe` `0x00596640`, `SH2-451`).
const FLAGS_PH_STAIRWELL_BOSS: &[usize] = &[
    FLAG_INTRO_TOILET_DONE,
    FLAG_INTRO_TENBOU_DONE,
    FLAG_TENBOU_BGM_SWITCH,
    FLAG_TENBOU_POST_A,
    FLAG_TENBOU_POST_B,
    FLAG_WOODSIDE_FLASHLIGHT_PICKUP,
    143,
    529,
];

/// Brookhaven Otherworld Flesh Lips active flags (without `FLAG_MARIA_ACCOMPANYING` since Maria
/// is separated from James during the Examination Room boss fight; sets `207, 208, 209` to block
/// `ACT1_HOSPITAL_1FW_B_EVENT_LIST[1..=2]` re-trigger and boss-active `flag 521` from `sh2pc.exe`
/// Stage 22 `#2` `0x0058b580`, `SH2-451`).
const FLAGS_FLESH_LIPS_BOSS: &[usize] = &[
    FLAG_INTRO_TOILET_DONE,
    FLAG_INTRO_TENBOU_DONE,
    FLAG_TENBOU_BGM_SWITCH,
    FLAG_TENBOU_POST_A,
    FLAG_TENBOU_POST_B,
    FLAG_WOODSIDE_FLASHLIGHT_PICKUP,
    FLAG_MET_MARIA_ROSEWATER,
    207,
    208,
    209,
    521,
];

/// Labyrinth East Abstract Daddy active flags (`FLAGS_NIGHT_TOWN` + `633, 332, 333` so
/// `STAGE_LABYRINTH_E_EV[1..=3]` `demo 66`/`67` cannot re-trigger on tour entry, `SH2-451`).
const FLAGS_ABSTRACT_DADDY_BOSS: &[usize] = &[
    FLAG_INTRO_TOILET_DONE,
    FLAG_INTRO_TENBOU_DONE,
    FLAG_TENBOU_BGM_SWITCH,
    FLAG_TENBOU_POST_A,
    FLAG_TENBOU_POST_B,
    FLAG_WOODSIDE_FLASHLIGHT_PICKUP,
    FLAG_MET_MARIA_ROSEWATER,
    crate::dev_console::checkpoints::act_flags::FLAG_NIGHT_TOWN_ACTIVE,
    crate::dev_console::checkpoints::act_flags::FLAG_NIGHT_ENVIRONMENT,
    633,
    332,
    333,
];

/// Meat Locker Eddie Phase 1 active flags (`sh2pc.exe` Stage 37 `STAGE_EDDIE_BOSS_EV[1]`:
/// sets `375` so intro `prog[1]` cannot re-trigger, and deliberately leaves `flag(376)` CLEAR
/// because `sh2pc.exe` `0x0057ed40` spawns door `0x0429` directly without `flag(376)` and
/// `ev[1]` requires `!373, 376` to fire `prog[2]` on Eddie escape, `SH2-451`).
const FLAGS_EDDIE_PHASE1_BOSS: &[usize] = &[
    FLAG_INTRO_TOILET_DONE,
    FLAG_INTRO_TENBOU_DONE,
    FLAG_TENBOU_BGM_SWITCH,
    FLAG_TENBOU_POST_A,
    FLAG_TENBOU_POST_B,
    FLAG_WOODSIDE_FLASHLIGHT_PICKUP,
    FLAG_MET_MARIA_ROSEWATER,
    375,
];

/// Meat Locker Eddie Phase 2 active flags (`sh2pc.exe` Stage 37 `STAGE_EDDIE_BOSS_EV[3]`:
/// sets `375, 376, 377` so Room 1 & Room 2 intros cannot re-trigger, and deliberately leaves
/// `flag(378)` CLEAR because `sh2pc.exe` `0x0057ef80` spawns door `0x0438` directly without
/// `flag(378)` and `ev[3]` requires `!374, 378` to fire `prog[4]` on Eddie defeat, `SH2-451`).
const FLAGS_EDDIE_PHASE2_BOSS: &[usize] = &[
    FLAG_INTRO_TOILET_DONE,
    FLAG_INTRO_TENBOU_DONE,
    FLAG_TENBOU_BGM_SWITCH,
    FLAG_TENBOU_POST_A,
    FLAG_TENBOU_POST_B,
    FLAG_WOODSIDE_FLASHLIGHT_PICKUP,
    FLAG_MET_MARIA_ROSEWATER,
    375,
    376,
    377,
];

/// Mary / Maria Final Boss active flags (`FLAGS_POST_ROOM312_TAPE` + `503, 504, 505` to block
/// `STAGE_END_RECOVERY_EV[1..=6]` `demo 88` re-trigger + `flag(531)` / `0x0213` from `sh2pc.exe`
/// `0x0043fd37`/`0x00440af8`/`0x0043e9c7`/`0x0057473b`, unmuting `end/bgm_002.adx` Page 42 from
/// situation `14` to `4`, `SH2-451`).
const FLAGS_MARY_BOSS: &[usize] = &[
    FLAG_INTRO_TOILET_DONE,
    FLAG_INTRO_TENBOU_DONE,
    FLAG_TENBOU_BGM_SWITCH,
    FLAG_TENBOU_POST_A,
    FLAG_TENBOU_POST_B,
    FLAG_WOODSIDE_FLASHLIGHT_PICKUP,
    FLAG_MET_MARIA_ROSEWATER,
    crate::dev_console::checkpoints::act_flags::FLAG_NIGHT_TOWN_ACTIVE,
    crate::dev_console::checkpoints::act_flags::FLAG_NIGHT_ENVIRONMENT,
    crate::dev_console::checkpoints::act_flags::FLAG_WATCHED_ROOM_312_TAPE,
    503,
    504,
    505,
    531,
];

/// Labyrinth East Abstract Daddy Boss (`0x0204`, `id = 0x0d`, `sub_type = 6` active boss per
/// `sh2pc.exe` `0x00580e21` / `0x004b6874` / `enPAPInitData` `SLUS_202.28` `0x0015a060:78-115`).
const BOSS_ABSTRACT_DADDY_SPAWNS: &[ScriptedEnemySpawn] = &[ScriptedEnemySpawn {
    kind: 0x0204,
    id: 0x0d,
    position_mm: ABSTRACT_DADDY_SPAWN_POS_MM,
    yaw_rad: ABSTRACT_DADDY_SPAWN_YAW_RAD,
    sub_type: 6,
}];

/// Meat Locker Eddie Phase 1 Boss (`0x0205`, `id = 0x0e`, `sub_type = 0` matching `sh2pc.exe`
/// `0x0057edb9` / `0x0057ef2f`, `0x008cd1b0`).
const BOSS_EDDIE_PHASE1_SPAWNS: &[ScriptedEnemySpawn] = &[ScriptedEnemySpawn {
    kind: 0x0205,
    id: 0x0e,
    position_mm: EDDIE_R1_SPAWN_POS_MM,
    yaw_rad: EDDIE_R1_SPAWN_YAW_RAD,
    sub_type: 0,
}];

/// Meat Locker Eddie Phase 2 Boss (`0x0205`, `id = 0x0e`, `sub_type = 6` Phase 2 active boss per
/// `sh2pc.exe` `0x0057f008..0x0057f02e`, `0x008cd3a8`, `SH2-451`).
const BOSS_EDDIE_PHASE2_SPAWNS: &[ScriptedEnemySpawn] = &[ScriptedEnemySpawn {
    kind: 0x0205,
    id: 0x0e,
    position_mm: EDDIE_R2_SPAWN_POS_MM,
    yaw_rad: EDDIE_R2_SPAWN_YAW_RAD,
    sub_type: 6,
}];

/// Lakeview Hotel Roof (`ru73`) rooftop arena entry James pose facing Mary/Maria Final Boss,
/// placed at the exact retail rooftop floor altitude `y = -16005.0` mm (`sh2pc.exe`
/// `stage_end_recovery` `0x0043ff93 = 0xc67a1400` and live `sh2-retail-bridge` warp verification),
/// so `ru74.map` pre-fight bed overlay (`0x00440a51`: `y > -16000.0`) hides cleanly and rooftop
/// storm lighting (`0x0044073d`: `y <= -16000.0`) engages (`SH2-387`).
const MARY_FINAL_BOSS_JAMES_POSE: ([f32; 3], f32) = ([56_400.0, -16_005.0, 56_000.0], 0.0);

/// Lakeview Hotel Roof Mary/Maria Final Boss (`0x0206`, `id = 0x11`, `sub_type = 0`) exact spawn
/// from `sh2pc.exe` `stage_end_recovery` `ev_prog[1]` (`CharaWorkCreate` `0x0048f890`:
/// position vector at `0x007b1388` = `[57098.6015625, -16920.6953125, 57825.5]`, zero-initialized
/// `.bss` rotation vector at `0x009329b8` -> `yaw_rad = 0.0`).
const BOSS_MARY_FINAL_SPAWNS: &[ScriptedEnemySpawn] = &[ScriptedEnemySpawn {
    kind: 0x0206,
    id: 0x11,
    position_mm: [57_098.6, -16_920.695, 57_825.5],
    yaw_rad: 0.0,
    sub_type: 0,
}];

/// Flesh Lips boss arena (`hp37`, Stage 22) James entry pose at `hp37.cld` exact room origin
/// `[-140_000.0, 0.0, -20_000.0]` (1500 mm inside south door wall `WALL[1]` at `Z = -21_500.0`,
/// `SH2-388`; `0x008d7330` `[-140_000.0, -487.5, -21_600.0]` is door model `b_d01.mdl`, NOT James).
pub(super) const FLESH_LIPS_BOSS_JAMES_POSE: ([f32; 3], f32) = ([-140_000.0, 0.0, -20_000.0], 0.0);

/// Curated playlist of all 7 Silent Hill 2 boss fights (including Eddie Phase 1 & Phase 2).
pub const STOPS_BOSSES: &[QaTourStop] = &[
    QaTourStop {
        id: "boss-ph-stairwell",
        title: "Pyramid Head Stairwell (ap88)",
        what_to_check: "PH Great Knife swings, timer retreat & siren drain",
        stage_id: 12,
        room_id: Some("ap88"),
        spawn_pos_override: None,
        cutscene_id: None,
        drop_into_gameplay_after_cutscene: false,
        pre_grant_items: GEAR_APARTMENTS,
        pre_set_flags: FLAGS_PH_STAIRWELL_BOSS,
        flashlight_on: Some(true),
        weapon_equip: Some(ITEM_HANDGUN),
        scripted_boss_spawns: BOSS_PH_STAIRWELL_SPAWNS,
    },
    QaTourStop {
        id: "boss-flesh-lips",
        title: "Flesh Lips x3 (hp37)",
        what_to_check: "Ceiling cage swoops, grab struggle & shotgun stagger",
        stage_id: 22,
        room_id: Some("hp37"),
        spawn_pos_override: Some(FLESH_LIPS_BOSS_JAMES_POSE),
        cutscene_id: None,
        drop_into_gameplay_after_cutscene: false,
        pre_grant_items: GEAR_HOSPITAL,
        pre_set_flags: FLAGS_FLESH_LIPS_BOSS,
        flashlight_on: Some(true),
        weapon_equip: Some(ITEM_SHOTGUN),
        scripted_boss_spawns: &STAGE22_FLESH_LIPS_SPAWNS,
    },
    QaTourStop {
        id: "boss-abstract-daddy",
        title: "Abstract Daddy (ps97)",
        what_to_check: "Tight room pathing, charge grab & shotgun knockback",
        stage_id: 35,
        room_id: Some("ps97"),
        spawn_pos_override: Some(ABSTRACT_DADDY_POST_INTRO_JAMES_POSE),
        cutscene_id: None,
        drop_into_gameplay_after_cutscene: false,
        pre_grant_items: GEAR_LATE_GAME,
        pre_set_flags: FLAGS_ABSTRACT_DADDY_BOSS,
        flashlight_on: Some(true),
        weapon_equip: Some(ITEM_SHOTGUN),
        scripted_boss_spawns: BOSS_ABSTRACT_DADDY_SPAWNS,
    },
    QaTourStop {
        id: "boss-eddie-1",
        title: "Eddie Phase 1 - Locker 1 (ps189)",
        what_to_check: "Revolver shots, melee rush & Phase 1 escape threshold",
        stage_id: 37,
        room_id: Some("ps189"),
        spawn_pos_override: Some(EDDIE_R1_POST_INTRO_JAMES_POSE),
        cutscene_id: None,
        drop_into_gameplay_after_cutscene: false,
        pre_grant_items: GEAR_LATE_GAME,
        pre_set_flags: FLAGS_EDDIE_PHASE1_BOSS,
        flashlight_on: Some(true),
        weapon_equip: Some(ITEM_SHOTGUN),
        scripted_boss_spawns: BOSS_EDDIE_PHASE1_SPAWNS,
    },
    QaTourStop {
        id: "boss-eddie-2",
        title: "Eddie Phase 2 - Locker 2 (ps193)",
        what_to_check: "Hanging meat cover, aggressive revolver AI & defeat",
        stage_id: 37,
        room_id: Some("ps193"),
        spawn_pos_override: Some(EDDIE_R2_POST_INTRO_JAMES_POSE),
        cutscene_id: None,
        drop_into_gameplay_after_cutscene: false,
        pre_grant_items: GEAR_LATE_GAME,
        pre_set_flags: FLAGS_EDDIE_PHASE2_BOSS,
        flashlight_on: Some(true),
        weapon_equip: Some(ITEM_HUNTING_RIFLE),
        scripted_boss_spawns: BOSS_EDDIE_PHASE2_SPAWNS,
    },
    // Stage 44 (`stg_hotel_1f_b`) Lobby (`ru25`): post-intro Twin Pyramid Heads (`sub_type = 6`).
    QaTourStop {
        id: "boss-twin-ph",
        title: "Twin Pyramid Heads (ru25)",
        what_to_check: "Dual spear thrusts, 0.75x HP overflow & suicide trigger",
        stage_id: 44,
        room_id: Some("ru25"),
        spawn_pos_override: Some(STG44_TWIN_PH_POST_INTRO_JAMES_POSE),
        cutscene_id: None,
        drop_into_gameplay_after_cutscene: false,
        pre_grant_items: GEAR_LATE_GAME,
        pre_set_flags: FLAGS_POST_ROOM312_TAPE,
        flashlight_on: Some(true),
        weapon_equip: Some(ITEM_HUNTING_RIFLE),
        scripted_boss_spawns: &STG44_TWIN_PH_BOSS_SPAWNS,
    },
    QaTourStop {
        id: "boss-mary-maria",
        title: "Mary / Maria Final Boss (ru73)",
        what_to_check: "Hover spring-damper, moth swarm & tentacle strangle",
        stage_id: 48,
        room_id: Some("ru73"),
        spawn_pos_override: Some(MARY_FINAL_BOSS_JAMES_POSE),
        cutscene_id: None,
        drop_into_gameplay_after_cutscene: false,
        pre_grant_items: GEAR_LATE_GAME,
        pre_set_flags: FLAGS_MARY_BOSS,
        flashlight_on: Some(true),
        weapon_equip: Some(ITEM_HUNTING_RIFLE),
        scripted_boss_spawns: BOSS_MARY_FINAL_SPAWNS,
    },
];
