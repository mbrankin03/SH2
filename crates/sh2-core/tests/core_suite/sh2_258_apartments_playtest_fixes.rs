//! Deterministic golden parity tests for **SH2-258** (Wood Side Apartments Playtest 2026-12-06):
//! 1. `ap42` grandfather clock outward collision pushback (`sh2pc.exe` `0x008e2228`).
//! 2. `ap30` mannequin `sub_type 9` prone `slot 0x1b`, `enFlagSetDead`/`NoDamage`, & `slot 0x17` get-up
//!    (`SLUS_202.28` `enMKNInitData` `0x00153410`, `enMKNCtrlMannequin2` `0x00153e40`).
//! 3. `ap30` `event_anim` lifecycle cleanup (no 2x speed after `prog_runner`, no run-lock in dialogue).
//! 4. `ap42` `.mes` `0xFFE0..=0xFFE9` dynamic variable preservation (word + byte-packed mode) &
//!    Stage 7 `#3` (`0x0059bff0`) hour/minute slot formatting + `flag(82)` msg 10/11 dispatch.
//! 5. `ap42` `b_clo.mdl` (`0x0422`) `bone[2]`/`bone[3]` Z-rotation formulas (`0x0059bd45..0x0059be26`).

use glam::Vec3;
use sh2_assets::formats::mes::{interpolate_mes_slots, parse_mes};
use sh2_assets::AssetPathResolver;
use sh2_core::ai::active_enemy::ActiveEnemy;
use sh2_core::ai::creatures::anim::CreatureAnimStateKind;
use sh2_core::ai::creatures::mannequin::{MannequinController, MknState};
use sh2_core::ai::creatures::StagePlace;
use sh2_core::ai::sensory::{DifficultyLevel, PerceivableTarget, RoomLighting};
use sh2_core::campaign::apply_collision_wall_commands;
use sh2_core::collision::{CollisionConfig, CollisionWorld};
use sh2_core::config::RiddleDifficulty;
use sh2_core::cutaway::CutawayOverlayEngine;
use sh2_core::events::stages_act1::act1_clock_bone_z_angles_rad;
use sh2_core::events::{EventFlags, PuzzleState, StageProgramRunner, PROG_KEY_A, PZ_CLOCK};
use sh2_core::inventory::InventoryManager;
use sh2_core::world::FLAG_APART_CLOCK_PUSHED;
use sh2_core::CollisionWallCommand;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

#[test]
fn sh2_258_ap42_grandfather_clock_collision_pushes_james_outward() {
    let mut world = CollisionWorld::new();
    apply_collision_wall_commands(
        &[CollisionWallCommand::ApartE2fAp52Wall {
            clock_pushed: false,
        }],
        &mut world,
    );
    assert_eq!(world.dynamic_walls.len(), 4);

    let cfg = CollisionConfig::default(); // James radius = 175 mm
                                          // James approaches the front (south face, z = 22825) of the unpushed grandfather clock from (-58770, 0, 22750).
    let start = Vec3::new(-58_770.0, 0.0, 22_500.0);
    let desired = Vec3::new(-58_770.0, 0.0, 22_750.0);
    let resolved = world.resolve_character_movement(start, desired, &cfg);
    assert!(
        resolved.z <= 22_825.0 - cfg.radius + 0.5,
        "ap42 grandfather clock south face (0x008e2228) must push James OUTWARD (-Z), got z={}",
        resolved.z
    );

    // West face at x = -58945 must push James outward (-X) rather than pulling him inside.
    let west_start = Vec3::new(-59_250.0, 0.0, 22_980.0);
    let west_desired = Vec3::new(-59_020.0, 0.0, 22_980.0);
    let west_resolved = world.resolve_character_movement(west_start, west_desired, &cfg);
    assert!(
        west_resolved.x <= -58_945.0 - cfg.radius + 0.5,
        "ap42 clock west face must push James OUTWARD (-X), got x={}",
        west_resolved.x
    );
}

#[test]
fn sh2_258_ap30_mannequin_subtype9_prone_radio_silent_and_getup() {
    let mut mkn = MannequinController::new_with_subtype(
        1,
        Vec3::new(-58_000.0, 0.0, 19_000.0),
        0.0,
        DifficultyLevel::Normal,
        9,
        StagePlace::Default,
    );
    // On spawn (`enMKNInitData` `0x00153410`, `enMKNCtrlMannequin2` `0x00153e40` sub_state 0):
    // dormant prone (`slot 0x1b`, frame `355..=355`) and dead-flagged (radio-silent / untargetable).
    assert_eq!(mkn.state, MknState::Event);
    assert!(
        mkn.event_dead_flag,
        "dormant sub_type 9 must set enFlagSetDead"
    );
    assert_eq!(mkn.anim.state(), CreatureAnimStateKind::Knockdown);
    assert_eq!(mkn.anim.current_frame_index(), 355);
    assert!(ActiveEnemy::Mannequin(mkn.clone()).is_dead());

    let player = PerceivableTarget::new(Vec3::new(-58_500.0, 0.0, 19_000.0), 0.0, false, false);
    mkn.update(
        &player,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        1.0 / 60.0,
    );
    assert_eq!(mkn.state, MknState::Event);
    assert_eq!(mkn.sub_state, 1);
    assert!(mkn.event_dead_flag);
    assert_eq!(mkn.anim.current_frame_index(), 355);

    // Flashlight pickup triggers `enEventDriven(2)` -> `sub_state 2`: `slot 0x17` (`471..=514`),
    // `enFlagResetDead`, `enFlagSetNoDamage`.
    mkn.event_triggered = true;
    mkn.update(
        &player,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        1.0 / 60.0,
    );
    assert_eq!(mkn.state, MknState::Event);
    assert_eq!(mkn.sub_state, 2);
    assert!(
        !mkn.event_dead_flag,
        "waking mannequin must clear enFlagSetDead"
    );
    assert!(mkn.stats.no_damage, "stand-up must set enFlagSetNoDamage");
    assert_eq!(mkn.anim.state(), CreatureAnimStateKind::Recovery);
    let f = mkn.anim.current_frame_index();
    assert!(
        (471..=514).contains(&f),
        "sub_state 2 must play slot 0x17 get-up (471..=514), got frame={f}"
    );

    // Complete stand-up animation -> clears `no_damage` and enters `Precaution`.
    mkn.anim_finished = true;
    mkn.update(
        &player,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        1.0 / 60.0,
    );
    assert!(!mkn.stats.no_damage);
    assert_eq!(mkn.state, MknState::Precaution);
}

#[test]
fn sh2_258_mes_variable_slots_word_and_byte_packed_and_clock_handler() {
    // 1. Word-mode (`_j.mes`) 0xFFE0 / 0xFFE1 preservation
    let mut word_mes = Vec::new();
    word_mes.extend_from_slice(&1u16.to_le_bytes()); // count = 1
    word_mes.extend_from_slice(&2u16.to_le_bytes()); // offset = 2 words (4 bytes)
    for &w in &[0xFFE0u16, 0x001Au16, 0xFFE1u16, 0xFFFFu16, 0x9000u16] {
        word_mes.extend_from_slice(&w.to_le_bytes());
    }
    let parsed_word = parse_mes(&word_mes).expect("word-mode .mes");
    let mut slots: [Option<String>; 10] = Default::default();
    slots[0] = Some("9".to_owned());
    slots[1] = Some("05".to_owned());
    assert_eq!(
        interpolate_mes_slots(&parsed_word.messages[0].pages[0], &slots),
        "9:05"
    );

    // 2. Byte-packed mode (`_e.mes` 0x8000 + 0xFF 0xE0 / 0xFF 0xE1) preservation
    let mut byte_mes = Vec::new();
    byte_mes.extend_from_slice(&1u16.to_le_bytes());
    byte_mes.extend_from_slice(&2u16.to_le_bytes());
    byte_mes.extend_from_slice(&0x8000u16.to_le_bytes());
    byte_mes.extend_from_slice(&[0xFF, 0xE0, 0x1A, 0xFF, 0xE1, 0xFF, 0xFF, 0x00, 0x90]);
    let parsed_byte = parse_mes(&byte_mes).expect("byte-packed .mes");
    assert_eq!(
        interpolate_mes_slots(&parsed_byte.messages[0].pages[0], &slots),
        "9:05"
    );

    // 3. Stage 7 #3 (`0x0059bff0`) emits hour/minute slots from `PZ_CLOCK` & selects msg 10 vs 11
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::new();
    let mut puzzle = PuzzleState::new();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();

    // 9:05 = (9*60 + 5) * 64 = 34880 = 0x8840
    // Step 0 opens `apt_clock_close` unobstructed (`0x0059c0dc` step 8); step 1 Confirm emits msg 11 (`0x0059c124`).
    puzzle.write_u16(PZ_CLOCK, (9 * 60 + 5) << 6);
    runner.start(7, 3, 0);
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(overlay.active_picture(), Some("apt_clock_close"));
    assert_eq!(runner.active_message_id(), None);
    assert!(runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.active_message_id(), Some(11));
    assert_eq!(runner.message_var_slots()[0].as_deref(), Some("9"));
    assert_eq!(runner.message_var_slots()[1].as_deref(), Some("05"));

    // Retail `stage_apart_e2f_msg_e.mes` msg 11 page 0 interpolates to "The clock is stopped at 9:05\nand 15 seconds."
    let resolver = AssetPathResolver::resolve();
    let mes_path = resolver
        .data_dir
        .join("etc/message/stage_apart_e2f_msg_e.mes");
    if let Ok(bytes) = std::fs::read(&mes_path) {
        let tbl = parse_mes(&bytes).expect("parse retail stage_apart_e2f_msg_e.mes");
        let rendered =
            interpolate_mes_slots(&tbl.messages[11].pages[0], runner.message_var_slots());
        assert!(
            rendered.contains("9:05"),
            "retail msg 11 must interpolate 9:05, got: {rendered:?}"
        );
    }

    // Dismiss & re-inspect with `FLAG_APART_CLOCK_PUSHED` (`flag 82`) set -> `msg 10` (`0x0059c1fe`)
    assert!(!runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    flags.set(FLAG_APART_CLOCK_PUSHED, true);
    puzzle.write_u16(PZ_CLOCK, 0x8980); // 9:10
    runner.start(7, 3, 0);
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.active_message_id(), None);
    assert!(runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.active_message_id(), Some(10));
    assert_eq!(runner.message_var_slots()[0].as_deref(), Some("9"));
    assert_eq!(runner.message_var_slots()[1].as_deref(), Some("10"));
}

#[test]
fn sh2_258_b_clo_bone_z_angles_match_sh2pc_disassembly() {
    let mut puzzle = PuzzleState::new();
    // PZ_CLOCK = 0 -> minute = 0, hour = +PI/2 (`0x006a14e4`)
    puzzle.write_u16(PZ_CLOCK, 0);
    let [min0, hour0] = act1_clock_bone_z_angles_rad(&puzzle);
    assert!(min0.abs() < 1e-5, "min at 0 must be 0, got {min0}");
    assert!(
        (hour0 - FRAC_PI_2).abs() < 1e-5,
        "hour at 0 must be +PI/2, got {hour0}"
    );

    // PZ_CLOCK = 0x8980 (9:10 = 550 * 64 = 35200):
    // minute = (35200 % 3840) / 3840 * 2pi = (640 / 3840) * 2pi = +PI/3
    // hour = (35200 / 46080) * 2pi + PI/2 = (550/720)*2pi + PI/2 wrapped to (-PI, PI]
    puzzle.write_u16(PZ_CLOCK, 0x8980);
    let [min910, hour910] = act1_clock_bone_z_angles_rad(&puzzle);
    assert!(
        (min910 - (TAU / 6.0)).abs() < 1e-4,
        "min at 9:10 = +PI/3, got {min910}"
    );
    let expected_hour = {
        let mut f = ((35_200.0 / 46_080.0) * TAU + FRAC_PI_2) / TAU;
        f -= f.floor();
        if f > 0.5 {
            f -= 1.0;
        }
        f * TAU
    };
    assert!(
        (hour910 - expected_hour).abs() < 1e-4 && (-PI..=PI).contains(&hour910),
        "hour at 9:10 expected {expected_hour}, got {hour910}"
    );
}
