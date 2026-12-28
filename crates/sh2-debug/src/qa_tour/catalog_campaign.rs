//! Curated full-game Campaign QA Tour catalog (`SH2-379`).
//!
//! All stage IDs (`1..=58`), room codes, spawn poses, item IDs, and event flags are derived 1:1
//! from verified `sh2-core` tables (`room_loader::descriptors`, `campaign::replay::routes`,
//! `dev_console::checkpoints::act_flags`).

use std::f32::consts::{FRAC_PI_2, PI};

use sh2_core::ai::creatures::insects::APART_E2F_INSECT_HOME_POS_MM;

use crate::dev_console::checkpoints::act_flags::{
    FLAGS_NIGHT_TOWN, FLAGS_POST_FLESH_LIPS_OTHERWORLD, FLAGS_POST_INTRO, FLAGS_POST_ROOM312_TAPE,
    FLAGS_POST_ROSEWATER_MARIA, FLAGS_POST_WOODSIDE_FLASHLIGHT, FLAGS_RU21_POST_ANGELA,
    GEAR_APARTMENTS, GEAR_HOSPITAL, GEAR_LATE_GAME, GEAR_OPENING, GEAR_TOWN_EAST, ITEM_HANDGUN,
    ITEM_HUNTING_RIFLE, ITEM_SHOTGUN, ITEM_WOODEN_PLANK,
};

use super::QaTourStop;

/// Binary-verified Wood Side Room 205 (`ap30`) spawn pose (`crates/sh2-core/src/campaign/replay/routes.rs`,
/// `stg_apart_e2f` `sh2pc.exe` `0x008e2d88`).
pub(super) const WOODSIDE_ROOM205_AP30_POSE: ([f32; 3], f32) = ([-20_000.0, 0.0, 20_800.0], PI);

/// Binary-verified Wood Side Room 202 / Butterfly Room (`ap34`, `room_name == 0x16`) floor spawn
/// pose derived from `APART_E2F_INSECT_HOME_POS_MM` (`sh2pc.exe` `.rdata` table `0x008e3254`:
/// `[-22800.0, -700.0, 59200.0]`).
pub(super) const WOODSIDE_ROOM202_AP34_POSE: ([f32; 3], f32) = (
    [
        APART_E2F_INSECT_HOME_POS_MM[0],
        0.0,
        APART_E2F_INSECT_HOME_POS_MM[2],
    ],
    0.0,
);

/// Binary-verified Stage 22 `hp178` spawn pose (`sh2pc.exe` `0x008d6d5e`, `ev[12]` doorway
/// X = `-105177.5` + 250 mm clearance along `+X`, corridor Z = `-260200.0`, facing `+X` = `FRAC_PI_2`;
/// verified inside `hp178.cld` floor `x=[-105500,-93850], z=[-261550,-258600]` and `hp178.cam[0]`).
pub(super) const HOSPITAL_OTHERWORLD_1F_HP178_POSE: ([f32; 3], f32) =
    ([-104_927.5, 0.0, -260_200.0], FRAC_PI_2);

/// Binary-verified Stage 14 `cc50` spawn pose outside Brookhaven Hospital (`sh2pc.exe` `0x008da6b0`,
/// `Stage 14 ev[11]` -> `(-98875.0, 0.0, 42068.2)`).
pub(super) const TOWN_WEST_NIGHT_CC50_POSE: ([f32; 3], f32) = ([-98_875.0, 0.0, 42_068.2], 0.0);

/// Helper constructor keeping static gameplay stop declarations concise.
#[allow(clippy::too_many_arguments)]
pub(super) const fn gameplay_stop(
    id: &'static str,
    title: &'static str,
    what_to_check: &'static str,
    stage_id: u16,
    room_id: Option<&'static str>,
    spawn_pos_override: Option<([f32; 3], f32)>,
    pre_grant_items: &'static [(u8, u16)],
    pre_set_flags: &'static [usize],
    flashlight_on: Option<bool>,
    weapon_equip: Option<u8>,
) -> QaTourStop {
    QaTourStop {
        id,
        title,
        what_to_check,
        stage_id,
        room_id,
        spawn_pos_override,
        cutscene_id: None,
        drop_into_gameplay_after_cutscene: false,
        pre_grant_items,
        pre_set_flags,
        flashlight_on,
        weapon_equip,
        scripted_boss_spawns: &[],
    }
}

/// Curated full-game Campaign QA tour (18 high-signal stops across all acts).
pub const STOPS_CAMPAIGN: &[QaTourStop] = &[
    gameplay_stop(
        "camp-ob01",
        "Observation Deck (ob01)",
        "Outdoor fog, lake horizon, railing camera rail & footsteps",
        3,
        Some("ob01"),
        None,
        GEAR_OPENING,
        FLAGS_POST_INTRO,
        Some(false),
        None,
    ),
    gameplay_stop(
        "camp-ca11",
        "Forest Trail & Graveyard (ca11)",
        "Foliage alpha cutouts, wet trail SFX & outdoor LoadBg streaming",
        4,
        Some("ca04"),
        None,
        GEAR_OPENING,
        FLAGS_POST_INTRO,
        Some(false),
        None,
    ),
    gameplay_stop(
        "camp-cb54",
        "Silent Hill Town East (cb54)",
        "Thick town fog, road camera rails & radio static proximity",
        5,
        Some("cb64"),
        None,
        GEAR_TOWN_EAST,
        FLAGS_POST_INTRO,
        Some(false),
        Some(ITEM_WOODEN_PLANK),
    ),
    gameplay_stop(
        "camp-ap06",
        "Wood Side Apartments 1F (ap06)",
        "Lobby darkness, apartment map pickup & staircase doors",
        6,
        Some("ap06"),
        None,
        GEAR_TOWN_EAST,
        FLAGS_POST_INTRO,
        Some(false),
        Some(ITEM_WOODEN_PLANK),
    ),
    // Authentic Room 205: NO flashlight & flag 625 unset so glowing mannequin dress spotlight triggers.
    gameplay_stop(
        "camp-ap30",
        "Wood Side Room 205 Mannequin (ap30)",
        "Glowing dress fake spotlight, flashlight pickup & mannequin wake",
        7,
        Some("ap30"),
        Some(WOODSIDE_ROOM205_AP30_POSE),
        GEAR_TOWN_EAST,
        FLAGS_POST_INTRO,
        Some(false),
        Some(ITEM_WOODEN_PLANK),
    ),
    gameplay_stop(
        "camp-ap34",
        "Wood Side Room 202 Moths (ap34)",
        "Butterfly/moth swarm insects, flashlight shadow & wall hole",
        7,
        Some("ap34"),
        Some(WOODSIDE_ROOM202_AP34_POSE),
        GEAR_APARTMENTS,
        FLAGS_POST_WOODSIDE_FLASHLIGHT,
        Some(true),
        Some(ITEM_HANDGUN),
    ),
    gameplay_stop(
        "camp-ap18",
        "Wood Side Room 307 PH Closet (ap18)",
        "Closet corridor lighting, flashlight shadows & 3F East doors",
        9,
        Some("ap104"),
        None,
        GEAR_APARTMENTS,
        FLAGS_POST_WOODSIDE_FLASHLIGHT,
        Some(true),
        Some(ITEM_HANDGUN),
    ),
    gameplay_stop(
        "camp-ap84",
        "Blue Creek Apartments 1F (ap84)",
        "Grungy Blue Creek corridors, coin desk & enemy radio static",
        10,
        Some("ap92"),
        None,
        GEAR_APARTMENTS,
        FLAGS_POST_WOODSIDE_FLASHLIGHT,
        Some(true),
        Some(ITEM_HANDGUN),
    ),
    gameplay_stop(
        "camp-cc11",
        "Town West & Rosewater Park (cc11)",
        "Lakefront fog, park statues & outdoor streaming transitions",
        14,
        Some("cc76"),
        None,
        GEAR_APARTMENTS,
        FLAGS_POST_WOODSIDE_FLASHLIGHT,
        Some(false),
        Some(ITEM_HANDGUN),
    ),
    gameplay_stop(
        "camp-hp01",
        "Brookhaven Hospital 1F (hp01)",
        "Hospital reception lighting, nurses & map/door transitions",
        18,
        Some("hp01"),
        None,
        GEAR_HOSPITAL,
        FLAGS_POST_ROSEWATER_MARIA,
        Some(true),
        Some(ITEM_SHOTGUN),
    ),
    gameplay_stop(
        "camp-hp178",
        "Brookhaven Otherworld 1F (hp178)",
        "Rusty Otherworld textures, darkness falloff & ambient audio",
        22,
        Some("hp178"),
        Some(HOSPITAL_OTHERWORLD_1F_HP178_POSE),
        GEAR_HOSPITAL,
        FLAGS_POST_FLESH_LIPS_OTHERWORLD,
        Some(true),
        Some(ITEM_SHOTGUN),
    ),
    gameplay_stop(
        "camp-ps01",
        "Historical Society (ps01)",
        "Gallery paintings, Pyramid Head portrait & long descending stairs",
        28,
        Some("ps01"),
        None,
        GEAR_HOSPITAL,
        FLAGS_NIGHT_TOWN,
        Some(true),
        Some(ITEM_SHOTGUN),
    ),
    gameplay_stop(
        "camp-ps21",
        "Toluca Prison North (ps21)",
        "Cellblock shadows, tablet doors & prison ambient soundscape",
        31,
        Some("ps21"),
        None,
        GEAR_LATE_GAME,
        FLAGS_NIGHT_TOWN,
        Some(true),
        Some(ITEM_SHOTGUN),
    ),
    gameplay_stop(
        "camp-ps66",
        "Labyrinth West (ps66)",
        "Tight labyrinth corridors, rotating cube & wire fence geometry",
        34,
        Some("ps66"),
        None,
        GEAR_LATE_GAME,
        FLAGS_NIGHT_TOWN,
        Some(true),
        Some(ITEM_HUNTING_RIFLE),
    ),
    gameplay_stop(
        "camp-rr25",
        "Lakeview Hotel 1F (rr25)",
        "Grand lobby lighting, music box & piano restaurant entry",
        40,
        Some("rr29"),
        None,
        GEAR_LATE_GAME,
        FLAGS_NIGHT_TOWN,
        Some(true),
        Some(ITEM_HUNTING_RIFLE),
    ),
    gameplay_stop(
        "camp-rr91",
        "Lakeview Hotel 3F Room 312 (rr91)",
        "Room 312 VCR setup, lakeside window & pre-tape atmosphere",
        42,
        Some("rr87"),
        None,
        GEAR_LATE_GAME,
        FLAGS_NIGHT_TOWN,
        Some(true),
        Some(ITEM_HUNTING_RIFLE),
    ),
    gameplay_stop(
        "camp-ru33",
        "Lakeview Hotel Otherworld 1F (ru33)",
        "Charred waterlogged hotel lobby, reflections & Twin PH arena",
        44,
        Some("ru33"),
        None,
        GEAR_LATE_GAME,
        FLAGS_POST_ROOM312_TAPE,
        Some(true),
        Some(ITEM_HUNTING_RIFLE),
    ),
    gameplay_stop(
        "camp-ru21",
        "Burning Staircase (ru21)",
        "Fire wall VFX, Angela staircase lighting & flame knockback",
        47,
        Some("ru21"),
        None,
        GEAR_LATE_GAME,
        FLAGS_RU21_POST_ANGELA,
        Some(true),
        Some(ITEM_HUNTING_RIFLE),
    ),
];
