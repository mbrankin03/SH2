//! Canonical 58-stage [`StageRoomDescriptor`] table (`SH2-50`, `SH2-246`).
//!
//! Verified 1:1 against retail PC `sh2pc.exe` `StgOverlayGetStageData` (`0x00494ec0`, jump table
//! `0x00495048`), PS2 prototype `SLUS_202.28` (`0x00228670`), `RoomName` (`0x001af0f0`), and
//! retail `data/bg/` + `data/bg2/` files on disk.

use super::StageRoomDescriptor;

/// Helper constructor keeping each stage entry concise and within the anti-monolith LOC ceiling.
const fn desc(
    stage_id: u16,
    stage_name: &'static str,
    default_room_id: &'static str,
    default_cam_rel_path: &'static str,
) -> StageRoomDescriptor {
    StageRoomDescriptor {
        stage_id,
        stage_name,
        default_room_id,
        default_cam_rel_path,
    }
}

/// Returns the canonical [`StageRoomDescriptor`] for retail stages `1..=58`
/// (*Letter from Silent Heaven* stages `1..=52` and *Born from a Wish* stages `53..=58`).
///
/// Every entry is cross-checked against `sh2pc.exe` `0x00495048` (`Stage_Data` VA + `glb_crd`
/// at `+0x24`) and incoming `StageChange` room coordinates.
#[must_use]
pub const fn stage_room_descriptor(stage_id: u16) -> Option<StageRoomDescriptor> {
    Some(match stage_id {
        // Stage 1: `stg_tgs_trial` (`sh2pc 0x008eebd0`, `glb_crd = 10` `hp`).
        1 => desc(
            1,
            "Brookhaven Hospital (TGS Trial)",
            "hp01",
            "bg/hp/hp01.cam",
        ),
        // Stage 2: `stg_toilet` (`sh2pc 0x008ee400`, `glb_crd = 5` `er`).
        2 => desc(2, "Opening Restroom", "er01", "bg/er/er01.cam"),
        // Stage 3: `stg_ovservation` (`sh2pc 0x008ee0c8`, `glb_crd = 6` `ob`).
        3 => desc(3, "Observation Deck", "ob01", "bg/ob/ob01.cam"),
        // Stage 4: `stg_forest` (`sh2pc 0x008e7588`, `glb_crd = 1` `ca`, outdoor).
        4 => desc(4, "Forest Trail & Graveyard", "ca11", "bg/ca/ca11.cam"),
        // Stage 5: `stg_town_east` (`sh2pc 0x008e6e28`, `glb_crd = 2` `cb`, outdoor).
        5 => desc(5, "Silent Hill Town East", "cb54", "bg/cb/cb54.cam"),
        // Stage 6: `stg_apart_e1f` (`sh2pc 0x008e5d58`, `glb_crd = 9` `ap`, lobby entry `ap06`).
        6 => desc(6, "Wood Side Apartments 1F", "ap06", "bg/ap/ap06.cam"),
        // Stage 7: `stg_apart_e2f` (`sh2pc 0x008e48c8`, `glb_crd = 9` `ap`).
        7 => desc(7, "Wood Side Apartments 2F", "ap34", "bg/ap/ap34.cam"),
        // Stage 8: `stg_apart_e3fw` (`sh2pc 0x008e2db0`, `glb_crd = 9` `ap`).
        8 => desc(
            8,
            "Wood Side Apartments 3F West",
            "ap104",
            "bg/ap/ap104.cam",
        ),
        // Stage 9: `stg_apart_e3fe` (`sh2pc 0x008e2380`, `glb_crd = 9` `ap`).
        9 => desc(9, "Wood Side Apartments 3F East", "ap18", "bg/ap/ap18.cam"),
        // Stage 10: `stg_apart_w1f` (`sh2pc 0x008e1640`, `glb_crd = 9` `ap`).
        10 => desc(10, "Blue Creek Apartments 1F", "ap84", "bg/ap/ap84.cam"),
        // Stage 11: `stg_apart_w2f` (`sh2pc 0x008e01a0`, `glb_crd = 9` `ap`, entry `ap96`).
        11 => desc(11, "Blue Creek Apartments 2F", "ap96", "bg/ap/ap96.cam"),
        // Stage 12: `stg_apart_stair` (`sh2pc 0x008df238`, `glb_crd = 9` `ap`, shared Wood Side `ap22` + Blue Creek `ap108`).
        12 => desc(
            12,
            "Apartments Lobby & Stairwells",
            "ap22",
            "bg/ap/ap22.cam",
        ),
        // Stage 13: `stg_apart_out` (`sh2pc 0x008de9c8`, `glb_crd = 2` `cb`, outdoor).
        13 => desc(
            13,
            "Wood Side Apartments Courtyard",
            "cb46",
            "bg/cb/cb46.cam",
        ),
        // Stage 14: `stg_town_west` (`sh2pc 0x008de538`, `glb_crd = 3` `cc`, outdoor).
        14 => desc(
            14,
            "Silent Hill Town West & Rosewater Park",
            "cc11",
            "bg/cc/cc11.cam",
        ),
        // Stage 15: `stg_bowling` (`sh2pc 0x008da970`, `glb_crd = 7` `bw`).
        15 => desc(15, "Pete's Bowl-O-Rama", "bw01", "bg/bw/bw01.cam"),
        // Stage 16: `stg_to_heaven` (`sh2pc 0x008da6b0`, `glb_crd = 3` `cc`, outdoor).
        16 => desc(16, "Heaven's Night Alley", "cc50", "bg/cc/cc50.cam"),
        // Stage 17: `stg_heaven_night` (`sh2pc 0x008da410`, `glb_crd = 8` `th`, entry `th01`).
        17 => desc(17, "Heaven's Night Interior", "th01", "bg/th/th01.cam"),
        // Stage 18: `stg_hospital_1f_f` (`sh2pc 0x008d9e70`, `glb_crd = 10` `hp`).
        18 => desc(18, "Brookhaven Hospital 1F", "hp01", "bg/hp/hp01.cam"),
        // Stage 19: `stg_hospital_2f_f` (`sh2pc 0x008d8c28`, `glb_crd = 10` `hp`, entry `hp73`).
        19 => desc(19, "Brookhaven Hospital 2F", "hp73", "bg/hp/hp73.cam"),
        // Stage 20: `stg_hospital_3f_f` (`sh2pc 0x008d7d60`, `glb_crd = 10` `hp`, entry `hp105`).
        20 => desc(20, "Brookhaven Hospital 3F", "hp105", "bg/hp/hp105.cam"),
        // Stage 21: `stg_hospital_rf_f` (`sh2pc 0x008d73d8`, `glb_crd = 10` `hp`, entry `hp21`).
        21 => desc(
            21,
            "Brookhaven Hospital Roof & Stairwell",
            "hp21",
            "bg/hp/hp21.cam",
        ),
        // Stage 22: `stg_hospital_1fw_b` (`sh2pc 0x008d7098`, `glb_crd = 10` `hp`, entry `hp178`).
        22 => desc(
            22,
            "Brookhaven Hospital 1F West (Otherworld)",
            "hp178",
            "bg/hp/hp178.cam",
        ),
        // Stage 23: `stg_hospital_1fe_b` (`sh2pc 0x008d6ac8`, `glb_crd = 10` `hp`, entry `hp150`).
        23 => desc(
            23,
            "Brookhaven Hospital 1F East (Otherworld)",
            "hp150",
            "bg/hp/hp150.cam",
        ),
        // Stage 24: `stg_hospital_2f_b` (`sh2pc 0x008d6548`, `glb_crd = 10` `hp`, entry `hp202`).
        24 => desc(
            24,
            "Brookhaven Hospital 2F (Otherworld)",
            "hp202",
            "bg/hp/hp202.cam",
        ),
        // Stage 25: `stg_hospital_3f_b` (`sh2pc 0x008d5fd8`, `glb_crd = 10` `hp`, entry `hp206`).
        25 => desc(
            25,
            "Brookhaven Hospital 3F (Otherworld)",
            "hp206",
            "bg/hp/hp206.cam",
        ),
        // Stage 26: `stg_hospital_bf_b` (`sh2pc 0x008d5460`, `glb_crd = 10` `hp`, entry `hp158`).
        26 => desc(
            26,
            "Brookhaven Hospital Basement (Otherworld)",
            "hp158",
            "bg/hp/hp158.cam",
        ),
        // Stage 27: `stg_hospital_pass` (`sh2pc 0x008d4ba0`, `glb_crd = 10` `hp`, PH chase corridor `hp230`).
        27 => desc(
            27,
            "Brookhaven Hospital Basement Corridor",
            "hp230",
            "bg/hp/hp230.cam",
        ),
        // Stage 28: `stg_society` (`sh2pc 0x008d4950`, `glb_crd = 11` `ps`).
        28 => desc(
            28,
            "Silent Hill Historical Society",
            "ps01",
            "bg/ps/ps01.cam",
        ),
        // Stage 29: `stg_delusion_2` (`sh2pc 0x008d4648`, `glb_crd = 11` `ps`).
        29 => desc(
            29,
            "Historical Society Underground",
            "ps13",
            "bg/ps/ps13.cam",
        ),
        // Stage 30: `stg_delusion_3` (`sh2pc 0x008d4208`, `glb_crd = 11` `ps`, well & Bug Room `ps55`).
        30 => desc(
            30,
            "Historical Society Well & Bug Room",
            "ps55",
            "bg/ps/ps55.cam",
        ),
        // Stage 31: `stg_prison_n` (`sh2pc 0x008d3518`, `glb_crd = 11` `ps`).
        31 => desc(31, "Toluca Prison North", "ps21", "bg/ps/ps21.cam"),
        // Stage 32: `stg_prison_s` (`sh2pc 0x008d2738`, `glb_crd = 11` `ps`, entry `ps29`).
        32 => desc(32, "Toluca Prison South", "ps29", "bg/ps/ps29.cam"),
        // Stage 33: `stg_prison_bf` (`sh2pc 0x008d1c48`, `glb_crd = 11` `ps`, entry `ps47`).
        33 => desc(33, "Toluca Prison Basement", "ps47", "bg/ps/ps47.cam"),
        // Stage 34: `stg_labyrinth_w` (`sh2pc 0x008d1470`, `glb_crd = 11` `ps`, entry `ps66`).
        34 => desc(34, "Labyrinth West", "ps66", "bg/ps/ps66.cam"),
        // Stage 35: `stg_labyrinth_e` (`sh2pc 0x008d0230`, `glb_crd = 11` `ps`).
        35 => desc(35, "Labyrinth East", "ps97", "bg/ps/ps97.cam"),
        // Stage 36: `stg_labyrinth_n` (`sh2pc 0x008cf2d8`, `glb_crd = 11` `ps`, entry `ps105`).
        36 => desc(36, "Labyrinth North", "ps105", "bg/ps/ps105.cam"),
        // Stage 37: `stg_eddie_boss` (`sh2pc 0x008ccff8`, `glb_crd = 11` `ps`).
        37 => desc(37, "Meat Locker (Eddie Boss)", "ps189", "bg/ps/ps189.cam"),
        // Stage 38: `stg_lake` (`sh2pc 0x008cc948`, `glb_crd = 4` `cd`, outdoor).
        38 => desc(38, "Toluca Lake", "cd01", "bg/cd/cd01.cam"),
        // Stage 39: `stg_hotel_bf_f` (`sh2pc 0x008cc640`, `glb_crd = 12` `rr`, Garden dock `rr01` + Basement).
        39 => desc(
            39,
            "Lakeview Hotel Garden & Basement",
            "rr01",
            "bg/rr/rr01.cam",
        ),
        // Stage 40: `stg_hotel_1f_f` (`sh2pc 0x008cbcf8`, `glb_crd = 12` `rr`).
        40 => desc(40, "Lakeview Hotel 1F", "rr25", "bg/rr/rr25.cam"),
        // Stage 41: `stg_hotel_2f_f` (`sh2pc 0x008ca3d0`, `glb_crd = 12` `rr`, entry `rr63`).
        41 => desc(41, "Lakeview Hotel 2F", "rr63", "bg/rr/rr63.cam"),
        // Stage 42: `stg_hotel_3f_f` (`sh2pc 0x008c91a8`, `glb_crd = 12` `rr`).
        42 => desc(42, "Lakeview Hotel 3F (Room 312)", "rr91", "bg/rr/rr91.cam"),
        // Stage 43: `stg_hotel_bf_b` (`sh2pc 0x008c8c20`, `glb_crd = 13` `ru`).
        43 => desc(
            43,
            "Lakeview Hotel Basement (Otherworld)",
            "ru09",
            "bg/ru/ru09.cam",
        ),
        // Stage 44: `stg_hotel_1f_b` (`sh2pc 0x008c81f8`, `glb_crd = 13` `ru`, entry `ru33`).
        44 => desc(
            44,
            "Lakeview Hotel 1F (Otherworld)",
            "ru33",
            "bg/ru/ru33.cam",
        ),
        // Stage 45: `stg_hotel_2f_b` (`sh2pc 0x008c7998`, `glb_crd = 13` `ru`, entry `ru49`).
        45 => desc(
            45,
            "Lakeview Hotel 2F (Otherworld)",
            "ru49",
            "bg/ru/ru49.cam",
        ),
        // Stage 46: `stg_hotel_3f_b` (`sh2pc 0x008c7200`, `glb_crd = 13` `ru`, entry `ru61`).
        46 => desc(
            46,
            "Lakeview Hotel 3F (Otherworld)",
            "ru61",
            "bg/ru/ru61.cam",
        ),
        // Stage 47: `stg_hotel_fire` (`sh2pc 0x008c6d88`, `glb_crd = 13` `ru`, Angela burning staircase `ru21`).
        47 => desc(
            47,
            "Lakeview Hotel Burning Staircase",
            "ru21",
            "bg/ru/ru21.cam",
        ),
        // Stage 48: `stg_end_recovery` (`sh2pc 0x007b12c0`, `glb_crd = 13` `ru`, Leave ending roof `ru73`).
        48 => desc(
            48,
            "Lakeview Hotel Final Boss (Leave)",
            "ru73",
            "bg/ru/ru73.cam",
        ),
        // Stage 49: `stg_end_maria` (`sh2pc 0x007b1f98`, `glb_crd = 13` `ru`, Maria ending roof `ru73`).
        49 => desc(
            49,
            "Lakeview Hotel Final Boss (Maria)",
            "ru73",
            "bg/ru/ru73.cam",
        ),
        // Stage 50: `stg_end_suicide` (`sh2pc 0x007b0598`, `glb_crd = 13` `ru`, In Water ending roof `ru73`).
        50 => desc(
            50,
            "Lakeview Hotel Final Boss (In Water)",
            "ru73",
            "bg/ru/ru73.cam",
        ),
        // Stage 51: `stg_end_rebirth` (`sh2pc 0x008c6940`, `glb_crd = 13` `ru`, Rebirth ending roof `ru73`).
        51 => desc(
            51,
            "Lakeview Hotel Final Boss (Rebirth)",
            "ru73",
            "bg/ru/ru73.cam",
        ),
        // Stage 52: `stg_end_dog` (`sh2pc 0x008c5f48`, `glb_crd = 14` `qp`, cutscene-only; no `qp05.cld` on disk).
        52 => desc(
            52,
            "Observation Room (Dog Ending)",
            "qp05",
            "bg/qp/qp05.cam",
        ),
        // Stage 53: `stg_wish_heaven` (`sh2pc 0x008c5de0`, `glb_crd = 8` `th`, BFaW opening `th01`).
        53 => desc(
            53,
            "Heaven's Night (Born from a Wish)",
            "th01",
            "bg/th/th01.cam",
        ),
        // Stage 54: `stg_wish_end` (`sh2pc 0x008c5970`, `glb_crd = 3` `cc`, outdoor).
        54 => desc(
            54,
            "Silent Hill Town West (Born from a Wish)",
            "cc51",
            "bg/cc/cc51.cam",
        ),
        // Stage 55: `stg_wish_1f` (`sh2pc 0x008c4548`, `glb_crd = 16` `ma`).
        55 => desc(55, "Baldwin Mansion 1F", "ma01", "bg2/ma/ma01.cam"),
        // Stage 56: `stg_wish_2f` (`sh2pc 0x008c3470`, `glb_crd = 16` `ma`, entry `ma33`).
        56 => desc(56, "Baldwin Mansion 2F", "ma33", "bg2/ma/ma33.cam"),
        // Stage 57: `stg_wish_bf` (`sh2pc 0x008c2978`, `glb_crd = 16` `ma`).
        57 => desc(57, "Baldwin Mansion Basement", "ma65", "bg2/ma/ma65.cam"),
        // Stage 58: `stg_wish_ap` (`sh2pc 0x008c2460`, `glb_crd = 9` `ap`).
        58 => desc(
            58,
            "Blue Creek Apartments (Born from a Wish)",
            "ap108",
            "bg/ap/ap108.cam",
        ),
        _ => return None,
    })
}
