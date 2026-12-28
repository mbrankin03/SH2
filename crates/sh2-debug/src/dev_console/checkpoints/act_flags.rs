//! Binary-verified starter inventories and Act-progression `EventFlags` sets for curated
//! playtest checkpoints (`SH2-247`).
//!
//! Every item ID matches `crates/sh2-core/src/inventory/catalog.rs`, and every flag index is
//! verified 1:1 against `SLUS_202.28` / `sh2pc.exe` (`AGENTS.md` §3).

/// Retail `ITEM_CATALOG` item IDs (`crates/sh2-core/src/inventory/catalog.rs`).
pub(crate) const ITEM_HEALTH_DRINK: u8 = 1;
pub(crate) const ITEM_FIRST_AID_KIT: u8 = 2;
pub(crate) const ITEM_HANDGUN: u8 = 4;
pub(crate) const ITEM_HANDGUN_BULLETS: u8 = 5;
pub(crate) const ITEM_SHOTGUN: u8 = 6;
pub(crate) const ITEM_SHOTGUN_SHELLS: u8 = 7;
pub(crate) const ITEM_HUNTING_RIFLE: u8 = 8;
pub(crate) const ITEM_RIFLE_SHELLS: u8 = 9;
pub(crate) const ITEM_REVOLVER: u8 = 10;
pub(crate) const ITEM_REVOLVER_BULLETS: u8 = 11;
pub(crate) const ITEM_WOODEN_PLANK: u8 = 13;
pub(crate) const ITEM_STEEL_PIPE: u8 = 14;
pub(crate) const ITEM_CHINESE_CLEAVER: u8 = 17;
pub(crate) const ITEM_FLASHLIGHT: u8 = 18;
pub(crate) const ITEM_RADIO: u8 = 19;
pub(crate) const ITEM_PHOTO_OF_MARY: u8 = 20;
pub(crate) const ITEM_LETTER_FROM_MARY: u8 = 21;

/// Flag `32` (`0x20`): Stage 2 `first_toilet` intro completed (`cutscene_handoff.rs`).
pub(crate) const FLAG_INTRO_TOILET_DONE: usize = 0x0020;
/// Flag `33` (`0x21`): Stage 3 `tenbou` intro completed (`cutscene_handoff.rs`).
pub(crate) const FLAG_INTRO_TENBOU_DONE: usize = 0x0021;
/// Flag `517` (`0x205`): `tenbou` BGM switch (`sh2pc.exe` `0x005a0936`).
pub(crate) const FLAG_TENBOU_BGM_SWITCH: usize = 517;
/// Flag `1504` (`0x5e0`): `tenbou` post-demo flag A (`sh2pc.exe` `0x005a08b9`).
pub(crate) const FLAG_TENBOU_POST_A: usize = 1504;
/// Flag `1553` (`0x611`): `tenbou` post-demo flag B (`sh2pc.exe` `0x005a08c2`).
pub(crate) const FLAG_TENBOU_POST_B: usize = 1553;
/// Flag `625`: Wood Side Apartments Room 205 mannequin flashlight pickup (`sh2pc.exe` `0x0050a010`).
pub(crate) const FLAG_WOODSIDE_FLASHLIGHT_PICKUP: usize = 625;
/// Flag `152`: Met Maria at Rosewater Park (`sh2pc.exe` `0x00593af0`).
pub(crate) const FLAG_MET_MARIA_ROSEWATER: usize = 152;
/// Flag `15`: Maria is currently accompanying James (`sh2pc.exe` `0x00593af0` / `0x00591bd0`).
pub(crate) const FLAG_MARIA_ACCOMPANYING: usize = 15;
/// Flag `251`: Brookhaven Otherworld completed / Night Town active (`sh2pc.exe` `0x00591c00`).
pub(crate) const FLAG_NIGHT_TOWN_ACTIVE: usize = 251;
/// Flag `168`: Nighttime environment flag (`sh2pc.exe` `0x00440eef` / `0x01f7a9f4 & 0x100`).
pub(crate) const FLAG_NIGHT_ENVIRONMENT: usize = 168;
/// Flag `475`: Lakeview Hotel Room 312 videotape watched (`sh2pc.exe` `stage_hotel_3f_f`).
pub(crate) const FLAG_WATCHED_ROOM_312_TAPE: usize = 475;
/// Flag `482` (`0x1e2`): Angela burning staircase cutscene (`demo_id == 0x53`) completed
/// (`STAGE_HOTEL_FIRE_EV[1]` `sh2pc.exe` `0x008c6cc0`: `ev(0x81e20268, ...)`).
pub(crate) const FLAG_RU21_ANGELA_DONE: usize = 482;

/// Opening Restroom / Observation Deck / Forest Trail starter gear.
pub(crate) const GEAR_OPENING: &[(u8, u16)] =
    &[(ITEM_PHOTO_OF_MARY, 1), (ITEM_LETTER_FROM_MARY, 1)];

/// Town East & Wood Side 1F entry gear (NO Flashlight `18` so Room 205 `ap30` pickup +
/// glowing mannequin spotlight can be tested authentically).
pub(crate) const GEAR_TOWN_EAST: &[(u8, u16)] = &[
    (ITEM_PHOTO_OF_MARY, 1),
    (ITEM_LETTER_FROM_MARY, 1),
    (ITEM_RADIO, 1),
    (ITEM_WOODEN_PLANK, 1),
    (ITEM_HEALTH_DRINK, 2),
];

/// Post-Room-205 Apartments / Town West / Bowling gear (Flashlight `18` + Handgun `4`).
pub(crate) const GEAR_APARTMENTS: &[(u8, u16)] = &[
    (ITEM_PHOTO_OF_MARY, 1),
    (ITEM_LETTER_FROM_MARY, 1),
    (ITEM_FLASHLIGHT, 1),
    (ITEM_RADIO, 1),
    (ITEM_WOODEN_PLANK, 1),
    (ITEM_HANDGUN, 1),
    (ITEM_HANDGUN_BULLETS, 40),
    (ITEM_HEALTH_DRINK, 3),
    (ITEM_FIRST_AID_KIT, 1),
];

/// Brookhaven Hospital & Historical Society gear (Steel Pipe + Shotgun).
pub(crate) const GEAR_HOSPITAL: &[(u8, u16)] = &[
    (ITEM_PHOTO_OF_MARY, 1),
    (ITEM_LETTER_FROM_MARY, 1),
    (ITEM_FLASHLIGHT, 1),
    (ITEM_RADIO, 1),
    (ITEM_STEEL_PIPE, 1),
    (ITEM_HANDGUN, 1),
    (ITEM_HANDGUN_BULLETS, 60),
    (ITEM_SHOTGUN, 1),
    (ITEM_SHOTGUN_SHELLS, 18),
    (ITEM_HEALTH_DRINK, 4),
    (ITEM_FIRST_AID_KIT, 2),
];

/// Prison / Labyrinth / Lakeview Hotel late-game gear (Hunting Rifle added).
pub(crate) const GEAR_LATE_GAME: &[(u8, u16)] = &[
    (ITEM_PHOTO_OF_MARY, 1),
    (ITEM_LETTER_FROM_MARY, 1),
    (ITEM_FLASHLIGHT, 1),
    (ITEM_RADIO, 1),
    (ITEM_STEEL_PIPE, 1),
    (ITEM_HANDGUN, 1),
    (ITEM_HANDGUN_BULLETS, 80),
    (ITEM_SHOTGUN, 1),
    (ITEM_SHOTGUN_SHELLS, 24),
    (ITEM_HUNTING_RIFLE, 1),
    (ITEM_RIFLE_SHELLS, 12),
    (ITEM_HEALTH_DRINK, 5),
    (ITEM_FIRST_AID_KIT, 3),
];

/// *Born from a Wish* Maria starter gear (Revolver + Chinese Cleaver).
pub(crate) const GEAR_MARIA_BFAW: &[(u8, u16)] = &[
    (ITEM_REVOLVER, 1),
    (ITEM_REVOLVER_BULLETS, 30),
    (ITEM_CHINESE_CLEAVER, 1),
    (ITEM_HEALTH_DRINK, 2),
    (ITEM_FIRST_AID_KIT, 1),
];

/// Flags active after the opening `first_toilet` + `tenbou` cutscenes (Observation -> Wood Side 1F).
pub(crate) const FLAGS_POST_INTRO: &[usize] = &[
    FLAG_INTRO_TOILET_DONE,
    FLAG_INTRO_TENBOU_DONE,
    FLAG_TENBOU_BGM_SWITCH,
    FLAG_TENBOU_POST_A,
    FLAG_TENBOU_POST_B,
];

/// Flags active after Wood Side Room 205 flashlight pickup (`flag 625`).
pub(crate) const FLAGS_POST_WOODSIDE_FLASHLIGHT: &[usize] = &[
    FLAG_INTRO_TOILET_DONE,
    FLAG_INTRO_TENBOU_DONE,
    FLAG_TENBOU_BGM_SWITCH,
    FLAG_TENBOU_POST_A,
    FLAG_TENBOU_POST_B,
    FLAG_WOODSIDE_FLASHLIGHT_PICKUP,
];

/// Flags active after meeting Maria at Rosewater Park (`flags 625, 152, 15`).
pub(crate) const FLAGS_POST_ROSEWATER_MARIA: &[usize] = &[
    FLAG_INTRO_TOILET_DONE,
    FLAG_INTRO_TENBOU_DONE,
    FLAG_TENBOU_BGM_SWITCH,
    FLAG_TENBOU_POST_A,
    FLAG_TENBOU_POST_B,
    FLAG_WOODSIDE_FLASHLIGHT_PICKUP,
    FLAG_MET_MARIA_ROSEWATER,
    FLAG_MARIA_ACCOMPANYING,
];

/// Flags active after meeting Maria at Rosewater Park when she is temporarily separated from James
/// (e.g. Hospital Examination Room / Flesh Lips `go_to_ura_a`, omitting `FLAG_MARIA_ACCOMPANYING`).
pub(crate) const FLAGS_POST_ROSEWATER_NO_MARIA: &[usize] = &[
    FLAG_INTRO_TOILET_DONE,
    FLAG_INTRO_TENBOU_DONE,
    FLAG_TENBOU_BGM_SWITCH,
    FLAG_TENBOU_POST_A,
    FLAG_TENBOU_POST_B,
    FLAG_WOODSIDE_FLASHLIGHT_PICKUP,
    FLAG_MET_MARIA_ROSEWATER,
];

/// Flags active after Flesh Lips boss fight entering Brookhaven Hospital Otherworld 1F (`hp178`,
/// Stage 22). Includes `flag(207..=214)` (`flag_work[6]` `0x01f7a9f8` bits `15..=22`: e.g. Flesh Lips
/// defeated `flag(210)` `0x40000` at `sh2pc.exe` `0x004b3544`/Hospital transition `flag(213..=214)`
/// `0x0058be89`/`0x0058c005`) and omits `FLAG_MARIA_ACCOMPANYING` (`flag(15)`).
pub(crate) const FLAGS_POST_FLESH_LIPS_OTHERWORLD: &[usize] = &[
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
    210,
    211,
    212,
    213,
    214,
];

/// Flags active after Brookhaven Otherworld (`flags 625, 152, 251, 168`: Night Town -> Hotel 312).
pub(crate) const FLAGS_NIGHT_TOWN: &[usize] = &[
    FLAG_INTRO_TOILET_DONE,
    FLAG_INTRO_TENBOU_DONE,
    FLAG_TENBOU_BGM_SWITCH,
    FLAG_TENBOU_POST_A,
    FLAG_TENBOU_POST_B,
    FLAG_WOODSIDE_FLASHLIGHT_PICKUP,
    FLAG_MET_MARIA_ROSEWATER,
    FLAG_NIGHT_TOWN_ACTIVE,
    FLAG_NIGHT_ENVIRONMENT,
];

/// Flags active after watching the Room 312 videotape (`flag 475`: Hotel Otherworld -> Final Boss).
pub(crate) const FLAGS_POST_ROOM312_TAPE: &[usize] = &[
    FLAG_INTRO_TOILET_DONE,
    FLAG_INTRO_TENBOU_DONE,
    FLAG_TENBOU_BGM_SWITCH,
    FLAG_TENBOU_POST_A,
    FLAG_TENBOU_POST_B,
    FLAG_WOODSIDE_FLASHLIGHT_PICKUP,
    FLAG_MET_MARIA_ROSEWATER,
    FLAG_NIGHT_TOWN_ACTIVE,
    FLAG_NIGHT_ENVIRONMENT,
    FLAG_WATCHED_ROOM_312_TAPE,
];

/// Flags active in `ru21` Burning Staircase after Angela's cutscene (`flag 482`, `STAGE_HOTEL_FIRE_EV[1]`
/// `sh2pc.exe` `0x008c6cc0`), arming the `ev_prog[2]` fire-wall damage/knockback trigger.
pub(crate) const FLAGS_RU21_POST_ANGELA: &[usize] = &[
    FLAG_INTRO_TOILET_DONE,
    FLAG_INTRO_TENBOU_DONE,
    FLAG_TENBOU_BGM_SWITCH,
    FLAG_TENBOU_POST_A,
    FLAG_TENBOU_POST_B,
    FLAG_WOODSIDE_FLASHLIGHT_PICKUP,
    FLAG_MET_MARIA_ROSEWATER,
    FLAG_NIGHT_TOWN_ACTIVE,
    FLAG_NIGHT_ENVIRONMENT,
    FLAG_WATCHED_ROOM_312_TAPE,
    FLAG_RU21_ANGELA_DONE,
];
