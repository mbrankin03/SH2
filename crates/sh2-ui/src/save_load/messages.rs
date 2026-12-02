//! Retail `etc/message/m_card_x_msg_e.mes` index resolution and fallback strings for the
//! Save/Load screen (`SLUS_202.28` `SetSavePointName` `0x002479d0`, `MC/savedata.c:17-22`;
//! `sh2pc.exe` `FUN_00454f70` `0x00454f70` & `FUN_00453550` `0x00453550`).

use sh2_core::campaign::SaveSlotKind;

/// Relative path to the English Save/Load message table inside `data/` (or `sh2e/`).
pub const MC_MSG_REL_PATH: &str = "etc/message/m_card_x_msg_e.mes";

/// Sentinel stored in `save_point_name_id` for Game Result clear saves
/// (`sh2pc.exe` `FUN_00453550` `0x00453550`, `sh2pc_00450000.c:2441-2445`).
pub const MC_MSG_GAME_RESULT_SENTINEL: u16 = 0xFF;

/// Message index in `m_card_x_msg_e.mes` for `"Game Result"` (`0x50` = `80`,
/// `sh2pc.exe` `FUN_00453550`, `sh2pc_00450000.c:2445`).
pub const MC_MSG_GAME_RESULT_ID: usize = 0x50;

/// Message index in `m_card_x_msg_e.mes` for the single PC folder tab label:
/// `"Saved Games"` in retail PC `data/` and `"Save Folder"` in SH2:EE `sh2e/`.
pub const MC_MSG_SAVED_GAMES_TAB_ID: usize = 0x67;

/// Message index in `m_card_x_msg_e.mes` for the PC save list header:
/// `"SILENT HILL 2 Save Files"` (`sh2pc.exe` `FUN_00453550`, `sh2pc_00450000.c:2346`).
pub const MC_MSG_SAVE_FILES_HEADER_ID: usize = 0x9A;

/// Base offset added to `playing.stage` (`DAT_01dbbf80`) for PC Save Anywhere labels
/// (`sh2pc.exe` `FUN_00454f70` `0x00454f70`, `sh2pc_00450000.c:3184`: `stage + 0x9D`).
pub const MC_MSG_STAGE_BASE_OFFSET: usize = 0x9D;

/// Message index in `m_card_x_msg_e.mes` for `"Quick Save"` (`0xD8` = `216`,
/// `sh2pc.exe` `FUN_00454f70` `0x00454f70`, `sh2pc_00450000.c:3181`).
pub const MC_MSG_QUICK_SAVE_ID: usize = 0xD8;

/// Resolves the exact `etc/message/m_card_x_msg_e.mes` message index for a save slot
/// (`sh2pc.exe` `FUN_00454f70` `0x00454f70` & `FUN_00453550` `0x00453550`):
/// - `save_point_name_id == 0xFF` -> `0x50` (`"Game Result"`).
/// - `save_point_name_id != 0` -> direct index (`2..=25`, `80..=83`, or `0xD8`).
/// - `save_point_name_id == 0` & `SaveSlotKind::Quicksave` -> `0xD8` (`216`, `"Quick Save"`).
/// - `save_point_name_id == 0` (Save Anywhere) -> `(stage_id as usize) + 0x9D` (`stage_id + 157`).
#[must_use]
pub const fn resolve_save_location_msg_id(
    save_point_name_id: u16,
    stage_id: u16,
    kind: SaveSlotKind,
) -> usize {
    if save_point_name_id == MC_MSG_GAME_RESULT_SENTINEL {
        MC_MSG_GAME_RESULT_ID
    } else if save_point_name_id != 0 {
        save_point_name_id as usize
    } else if matches!(kind, SaveSlotKind::Quicksave) {
        MC_MSG_QUICK_SAVE_ID
    } else {
        (stage_id as usize) + MC_MSG_STAGE_BASE_OFFSET
    }
}

/// Retail PC fallback string table derived verbatim from `data/etc/message/m_card_x_msg_e.mes`
/// (used only when retail `.mes` data is not loaded from disk, e.g., headless unit tests).
#[must_use]
pub const fn retail_mc_message_fallback(msg_id: usize) -> Option<&'static str> {
    match msg_id {
        // Red Square save point names (`0x00..=0x19`)
        0 => Some("Save anywhere"),
        1 => Some("Name undecided"),
        2 => Some("Forest"),
        3 => Some("Parking lot"),
        4 => Some("Motorhome"),
        5 => Some("Apt. bldg. SW staircase"),
        6 => Some("Apt. bldg. 2nd floor room"),
        7 => Some("West Apt. bldg. 1st floor room"),
        8 => Some("West Apt. bldg. 2nd floor room"),
        9 => Some("Motel"),
        10 => Some("Hospital office"),
        11 => Some("Hospital 3rd floor patient's room"),
        12 => Some("Hospital 1st floor hallway"),
        13 => Some("Hospital South stairway"),
        14 => Some("Hospital lobby"),
        15 => Some("Historical Society Building"),
        16 => Some("Prison cafeteria"),
        17 => Some("Prison toilet"),
        18 => Some("Elevator"),
        19 => Some("Labyrinth hallway"),
        20 => Some("Catacomb"),
        21 => Some("Shipping dock"),
        22 => Some("Hotel lobby"),
        23 => Some("Hotel elevator hall"),
        24 => Some("Hotel 3rd floor hall"),
        25 => Some("Hotel 1st floor hall"),
        // Clear save & Born from a Wish Red Square save points (`0x50..=0x53`)
        0x50 => Some("Game Result"),
        0x51 => Some("Maria: Mansion Livingroom"),
        0x52 => Some("Maria: Mansion Hallway"),
        0x53 => Some("Maria: 1F Apartment"),
        // PC folder tab & list header (`0x67`, `0x9A`)
        0x67 => Some("Saved Games"),
        0x9A => Some("SILENT HILL 2 Save Files"),
        // PC Save Anywhere stage names (`stage_id + 0x9D`, `157..=215`)
        157 => Some("Stage Null"),
        158 => Some("TGS Trial"),
        159 => Some("Toilet"),
        160 => Some("Observation Deck"),
        161 => Some("Forest"),
        162 => Some("Town East"),
        163 => Some("Apt E Side 1st Fl"),
        164 => Some("Apt E Side 2nd Fl"),
        165 => Some("Apt E Side 3rd Fl W"),
        166 => Some("Apt E Side 3rd Fl E"),
        167 => Some("Apt W Side 1st Fl"),
        168 => Some("Apt W Side 2nd Fl"),
        169 => Some("Apt Stairway"),
        170 => Some("Outside Apt"),
        171 => Some("Town West"),
        172 => Some("Bowling Alley"),
        173 => Some("Outside Heaven's Night"),
        174 => Some("Heaven's Night"),
        175 => Some("Hospital 1st Fl"),
        176 => Some("Hospital 2nd Fl"),
        177 => Some("Hospital 3rd Fl"),
        178 => Some("Hospital Roof/Elevator"),
        179 => Some("Hospital Reverse Side 1st Fl W"),
        180 => Some("Hospital Reverse Side 1st Fl E"),
        181 => Some("Hospital Reverse Side 2nd Fl"),
        182 => Some("Hospital Reverse Side 3rd Fl"),
        183 => Some("Hospital Basement/Stair/Elev"),
        184 => Some("Hospital Reverse Side Corridor"),
        185 => Some("Historical Society Building"),
        186 => Some("Strange Area 1"),
        187 => Some("Strange Area 2"),
        188 => Some("Prison North"),
        189 => Some("Prison South"),
        190 => Some("Prison Underground"),
        191 => Some("Labyrinth West"),
        192 => Some("Labyrinth East"),
        193 => Some("Labyrinth North"),
        194 => Some("Eddie Boss"),
        195 => Some("Lake"),
        196 => Some("Hotel Basement"),
        197 => Some("Hotel 1st Fl"),
        198 => Some("Hotel 2nd Fl"),
        199 => Some("Hotel 3rd Fl"),
        200 => Some("Hotel Basement Reverse Side"),
        201 => Some("Hotel 1st Fl Reverse Side"),
        202 => Some("Hotel 2nd Fl Reverse Side"),
        203 => Some("Hotel 3rd Fl Reverse Side"),
        204 => Some("Hotel Fire"),
        205 => Some("Ending Recovery"),
        206 => Some("Ending Maria"),
        207 => Some("Ending Suicide"),
        208 => Some("Ending Rebirth"),
        209 => Some("Ending Dog"),
        210 => Some("Maria: Heaven's Night"),
        211 => Some("Maria: Town"),
        212 => Some("Maria: Mansion 1st Fl"),
        213 => Some("Maria: Mansion 2nd Fl"),
        214 => Some("Maria: Mansion Basement"),
        215 => Some("Maria: Apt Bldg"),
        // Quick Save (`0xD8` = `216`)
        216 => Some("Quick Save"),
        _ => None,
    }
}

/// Resolves the authentic location name for a save slot using loaded `m_card_x_msg_e.mes` strings
/// when available, falling back to [`retail_mc_message_fallback`].
#[must_use]
pub fn save_point_location_name(
    save_point_name_id: u16,
    stage_id: u16,
    kind: SaveSlotKind,
    mc_messages: Option<&[String]>,
) -> &str {
    let msg_id = resolve_save_location_msg_id(save_point_name_id, stage_id, kind);
    if let Some(s) = mc_messages
        .and_then(|table| table.get(msg_id))
        .map(String::as_str)
        .filter(|s| !s.is_empty())
    {
        return s;
    }
    retail_mc_message_fallback(msg_id).unwrap_or("Name undecided")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_indices_match_sh2pc_fun_00454f70_and_fun_00453550() {
        // Red Square save points (2..=25)
        assert_eq!(resolve_save_location_msg_id(2, 4, SaveSlotKind::Manual), 2);
        assert_eq!(
            resolve_save_location_msg_id(25, 45, SaveSlotKind::Manual),
            25
        );
        assert_eq!(
            save_point_location_name(2, 4, SaveSlotKind::Manual, None),
            "Forest"
        );
        assert_eq!(
            save_point_location_name(3, 4, SaveSlotKind::Manual, None),
            "Parking lot"
        );
        assert_eq!(
            save_point_location_name(15, 28, SaveSlotKind::Manual, None),
            "Historical Society Building"
        );
        assert_eq!(
            save_point_location_name(25, 45, SaveSlotKind::Manual, None),
            "Hotel 1st floor hall"
        );

        // Game Result sentinel `0xFF` -> `0x50` (80)
        assert_eq!(
            resolve_save_location_msg_id(0xFF, 48, SaveSlotKind::Manual),
            0x50
        );
        assert_eq!(
            save_point_location_name(0xFF, 48, SaveSlotKind::Manual, None),
            "Game Result"
        );
        assert_eq!(
            save_point_location_name(0x50, 48, SaveSlotKind::Manual, None),
            "Game Result"
        );

        // Born from a Wish Red Square save points (81..=83)
        assert_eq!(
            save_point_location_name(81, 55, SaveSlotKind::Manual, None),
            "Maria: Mansion Livingroom"
        );
        assert_eq!(
            save_point_location_name(82, 55, SaveSlotKind::Manual, None),
            "Maria: Mansion Hallway"
        );
        assert_eq!(
            save_point_location_name(83, 58, SaveSlotKind::Manual, None),
            "Maria: 1F Apartment"
        );

        // Save Anywhere (`save_point_name_id == 0`) -> `stage_id + 157`
        assert_eq!(
            resolve_save_location_msg_id(0, 2, SaveSlotKind::Manual),
            159
        );
        assert_eq!(
            save_point_location_name(0, 2, SaveSlotKind::Manual, None),
            "Toilet"
        );
        assert_eq!(
            save_point_location_name(0, 3, SaveSlotKind::Manual, None),
            "Observation Deck"
        );
        assert_eq!(
            save_point_location_name(0, 4, SaveSlotKind::Manual, None),
            "Forest"
        );
        assert_eq!(
            save_point_location_name(0, 5, SaveSlotKind::Manual, None),
            "Town East"
        );

        // Quick Save -> `0xD8` (216)
        assert_eq!(
            resolve_save_location_msg_id(0, 3, SaveSlotKind::Quicksave),
            0xD8
        );
        assert_eq!(
            save_point_location_name(0, 3, SaveSlotKind::Quicksave, None),
            "Quick Save"
        );
        assert_eq!(
            save_point_location_name(0xD8, 3, SaveSlotKind::Quicksave, None),
            "Quick Save"
        );
    }

    #[test]
    fn loaded_mes_table_overrides_fallback_including_sh2ee_strings() {
        let mut custom = vec![String::new(); 217];
        custom[MC_MSG_SAVED_GAMES_TAB_ID] = "Save Folder".to_string();
        custom[159] = "Restroom/Motorhome/Bar".to_string();
        assert_eq!(
            save_point_location_name(0, 2, SaveSlotKind::Manual, Some(&custom)),
            "Restroom/Motorhome/Bar"
        );
    }

    #[test]
    fn fallback_table_matches_retail_m_card_x_msg_e_mes_verbatim() {
        let candidates = [
            "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/etc/message/m_card_x_msg_e.mes",
            "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/etc/message/m_card_x_msg_e.mes",
        ];
        let Some(path) = candidates
            .iter()
            .find(|p| std::path::Path::new(p).is_file())
        else {
            return;
        };
        let bytes = std::fs::read(path).expect("read m_card_x_msg_e.mes");
        let table = sh2_assets::formats::mes::parse_mes(&bytes).expect("parse m_card_x_msg_e.mes");

        for idx in (0..=25)
            .chain(0x50..=0x53)
            .chain([MC_MSG_SAVED_GAMES_TAB_ID, MC_MSG_SAVE_FILES_HEADER_ID])
            .chain(157..=216)
        {
            let expected = table.get_text(idx).expect("retail index present");
            let actual = retail_mc_message_fallback(idx).expect("fallback entry present");
            assert_eq!(
                actual, expected,
                "m_card_x_msg_e.mes fallback mismatch at index {idx} (0x{idx:02x})"
            );
        }
    }
}
