//! Deterministic unit & retail-asset parity tests for **SH2-317**:
//! 1. Red Square save point pure-red fade-out (`1.2s`, `0xFFFF0000`, `EventExecSave` `0x001aab10`
//!    / `0x0048c1d0` `FUN_004eeab0(0xb, 0.0)`), pure-red fade-in (`1.5s`, `mcSaveMenu` `0x00242c70`
//!    / `0x00453d60` `FUN_004eeab0(0xc, 1.5f)`), black exit fade-out (`1.5s`, `0x00453d60` case
//!    `0xf`), and black return fade-in (`1.2s`, `EventExecSave` step `6`).
//! 2. Stage 2 `ev_prog[4]` (`0x005a1830`, `ACT1_TOILET_EVENT_LIST[5]`): Neely's Bar (`er09`) map
//!    cutaway (`data/pic/out/p_outmape.tex` at `0x007dcca8`), POI flags (`1489, 1492, 1493, 1512`),
//!    first-visit `flag(47)` branches, Town East map (`map_id = 2`, `SE 0x2b17`), `msg 8`,
//!    `flag(1498)` / `flag(1510)`, and Memo #7 (`set_flag = 644`).
//! 3. Stage 7 `ev_prog[1]` (`0x00599d90`, `ACT1_APART_E2F_EVENT_LIST[15]`): Room 208 (`ap42`) wall
//!    writing (`msg 7` -> Confirm -> `data/pic/apt/clock_name.tex` at `0x007cf3b8` -> dimmed
//!    `msg 8` -> `flag 74` Memo #13; Cancel at `msg 7` exits without cutaway or `flag 74`).

use sh2_core::campaign::{
    CampaignOrchestrator, CampaignPhase, CampaignTickInput, FadeColor, OverlayMenuKind,
    ScreenFadeState, SAVE_EXIT_FADE_OUT_BLACK_DURATION_SECS, SAVE_FADE_IN_RED_DURATION_SECS,
    SAVE_FADE_OUT_RED_DURATION_SECS, SAVE_FADE_RED_RGB, SAVE_RETURN_FADE_IN_BLACK_DURATION_SECS,
};
use sh2_core::config::{ActionDifficulty, OutdoorStreamingMode, RiddleDifficulty};
use sh2_core::cutaway::CutawayOverlayEngine;
use sh2_core::events::{EventFlags, PuzzleState, StageProgramRunner, PROG_KEY_A, PROG_KEY_B};
use sh2_core::inventory::InventoryManager;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

#[test]
fn sh2_317_screen_fade_state_red_save_color_and_exact_durations() {
    // Pure red ARGB 0xFFFF0000 (`sh2pc.exe` `0x004796dc` / `0x004796f0`)
    assert_eq!(FadeColor::Red.rgb_u8(), SAVE_FADE_RED_RGB);
    assert_eq!(FadeColor::Red.rgb_u8(), [0xFF, 0x00, 0x00]);
    assert_eq!(FadeColor::Black.rgb_u8(), [0x00, 0x00, 0x00]);

    let mut fade = ScreenFadeState::new_clear();
    // 1. Red fade-out over 1.2s (`FUN_004eeab0(0xb, 0.0)`)
    fade.start_fade_out_colored(FadeColor::Red, SAVE_FADE_OUT_RED_DURATION_SECS);
    assert_eq!(fade.color(), FadeColor::Red);
    fade.tick(0.6);
    assert!((fade.black_alpha() - 0.5).abs() < 1e-4);
    assert!(!fade.is_fully_black());
    fade.tick(0.6);
    assert!(fade.is_fully_black());
    assert!((fade.black_alpha() - 1.0).abs() < 1e-4);

    // 2. Red fade-in over 1.5s (`FUN_004eeab0(0xc, 0x3fc00000)`)
    fade.start_fade_in_colored(FadeColor::Red, SAVE_FADE_IN_RED_DURATION_SECS, false);
    assert_eq!(fade.color(), FadeColor::Red);
    assert!((fade.black_alpha() - 1.0).abs() < 1e-4);
    fade.tick(0.75);
    assert!((fade.black_alpha() - 0.5).abs() < 1e-4);
    fade.tick(0.75);
    assert!(fade.is_fully_clear());

    // 3. Black exit fade-out over 1.5s (`FUN_004eeab0(1, 0x3fc00000)`)
    fade.start_fade_out_colored(FadeColor::Black, SAVE_EXIT_FADE_OUT_BLACK_DURATION_SECS);
    assert_eq!(fade.color(), FadeColor::Black);
    fade.tick(0.75);
    assert!((fade.black_alpha() - 0.5).abs() < 1e-4);
    fade.tick(0.75);
    assert!(fade.is_fully_black());

    // 4. Black return fade-in over 1.2s (`FUN_004eeab0(4, 0.0)`)
    fade.start_fade_in_colored(
        FadeColor::Black,
        SAVE_RETURN_FADE_IN_BLACK_DURATION_SECS,
        false,
    );
    assert_eq!(fade.color(), FadeColor::Black);
    fade.tick(0.6);
    assert!((fade.black_alpha() - 0.5).abs() < 1e-4);
    fade.tick(0.6);
    assert!(fade.is_fully_clear());
}

#[test]
fn sh2_317_neelys_bar_ev_prog_4_first_visit_without_flag_47_full_coroutine() {
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::default();
    let mut puzzle = PuzzleState::default();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();

    // Start Stage 2 ev_prog[4] (`0x005a1830`, completion_flag = 644 Memo #7)
    runner.start(2, 4, 644);

    // Step 0 -> 1: locks player, stand anim 0x65, emits msg 6
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal
    ));
    assert!(runner.is_player_locked());
    assert_eq!(runner.take_player_pickup_anim(), Some(0x0065));
    assert_eq!(runner.active_message_id(), Some(6));
    assert_eq!(overlay.active_picture(), None);

    // Dismiss msg 6 -> opens undimmed cutaway `out_p_outmape`
    assert!(runner.tick(
        PROG_KEY_A,
        PROG_KEY_A,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal
    ));
    assert_eq!(runner.active_message_id(), None);
    assert_eq!(overlay.active_picture(), Some("out_p_outmape"));

    // Confirm on cutaway (!flag(251) && !flag(1498) && !flag(47)):
    // sets POI flags 1489, 1492, 1493, 1512, keeps cutaway dimmed with msg 7
    assert!(runner.tick(
        PROG_KEY_A,
        PROG_KEY_A,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal
    ));
    for poi in [1489, 1492, 1493, 1512] {
        assert!(
            flags.get(poi),
            "POI flag {poi} must be set on Neely's Bar map inspect"
        );
    }
    assert_eq!(overlay.active_picture(), Some("out_p_outmape"));
    assert_eq!(runner.active_message_id(), Some(7));
    assert_eq!(runner.take_open_map_id(), None);

    // Dismiss msg 7 -> clears cutaway, requests Town East map (`map_id = 2`) + SE 0x2b17
    assert!(runner.tick(
        PROG_KEY_A,
        PROG_KEY_A,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal
    ));
    assert_eq!(overlay.active_picture(), None);
    assert_eq!(runner.active_message_id(), None);
    assert_eq!(runner.take_open_map_id(), Some(2));
    assert!(runner.sound_effects().contains(&0x2b17));

    // Resume after Town Map closes -> emits msg 8
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal
    ));
    assert_eq!(runner.active_message_id(), Some(8));

    // Dismiss msg 8 -> sets flag(1510), flag(1498), commits set_flag 644 (Memo #7), unlocks & finishes
    assert!(!runner.tick(
        PROG_KEY_A,
        PROG_KEY_A,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal
    ));
    assert!(flags.get(1510), "flag(1510) must be set when !flag(47)");
    assert!(flags.get(1498), "flag(1498) must be set on completion");
    assert!(
        flags.get(644),
        "Memo #7 completion flag 644 must be committed"
    );
    assert!(!runner.is_player_locked());
}

#[test]
fn sh2_317_neelys_bar_ev_prog_4_flag_47_and_revisit_branches() {
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::default();
    let mut puzzle = PuzzleState::default();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();

    // Branch A: first visit with flag(47) already set -> skips msg 7, opens map_id = 2 directly,
    // emits msg 8, sets flag(1498) WITHOUT flag(1510).
    flags.set(47, true);
    runner.start(2, 4, 644);
    runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    runner.tick(
        PROG_KEY_A,
        PROG_KEY_A,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    assert_eq!(overlay.active_picture(), Some("out_p_outmape"));
    runner.tick(
        PROG_KEY_A,
        PROG_KEY_A,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    assert_eq!(
        runner.active_message_id(),
        None,
        "must skip msg 7 when flag(47) is set"
    );
    assert_eq!(runner.take_open_map_id(), Some(2));
    assert!(runner.sound_effects().contains(&0x2b17));
    runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    assert_eq!(runner.active_message_id(), Some(8));
    assert!(!runner.tick(
        PROG_KEY_A,
        PROG_KEY_A,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal
    ));
    assert!(
        !flags.get(1510),
        "flag(1510) must NOT be set when flag(47) is already set"
    );
    assert!(flags.get(1498));
    assert!(flags.get(644));

    // Branch B: revisit (flag(1498) already set) -> msg 6 -> cutaway -> exits directly without map or msg 7/8
    runner.start(2, 4, 644);
    runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    assert_eq!(runner.active_message_id(), Some(6));
    runner.tick(
        PROG_KEY_A,
        PROG_KEY_A,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    assert_eq!(overlay.active_picture(), Some("out_p_outmape"));
    assert!(!runner.tick(
        PROG_KEY_B,
        PROG_KEY_B,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal
    ));
    assert_eq!(runner.take_open_map_id(), None);
    assert_eq!(overlay.active_picture(), None);
}

#[test]
fn sh2_317_neelys_bar_campaign_orchestrator_opens_town_map_and_resumes_msg_8() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 2;
    sim.scenario.current_room = "er09".to_string();
    let mut orch = CampaignOrchestrator::from_saved_stage(
        2,
        Some("er09".to_string()),
        [20225.0, 0.0, -19331.0],
        1.43,
        OutdoorStreamingMode::default(),
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    orch.fade = ScreenFadeState::new_clear();
    orch.player_locked = false;

    sim.scenario.prog_runner.start(2, 4, 644);
    let idle = CampaignTickInput::default();
    let press_a = CampaignTickInput {
        action_pressed: true,
        ..CampaignTickInput::default()
    };

    // Frame 1: msg 6
    let eff = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert_eq!(eff.stage_message, Some(6));
    // Dismiss msg 6 -> triggers cutaway fade-out -> reveal -> fade-in for `out_p_outmape`
    let _ = orch.step(&mut sim, &press_a, 1.0 / 60.0);
    for _ in 0..160 {
        let _ = orch.step(&mut sim, &idle, 1.0 / 60.0);
        if sim.scenario.cutaway_overlay.active_picture() == Some("out_p_outmape")
            && orch.fade.is_fully_clear()
        {
            break;
        }
    }
    assert_eq!(
        sim.scenario.cutaway_overlay.active_picture(),
        Some("out_p_outmape")
    );
    // Confirm on cutaway -> dimmed msg 7
    let eff_msg7 = orch.step(&mut sim, &press_a, 1.0 / 60.0);
    assert_eq!(eff_msg7.stage_message, Some(7));
    // Dismiss msg 7 -> opens OverlayMenu(Map) with active_program_map_id = Some(2) & SE 0x2b17
    let eff_map = orch.step(&mut sim, &press_a, 1.0 / 60.0);
    assert!(eff_map.sound_effects.contains(&0x2b17));
    assert_eq!(orch.phase, CampaignPhase::OverlayMenu(OverlayMenuKind::Map));
    assert_eq!(orch.active_program_map_id, Some(2));
    // Close map -> returns to ActiveGameplay -> next tick emits msg 8
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            cancel_pressed: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    assert_eq!(orch.active_program_map_id, None);
    let eff_msg8 = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert_eq!(eff_msg8.stage_message, Some(8));
    // Dismiss msg 8 -> finishes & commits Memo #7 (644)
    let _ = orch.step(&mut sim, &press_a, 1.0 / 60.0);
    assert!(!sim.scenario.prog_runner.is_running());
    assert!(sim.scenario.flags.get(644));
    assert!(sim.scenario.flags.get(1498));
    assert!(sim.scenario.flags.get(1510));
}

#[test]
fn sh2_317_room_208_wall_writing_ev_prog_1_confirm_and_cancel_paths() {
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::default();
    let mut puzzle = PuzzleState::default();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();

    // Path A: Cancel at msg 7 ("What's this?") exits without cutaway and suppresses flag 74 (Memo #13)
    runner.start(7, 1, 74);
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal
    ));
    assert_eq!(runner.active_message_id(), Some(7));
    assert_eq!(runner.take_player_pickup_anim(), Some(0x0065));
    assert!(!runner.tick(
        PROG_KEY_B,
        PROG_KEY_B,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal
    ));
    assert_eq!(overlay.active_picture(), None);
    assert!(
        !flags.get(74),
        "Cancelling msg 7 must NOT set Memo #13 flag 74 (`0x00599dff`)"
    );
    assert!(!runner.is_player_locked());

    // Path B: Confirm at msg 7 -> undimmed `apt_clock_name` -> Confirm/Cancel -> dimmed msg 8
    // ("Henry / Mildred / Scott") -> Confirm/Cancel -> hides cutaway, commits flag 74 (Memo #13)
    runner.start(7, 1, 74);
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal
    ));
    assert_eq!(runner.active_message_id(), Some(7));
    assert!(runner.tick(
        PROG_KEY_A,
        PROG_KEY_A,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal
    ));
    assert_eq!(runner.active_message_id(), None);
    assert_eq!(overlay.active_picture(), Some("apt_clock_name"));
    assert!(runner.tick(
        PROG_KEY_A,
        PROG_KEY_A,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal
    ));
    assert_eq!(overlay.active_picture(), Some("apt_clock_name"));
    assert_eq!(runner.active_message_id(), Some(8));
    assert!(!runner.tick(
        PROG_KEY_A,
        PROG_KEY_A,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal
    ));
    assert_eq!(overlay.active_picture(), None);
    assert_eq!(runner.active_message_id(), None);
    assert!(
        flags.get(74),
        "Completing Room 208 wall-writing cutaway must commit Memo #13 flag 74"
    );
    assert!(!runner.is_player_locked());
}

#[test]
fn sh2_317_retail_cutaway_textures_decode_cleanly() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    if !resolver.has_ps2_pic_pack() {
        return;
    }
    let loader = sh2_assets::TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());

    let bar_map = loader
        .load_cutaway_texture("out_p_outmape", false)
        .expect("retail data/pic/out/p_outmape.tex must decode");
    assert!(bar_map.texture.width >= 256 && bar_map.texture.height >= 256);
    assert!(bar_map.texture.rgba.iter().any(|&b| b != 0));

    let wall_writing = loader
        .load_cutaway_texture("apt_clock_name", false)
        .expect("retail data/pic/apt/clock_name.tex must decode");
    assert!(wall_writing.texture.width >= 256 && wall_writing.texture.height >= 256);
    assert!(wall_writing.texture.rgba.iter().any(|&b| b != 0));
}

#[test]
fn sh2_317_new_game_campaign_save_fade_roundtrip_smoke() {
    let _ = ActionDifficulty::Normal;
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        4,
        Some("ca12".to_string()),
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    orch.phase = CampaignPhase::SavePointFadeOut {
        save_point_name_id: 2,
    };
    orch.active_save_point_name_id = Some(2);
    orch.fade
        .start_fade_out_colored(FadeColor::Red, SAVE_FADE_OUT_RED_DURATION_SECS);
    let idle = CampaignTickInput::default();

    // Advance 1.2s -> transitions to OverlayMenu(Save) with 1.5s red fade-in
    for _ in 0..75 {
        let _ = orch.step(&mut sim, &idle, 1.0 / 60.0);
    }
    assert_eq!(
        orch.phase,
        CampaignPhase::OverlayMenu(OverlayMenuKind::Save)
    );
    assert_eq!(orch.fade.color(), FadeColor::Red);
    assert!(!orch.fade.is_fully_clear());

    // Advance 1.5s -> red fade-in completes
    for _ in 0..95 {
        let _ = orch.step(&mut sim, &idle, 1.0 / 60.0);
    }
    assert!(orch.fade.is_fully_clear());

    // Begin exit -> 1.5s black fade-out -> ActiveGameplay with 1.2s black fade-in
    orch.begin_save_menu_exit();
    assert_eq!(orch.phase, CampaignPhase::SaveMenuFadeOut);
    assert_eq!(orch.fade.color(), FadeColor::Black);
    for _ in 0..95 {
        let _ = orch.step(&mut sim, &idle, 1.0 / 60.0);
    }
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    assert_eq!(orch.active_save_point_name_id, None);
    assert!(!orch.player_locked);
    assert_eq!(orch.fade.color(), FadeColor::Black);
    let eff_post = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert!(eff_post.allow_gameplay_sim);
}
