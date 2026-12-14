//! SH2-303 regression & 1:1 parity tests for Wood Side Apartments (`ap42`, `ap104`, `ap50`):
//!
//! 1. Room 208 (`ap42`) dead body cutscene wiring (`demo_no = 10` `kao.dds` vs `demo_no = 15`
//!    `dust.dds`, `sh2pc.exe` Stage 7 `#12` `0x0059b130` & `#11` `0x0059b010`) preventing the
//!    out-of-bounds softlock teleport to `ap50` `(-103190, -558, 9451)`.
//! 2. Wood Side 3F West (`ap104`) Laura key behind bars (`sh2pc.exe` Stage 8 `#1` `0x00599b10`):
//!    `EvSubQuestion(3)` Yes/No branching, message clear before `kagikeri.dds`, `flag(67)` +
//!    conditional `flag(68)` preventing infinite retrigger and moving `x_keycourt.mdl` (`0x0732`).
//! 3. Wood Side 2F (`ap50`) scream reaction animation (`EvProgAnyoneCry` `0x0059b1f0`,
//!    `PlayerEventAnimeSet(0x4e22)` at `0x0059b22a`, `_AnimeInfo` `0x008e15dc` ->
//!    `jms_stg_apart_e2f.anm` frames `20..=87` @ `30.0 fps`).

use std::path::PathBuf;

use sh2_assets::formats::anm::parse_anm;
use sh2_assets::formats::demo::{parse_demo_dds, DemoDdsEvaluator};
use sh2_assets::formats::mes::MesLayoutOp;
use sh2_assets::parse_mdl;
use sh2_core::animation::{AnimationStateKind, JamesStageClips, PlayerEventAnimState};
use sh2_core::campaign::{CampaignOrchestrator, CampaignPhase, CampaignTickInput};
use sh2_core::config::{OutdoorStreamingMode, RiddleDifficulty};
use sh2_core::cutaway::CutawayOverlayEngine;
use sh2_core::cutscene::{find_drama_demo_by_no, SUBTITLES_KAO};
use sh2_core::events::stages_act1::{act1_stage_descriptor, ACT1_ITEM_CANNED_JUICE};
use sh2_core::events::{EventFlags, PuzzleState, StageProgramRunner, PROG_KEY_A, PROG_KEY_B};
use sh2_core::inventory::InventoryManager;
use sh2_core::scenario::ScenarioKind;
use sh2_core::SimulationCore;

fn retail_game_root() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
        PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
    ];
    candidates
        .into_iter()
        .find(|p| p.join("data/demo/kao/kao.dds").exists())
}

#[test]
fn sh2_303_room208_dead_body_demo10_is_kao_and_trash_chute_demo15_is_dust() {
    // Stage 7 #12 (`0x0059b130`, `DramaDemoPlayInfo` `0x008e31d4`): Room 208 (`ap42`) dead body.
    let kao = find_drama_demo_by_no(10).expect("demo_no 10 (kao) in catalog");
    assert_eq!(kao.id, "kao");
    assert_eq!(kao.dds_path, "data/demo/kao/kao.dds");
    assert_eq!(kao.stage_map_path, "bg/ap/ap42.map");
    assert_eq!(kao.stage_name, "ap42");
    assert_eq!(kao.msg_start, 25);
    assert_eq!(kao.subtitle_windows, SUBTITLES_KAO);
    assert_eq!(kao.stream_no, 60069);
    assert_eq!(kao.stream_start, 13);

    // Stage 7 #11 (`0x0059b010`, `DramaDemoPlayInfo` `0x008e3154`): 2F Trash Chute (`ap50`).
    let dust = find_drama_demo_by_no(15).expect("demo_no 15 (dust) in catalog");
    assert_eq!(dust.id, "dust");
    assert_eq!(dust.dds_path, "data/demo/dust/dust.dds");
    assert_eq!(dust.stage_map_path, "bg/ap/ap50.map");
    assert_eq!(dust.stage_name, "ap50");
    assert_eq!(dust.msg_start, 0);
    assert!(dust.subtitle_windows.is_empty());
    assert_eq!(dust.stream_no, 60007);
    assert_eq!(dust.stream_start, 15);

    // Verify Stage 7 #12 requests demo 10 (`kao`) and Stage 7 #11 requests demo 15 (`dust`).
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::new();
    let mut puzzle = PuzzleState::new();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();

    runner.start(7, 12, 71);
    assert!(!runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.take_requested_demo(), Some(10));
    assert!(flags.get(71), "Stage 7 #12 must set completion flag 71");

    inv.item_get_now(ACT1_ITEM_CANNED_JUICE);
    runner.start(7, 11, 95);
    assert!(!runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.take_requested_demo(), Some(15));
    assert!(flags.get(95), "Stage 7 #11 must set trash chute flag 95");
}

#[test]
fn sh2_303_retail_kao_dds_stays_inside_ap42_not_ap50() {
    let Some(root) = retail_game_root() else {
        return;
    };
    let kao_bytes = std::fs::read(root.join("data/demo/kao/kao.dds")).expect("read kao.dds");
    let kao_dds = parse_demo_dds(&kao_bytes).expect("parse kao.dds");
    let mut kao_eval = DemoDdsEvaluator::new(kao_dds);
    let (kao_state, _) = kao_eval.sample_at(0.0, 0.0, 0.0);
    let cam0 = kao_state.camera_pos;
    // Room 208 (`ap42`) sits around X ~ -58,000 mm, Z ~ +19,000..+23,000 mm (whereas `dust.dds`
    // in `ap50` is at X ~ -102,242 mm, Z ~ +9,828 mm).
    assert!(
        (-65_000.0..=-52_000.0).contains(&cam0[0]) && (15_000.0..=26_000.0).contains(&cam0[2]),
        "kao.dds camera frame 0 {cam0:?} must lie inside Room 208 (ap42), not ap50"
    );

    let dust_bytes = std::fs::read(root.join("data/demo/dust/dust.dds")).expect("read dust.dds");
    let dust_dds = parse_demo_dds(&dust_bytes).expect("parse dust.dds");
    let mut dust_eval = DemoDdsEvaluator::new(dust_dds);
    let dust_cam0 = dust_eval.sample_at(0.0, 0.0, 0.0).0.camera_pos;
    assert!(
        (-106_000.0..=-98_000.0).contains(&dust_cam0[0])
            && (7_000.0..=13_000.0).contains(&dust_cam0[2]),
        "dust.dds camera frame 0 {dust_cam0:?} must lie inside 2F trash chute hallway (ap50)"
    );
}

#[test]
fn sh2_303_laura_key_no_branch_keeps_key_and_allows_reexamine() {
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::new();
    let mut puzzle = PuzzleState::new();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();

    // Step 0 (`sh2pc.exe` `0x00599b10`): locks player, displays `EvSubQuestion(3)`, sets flag 540.
    runner.start(8, 1, 0);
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
    assert!(runner.is_player_locked());
    assert_eq!(runner.active_message_id(), Some(3));
    assert!(flags.get(540));
    assert!(
        !flags.get(1655),
        "flag 1655 must only be set on Easy riddle difficulty (`0x00599b68..0x00599b77`)"
    );
    assert_eq!(runner.take_requested_demo(), None);

    // Choosing NO (`PROG_KEY_B`): clears message, clears flag 540, does NOT launch demo 9 or set flag 67.
    assert!(!runner.tick(
        PROG_KEY_B,
        PROG_KEY_B,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.active_message_id(), None);
    assert_eq!(runner.take_requested_demo(), None);
    assert!(!flags.get(540));
    assert!(
        !flags.get(67),
        "choosing No must NOT set flag 67 so James can re-examine the key"
    );
}

#[test]
fn sh2_303_laura_key_yes_branch_clears_msg_sets_flag67_swaps_prop_and_blocks_retrigger() {
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::new();
    // Simulate Handgun already picked up (`flag(66)`) to verify conditional `FUN_00599a60` -> `flag(68)`.
    flags.set(66, true);
    let mut puzzle = PuzzleState::new();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();

    // Easy difficulty must set `flag(1655)` (`0x00599b68..0x00599b77`).
    runner.start(8, 1, 0);
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Easy,
    ));
    assert!(flags.get(1655));
    assert_eq!(runner.active_message_id(), Some(3));

    // Confirm YES (`PROG_KEY_A`): clears message, sets flag 67 (+ flag 68 since flag 66 is set),
    // clears flag 540, and requests `demo 9` (`kagikeri.dds`).
    assert!(!runner.tick(
        PROG_KEY_A,
        PROG_KEY_A,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Easy,
    ));
    assert_eq!(
        runner.active_message_id(),
        None,
        "message must be cleared before kagikeri.dds launches (`0x4a2350 -> 0x47eee0`)"
    );
    assert_eq!(runner.take_requested_demo(), Some(9));
    assert!(!flags.get(540));
    assert!(flags.get(67), "flag 67 (`0x43`) must be set on Yes");
    assert!(
        flags.get(68),
        "flag 68 (`0x44`) must be set when flag 66 is already set (`0x00599ce8..0x00599cf1`)"
    );

    // Verify Stage 8 (`stg_apart_e3fw`) `event_list[0]` (`!flag(67)`) is now disabled and `[1]`
    // (`flag(67) && !flag(92)`) is active so the cutscene can never retrigger.
    let e3fw = act1_stage_descriptor(8).expect("Stage 8 descriptor");
    let ev0 = &e3fw.event_list[0];
    let ev1 = &e3fw.event_list[1];
    assert_eq!(ev0.flag_0(), 67);
    assert!(!ev0.flag_0_expected_set());
    assert!(
        flags.get(ev0.flag_0() as usize) != ev0.flag_0_expected_set(),
        "Event_List[0] must be disabled once flag(67) is set"
    );
    assert_eq!(ev1.flag_0(), 67);
    assert!(ev1.flag_0_expected_set());
    assert_eq!(ev1.flag_1(), 92);
    assert!(!ev1.flag_1_expected_set());

    // Verify Stage 8 `model_list` hides pre-kick key (`flag_0 = 67`) and shows
    // kicked key (`flag_1 = 67, flag_0 = 92`).
    let pre_kick = &e3fw.model_list[1];
    let post_kick = &e3fw.model_list[2];
    assert_eq!(pre_kick.kind, 0x0732);
    assert_eq!(pre_kick.flag_0, 67);
    assert_eq!(post_kick.kind, 0x0732);
    assert_eq!(post_kick.flag_1, 67);
    assert_eq!(post_kick.flag_0, 92);
}

#[test]
fn sh2_303_retail_stage_apart_e3fw_msg3_has_three_pages_and_yes_no_prompt() {
    let Some(root) = retail_game_root() else {
        return;
    };
    let bytes = std::fs::read(root.join("data/etc/message/stage_apart_e3fw_msg_e.mes"))
        .expect("read stage_apart_e3fw_msg_e.mes");
    let table = sh2_assets::formats::mes::parse_mes(&bytes).expect("parse mes");
    let msg3 = table.get(3).expect("msg[3] present");
    assert_eq!(msg3.pages.len(), 3, "Laura key prompt msg[3] has 3 pages");
    assert!(msg3.pages[0].contains("key on the ground"));
    assert!(msg3.pages[2].contains("Will you pick it up?"));
    assert!(
        msg3.page_meta[2]
            .layout_ops
            .contains(&MesLayoutOp::YesNoPrompt { default_no: false }),
        "msg[3] final page must contain 0xFFF6 YesNoPrompt"
    );
}

#[test]
fn sh2_303_ap50_scream_reaction_anim_0x4e22_plays_and_advances_in_campaign() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        7,
        Some("ap50".to_owned()),
        [-99_671.0, -5.0, 11_764.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    // Complete initial room load into ActiveGameplay.
    for _ in 0..32 {
        let fx = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        if fx.load_room.is_some() {
            orch.notify_room_assets_loaded();
        }
        if orch.phase == CampaignPhase::ActiveGameplay {
            break;
        }
    }
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);

    sim.scenario.prog_runner.start(7, 13, 69);

    let input = CampaignTickInput::default();
    let eff = orch.step(&mut sim, &input, 1.0 / 30.0);
    assert!(
        eff.sound_effects.contains(&0x9c49),
        "EvProgAnyoneCry must emit SE 0x9c49"
    );
    assert_eq!(
        sim.event_anim,
        PlayerEventAnimState::Playing {
            anim_id: JamesStageClips::APART_E2F_SCREAM_REACT_ANIM_ID,
            paused: false,
        }
    );
    assert_eq!(
        sim.active_event_anim_overlay_path(),
        Some(JamesStageClips::APART_E2F_ANM_REL_PATH)
    );
    assert_eq!(sim.animation.state(), AnimationStateKind::EventAction);
    let rel_after_tick1 = sim.animation.relative_frame_offset();
    assert!(
        rel_after_tick1 >= 0.5,
        "0x4e22 scream reaction must start and advance on tick 1 (got rel={rel_after_tick1})"
    );

    // Step additional frames while `prog_runner` is running: animation must keep advancing!
    for _ in 0..30 {
        let _ = orch.step(&mut sim, &input, 1.0 / 30.0);
    }
    assert!(
        sim.animation.relative_frame_offset() > rel_after_tick1 + 25.0,
        "0x4e22 must advance across frames while EvProgAnyoneCry holds player locked"
    );

    // Advance past 68 frames (2.267 s @ 30 fps) and verify clip finishes cleanly.
    for _ in 0..45 {
        let _ = orch.step(&mut sim, &input, 1.0 / 30.0);
    }
    assert!(sim.is_event_anim_finished());
}

#[test]
fn sh2_303_retail_jms_stg_apart_e2f_anm_contains_0x4e22_frame_range() {
    let Some(root) = retail_game_root() else {
        return;
    };
    let mdl_bytes = std::fs::read(root.join("data/chr/jms/hhh_jms.mdl")).expect("read hhh_jms.mdl");
    let mdl = parse_mdl(&mdl_bytes).expect("parse hhh_jms.mdl");
    let anm_bytes = std::fs::read(root.join(JamesStageClips::APART_E2F_ANM_REL_PATH))
        .expect("read jms_stg_apart_e2f.anm");
    let anm = parse_anm(&anm_bytes, mdl.bone_count, &mdl.parents).expect("parse jms_stg_apart_e2f");
    assert!(
        anm.frames.len() >= 88,
        "jms_stg_apart_e2f.anm must have >= 88 frames for 0x4e22 (20..=87), got {}",
        anm.frames.len()
    );
}
