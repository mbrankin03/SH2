//! Act 2B Lakeview Hotel Normal (`Stages 39..=42`) & Otherworld (`Stages 43..=47`)
//! headless golden-path progression test (`SH2-251`).

use sh2_core::ai::AiBossEvents;
use sh2_core::campaign::{CampaignPhase, CampaignTickInput};
use sh2_core::config::RiddleDifficulty;
use sh2_core::endings::{
    MainEndingKind, FLAG_ENDING_LEAVE, FLAG_MARY_HALLWAY_MONOLOGUE_COMPLETE,
    ROOM_HOTEL_CORRIDOR_MONOLOGUE,
};
use sh2_core::events::stages_act2::{
    is_hotel_2f_teleport_corridor_room, selected_briefcase_word, BRIEFCASE_TRUNK_DRUMS,
    FLAG_BAR_CAN_OPENED, FLAG_BAR_DOOR_UNLOCKED, FLAG_BAR_LANTERN_LIT, FLAG_BRIEFCASE_UNLOCKED,
    FLAG_CLOAKROOM_FISH_KEY_USED, FLAG_DOG_KEY_DOOR_UNLOCKED, FLAG_ELEVATOR_OVERWEIGHT_ALARM,
    FLAG_ELEVATOR_WEIGHT_OK, FLAG_HOTEL_TRANSITIONED_TO_OTHERWORLD, FLAG_MUSIC_BOX_SOLVED,
    FLAG_PHOTO_CLEANED_WITH_THINNER, FLAG_READING_ROOM_HEADPHONES_HEARD, FLAG_RUST_EGG_INSERTED,
    FLAG_SCARLET_EGG_INSERTED, FLAG_SHELF_HAS_ITEMS, ITEM_BAR_KEY, ITEM_CAN_OPENER, ITEM_DOG_KEY,
    ITEM_FISH_KEY, ITEM_HOTEL_204_KEY, ITEM_HOTEL_STAIRWAY_KEY, ITEM_LIGHTBULB,
    ITEM_MUSIC_BOX_CINDERELLA, ITEM_MUSIC_BOX_LITTLE_MERMAID, ITEM_MUSIC_BOX_SNOW_WHITE,
    ITEM_RUST_COLORED_EGG, ITEM_SCARLET_EGG, ITEM_THINNER, ITEM_VIDEOTAPE,
};
use sh2_core::events::{PROG_KEY_A, PROG_KEY_DOWN, PROG_KEY_RIGHT, PROG_KEY_UP, PZ_DRUM};

use super::{make_stage_orch, DT_60HZ};

/// Runs a single Hotel `ev_prog` to completion on `sim.scenario` (up to `max_ticks`).
fn run_prog_ticks(
    sim: &mut sh2_core::simulation::SimulationCore,
    stage: u8,
    prog_no: u8,
    completion_flag: u16,
    inputs: &[u32],
) {
    let scen = &mut sim.scenario;
    scen.prog_runner.start(stage, prog_no, completion_flag);
    for &down in inputs {
        let running = scen.prog_runner.tick_with_campaign(
            down,
            down,
            DT_60HZ,
            &mut scen.flags,
            &mut scen.puzzle_state,
            &mut scen.inventory_mgr,
            &mut scen.cutaway_overlay,
            scen.riddle_difficulty,
            Some(&scen.playing_info),
            Some(&scen.ending_tracker),
            Some(&mut scen.active_elevator),
        );
        if !running {
            break;
        }
    }
    assert!(
        !scen.prog_runner.is_running(),
        "Stage {stage} #{prog_no} should finish cleanly"
    );
}

#[test]
fn hotel_normal_bar_music_box_elevator_briefcase_and_vcr_golden_path() {
    let (mut sim, mut orch) = make_stage_orch(39, "rr01");
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);

    // 1. Stage 39 #4..#6: Bar Venus Tears Can Opener -> Lightbulb -> Lantern -> Bar Key.
    sim.scenario.inventory_mgr.give_raw(ITEM_CAN_OPENER, 1);
    sim.scenario.inventory_mgr.give_raw(ITEM_BAR_KEY, 1);
    run_prog_ticks(&mut sim, 39, 4, 385, &[0]);
    assert!(sim.scenario.flags.get(FLAG_BAR_CAN_OPENED));
    assert!(!sim.scenario.inventory_mgr.has_item(ITEM_CAN_OPENER));
    assert!(sim.scenario.inventory_mgr.has_item(ITEM_LIGHTBULB));
    assert_eq!(sim.scenario.prog_runner.take_requested_demo(), Some(79));

    run_prog_ticks(&mut sim, 39, 5, 386, &[0]);
    assert!(sim.scenario.flags.get(FLAG_BAR_LANTERN_LIT));
    assert!(!sim.scenario.inventory_mgr.has_item(ITEM_LIGHTBULB));

    run_prog_ticks(&mut sim, 39, 6, 387, &[0]);
    assert!(sim.scenario.flags.get(FLAG_BAR_DOOR_UNLOCKED));

    // 2. Stage 40 #11: Restaurant Laura cutscene -> Letter from Laura (item 22) + flags 528, 636, 383.
    run_prog_ticks(&mut sim, 40, 11, 0, &[0]);
    assert!(sim.scenario.flags.get(528));
    assert!(sim.scenario.flags.get(636));
    assert!(sim.scenario.flags.get(383));
    assert!(sim.scenario.inventory_mgr.has_item(22));
    assert_eq!(sim.scenario.prog_runner.take_requested_demo(), Some(78));

    // 3. Stage 41 #7 & #11: Cloakroom Fish Key -> Room 204 Key; Room 202 Thinner -> flag 412.
    sim.scenario.inventory_mgr.give_raw(ITEM_FISH_KEY, 1);
    sim.scenario.inventory_mgr.give_raw(ITEM_THINNER, 1);
    run_prog_ticks(&mut sim, 41, 7, 403, &[0]);
    assert!(sim.scenario.flags.get(FLAG_CLOAKROOM_FISH_KEY_USED));
    assert!(sim.scenario.inventory_mgr.has_item(ITEM_HOTEL_204_KEY));

    run_prog_ticks(&mut sim, 41, 11, 412, &[0]);
    assert!(sim.scenario.flags.get(FLAG_PHOTO_CLEANED_WITH_THINNER));
    assert!(!sim.scenario.inventory_mgr.has_item(ITEM_THINNER));

    // 4. Stage 41 #10: Room 204 4-Drum Briefcase -> Cinderella Music Box (68).
    let target = selected_briefcase_word(&sim.scenario.flags).as_bytes();
    sim.scenario.prog_runner.start(41, 10, 413);
    // Step 0 initializes drums.
    let _ = sim.scenario.prog_runner.tick(
        0,
        0,
        DT_60HZ,
        &mut sim.scenario.flags,
        &mut sim.scenario.puzzle_state,
        &mut sim.scenario.inventory_mgr,
        &mut sim.scenario.cutaway_overlay,
        RiddleDifficulty::Normal,
    );
    for wheel in 0..4usize {
        let target_pos = BRIEFCASE_TRUNK_DRUMS[wheel]
            .iter()
            .position(|&c| c == target[wheel])
            .unwrap() as u8;
        while (sim.scenario.puzzle_state.raw()[PZ_DRUM + wheel] & 7) != target_pos {
            let running = sim.scenario.prog_runner.tick(
                PROG_KEY_UP,
                PROG_KEY_UP,
                DT_60HZ,
                &mut sim.scenario.flags,
                &mut sim.scenario.puzzle_state,
                &mut sim.scenario.inventory_mgr,
                &mut sim.scenario.cutaway_overlay,
                RiddleDifficulty::Normal,
            );
            if !running {
                break;
            }
        }
        if wheel < 3 && sim.scenario.prog_runner.is_running() {
            let _ = sim.scenario.prog_runner.tick(
                PROG_KEY_RIGHT,
                PROG_KEY_RIGHT,
                DT_60HZ,
                &mut sim.scenario.flags,
                &mut sim.scenario.puzzle_state,
                &mut sim.scenario.inventory_mgr,
                &mut sim.scenario.cutaway_overlay,
                RiddleDifficulty::Normal,
            );
        }
    }
    assert!(sim.scenario.flags.get(FLAG_BRIEFCASE_UNLOCKED));
    assert!(sim
        .scenario
        .inventory_mgr
        .has_item(ITEM_MUSIC_BOX_CINDERELLA));

    // 5. Stage 41 #1, #6, #5: Employee Elevator weight check + Cupboard deposit/withdraw.
    run_prog_ticks(&mut sim, 41, 1, 0, &[0]);
    assert!(!sim.scenario.flags.get(FLAG_ELEVATOR_WEIGHT_OK));
    assert!(sim.scenario.flags.get(FLAG_ELEVATOR_OVERWEIGHT_ALARM));

    run_prog_ticks(&mut sim, 41, 6, 0, &[0]);
    assert!(sim.scenario.flags.get(FLAG_SHELF_HAS_ITEMS));
    assert!(sim.scenario.flags.get(FLAG_ELEVATOR_WEIGHT_OK));

    run_prog_ticks(&mut sim, 41, 1, 0, &[0]);
    assert!(sim.scenario.flags.get(FLAG_ELEVATOR_WEIGHT_OK));

    run_prog_ticks(&mut sim, 41, 5, 0, &[0]);
    assert!(!sim.scenario.flags.get(FLAG_SHELF_HAS_ITEMS));
    assert!(sim
        .scenario
        .inventory_mgr
        .has_item(ITEM_MUSIC_BOX_CINDERELLA));

    // 6. Stage 40 #5: 1F Lobby 3-Figurine Music Box across all 4 riddle difficulties -> Stairway Key (48).
    for diff in [
        RiddleDifficulty::Easy,
        RiddleDifficulty::Normal,
        RiddleDifficulty::Hard,
        RiddleDifficulty::Extra,
    ] {
        let mut s = sh2_core::simulation::SimulationCore::new(
            sh2_core::scenario::ScenarioKind::LetterFromSilentHeaven,
        );
        s.scenario.riddle_difficulty = diff;
        s.scenario
            .inventory_mgr
            .give_raw(ITEM_MUSIC_BOX_LITTLE_MERMAID, 1);
        s.scenario
            .inventory_mgr
            .give_raw(ITEM_MUSIC_BOX_SNOW_WHITE, 1);
        s.scenario
            .inventory_mgr
            .give_raw(ITEM_MUSIC_BOX_CINDERELLA, 1);
        // Box selector order in `tick_hotel_music_box`: 0=Mermaid(67), 1=Cinderella(68), 2=SnowWhite(69).
        // Normal: [Mermaid(0), SnowWhite(2), Cinderella(1)]; Hard/Extra: [SnowWhite(2), Mermaid(0), Cinderella(1)].
        let inputs: Vec<u32> = match diff {
            RiddleDifficulty::Easy | RiddleDifficulty::Normal => vec![
                0,
                PROG_KEY_A,
                PROG_KEY_RIGHT,
                PROG_KEY_DOWN,
                PROG_KEY_DOWN,
                PROG_KEY_A,
                PROG_KEY_RIGHT,
                PROG_KEY_UP,
                PROG_KEY_A,
                PROG_KEY_RIGHT,
                PROG_KEY_A,
            ],
            RiddleDifficulty::Hard | RiddleDifficulty::Extra => vec![
                0,
                PROG_KEY_DOWN,
                PROG_KEY_DOWN,
                PROG_KEY_A,
                PROG_KEY_RIGHT,
                PROG_KEY_DOWN,
                PROG_KEY_A,
                PROG_KEY_RIGHT,
                PROG_KEY_DOWN,
                PROG_KEY_A,
                PROG_KEY_RIGHT,
                PROG_KEY_A,
            ],
        };
        run_prog_ticks(&mut s, 40, 5, 472, &inputs);
        assert!(
            s.scenario.flags.get(FLAG_MUSIC_BOX_SOLVED),
            "Music Box must solve on {diff:?}"
        );
        assert!(
            s.scenario.inventory_mgr.has_item(ITEM_HOTEL_STAIRWAY_KEY),
            "Music Box must grant Hotel Stairway Key on {diff:?}"
        );
    }

    // 7. Stage 42 #3: Room 312 VCR -> cutaway fade-in -> demo 81 -> murder.bik -> demo 82 + flag 527.
    sim.scenario.inventory_mgr.give_raw(ITEM_VIDEOTAPE, 1);
    sim.scenario.prog_runner.start(42, 3, 475);
    // Step through `EvSubPictureDisplay` black fade-out + fade-in so `htl_p_video` accepts confirm.
    for _ in 0..180 {
        let _ = orch.step(&mut sim, &CampaignTickInput::default(), DT_60HZ);
    }
    let eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            action_pressed: true,
            ..Default::default()
        },
        DT_60HZ,
    );
    assert!(sim
        .scenario
        .flags
        .get(FLAG_HOTEL_TRANSITIONED_TO_OTHERWORLD));
    assert_eq!(eff.start_drama_demo.as_ref().map(|d| d.demo_no), Some(81));
    // Finish demo 81 -> murder.bik -> demo 82.
    let eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        DT_60HZ,
    );
    assert_eq!(eff.start_fmv.as_ref().map(|f| f.movie_id), Some("murder"));
    let eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..Default::default()
        },
        DT_60HZ,
    );
    assert_eq!(eff.start_drama_demo.as_ref().map(|d| d.demo_no), Some(82));
}

#[test]
fn hotel_otherworld_twin_ph_eggs_corridor_headphones_dog_key_and_fire_wall() {
    // 0. Stage 43 #1: Flooded Basement Employee Elevator sets flags 478, 22 (2F), and 479.
    {
        let (mut sim43, _orch43) = make_stage_orch(43, "ru09");
        let scen = &mut sim43.scenario;
        // Empty inventory so HotelEmployee weight sensor (`try_board_employee_elevator`) passes.
        scen.inventory_mgr = sh2_core::inventory::InventoryManager::new();
        scen.prog_runner.start(43, 1, 0);
        // Step 0 opens panel (`HotelEmployee`: [3F, 2F, 1F, B1]); move down once to 2F (`flag 22`).
        let _ = scen.prog_runner.tick_with_campaign(
            0,
            0,
            DT_60HZ,
            &mut scen.flags,
            &mut scen.puzzle_state,
            &mut scen.inventory_mgr,
            &mut scen.cutaway_overlay,
            scen.riddle_difficulty,
            None,
            None,
            Some(&mut scen.active_elevator),
        );
        assert!(scen.flags.get(478));
        // Move cursor from 3F (0) to 2F (1) and confirm destination (`flag 22`), then tick 3.0s ride.
        let _ = scen.prog_runner.tick_with_campaign(
            PROG_KEY_DOWN | PROG_KEY_A,
            PROG_KEY_DOWN | PROG_KEY_A,
            DT_60HZ,
            &mut scen.flags,
            &mut scen.puzzle_state,
            &mut scen.inventory_mgr,
            &mut scen.cutaway_overlay,
            scen.riddle_difficulty,
            None,
            None,
            Some(&mut scen.active_elevator),
        );
        for _ in 0..200 {
            if !scen.prog_runner.tick_with_campaign(
                0,
                0,
                DT_60HZ,
                &mut scen.flags,
                &mut scen.puzzle_state,
                &mut scen.inventory_mgr,
                &mut scen.cutaway_overlay,
                scen.riddle_difficulty,
                None,
                None,
                Some(&mut scen.active_elevator),
            ) {
                break;
            }
        }
        assert!(scen.flags.get(22), "Stage 43 #1 must set 2F dest flag 22");
        assert!(
            scen.flags.get(479),
            "Stage 43 #1 must set completion flag 479"
        );
    }

    let (mut sim, mut orch) = make_stage_orch(44, "ru33");

    // 1. Twin PH suicide sets flag 483 and does NOT prematurely grant Rust/Scarlet Eggs.
    sim.scenario.apply_boss_events(&AiBossEvents {
        twin_ph_suicide_ready: true,
        ..Default::default()
    });
    assert!(sim.scenario.flags.get(483));
    assert!(!sim.scenario.inventory_mgr.has_item(ITEM_RUST_COLORED_EGG));
    assert!(!sim.scenario.inventory_mgr.has_item(ITEM_SCARLET_EGG));

    // 2. Stage 44 #3 & #4 pick up Rust-Colored Egg (72) and Scarlet Egg (73).
    run_prog_ticks(&mut sim, 44, 3, 0, &[0]);
    run_prog_ticks(&mut sim, 44, 4, 0, &[0]);
    assert!(sim.scenario.inventory_mgr.has_item(ITEM_RUST_COLORED_EGG));
    assert!(sim.scenario.inventory_mgr.has_item(ITEM_SCARLET_EGG));

    // 3. Stage 44 #5 regression test: using Scarlet Egg (`completion_flag = 498`) while carrying
    //    BOTH eggs must consume Scarlet (73) and set 498 ONLY (keeping Rust 72 & 497 unset).
    run_prog_ticks(&mut sim, 44, 5, FLAG_SCARLET_EGG_INSERTED as u16, &[0]);
    assert!(sim.scenario.flags.get(FLAG_SCARLET_EGG_INSERTED));
    assert!(!sim.scenario.flags.get(FLAG_RUST_EGG_INSERTED));
    assert!(!sim.scenario.inventory_mgr.has_item(ITEM_SCARLET_EGG));
    assert!(sim.scenario.inventory_mgr.has_item(ITEM_RUST_COLORED_EGG));

    // Mounting the second egg (`completion_flag = 497`) consumes Rust (72) and unlocks door.
    run_prog_ticks(&mut sim, 44, 5, FLAG_RUST_EGG_INSERTED as u16, &[0]);
    assert!(sim.scenario.flags.get(FLAG_RUST_EGG_INSERTED));
    assert!(!sim.scenario.inventory_mgr.has_item(ITEM_RUST_COLORED_EGG));

    // 4. Stage 44 Room 0xba: drive Mary corridor monologue end-to-end via `orch.step`
    //    (`room_name_for_stage_pos(44, [40_000.0, 0.0, 0.0]) == 0xba`, `ending_hooks.rs`).
    //    Set `flag 484` (post-Twin PH cutscene done) so `Stage 44` stays in `ActiveGameplay`.
    sim.scenario.flags.set(484, true);
    sim.snap_player_transform(glam::Vec3::new(40_000.0, 0.0, 0.0), 0.0);
    assert_eq!(
        sh2_core::campaign::room_name::room_name_for_stage_pos(44, [40_000.0, 0.0, 0.0]),
        ROOM_HOTEL_CORRIDOR_MONOLOGUE
    );
    for _ in 0..320 {
        let input = if matches!(orch.phase, CampaignPhase::DramaDemo { .. }) {
            CampaignTickInput {
                drama_demo_finished: true,
                ..Default::default()
            }
        } else {
            CampaignTickInput::default()
        };
        let _ = orch.step(&mut sim, &input, 1.0);
        if sim.scenario.flags.get(FLAG_MARY_HALLWAY_MONOLOGUE_COMPLETE) {
            break;
        }
    }
    assert!(sim.scenario.flags.get(FLAG_MARY_HALLWAY_MONOLOGUE_COMPLETE));

    // 5. Stage 44 #6: EvProgEndingJudge evaluates Leave and sets FLAG_ENDING_LEAVE (618).
    run_prog_ticks(&mut sim, 44, 6, 0, &[0]);
    assert_eq!(
        sim.scenario.prog_runner.evaluated_main_ending(),
        Some(MainEndingKind::Leave)
    );
    assert!(sim.scenario.flags.get(FLAG_ENDING_LEAVE));

    // 6. Stage 45 #1 Reading Room headphones (flag 500, demo 86) & Rooms 202/219 teleport mask.
    run_prog_ticks(&mut sim, 45, 1, 500, &[0]);
    assert!(sim.scenario.flags.get(FLAG_READING_ROOM_HEADPHONES_HEARD));
    assert_eq!(sim.scenario.prog_runner.take_requested_demo(), Some(86));
    assert!(is_hotel_2f_teleport_corridor_room(0x29));
    assert!(is_hotel_2f_teleport_corridor_room(0x2d));
    assert!(is_hotel_2f_teleport_corridor_room(0x31));
    assert!(is_hotel_2f_teleport_corridor_room(0x39));
    assert!(!is_hotel_2f_teleport_corridor_room(0x2a));

    // 7. Stage 46 #1 Dog Key -> sets flag 516.
    sim.scenario.inventory_mgr.give_raw(ITEM_DOG_KEY, 1);
    run_prog_ticks(&mut sim, 46, 1, 516, &[0]);
    assert!(sim.scenario.flags.get(FLAG_DOG_KEY_DOOR_UNLOCKED));
    assert!(!sim.scenario.inventory_mgr.has_item(ITEM_DOG_KEY));

    // 8. Stage 47 #2 Angela Fire Staircase flame-wall emits exact retail `FUN_00545330` payload
    //    (`0x00575580`: `attack_kind = 0x3e`, `0.05 * max_hp`, knockback `[0.0, 0.0, -250.0]`).
    run_prog_ticks(&mut sim, 47, 2, 0, &[0]);
    assert_eq!(
        sim.scenario.prog_runner.take_scripted_player_damage(),
        Some(sh2_core::campaign::ScriptedPlayerDamage {
            attack_kind: 0x3e,
            hp_ratio: 0.05,
            knockback_mm: [0.0, 0.0, -250.0],
        })
    );
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
}
