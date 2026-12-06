//! Act 2A pickups, Stage 30 `prog[2,3,4,5,7]` exact 1:1 parity, Prison & Labyrinth riddles
//! across all 4 `RiddleDifficulty` tiers, and Toluca Lake Rebirth/UFO tests (`SH2-250`).

use sh2_core::campaign::stage_hooks::eval_room_init_hook;
use sh2_core::config::RiddleDifficulty;
use sh2_core::events::horror_triggers::StageEventDispatcher;
use sh2_core::events::stage_programs::act2_society_prison::society_delusion::{
    DELUSION3_GRATE_UNLOCK_POSE, DELUSION3_WALL_BREAK_POSE,
};
use sh2_core::events::stages_act2::{
    decode_hangman_digits, hangman_innocent_slot, FLAG_CUBE_MARIA_PATH_OPEN,
    FLAG_CUBE_PASSAGE_OPEN, FLAG_DELUSION3_BUG_DOOR_LOCKED, FLAG_DELUSION3_SPIRAL_KEY_USED,
    FLAG_FLASHLIGHT_BATTERY_DEAD, FLAG_HANGMAN_CORRECT_ROPE_BASE, FLAG_HANGMAN_HANDCUFFS_UNLOCKED,
    FLAG_HANGMAN_ROPE_PULLED_BASE, FLAG_HANGMAN_WRONG_ROPE_AMBUSH,
    FLAG_LABYRINTH_SPARK_DEACTIVATED, FLAG_LABYRINTH_WIRE_CUT, FLAG_PRISON_TRAPDOOR_OPENED,
    FLAG_SCAFFOLD_ALL_SET, ITEM_COMBO_TRAPDOOR_HANDLE, ITEM_DRY_CELL_BATTERY,
    ITEM_KEY_OF_PERSECUTED, ITEM_SPIRAL_WRITING_KEY, ITEM_TABLET_GLUTTONOUS_PIG,
    ITEM_TABLET_OPPRESSOR, ITEM_TABLET_SEDUCTRESS, ITEM_WIRE_CUTTER, SE_FALSE_CHARGE_KEY_UNLOCK,
    SE_PRISON_TRAPDOOR_OPEN, SE_ROACH_KEYPAD_UNLOCK, SE_SCAFFOLD_GALLOWS_SCREAM,
};
use sh2_core::events::{
    EventFlags, PuzzleState, Sh2Rng, PROG_KEY_A, PROG_KEY_RIGHT, PZ_HANGMAN, PZ_PANEL,
};
use sh2_core::inventory::InventoryManager;

use super::{move_3x3_inputs, run_prog_to_completion};

#[test]
fn sh2_250_act2a_all_13_pickups_and_puzzles_across_all_4_riddle_difficulties() {
    for riddle in [
        RiddleDifficulty::Easy,
        RiddleDifficulty::Normal,
        RiddleDifficulty::Hard,
        RiddleDifficulty::Extra,
    ] {
        let mut flags = EventFlags::new();
        let mut puzzle = PuzzleState::default();
        puzzle.raw_mut()[PZ_PANEL] = 1;
        puzzle.raw_mut()[PZ_PANEL + 1] = 4;
        puzzle.raw_mut()[PZ_PANEL + 2] = 7;
        // Digits `[0, 1, 2, 5, 3, 4]` -> `0 + 1*6 + 2*36 + 5*216 + 3*1296 + 4*7776 = 36150`.
        puzzle.write_u16(PZ_HANGMAN, 36_150);
        assert_eq!(decode_hangman_digits(&puzzle), [0, 1, 2, 5, 3, 4]);
        assert_eq!(hangman_innocent_slot(&puzzle), Some(3));

        let mut inv = InventoryManager::new();

        // Stage 28 `#2`: Obsidian Goblet (`77`)
        run_prog_to_completion(
            28,
            2,
            None,
            &[0, PROG_KEY_A],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(inv.has_item(77), "Obsidian Goblet must be granted");

        // Stage 30 `#2` (`0x00585f90`): Brick-wall break -> SE `0x497f`, `flag 268`, teleport `0x008d4298`
        let (mut r_wall, wall_ses) =
            run_prog_to_completion(30, 2, None, &[0], &mut flags, &mut puzzle, &mut inv, riddle);
        assert!(flags.get(268));
        assert!(wall_ses.contains(&0x497f));
        assert_eq!(
            r_wall.take_player_teleport(),
            Some(DELUSION3_WALL_BREAK_POSE)
        );

        // Stage 30 `#3` (`0x00586040`): EvSubItemGet(41, 5) Spiral-writing key + lock door (`269`)
        // & kill flashlight battery (`272`, `0x01f7aa00 |= 0x12000`)
        let (mut r_key_get, _) = run_prog_to_completion(
            30,
            3,
            None,
            &[0, PROG_KEY_A],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(inv.has_item(ITEM_SPIRAL_WRITING_KEY));
        assert!(flags.get(FLAG_DELUSION3_BUG_DOOR_LOCKED));
        assert!(flags.get(FLAG_FLASHLIGHT_BATTERY_DEAD));
        assert_eq!(r_key_get.take_enable_flashlight(), Some(false));

        // Stage 30 `#7` (`0x00586d70`): Dry Cell Battery (`55`) -> SE `0x4278`, consumes `55`,
        // clears `flag 272`, restores flashlight
        inv.give_raw(ITEM_DRY_CELL_BATTERY, 1);
        let (mut r_batt, batt_ses) = run_prog_to_completion(
            30,
            7,
            None,
            &[0, PROG_KEY_A],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(batt_ses.contains(&0x4278));
        assert!(!inv.has_item(ITEM_DRY_CELL_BATTERY));
        assert!(!flags.get(FLAG_FLASHLIGHT_BATTERY_DEAD));
        assert_eq!(r_batt.take_enable_flashlight(), Some(true));

        // Stage 30 `#4` (`0x005872a0`): Roach Room 3x3 Keypad (`[1, 4, 7]`)
        let mut keypad_inputs = vec![0];
        keypad_inputs.extend(move_3x3_inputs(0, 1));
        keypad_inputs.extend(move_3x3_inputs(1, 4));
        keypad_inputs.extend(move_3x3_inputs(4, 7));
        let (_, kp_ses) = run_prog_to_completion(
            30,
            4,
            None,
            &keypad_inputs,
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(!flags.get(FLAG_DELUSION3_BUG_DOOR_LOCKED));
        assert!(kp_ses.contains(&SE_ROACH_KEYPAD_UNLOCK));

        // Stage 30 `#5` (`0x005869e0`): Spiral-writing key floor grate unlock -> consumes `41`,
        // SE `0x2b39` + `0x2b36`, sets `flag 271`, teleports James to `0x008d42c8`
        let (mut r_grate, grate_ses) = run_prog_to_completion(
            30,
            5,
            None,
            &[0, PROG_KEY_A],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(!inv.has_item(ITEM_SPIRAL_WRITING_KEY));
        assert!(flags.get(FLAG_DELUSION3_SPIRAL_KEY_USED));
        assert!(grate_ses.contains(&0x2b39));
        assert!(grate_ses.contains(&0x2b36));
        assert_eq!(
            r_grate.take_player_teleport(),
            Some(DELUSION3_GRATE_UNLOCK_POSE)
        );

        // Stage 31 `#2..#6`: Prison Map + Gluttonous Pig (60) + Seductress (61) + Rifle (8) + Lighter (63)
        for prog_no in 2..=6 {
            run_prog_to_completion(
                31,
                prog_no,
                None,
                &[0, PROG_KEY_A],
                &mut flags,
                &mut puzzle,
                &mut inv,
                riddle,
            );
        }
        for item_id in [60u8, 61, 8, 63] {
            assert!(inv.has_item(item_id), "Stage 31 item {item_id} missing");
        }

        // Stage 32 `#1..#3`: Oppressor (59 + flag 288) + Wax Doll (64) + Horseshoe (62 + map flag 2037)
        for prog_no in 1..=3 {
            run_prog_to_completion(
                32,
                prog_no,
                None,
                &[0, PROG_KEY_A],
                &mut flags,
                &mut puzzle,
                &mut inv,
                riddle,
            );
        }
        assert!(inv.has_item(ITEM_TABLET_OPPRESSOR) && flags.get(288));
        assert!(inv.has_item(64));
        assert!(inv.has_item(62) && flags.get(2037));

        // Stage 32 `#4`: 3-Tablet Gallows Scaffold
        let (_, gal_ses) = run_prog_to_completion(
            32,
            4,
            None,
            &[
                0,
                PROG_KEY_A,
                PROG_KEY_RIGHT,
                PROG_KEY_A,
                PROG_KEY_RIGHT,
                PROG_KEY_A,
            ],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(flags.get(FLAG_SCAFFOLD_ALL_SET));
        assert!(gal_ses.contains(&SE_SCAFFOLD_GALLOWS_SCREAM));
        assert!(!inv.has_item(ITEM_TABLET_GLUTTONOUS_PIG));
        assert!(!inv.has_item(ITEM_TABLET_SEDUCTRESS));

        // Stage 31 `#9`: Prison North Trapdoor (item 96 -> flag 283 + map flags 2038/2039)
        inv.give_raw(ITEM_COMBO_TRAPDOOR_HANDLE, 1);
        let (_, trapdoor_ses) =
            run_prog_to_completion(31, 9, None, &[0], &mut flags, &mut puzzle, &mut inv, riddle);
        assert!(flags.get(FLAG_PRISON_TRAPDOOR_OPENED));
        assert!(flags.get(2038) && flags.get(2039));
        assert!(trapdoor_ses.contains(&SE_PRISON_TRAPDOOR_OPEN));

        // Stage 34 `#2` (Great Knife 15), `#3` (Face Cube), `#6` (Wire Cutter 65), `#7` (Cut fence)
        run_prog_to_completion(
            34,
            2,
            None,
            &[0, PROG_KEY_A],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(inv.has_item(15));
        run_prog_to_completion(
            34,
            3,
            None,
            &[0, PROG_KEY_RIGHT, PROG_KEY_RIGHT, PROG_KEY_A],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(flags.get(FLAG_CUBE_PASSAGE_OPEN) && flags.get(FLAG_CUBE_MARIA_PATH_OPEN));

        run_prog_to_completion(
            34,
            6,
            None,
            &[0, PROG_KEY_A],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(inv.has_item(ITEM_WIRE_CUTTER));
        let (mut r_wire, _) =
            run_prog_to_completion(34, 7, None, &[0], &mut flags, &mut puzzle, &mut inv, riddle);
        assert!(flags.get(FLAG_LABYRINTH_WIRE_CUT) && flags.get(FLAG_LABYRINTH_SPARK_DEACTIVATED));
        assert_eq!(r_wire.take_requested_demo(), Some(65));

        // Stage 36 `#3` (Poem), `#2` wrong noose -> `EvRoomInit` `0x8b` reset -> `#2` innocent noose
        run_prog_to_completion(
            36,
            3,
            None,
            &[0, PROG_KEY_A],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        run_prog_to_completion(
            36,
            2,
            None,
            &[0, PROG_KEY_A],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(flags.get(FLAG_HANGMAN_ROPE_PULLED_BASE));
        assert!(!flags.get(FLAG_HANGMAN_CORRECT_ROPE_BASE));

        let mut disp = StageEventDispatcher::new();
        let mut rng = Sh2Rng::new(0x580250);
        eval_room_init_hook(36, 0x8b, &mut flags, &mut disp, &mut rng);
        assert!(!flags.get(FLAG_HANGMAN_ROPE_PULLED_BASE));
        assert!(flags.get(FLAG_HANGMAN_WRONG_ROPE_AMBUSH));

        run_prog_to_completion(
            36,
            2,
            None,
            &[
                0,
                PROG_KEY_RIGHT,
                PROG_KEY_RIGHT,
                PROG_KEY_RIGHT,
                PROG_KEY_A,
            ],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(flags.get(FLAG_HANGMAN_CORRECT_ROPE_BASE + 3));

        // Stage 36 `#5` (Key of Persecuted 42) + `#7` (Unlock handcuffs -> flag 367, demo 70)
        run_prog_to_completion(
            36,
            5,
            None,
            &[0, PROG_KEY_A],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(inv.has_item(ITEM_KEY_OF_PERSECUTED));
        let (mut r_key, key_ses) =
            run_prog_to_completion(36, 7, None, &[0], &mut flags, &mut puzzle, &mut inv, riddle);
        assert!(flags.get(FLAG_HANGMAN_HANDCUFFS_UNLOCKED));
        assert_eq!(r_key.take_requested_demo(), Some(70));
        assert!(key_ses.contains(&SE_FALSE_CHARGE_KEY_UNLOCK));

        // Stage 38 `#3` (Book Crimson Ceremony 67), `#4` (Rebirth demo 97 / ending_bit 0x08), `#5` (UFO SE 0xeafa)
        run_prog_to_completion(
            38,
            3,
            None,
            &[0, PROG_KEY_A],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(inv.has_item(67));
        let (mut r_rebirth, _) =
            run_prog_to_completion(38, 4, None, &[0], &mut flags, &mut puzzle, &mut inv, riddle);
        assert_eq!(r_rebirth.take_requested_demo(), Some(97));
        assert_eq!(r_rebirth.take_triggered_ending(), Some(0x08));
        let (_, ufo_ses) =
            run_prog_to_completion(38, 5, None, &[0], &mut flags, &mut puzzle, &mut inv, riddle);
        assert!(ufo_ses.contains(&0xeafa));
    }
}
