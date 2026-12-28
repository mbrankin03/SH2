//! Curated In-Game DramaDemo Cutscenes QA Tour catalog (`SH2-379`, `SH2-411`).
//!
//! Every `cutscene_id` matches a verified entry in `sh2-core::cutscene` (`find_drama_demo_by_id`)
//! starting at index `0` of any multi-step `sequence_chain`, paired with its exact retail
//! `stage_id`, matching `room_id: Some(DramaDemoPlayInfo::stage_name)`, binary-derived
//! `spawn_pos_override` from `sh2pc.exe` `CharaSetPos` (`0x005396c0`) / `EventResultMovePosition`
//! (`0x0048b780`), and `drop_into_gameplay_after_cutscene: true` so the tester can verify both
//! cutscene playback (camera, actors, lip-sync, subtitles, audio) and clean return to playable
//! gameplay afterward.

use std::f32::consts::{FRAC_PI_2, PI};

use sh2_core::cutscene::resolve_closet_post_cutscene_spawn;
use sh2_core::events::stage_programs::act2_labyrinth_lake::eddie_lake::EDDIE_R1_POST_INTRO_JAMES_POSE;
use sh2_core::events::stage_programs::act2_labyrinth_lake::labyrinth::ABSTRACT_DADDY_POST_OUTRO_JAMES_POSE;
use sh2_core::events::{
    STG4_JAMES_DEMO3_YAW, STG4_JAMES_POST_DEMO3_POS, STG5_FIRST_BATTLE_POST_PLAYER_POS,
    STG5_FIRST_BATTLE_POST_PLAYER_YAW,
};

use crate::dev_console::checkpoints::act_flags::{
    FLAGS_NIGHT_TOWN, FLAGS_POST_INTRO, FLAGS_POST_ROOM312_TAPE, FLAGS_POST_ROSEWATER_MARIA,
    FLAGS_POST_ROSEWATER_NO_MARIA, FLAGS_POST_WOODSIDE_FLASHLIGHT, GEAR_APARTMENTS, GEAR_HOSPITAL,
    GEAR_LATE_GAME, GEAR_OPENING, GEAR_TOWN_EAST,
};

use super::catalog_bosses::FLESH_LIPS_BOSS_JAMES_POSE;
use super::QaTourStop;

/// Stage 6 Room 101 (`ap100`) entry pose before/after `gero_edi` (`sh2pc.exe` Stage 6
/// `ACT1_APART_E1F_EVENT_LIST[0]` `0x008e34d0` `MovePlusProgram` -> `ev_prog[1]` `0x0059ca20`;
/// `EventResultMovePosition` `0x0048b855` `DoorLinePosX` on `ev_pos[0x0c]` at `0x008e339c`).
const GERO_EDI_AP100_POSE: ([f32; 3], f32) = ([19_974.857, 0.0, 101_545.0], 0.0);

/// Stage 10 Blue Creek Room 109 (`ap84`) post-`knife_agl` James pose (`sh2pc.exe` Stage 10
/// `ev_prog[3]` `0x00597fb0`, `CharaSetPos` `0x005396c0` at `0x00598241`: pos `0x008e07ac`,
/// yaw `0x008e07bc` = `0x3cdcc568`).
const KNIFE_AGL_AP84_POSE: ([f32; 3], f32) = ([60_185.0, 0.0, -98_580.0], 0.026_949_6);

/// Stage 14 Rosewater Park (`cc07`) post-`deai` James pose (`sh2pc.exe` Stage 14 `ev_prog[7]`
/// `0x00592710`, `CharaSetPos` `0x005396c0` at `0x0059280a` / `0x005929f2`: pos `0x008ddf9c`,
/// yaw `0xbfc90fdb` = `-FRAC_PI_2`).
const DEAI_CC07_POSE: ([f32; 3], f32) = ([4_580.87, 3_000.0, 103_940.0], -FRAC_PI_2);

/// Stage 15 Pete's Bowl-O-Rama (`bw01`) post-`bp_edi_1` James pose (`sh2pc.exe` Stage 15
/// `ev_prog[2]` `0x00591870`, `CharaSetPos` `0x005396c0` at `0x005918dc`: pos `0x008dabfc`,
/// yaw `0x008dac0c` = `0x401a4334`).
const BP_EDI_BW01_POSE: ([f32; 3], f32) = ([15_918.216, 0.0, 16_339.526], 2.410_351_8);

/// Stage 21 Brookhaven Roof (`hp137`) entry pose (`sh2pc.exe` Stage 21
/// `ACT1_HOSPITAL_RF_F_EVENT_LIST[5]` `0x008d7640`, `EventResultMovePosition` `0x0048b888`
/// `DoorLineNegX` on `ev_pos[0x3c]` at `0x008d750c`).
const KANAAMI_HP137_POSE: ([f32; 3], f32) = ([16_400.0, 0.0, -23_150.0], PI);

/// Stage 31 Toluca Prison Cafeteria (`ps21`) post-`edi_korosu` James pose (`sh2pc.exe` Stage 31
/// `ev_prog[1]` `0x00584df0`, `CharaSetPos` `0x005396c0` at `0x005850fa`: pos `0x008d3708`,
/// yaw `0xc030c136`).
const EDI_KOROSU_PS21_POSE: ([f32; 3], f32) = ([-60_117.0, 0.0, 61_186.5], -2.761_792_7);

/// Stage 34 Labyrinth Cell (`ps85`) post-`ikiteruka` James pose (`sh2pc.exe` Stage 34 `ev_prog[4]`
/// `0x00582580`, `CharaSetPos` `0x005396c0` at `0x0058273a`: pos `0x008d1664`, yaw `0x40490fdb` = `PI`).
const IKITERUKA_PS85_POSE: ([f32; 3], f32) = ([20_000.0, 0.0, 18_600.0], PI);

/// Stage 40 Lakeview Hotel 1F Restaurant (`rr41`) post-`piano_lau` James pose (`sh2pc.exe`
/// Stage 40 `ev_prog[11]` `0x0057bcc0`, `CharaSetPos` `0x005396c0` at `0x0057c03a`: pos `0x008cbef8`,
/// yaw `0.0`).
const PIANO_LAU_RR41_POSE: ([f32; 3], f32) = ([-59_930.5, 0.0, 61_014.5], 0.0);

/// Stage 42 Lakeview Hotel Room 312 (`rr91`) post-`vtr` James pose (`sh2pc.exe` Stage 42
/// `ev_prog[3]` `0x00577dd0`, `CharaSetPos` `0x005396c0` at `0x005781fa`: pos `0x008c947c`,
/// yaw `0x40490fdb` = `PI`).
const VTR_RR91_POSE: ([f32; 3], f32) = ([59_947.35, 0.0, 19_132.5], PI);

#[allow(clippy::too_many_arguments)]
const fn cutscene_stop(
    id: &'static str,
    title: &'static str,
    what_to_check: &'static str,
    stage_id: u16,
    room_id: &'static str,
    spawn_pos_override: Option<([f32; 3], f32)>,
    cutscene_id: &'static str,
    pre_grant_items: &'static [(u8, u16)],
    pre_set_flags: &'static [usize],
    flashlight_on: Option<bool>,
) -> QaTourStop {
    QaTourStop {
        id,
        title,
        what_to_check,
        stage_id,
        room_id: Some(room_id),
        spawn_pos_override,
        cutscene_id: Some(cutscene_id),
        drop_into_gameplay_after_cutscene: true,
        pre_grant_items,
        pre_set_flags,
        flashlight_on,
        weapon_equip: None,
        scripted_boss_spawns: &[],
    }
}

/// Curated playlist of 20 major in-game real-time 3D DramaDemo cutscenes across all acts.
pub const STOPS_CUTSCENES: &[QaTourStop] = &[
    cutscene_stop(
        "cs-first-toilet",
        "Restroom Mirror Intro (first_toilet)",
        "Mirror reflection, voice sync, subtitles & exit into er01",
        2,
        "er01",
        None,
        "first_toilet",
        GEAR_OPENING,
        &[],
        Some(false),
    ),
    cutscene_stop(
        "cs-tenbou",
        "Observation Deck (tenbou)",
        "Panning lake camera, Mary letter voiceover & ob01 handoff",
        3,
        "ob01",
        None,
        "tenbou",
        GEAR_OPENING,
        &[],
        Some(false),
    ),
    cutscene_stop(
        "cs-haka-agl",
        "Angela at Graveyard (haka_agl)",
        "James/Angela facial anim, voice sync & ca11 gameplay return",
        4,
        "ca11",
        Some((STG4_JAMES_POST_DEMO3_POS, STG4_JAMES_DEMO3_YAW)),
        "haka_agl",
        GEAR_OPENING,
        FLAGS_POST_INTRO,
        Some(false),
    ),
    cutscene_stop(
        "cs-first-battle",
        "First Lying Figure (first_battle)",
        "Tunnel lighting, radio static cue & plank combat handoff",
        5,
        "cb54",
        Some((
            STG5_FIRST_BATTLE_POST_PLAYER_POS,
            STG5_FIRST_BATTLE_POST_PLAYER_YAW,
        )),
        "first_battle",
        GEAR_TOWN_EAST,
        FLAGS_POST_INTRO,
        Some(false),
    ),
    cutscene_stop(
        "cs-gero-edi",
        "Meeting Eddie (gero_edi)",
        "Wood Side Room 101 lighting, Eddie anim & dialogue sync",
        6,
        "ap100",
        Some(GERO_EDI_AP100_POSE),
        "gero_edi",
        GEAR_TOWN_EAST,
        FLAGS_POST_INTRO,
        Some(true),
    ),
    cutscene_stop(
        "cs-kagikeri",
        "Laura Kicks Key (kagikeri)",
        "Wood Side 3F bars framing, Laura anim & ap104 return",
        8,
        "ap104",
        None,
        "kagikeri",
        GEAR_APARTMENTS,
        FLAGS_POST_WOODSIDE_FLASHLIGHT,
        Some(true),
    ),
    cutscene_stop(
        "cs-sankaku1",
        "Room 307 PH Closet (sankaku1)",
        "Closet slat lighting, Pyramid Head anim & Room 307 drop-in",
        9,
        "ap18",
        Some(resolve_closet_post_cutscene_spawn(false)),
        "sankaku1",
        GEAR_APARTMENTS,
        FLAGS_POST_WOODSIDE_FLASHLIGHT,
        Some(true),
    ),
    cutscene_stop(
        "cs-knife-agl",
        "Angela Mirror & Knife (knife_agl)",
        "Blue Creek Room 109 mirror, knife handoff & ap84 return",
        10,
        "ap84",
        Some(KNIFE_AGL_AP84_POSE),
        "knife_agl",
        GEAR_APARTMENTS,
        FLAGS_POST_WOODSIDE_FLASHLIGHT,
        Some(true),
    ),
    cutscene_stop(
        "cs-ap-boss",
        "PH Stairwell Intro (ap_boss)",
        "Pyramid Head stairwell reveal, siren cue & boss handoff",
        12,
        "ap88",
        None,
        "ap_boss",
        GEAR_APARTMENTS,
        FLAGS_POST_WOODSIDE_FLASHLIGHT,
        Some(true),
    ),
    cutscene_stop(
        "cs-deai",
        "Meeting Maria at Park (deai_c)",
        "Rosewater Park fog, Maria reveal & cc07 gameplay return",
        14,
        "cc07",
        Some(DEAI_CC07_POSE),
        "deai_c",
        GEAR_APARTMENTS,
        FLAGS_POST_WOODSIDE_FLASHLIGHT,
        Some(false),
    ),
    cutscene_stop(
        "cs-bp-edi-1",
        "Bowl-O-Rama Eddie & Laura (bp_edi_1)",
        "Bowling alley interior, pizza box prop & bw01 drop-in",
        15,
        "bw01",
        Some(BP_EDI_BW01_POSE),
        "bp_edi_1",
        GEAR_APARTMENTS,
        FLAGS_POST_ROSEWATER_MARIA,
        Some(false),
    ),
    cutscene_stop(
        "cs-kanaami",
        "Brookhaven Roof Ambush (kanaami)",
        "Pyramid Head roof push, fence break & camera framing",
        21,
        "hp137",
        Some(KANAAMI_HP137_POSE),
        "kanaami",
        GEAR_HOSPITAL,
        FLAGS_POST_ROSEWATER_MARIA,
        Some(false),
    ),
    cutscene_stop(
        "cs-go-to-ura",
        "Hospital Otherworld Shift (go_to_ura_a)",
        "Post-Flesh Lips transition & Brookhaven Otherworld drop-in (hp170)",
        22,
        "hp37",
        Some(FLESH_LIPS_BOSS_JAMES_POSE),
        "go_to_ura_a",
        GEAR_HOSPITAL,
        FLAGS_POST_ROSEWATER_NO_MARIA,
        Some(true),
    ),
    cutscene_stop(
        "cs-edi-korosu",
        "Prison Cafeteria Eddie (edi_korosu)",
        "Toluca Prison lighting, Eddie monologue & ps21 return",
        31,
        "ps21",
        Some(EDI_KOROSU_PS21_POSE),
        "edi_korosu",
        GEAR_LATE_GAME,
        FLAGS_NIGHT_TOWN,
        Some(true),
    ),
    cutscene_stop(
        "cs-ikiteruka",
        "Maria Behind Bars (ikiteruka_1)",
        "Labyrinth cell lighting, bar shadows & Maria dialogue",
        34,
        "ps85",
        Some(IKITERUKA_PS85_POSE),
        "ikiteruka_1",
        GEAR_LATE_GAME,
        FLAGS_NIGHT_TOWN,
        Some(true),
    ),
    cutscene_stop(
        "cs-papa-agl",
        "Angela & Abstract Daddy (papa_agl_a)",
        "Labyrinth East confrontation, TV prop & ps97 drop-in",
        35,
        "ps97",
        Some(ABSTRACT_DADDY_POST_OUTRO_JAMES_POSE),
        "papa_agl_a",
        GEAR_LATE_GAME,
        FLAGS_NIGHT_TOWN,
        Some(true),
    ),
    cutscene_stop(
        "cs-killer-edi",
        "Meat Locker Eddie (killer_edi)",
        "Cold storage lighting, Eddie confrontation & ps189 drop-in",
        37,
        "ps189",
        Some(EDDIE_R1_POST_INTRO_JAMES_POSE),
        "killer_edi",
        GEAR_LATE_GAME,
        FLAGS_NIGHT_TOWN,
        Some(true),
    ),
    cutscene_stop(
        "cs-piano-lau",
        "Hotel Restaurant Laura (piano_lau)",
        "Lakeview Hotel 1F lighting, letter reveal & rr41 return",
        40,
        "rr41",
        Some(PIANO_LAU_RR41_POSE),
        "piano_lau",
        GEAR_LATE_GAME,
        FLAGS_NIGHT_TOWN,
        Some(false),
    ),
    cutscene_stop(
        "cs-vtr",
        "Room 312 Videotape (vtr)",
        "Hybrid .dds + murder.bik FMV chain & Room 312 aftermath",
        42,
        "rr91",
        Some(VTR_RR91_POSE),
        "vtr",
        GEAR_LATE_GAME,
        FLAGS_NIGHT_TOWN,
        Some(false),
    ),
    cutscene_stop(
        "cs-fire-agl",
        "Burning Staircase Angela (fire_agl)",
        "Flame VFX, emotional dialogue & ru21 gameplay handoff",
        47,
        "ru21",
        None,
        "fire_agl",
        GEAR_LATE_GAME,
        FLAGS_POST_ROOM312_TAPE,
        Some(false),
    ),
];
