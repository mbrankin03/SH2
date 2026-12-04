//! Deterministic tests for all bespoke interactive puzzle stage programs and the
//! `MultiFloorElevatorPanel` live campaign wiring (`SH2-254`).

use crate::config::{ActionDifficulty, RiddleDifficulty};
use crate::cutaway::CutawayOverlayEngine;
use crate::events::engine::EventEngine;
use crate::events::stages_act1::{
    act1_stage_descriptor, ACT1_FLAG_LOUISE_HAIR_TAKEN, ACT1_FLAG_QUIZ_CHEST_SOLVED,
    ACT1_FLAG_ROOF_PYRAMID_HEAD_PUSHED, ACT1_FLAG_WING_KEYPAD_UNLOCKED, ACT1_ITEM_LAPIS_EYE_KEY,
    ACT1_ITEM_PURPLE_BULL_KEY, ACT1_SE_KEYPAD_BEEP, ACT1_SE_LOUISE_BOX_OPEN,
    ACT1_SE_QUIZ_CHEST_UNLOCK, ACT1_SE_WING_KEYPAD_UNLOCK,
};
use crate::events::stages_act2::{
    selected_briefcase_word, BRIEFCASE_TRUNK_DRUMS, FLAG_BRIEFCASE_UNLOCKED,
    FLAG_CUBE_MARIA_PATH_OPEN, FLAG_CUBE_PASSAGE_OPEN, FLAG_DELUSION3_BUG_DOOR_LOCKED,
    FLAG_ELEVATOR_OVERWEIGHT_ALARM, FLAG_MUSIC_BOX_SOLVED, FLAG_ROOM312_VCR_WATCHED,
    FLAG_SCAFFOLD_ALL_SET, ITEM_MUSIC_BOX_CINDERELLA, ITEM_MUSIC_BOX_LITTLE_MERMAID,
    ITEM_MUSIC_BOX_SNOW_WHITE, ITEM_TABLET_GLUTTONOUS_PIG, ITEM_TABLET_OPPRESSOR,
    ITEM_TABLET_SEDUCTRESS, ITEM_VIDEOTAPE, SE_BRIEFCASE_UNLOCK, SE_CUBE_PITCH, SE_CUBE_RUMBLE,
    SE_ELEVATOR_OVERWEIGHT, SE_ROACH_KEYPAD_UNLOCK, SE_SCAFFOLD_GALLOWS_SCREAM, SE_VCR_INSERT,
};
use crate::events::triggers::EventEvalInput;
use crate::events::{
    init_new_game, ClearData, EventFlags, PuzzleState, Sh2Rng, StageProgramRunner, PROG_KEY_A,
    PROG_KEY_B, PROG_KEY_DOWN, PROG_KEY_LEFT, PROG_KEY_RIGHT, PROG_KEY_UP, PZ_BOX_CODE, PZ_DRUM,
    PZ_PANEL, PZ_SAFE_CODE, PZ_WHEEL, PZ_WHEEL_GOAL,
};
use crate::inventory::InventoryManager;
use crate::world::{ElevatorCursorColor, ElevatorFloor, ElevatorKind, MultiFloorElevatorPanel};

use super::elevator::{
    elevator_floor_mask, ActivePuzzleHudSnapshot, FLAG_ELEVATOR_DEST_1F, FLAG_ELEVATOR_DEST_2F,
    FLAG_ELEVATOR_DEST_3F, SE_ELEVATOR_ARRIVAL_CHIME, SE_ELEVATOR_BUTTON_PRESS,
    SE_ELEVATOR_MOTOR_LOOP,
};

struct TestHarness {
    runner: StageProgramRunner,
    flags: EventFlags,
    puzzle: PuzzleState,
    inv: InventoryManager,
    overlay: CutawayOverlayEngine,
    elevator: Option<MultiFloorElevatorPanel>,
}

impl TestHarness {
    fn new() -> Self {
        Self {
            runner: StageProgramRunner::new(),
            flags: EventFlags::new(),
            puzzle: PuzzleState::new(),
            inv: InventoryManager::new(),
            overlay: CutawayOverlayEngine::new(),
            elevator: None,
        }
    }

    fn step(&mut self, down: u32, dt: f32) -> bool {
        self.runner.tick_with_campaign(
            down,
            down,
            dt,
            &mut self.flags,
            &mut self.puzzle,
            &mut self.inv,
            &mut self.overlay,
            RiddleDifficulty::Normal,
            None,
            None,
            Some(&mut self.elevator),
        )
    }
}

#[test]
fn hospital_normal_elevator_full_flow_sets_flag_and_triggers_retail_stage_change() {
    let mut h = TestHarness::new();
    // Stage 21 #1: Hospital Normal Elevator (floors: RF=0, 3F=1, 2F=2, 1F=3)
    h.runner.start(21, 1, 0);
    assert!(h.step(0, 0.016));
    assert_eq!(h.overlay.active_picture(), Some("hsp_p_h_elevator"));
    assert_eq!(
        h.elevator.as_ref().map(|e| e.kind),
        Some(ElevatorKind::HospitalNormal)
    );
    assert_eq!(elevator_floor_mask(h.elevator.as_ref()), 1);

    // Move cursor to 3F (index 1) -> floor_mask = 2, lights `hsp/p_h_elevator_botan` quad
    assert!(h.step(PROG_KEY_DOWN, 0.016));
    assert_eq!(elevator_floor_mask(h.elevator.as_ref()), 2);
    assert!(!h.overlay.frame_sprites().is_empty());

    // Confirm 3F -> emits 0x4a49 + 0x4a43, sets flag 23, enters 3.0s ride wait (Step 2)
    assert!(h.step(PROG_KEY_A, 0.016));
    assert!(h.elevator.is_none());
    assert!(h.flags.get(FLAG_ELEVATOR_DEST_3F));
    assert!(h.runner.sound_effects().contains(&SE_ELEVATOR_BUTTON_PRESS));
    assert!(h.runner.sound_effects().contains(&SE_ELEVATOR_MOTOR_LOOP));

    // Wait 3.1s -> stops 0x4a43, emits 0x4a44 arrival chime, finishes
    assert!(!h.step(0, 3.1));
    assert!(h
        .runner
        .stop_sound_effects()
        .contains(&SE_ELEVATOR_MOTOR_LOOP));
    assert!(h
        .runner
        .sound_effects()
        .contains(&SE_ELEVATOR_ARRIVAL_CHIME));

    // Retail `EventMainStandard` on Stage 21 immediately fires `StageChange` -> Stage 20 (3F)
    let desc = act1_stage_descriptor(21).expect("Stage 21 descriptor");
    let mut engine = EventEngine::new();
    let res = engine.tick_standard(
        desc.event_list,
        &[],
        desc.ev_pos,
        21,
        &EventEvalInput::default(),
        false,
        false,
        false,
        false,
        &mut h.flags,
        &mut h.inv,
    );
    assert_eq!(res.stage_transition.map(|t| t.dest_stage), Some(20));
    assert!(!h.flags.get(FLAG_ELEVATOR_DEST_3F));
}

#[test]
fn elevator_selecting_current_or_unflagged_floor_exits_without_phantom_ride() {
    let mut h = TestHarness::new();
    // Stage 21 #1 starts at `current_floor = Roof` with `cursor_index = 0` (`Roof`, no flag).
    // Pressing Confirm immediately must emit button click `0x4a49` and exit immediately
    // (`SLUS_202.28` `0x0024ab80` `_ev_p_step = 0xd`) without `0x4a43` motor hum or 3.0s wait.
    h.runner.start(21, 1, 0);
    assert!(h.step(0, 0.016));
    assert!(!h.step(PROG_KEY_A, 0.016));
    assert!(h.elevator.is_none());
    assert!(h.runner.sound_effects().contains(&SE_ELEVATOR_BUTTON_PRESS));
    assert!(!h.runner.sound_effects().contains(&SE_ELEVATOR_MOTOR_LOOP));
    assert!(!h.flags.get(FLAG_ELEVATOR_DEST_1F));
    assert!(!h.flags.get(FLAG_ELEVATOR_DEST_2F));
    assert!(!h.flags.get(FLAG_ELEVATOR_DEST_3F));

    // Stage 41 #4 starts at `current_floor = Floor2`. Moving cursor to `Floor2` (index 1) and
    // confirming must also exit immediately without setting flag 22 or starting the 3.0s ride.
    h.runner.start(41, 4, 0);
    assert!(h.step(0, 0.016));
    assert!(h.step(PROG_KEY_DOWN, 0.016)); // index 1 = Floor2 == current_floor
    assert!(!h.step(PROG_KEY_A, 0.016));
    assert!(h.elevator.is_none());
    assert!(h.runner.sound_effects().contains(&SE_ELEVATOR_BUTTON_PRESS));
    assert!(!h.runner.sound_effects().contains(&SE_ELEVATOR_MOTOR_LOOP));
    assert!(!h.flags.get(FLAG_ELEVATOR_DEST_2F));
}

#[test]
fn hospital_otherworld_elevator_sets_flag_21_and_transitions_to_stage_22() {
    let mut h = TestHarness::new();
    // Stage 26 #5: Hospital Otherworld Elevator (floors: 3F=0, 2F=1, 1F=2, B1=3)
    h.runner.start(26, 5, 0);
    h.step(0, 0.016);
    assert_eq!(h.overlay.active_picture(), Some("hsp_p_h_elevator_2"));
    h.step(PROG_KEY_DOWN, 0.016);
    h.step(PROG_KEY_DOWN, 0.016);
    h.step(PROG_KEY_A, 0.016);
    assert!(h.flags.get(FLAG_ELEVATOR_DEST_1F));
    assert!(!h.step(0, 3.1));

    let desc = act1_stage_descriptor(26).expect("Stage 26 descriptor");
    let mut engine = EventEngine::new();
    let res = engine.tick_standard(
        desc.event_list,
        &[],
        desc.ev_pos,
        26,
        &EventEvalInput::default(),
        false,
        false,
        false,
        false,
        &mut h.flags,
        &mut h.inv,
    );
    assert_eq!(res.stage_transition.map(|t| t.dest_stage), Some(22));
}

#[test]
fn hotel_employee_elevator_enforces_weight_limit_and_sh2ee_cursor_color() {
    let mut h = TestHarness::new();
    h.runner.set_sh2ee_world_fixes(true);
    h.inv.item_get_now(1); // Carrying item blocks boarding with SE 0x44c4
    h.runner.start(41, 4, 0);
    h.step(0, 0.016);
    assert_eq!(
        h.elevator.as_ref().map(|e| e.cursor_color),
        Some(ElevatorCursorColor::Green)
    );
    h.step(PROG_KEY_DOWN, 0.016);
    h.step(PROG_KEY_DOWN, 0.016);
    assert!(h.step(PROG_KEY_A, 0.016));
    assert!(h.runner.sound_effects().contains(&SE_ELEVATOR_OVERWEIGHT));
    assert!(h.flags.get(FLAG_ELEVATOR_OVERWEIGHT_ALARM));
    assert!(h.elevator.is_some());

    // Empty inventory -> confirm succeeds and sets flag 21 (1F)
    h.inv = InventoryManager::new();
    assert!(h.step(PROG_KEY_A, 0.016));
    assert!(h.flags.get(FLAG_ELEVATOR_DEST_1F));
    assert!(h.elevator.is_none());

    // Stage 43 #1 with Vanilla fixes off -> Gray cursor, selects 2F (flag 22)
    h.runner.set_sh2ee_world_fixes(false);
    h.runner.start(43, 1, 0);
    h.step(0, 0.016);
    assert_eq!(
        h.elevator
            .as_ref()
            .map(|e| (e.cursor_color, e.current_floor)),
        Some((ElevatorCursorColor::Gray, ElevatorFloor::Basement1))
    );
    h.step(PROG_KEY_DOWN, 0.016);
    h.step(PROG_KEY_A, 0.016);
    assert!(h.flags.get(FLAG_ELEVATOR_DEST_2F));
}

#[test]
fn act1_bespoke_puzzles_solve_via_live_stage_program_input() {
    let mut h = TestHarness::new();
    let mut rng = Sh2Rng::new(0x12345);
    init_new_game(
        &mut h.flags,
        &mut h.puzzle,
        &mut rng,
        RiddleDifficulty::Normal,
        ActionDifficulty::Normal,
        ClearData::default(),
    );

    // 1. Stage 10 #2 Coin Desk (Normal: Hole 1 Old Man 51, Hole 2 Prisoner 52, Hole 4 Snake 50)
    for id in [50, 51, 52] {
        h.inv.item_get_now(id);
    }
    h.runner.start(10, 2, 0);
    h.step(0, 0.016);
    assert_eq!(h.overlay.active_picture(), Some("apt_p_desk_coin"));
    assert!(matches!(
        h.runner.active_puzzle_hud(&h.flags, &h.puzzle, &h.inv),
        Some(ActivePuzzleHudSnapshot::CoinDesk { cursor_slot: 0, .. })
    ));
    h.step(PROG_KEY_RIGHT | PROG_KEY_DOWN, 0.016);
    h.step(PROG_KEY_A, 0.016);
    h.step(PROG_KEY_RIGHT | PROG_KEY_DOWN, 0.016);
    h.step(PROG_KEY_A, 0.016);
    h.step(PROG_KEY_RIGHT | PROG_KEY_DOWN, 0.016);
    h.step(PROG_KEY_RIGHT, 0.016);
    assert!(!h.step(PROG_KEY_A, 0.016));
    assert!(h.flags.get(142));

    // 2. Stage 11 #7 Safe Dial: code [1, 0, 1, 0], dial at 0
    h.puzzle.raw_mut()[PZ_SAFE_CODE..PZ_SAFE_CODE + 4].copy_from_slice(&[1, 0, 1, 0]);
    for b in 0..5 {
        h.flags.set(103 + b, false);
    }
    h.runner.start(11, 7, 0);
    h.step(0, 0.016);
    assert_eq!(h.overlay.active_picture(), Some("apt_p_safe_close"));
    for key in [PROG_KEY_LEFT, PROG_KEY_RIGHT, PROG_KEY_LEFT, PROG_KEY_RIGHT] {
        h.step(key, 0.016);
    }
    assert!(!h.step(PROG_KEY_A, 0.016));
    assert!(h.flags.get(108));

    // 3. Stage 20 #11 Hospital 3F Wing Keypad (Normal: 7-3-3-5)
    h.runner.start(20, 11, 0);
    h.step(0, 0.016);
    let mut cur = 0usize;
    for &digit in &[7usize, 3, 3, 5] {
        let target = digit - 1;
        while (cur / 3) != (target / 3) {
            h.step(PROG_KEY_DOWN, 0.016);
            cur = ((cur / 3 + 1) % 3) * 3 + (cur % 3);
        }
        while (cur % 3) != (target % 3) {
            h.step(PROG_KEY_RIGHT, 0.016);
            cur = (cur / 3) * 3 + ((cur % 3 + 1) % 3);
        }
        let running = h.step(PROG_KEY_A, 0.016);
        assert!(h.runner.sound_effects().contains(&ACT1_SE_KEYPAD_BEEP));
        if digit == 5 {
            assert!(!running);
            assert!(h
                .runner
                .sound_effects()
                .contains(&ACT1_SE_WING_KEYPAD_UNLOCK));
        }
    }
    assert!(h.flags.get(ACT1_FLAG_WING_KEYPAD_UNLOCKED));

    // 4. Stage 20 #9 Louise Box
    h.inv.item_get_now(ACT1_ITEM_PURPLE_BULL_KEY);
    h.inv.item_get_now(ACT1_ITEM_LAPIS_EYE_KEY);
    h.flags.set(ACT1_FLAG_ROOF_PYRAMID_HEAD_PUSHED, true);
    h.puzzle.write_u16(PZ_BOX_CODE, 0x1111);
    h.puzzle.raw_mut()[PZ_WHEEL_GOAL..PZ_WHEEL_GOAL + 4].copy_from_slice(&[1, 0, 0, 0]);
    h.puzzle.raw_mut()[PZ_WHEEL..PZ_WHEEL + 4].copy_from_slice(&[0, 0, 0, 0]);
    h.runner.start(20, 9, 0);
    h.step(0, 0.016);
    for _ in 0..4 {
        h.step(PROG_KEY_A, 0.016);
    }
    h.step(PROG_KEY_DOWN, 0.016);
    assert!(!h.step(PROG_KEY_A, 0.016));
    assert!(h.flags.get(ACT1_FLAG_LOUISE_HAIR_TAKEN));
    assert!(h.runner.sound_effects().contains(&ACT1_SE_LOUISE_BOX_OPEN));

    // 5. Stage 25 #3 Quiz Chest: (Q1=3, Q2=1, Q3=3)
    h.runner.start(25, 3, 0);
    h.step(0, 0.016);
    h.step(PROG_KEY_RIGHT, 0.016);
    h.step(PROG_KEY_RIGHT, 0.016);
    h.step(PROG_KEY_A, 0.016);
    h.step(PROG_KEY_DOWN | PROG_KEY_RIGHT, 0.016);
    h.step(PROG_KEY_A, 0.016);
    h.step(PROG_KEY_DOWN | PROG_KEY_LEFT, 0.016);
    assert!(!h.step(PROG_KEY_A, 0.016));
    assert!(h.flags.get(ACT1_FLAG_QUIZ_CHEST_SOLVED));
    assert!(h
        .runner
        .sound_effects()
        .contains(&ACT1_SE_QUIZ_CHEST_UNLOCK));
}

#[test]
fn act2_and_bfw_bespoke_puzzles_solve_via_live_stage_program_input() {
    let mut h = TestHarness::new();

    // 1. Stage 30 #4 Roach Keypad: lit keys [0, 1, 2]
    h.flags.set(FLAG_DELUSION3_BUG_DOOR_LOCKED, true);
    h.puzzle.raw_mut()[PZ_PANEL..PZ_PANEL + 3].copy_from_slice(&[0, 1, 2]);
    h.runner.start(30, 4, 0);
    h.step(0, 0.016);
    h.step(PROG_KEY_A, 0.016);
    h.step(PROG_KEY_RIGHT, 0.016);
    h.step(PROG_KEY_A, 0.016);
    h.step(PROG_KEY_RIGHT, 0.016);
    assert!(!h.step(PROG_KEY_A, 0.016));
    assert!(!h.flags.get(FLAG_DELUSION3_BUG_DOOR_LOCKED));
    assert!(h.runner.sound_effects().contains(&SE_ROACH_KEYPAD_UNLOCK));

    // 2. Stage 32 #4 Prison Gallows 3 Tablets (give one at a time to exercise cursor + 3-step mount)
    h.runner.start(32, 4, 0);
    h.step(0, 0.016);
    assert_eq!(h.overlay.active_picture(), Some("dls_p_tablet"));
    h.inv.item_get_now(ITEM_TABLET_OPPRESSOR);
    assert!(h.step(PROG_KEY_A, 0.016));
    h.inv.item_get_now(ITEM_TABLET_GLUTTONOUS_PIG);
    h.step(PROG_KEY_RIGHT, 0.016);
    assert!(h.step(PROG_KEY_A, 0.016));
    h.inv.item_get_now(ITEM_TABLET_SEDUCTRESS);
    h.step(PROG_KEY_RIGHT, 0.016);
    assert!(!h.step(PROG_KEY_A, 0.016));
    assert!(h.flags.get(FLAG_SCAFFOLD_ALL_SET));
    assert!(h
        .runner
        .sound_effects()
        .contains(&SE_SCAFFOLD_GALLOWS_SCREAM));

    // 3. Stage 34 #3 Labyrinth Rotating Face Cube
    h.runner.start(34, 3, 0);
    h.step(0, 0.016);
    h.step(PROG_KEY_UP, 0.016);
    assert!(h.runner.sound_effects().contains(&SE_CUBE_PITCH));
    assert!(h.runner.sound_effects().contains(&SE_CUBE_RUMBLE));
    assert!(h.flags.get(FLAG_CUBE_PASSAGE_OPEN));
    assert!(!h.flags.get(FLAG_CUBE_MARIA_PATH_OPEN));
    h.step(PROG_KEY_B, 0.016);

    // 4. Stage 40 #5 Hotel Lobby Music Box (Normal: Mermaid, SnowWhite, Cinderella)
    for id in [
        ITEM_MUSIC_BOX_LITTLE_MERMAID,
        ITEM_MUSIC_BOX_SNOW_WHITE,
        ITEM_MUSIC_BOX_CINDERELLA,
    ] {
        h.inv.item_get_now(id);
    }
    h.runner.start(40, 5, 0);
    h.step(0, 0.016);
    h.step(PROG_KEY_A, 0.016);
    h.step(PROG_KEY_RIGHT | PROG_KEY_UP, 0.016);
    h.step(PROG_KEY_A, 0.016);
    h.step(PROG_KEY_RIGHT | PROG_KEY_UP, 0.016);
    h.step(PROG_KEY_A, 0.016);
    h.step(PROG_KEY_RIGHT, 0.016);
    assert!(!h.step(PROG_KEY_A, 0.016));
    assert!(h.flags.get(FLAG_MUSIC_BOX_SOLVED));

    // 5. Stage 41 #10 Hotel Room 204 4-Drum Briefcase
    h.runner.start(41, 10, 0);
    h.step(0, 0.016);
    assert_eq!(h.overlay.active_picture(), Some("htl_p_trank"));
    let word = selected_briefcase_word(&h.flags).as_bytes();
    for wheel in 0..4usize {
        while BRIEFCASE_TRUNK_DRUMS[wheel][(h.puzzle.raw()[PZ_DRUM + wheel] & 7) as usize]
            != word[wheel]
        {
            h.step(PROG_KEY_UP, 0.016);
        }
        if wheel < 3 {
            h.step(PROG_KEY_RIGHT, 0.016);
        }
    }
    assert!(h.flags.get(FLAG_BRIEFCASE_UNLOCKED));
    assert!(h.runner.sound_effects().contains(&SE_BRIEFCASE_UNLOCK));

    // 6. Stage 42 #3 Room 312 VCR
    h.inv.item_get_now(ITEM_VIDEOTAPE);
    h.runner.start(42, 3, 0);
    h.step(0, 0.016);
    assert_eq!(h.overlay.active_picture(), Some("htl_p_video"));
    assert!(!h.step(PROG_KEY_A, 0.016));
    assert!(h.flags.get(FLAG_ROOM312_VCR_WATCHED));
    assert!(h.runner.sound_effects().contains(&SE_VCR_INSERT));

    // 7. Stage 55 #6 BFW Baldwin Tombstone (`sh2pc.exe` `0x0057328e` Case 0: White=Deg0, Black=Deg0, Red=Left90)
    for id in [79u8, 80, 81] {
        h.inv.item_get_now(id);
    }
    h.runner.start(55, 6, 0);
    h.step(0, 0.016);
    assert_eq!(h.overlay.active_picture(), Some("add_p_teien"));
    h.step(PROG_KEY_A, 0.016); // White @ Deg0
    h.step(PROG_KEY_RIGHT, 0.016);
    h.step(PROG_KEY_A, 0.016); // Black @ Deg0
    h.step(PROG_KEY_RIGHT | PROG_KEY_DOWN, 0.016); // Red @ Left90 (rot 3)
    assert!(!h.step(PROG_KEY_A, 0.016));
    assert!(h.flags.get(704));
    assert!(h.inv.has_item(82));
}

#[test]
fn retail_cutaway_assets_for_puzzles_and_elevators_exist_on_disk() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/pic");
    if !root.is_dir() {
        return;
    }
    for rel in [
        "apt/clock_open.tex",
        "apt/p_desk_coin.tex",
        "apt/p_safe_close.tex",
        "hsp/p_box.tex",
        "hsp/p_quiz.tex",
        "hsp/p_h_elevator.tex",
        "hsp/p_h_elevator_2.tex",
        "hsp/p_h_elevator_botan.tex",
        "htl/p_trank.tex",
        "htl/p_video.tex",
        "htl/p_htl_elevator.tex",
        "htl/p_htl_elevator_2.tex",
        "dls/p_tablet.tex",
        "dls/p_tablet_plate.tex",
        "add/p_teien.tex",
    ] {
        let path = root.join(rel);
        assert!(
            path.is_file(),
            "Expected retail cutaway asset at {}",
            path.display()
        );
    }
}
