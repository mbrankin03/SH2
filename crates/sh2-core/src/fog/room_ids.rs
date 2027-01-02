//! Complete 1:1 retail `sh2pc.exe` `FUN_00494900` (`0x00494900`, `sh2pc_00490000.c:2438-3028`)
//! and `SLUS_202.28` `RoomName` (`0x001af0f0`, `Event/stg_name.c:41-955`) stage-code to canonical
//! `room_id` mapping (`SH2-537`).
//!
//! Every indoor room entry below is derived directly from evaluating retail `FUN_00494900` on the
//! room's retail `.cam` world-space `(x, z)` coordinates (`uVar3 = floor(x/20000 + 16) * 32 +
//! floor(z/20000 + 16)`, `cell = (uVar3 - (uVar3 & 0x20)) - (uVar3 & 1)`).

use super::constants::*;
use crate::cutscene::{R_FINAL_BOSS_RM_ID, R_HTL_RM_312_ID};

/// Maps a stage/map code (case-insensitive, e.g. `"ob01"`, `"ca12"`, `"ap72"`, `"ma81"`, `"qp05"`)
/// to its canonical retail `sh2pc.exe` `FUN_00494900` (`0x00494900`) `room_id`.
///
/// Returns `0` only for unknown/unmapped stage codes.
#[must_use]
pub fn room_id_from_stage_code(stage_code: &str) -> u32 {
    let lower = stage_code.trim().to_ascii_lowercase();
    match lower.as_str() {
        // Outdoor areas 1..=5 (`FUN_00494900` cases 1..=5, 0x11) + legacy checkpoint aliases.
        "ob01" => R_OBSV_DECK_ID,
        "wp01" => R_FOREST_CEMETERY_ID,
        s if s.starts_with("ca") => R_FOREST_CEMETERY_ID,
        "tw01" | "tw02" => R_TOWN_EAST_ID,
        "ap07" => R_APT_E_COURTYARD_ID,
        s if s.starts_with("cb") => R_TOWN_EAST_ID,
        "tw11" | "tw12" => R_TOWN_WEST_ID,
        s if s.starts_with("cc") => R_TOWN_WEST_ID,
        "lk01" | "tl01" => R_TOWN_LAKE_ID,
        s if s.starts_with("cd") => R_TOWN_LAKE_ID,

        // Area 6: Extra (`er*`, `RoomNameExtra` `0x001af2b0` / `FUN_00494900` case 6).
        "er01" => R_RESTROOM_START_ID,
        "er05" | "mh01" | "saul_mh" => R_MOTORHOME_ID,
        "er09" => 0x06,
        "er13" => 0xBE,

        // Area 7: Pete's Bowl-O-Rama (`bw*`, `RoomNameBowling` `0x001af3c0` / `FUN_00494900` case 7).
        "bw09" => 0x09,
        "bw05" => 0x0A,
        "bw01" => 0x0B,

        // Area 8: Heaven's Night (`th*`, `RoomNameHeaven` `0x001af440` / `FUN_00494900` case 8).
        "th05" => 0x0C,
        "th01" => 0x0D,
        "th09" => 0xD5,

        // Area 9: Wood Side & Blue Creek Apartments (`ap*`, `RoomNameApart` `0x001af4b0` / `FUN_00494900` case 9).
        "ap10" => 0x0F,
        "ap22" => 0x10,
        "ap26" => 0x11,
        "ap06" => 0x12,
        "ap18" => 0x13,
        "ap14" => 0x14,
        "ap50" => 0x15,
        "ap34" => 0x16,
        "ap30" => 0x17,
        "ap42" => crate::world::ROOM_APT_E_RM_208 as u32, // 0x18
        "ap46" => 0x19,
        "ap01" => 0x1A,
        "ap54" => 0x1B,
        "ap58" => 0x1C,
        "ap38" => 0x1D,
        "ap100" => 0x1E,
        "ap104" => 0x1F,
        "ap108" => 0x20,
        "ap88" => 0x21,
        "ap76" => 0x22,
        "ap80" => 0x23,
        "ap84" => 0x24,
        "ap92" => 0x25,
        "ap96" => 0x26,
        "ap64" => 0x27,
        "ap72" | "ap28" | "bc209" => R_APT_W_RM_208_209_ID, // 0x28

        // Area 10: Brookhaven Hospital & Otherworld (`hp*`, `RoomNameHospital` `0x001af7b0` / `FUN_00494900` case 10).
        "hp21" => 0x29,
        "hp25" => 0x2A,
        "hp137" => 0x2B,
        "hp05" => 0x2C,
        "hp13" => 0x2D,
        "hp17" => 0x2E,
        "hp09" => 0x2F,
        "hp37" => 0x30,
        "hp45" => 0x31,
        "hp145" => 0x32,
        "hp01" => 0x33,
        "hp41" => 0x34,
        "hp53" => 0x35,
        "hp49" => 0x36,
        "hp65" => 0x37,
        "hp89" => 0x38,
        "hp61" => 0x39,
        "hp85" => 0x3A,
        "hp73" => 0x3B,
        "hp69" => 0x3C,
        "hp109" => 0x3D,
        "hp105" => 0x3E,
        "hp97" => 0x3F,
        "hp101" => 0x40,
        "hp121" => 0x41,
        "hp125" => 0x42,
        "hp77" => 0x43,
        "hp113" => 0x44,
        "hp133" => 0x45,
        "hp158" => 0x46,
        "hp162" => 0x47,
        "hp174" => 0x48,
        "hp170" => 0x49,
        "hp154" => 0x4A,
        "hp234" => 0x4B,
        "hp186" => 0x4C,
        "hp150" => 0x4D,
        "hp178" => 0x4E,
        "hp182" => 0x4F,
        "hp202" => 0x50,
        "hp198" => 0x51,
        "hp194" => 0x52,
        "hp190" => 0x53,
        "hp210" => 0x54,
        "hp218" => 0x55,
        "hp222" => 0x56,
        "hp214" => 0x57,
        "hp206" => 0x58,
        "hp226" => 0x59,
        "hp29" => 0x5A,
        "hp230" => 0x5B,
        "hp99" => R_HTL_RM_312_ID, // legacy test alias

        // Area 11: Historical Society, Toluca Prison & Labyrinth (`ps*`, `RoomNameDelusion` `0x001afcb0`).
        "ps01" => 0x5C,
        "ps09" => 0x5D,
        "ps13" => 0x5E,
        "ps05" => 0x5F,
        "ps70" => 0x60,
        "ps15" => 0x61,
        "ps55" => 0x62,
        "ps37" => 0x63,
        "ps53" => 0x64,
        "ps39" => 0x65,
        "ps45" => 0x66,
        "ps19" => 0x67,
        "ps29" => 0x68,
        "ps25" => 0x69,
        "ps63" => 0x6A,
        "ps17" => 0x6B,
        "ps21" => 0x6C,
        "ps40" => 0x6D,
        "ps43" => 0x6E,
        "ps59" => 0x6F,
        "ps61" => 0x70,
        "ps56" => 0x71,
        "ps33" => 0x72,
        "ps72" => 0x73,
        "ps47" => 0x74,
        "ps49" => 0x75,
        "ps51" => 0x76,
        "ps57" => 0x77,
        "ps66" => 0x78,
        "ps101" => 0x79,
        "ps173" => 0x7A,
        "ps169" => 0x7B,
        "ps177" => 0x7C,
        "ps161" => 0x7D,
        "ps181" => 0x7E,
        "ps157" => 0x7F,
        "ps93" => 0x80,
        "ps153" => 0x81,
        "ps89" => 0x82,
        "ps141" => 0x83,
        "ps125" => 0x84,
        "ps137" => crate::world::R_BUG_RM_ID, // 0x85
        "ps105" => 0x86,
        "ps121" => 0x87,
        "ps145" => 0x88,
        "ps85" => 0x89,
        "ps97" => 0x8A,
        "ps109" => 0x8B,
        "ps113" => 0x8C,
        "ps149" => 0x8D,
        "ps185" => R_EDI_BOSS_CORRIDOR_ID,      // 0x8E
        "ed01" | "ps189" => R_EDI_BOSS_RM_1_ID, // 0x8F
        "ed02" | "ps193" => R_EDI_BOSS_RM_2_ID, // 0x90

        // Area 12: Lakeview Hotel (`rr*`, `RoomNameHotelFace` `0x001b02f0` / `FUN_00494900` case 12).
        "rr09" => 0x91,
        "rr25" => 0x92,
        "rr37" => 0x93,
        "rr55" => 0x94,
        "rr51" => 0x95,
        "rr49" => 0x96,
        "rr45" => 0x97,
        "rr41" => 0x98,
        "rr29" => 0x99,
        "rr33" => 0x9A,
        "rr71" => 0x9B,
        "rr79" => 0x9C,
        "rr75" => 0x9D,
        "rr83" => 0x9E,
        "rr59" => 0x9F,
        "rr63" => 0xA0,
        "rr67" => 0xA1,
        "rr91" => R_HTL_RM_312_ID, // 0xA2
        "rr87" => 0xA3,
        "rr95" => 0xA4,
        "rr01" => 0xA5,
        "rr05" => 0xA6,
        "rr21" => 0xA7,
        "rr13" => 0xA8,
        "rr17" => 0xA9,

        // Area 13: Lakeview Hotel Otherworld (`ru*`, `RoomNameHotelBack` `0x001b0590` / `FUN_00494900` case 13).
        "ru21" => 0xAA,
        "ru09" => 0xAB,
        "ru25" => 0xAC,
        "ru29" => 0xAD,
        "ru33" => 0xAE,
        "ru37" => 0xAF,
        "ru53" => R_HTL_ALT_READING_RM_ID, // 0xB0
        "ru41" => 0xB1,
        "ru45" => 0xB2,
        "ru49" => 0xB3,
        "ru57" => 0xB4,
        "ru61" => 0xB5,
        "ru01" => 0xB6,
        "ru05" => 0xB7,
        "ru13" => 0xB8,
        "ru17" => 0xB9,
        "ru69" => crate::endings::ROOM_HOTEL_CORRIDOR_MONOLOGUE as u32, // 0xBA
        "ru73" => R_FINAL_BOSS_RM_ID,                                   // 0xBB

        // Area 14: Last Stage (`qp*`, `RoomNameLastStage` `0x001b0780` / `FUN_00494900` case 14).
        "qp01" => 0xBC,
        "qp05" | "ru77" => R_END_DOG_RM_ID, // 0xBD

        // Area 16: Born From a Wish — Baldwin Mansion (`ma*`, `RoomNameMansion` `0x001b07f0` / `FUN_00494900` case 0x10).
        "ma29" => R_MAN_GRAND_ENTRANCE_ID,      // 0xC0
        "ma41" => 0xC1,                         // R_MAN_LIVING_ROOM_1F
        "ma21" => R_MAN_LOUNGE_2F_ID,           // 0xC2
        "ma57" => 0xC3,                         // R_MAN_GRAVE_ROOM
        "ma53" => R_MAN_SERV_RM_ID,             // 0xC4
        "ma09" => 0xC5,                         // R_MAN_KIDS_RM
        "ma01" => 0xC6,                         // R_MAN_STUDY_RM
        "ma69" => 0xC7,                         // R_MAN_ATTIC
        "ma17" => 0xC8,                         // R_MAN_S_HALL_1F
        "ma61" => 0xC9,                         // R_MAN_S_HALL_STAIRCASE
        "ma49" => R_MAN_LONG_HALLWAY_ID,        // 0xCA
        "ma37" => 0xCB,                         // R_MAN_N_STAIRCASE
        "ma73" => 0xCC,                         // R_MAN_GUEST_HOUSE
        "ma33" => 0xCD,                         // R_MAN_CENTER_STAIRS
        "ma25" => 0xCE,                         // R_MAN_N_HALL_2F
        "ma45" => 0xCF,                         // R_MAN_GRAND_HALL_2F
        "ma13" => 0xD0,                         // R_MAN_S_HALL_2F
        "ma77" => 0xD1,                         // R_MAN_BF_TUNNEL
        "ma65" => 0xD2,                         // R_MAN_S_STAIRCASE
        "ma81" => R_MAN_OUTSIDE_ENTRANCE_ID,    // 0xD3
        "ma85" => R_MAN_BLUE_CREEK_ENTRANCE_ID, // 0xD4

        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fog::gating::FOG_ROOM_PACKED_MAP_IDS;

    fn stage_code_from_packed_map_id(packed: u32) -> String {
        let area = packed >> 16;
        let room_no = packed & 0xFFFF;
        let prefix = match area {
            0x01 => "ca",
            0x02 => "cb",
            0x03 => "cc",
            0x04 => "cd",
            0x05 => "ob",
            0x06 => "er",
            0x07 => "bw",
            0x08 => "th",
            0x09 => "ap",
            0x0A => "hp",
            0x0B => "ps",
            0x0C => "rr",
            0x0D => "ru",
            0x0E => "qp",
            0x10 => "ma",
            other => panic!("unexpected area 0x{other:02X}"),
        };
        format!("{prefix}{room_no:02}")
    }

    #[test]
    fn every_fog_speed_fix_room_id_resolves_from_canonical_stage_code() {
        let expected = [
            ("ca12", R_FOREST_CEMETERY_ID),
            ("cb54", R_TOWN_EAST_ID),
            ("cc01", R_TOWN_WEST_ID),
            ("cd01", R_TOWN_LAKE_ID),
            ("cd02", R_TOWN_LAKE_ID),
            ("ap07", R_APT_E_COURTYARD_ID),
            ("ap72", R_APT_W_RM_208_209_ID),
            ("ps185", R_EDI_BOSS_CORRIDOR_ID),
            ("ps189", R_EDI_BOSS_RM_1_ID),
            ("ps193", R_EDI_BOSS_RM_2_ID),
            ("ru53", R_HTL_ALT_READING_RM_ID),
            ("ru73", R_FINAL_BOSS_RM_ID),
            ("qp05", R_END_DOG_RM_ID),
            ("ma29", R_MAN_GRAND_ENTRANCE_ID),
            ("ma21", R_MAN_LOUNGE_2F_ID),
            ("ma53", R_MAN_SERV_RM_ID),
            ("ma49", R_MAN_LONG_HALLWAY_ID),
            ("ma81", R_MAN_OUTSIDE_ENTRANCE_ID),
            ("ma85", R_MAN_BLUE_CREEK_ENTRANCE_ID),
        ];
        for (code, id) in expected {
            assert_eq!(
                room_id_from_stage_code(code),
                id,
                "stage code `{code}` must resolve to 0x{id:02X}"
            );
            assert_ne!(id, 0);
        }
        assert_eq!(R_END_DOG_RM_ID, crate::cutscene::R_END_DOG_RM_ID);
        assert_eq!(R_END_DOG_RM_ID, 0xBD);
    }

    #[test]
    fn every_fog_room_packed_map_id_resolves_non_zero() {
        for &packed in FOG_ROOM_PACKED_MAP_IDS {
            let code = stage_code_from_packed_map_id(packed);
            let resolved = room_id_from_stage_code(&code);
            assert_ne!(
                resolved, 0,
                "FOG_ROOM_PACKED_MAP_IDS entry 0x{packed:08X} (`{code}`) must resolve non-zero"
            );
        }
    }

    #[test]
    fn hospital_motorhome_hotel_and_bfw_rooms_match_retail_fun_00494900() {
        assert_eq!(room_id_from_stage_code("er05"), 0x05);
        assert_eq!(room_id_from_stage_code("mh01"), 0x05);
        assert_eq!(room_id_from_stage_code("ap18"), 0x13);
        assert_eq!(room_id_from_stage_code("ap42"), 0x18);
        assert_eq!(room_id_from_stage_code("ap72"), 0x28);
        assert_eq!(room_id_from_stage_code("hp37"), 0x30);
        assert_eq!(room_id_from_stage_code("hp137"), 0x2B);
        assert_eq!(room_id_from_stage_code("hp170"), 0x49);
        assert_eq!(room_id_from_stage_code("rr25"), 0x92);
        assert_eq!(room_id_from_stage_code("rr41"), 0x98);
        assert_eq!(room_id_from_stage_code("rr71"), 0x9B);
        assert_eq!(room_id_from_stage_code("rr83"), 0x9E);
        assert_eq!(room_id_from_stage_code("ru33"), 0xAE);
        assert_eq!(room_id_from_stage_code("ma01"), 0xC6);
        assert_eq!(room_id_from_stage_code("ma13"), 0xD0);
        assert_eq!(room_id_from_stage_code("ma61"), 0xC9);
    }
}
