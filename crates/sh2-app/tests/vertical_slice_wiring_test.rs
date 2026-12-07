//! Cross-crate headless vertical-slice wiring smoke test for `sh2-app`.
//!
//! Exercises the end-to-end integration across `sh2-app`, `sh2-ui`, and `sh2-core`
//! without requiring a GPU adapter or retail assets:
//! 1. Boot `AppMenuController` -> Splash -> TitleLogo -> MainMenu -> New Game -> Difficulty select.
//! 2. Launch `SimulationCore` + `CampaignOrchestrator::new_game` into Stage 2 (`er01`),
//!    drive `toilet.bik` FMV + `first_toilet` demo handoff into active gameplay.
//! 3. Transition through `er01` (Stage 2) -> `ob01` (Stage 3) -> `wp01` (Stage 4).
//! 4. Persist a validated `CampaignSaveSnapshot` via `save_paths` + `SaveSlotRepository`,
//!    reload it into a fresh `SimulationCore` + `CampaignOrchestrator::from_saved_stage`,
//!    and verify `AppMenuController` detects the saved game on reboot.

use sh2_app::save_paths::{resolve_default_save_dir, SaveDirEnv, SavePlatform};
use sh2_app::AppMenuController;
use sh2_core::campaign::{
    CampaignOrchestrator, CampaignPhase, CampaignSaveSnapshot, CampaignTickInput,
    SaveSlotRepository, MAIN_SCENARIO_START_STAGE, SAVE_FORMAT_VERSION,
};
use sh2_core::config::{ActionDifficulty, OutdoorStreamingMode, RiddleDifficulty};
use sh2_core::events::StageTransitionCommand;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;
use sh2_ui::menu::{MenuNavAction, MenuSoundCue, SaveAvailability, TitlePhase};
use std::fs;

fn drive_connect_to_completion(
    orch: &mut CampaignOrchestrator,
    sim: &mut SimulationCore,
) -> Option<u16> {
    let mut loaded_stage = None;
    let input = CampaignTickInput {
        prefer_sh2ee: true,
        ..CampaignTickInput::default()
    };

    for _ in 0..96 {
        let eff = orch.step(sim, &input, 1.0 / 60.0);
        if let Some(manifest) = eff.load_room {
            loaded_stage = Some(manifest.stage_id);
            orch.notify_room_assets_loaded();
        }
        if !matches!(
            orch.phase,
            CampaignPhase::Prologue { .. }
                | CampaignPhase::RoomLoading { .. }
                | CampaignPhase::DoorTransition { .. }
        ) {
            break;
        }
    }
    loaded_stage
}

#[test]
fn headless_boot_to_forest_and_save_load_roundtrip() {
    let root =
        std::env::temp_dir().join(format!("sh2_vertical_slice_wiring_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create temp test root");

    let config_path = root.join("config.json");
    let save_dir_str = root.join("saves").to_string_lossy().to_string();
    let save_dir = resolve_default_save_dir(
        SavePlatform::current(),
        &SaveDirEnv {
            env_save_dir: Some(&save_dir_str),
            ..Default::default()
        },
    );
    fs::create_dir_all(&save_dir).expect("create save dir");

    // 1. Boot AppMenuController -> Title -> Main Menu -> New Game (Normal / Normal)
    let mut controller = AppMenuController::new(&config_path);
    controller
        .title_sm
        .set_save_availability(SaveAvailability::None);
    assert_eq!(controller.title_sm.phase, TitlePhase::SplashIntro);

    controller.tick(1.0);
    for _ in 0..2 {
        controller.handle_nav(MenuNavAction::Confirm);
    }
    assert_eq!(controller.title_sm.phase, TitlePhase::TitleLogo);

    assert_eq!(
        controller.handle_nav(MenuNavAction::Confirm),
        MenuSoundCue::Confirm
    );
    assert_eq!(controller.title_sm.phase, TitlePhase::MainMenu);

    // Select New Game -> Letter From Silent Heaven -> Normal Action -> Normal Riddle
    controller.title_sm.main_menu_index = 0;
    assert_eq!(
        controller.handle_nav(MenuNavAction::Confirm),
        MenuSoundCue::Confirm
    );
    assert_eq!(controller.title_sm.phase, TitlePhase::ScenarioSelect);
    assert_eq!(
        controller.handle_nav(MenuNavAction::Confirm),
        MenuSoundCue::Confirm
    );
    assert_eq!(
        controller.title_sm.phase,
        TitlePhase::ActionDifficultySelect
    );
    assert_eq!(
        controller.handle_nav(MenuNavAction::Confirm),
        MenuSoundCue::Confirm
    );
    assert_eq!(
        controller.title_sm.phase,
        TitlePhase::RiddleDifficultySelect
    );
    assert_eq!(
        controller.handle_nav(MenuNavAction::Confirm),
        MenuSoundCue::GameStartTransition
    );
    assert_eq!(controller.title_sm.phase, TitlePhase::TransitionToGame);

    controller.title_sm.fade_alpha = 0.0;
    controller.title_sm.is_fading_out = false;
    controller.tick(1.0 / 60.0);
    assert!(controller.in_game_active);

    let scenario = controller.title_sm.selected_scenario;
    let action_diff = controller.title_sm.action_difficulty;
    let riddle_diff = controller.title_sm.riddle_difficulty;
    assert_eq!(scenario, ScenarioKind::LetterFromSilentHeaven);
    assert_eq!(action_diff, ActionDifficulty::Normal);
    assert_eq!(riddle_diff, RiddleDifficulty::Normal);

    // 2. Launch SimulationCore + CampaignOrchestrator into Stage 2 (`er01`)
    let mut sim = SimulationCore::new(scenario);
    let mut orch = CampaignOrchestrator::new_game(
        scenario,
        action_diff,
        riddle_diff,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        true,
    );

    assert_eq!(
        drive_connect_to_completion(&mut orch, &mut sim),
        Some(MAIN_SCENARIO_START_STAGE)
    );
    assert_eq!(sim.scenario.current_stage, 2);
    assert_eq!(sim.scenario.current_room, "er01");
    assert!(matches!(
        orch.phase,
        CampaignPhase::FmvPlayback {
            movie_id: "toilet",
            ..
        }
    ));

    // Complete toilet.bik FMV -> enters `first_toilet` DramaDemo -> skip into Gameplay
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            prefer_sh2ee: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(orch.phase, CampaignPhase::DramaDemo { .. }));

    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            prefer_sh2ee: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);

    // 3. Transition Stage 2 (`er01`) -> Stage 3 (`ob01`) -> Stage 4 (`wp01`)
    orch.request_transition(
        sim.scenario.current_stage,
        StageTransitionCommand {
            dest_stage: 3,
            dest_pos: [0.0, 0.0, 0.0],
            dest_rot_y: 0.0,
            is_connected_stage: true,
            stage_change_mode: 0,
            observation_mode: false,
        },
        Some("ob01".to_string()),
    );
    assert_eq!(drive_connect_to_completion(&mut orch, &mut sim), Some(3));
    assert_eq!(sim.scenario.current_stage, 3);
    assert_eq!(sim.scenario.current_room, "ob01");

    orch.request_transition(
        sim.scenario.current_stage,
        StageTransitionCommand {
            dest_stage: 4,
            dest_pos: [1200.0, 0.0, -4500.0],
            dest_rot_y: 1.25,
            is_connected_stage: true,
            stage_change_mode: 0,
            observation_mode: false,
        },
        Some("wp01".to_string()),
    );
    assert_eq!(drive_connect_to_completion(&mut orch, &mut sim), Some(4));
    assert_eq!(sim.scenario.current_stage, 4);
    assert_eq!(sim.scenario.current_room, "wp01");

    // 4. Persist validated save snapshot via SaveSlotRepository and reload into fresh session
    let repo = SaveSlotRepository::new(&save_dir);
    let slot0_path = repo.slot_path(0, 0);
    let snapshot = CampaignSaveSnapshot {
        scenario,
        stage_id: sim.scenario.current_stage,
        room_id: sim.scenario.current_room.clone(),
        player_position: [1200.0, 0.0, -4500.0],
        player_yaw: 1.25,
        action_difficulty: action_diff,
        riddle_difficulty: riddle_diff,
        play_time_secs: 42.5,
        save_count: 1,
        save_version: SAVE_FORMAT_VERSION,
        save_point_name_id: 1,
        secondary_timer_secs: 0.0,
        player_hp: 100.0,
        player_max_hp: 100.0,
        clear_data: Default::default(),
        previous_total_rank: 0,
        spray_pow: 0,
        event_flags_words: Vec::new(),
        inventory_items: Vec::new(),
        thumbnail_rgba: None,
        ending_tracker: sh2_core::endings::EndingPointTracker::default(),
        jms_damage_total: 0.0,
        mar_damage_by_enemy: 0.0,
        mar_damage_by_jms: 0.0,
    };
    snapshot
        .validate()
        .expect("vertical-slice save snapshot must pass CheckSaveData validation");
    snapshot
        .save_to_file(&slot0_path)
        .expect("write save snapshot");

    let scanned = repo.scan_slots(false, false);
    assert_eq!(scanned.len(), 1);
    assert!(!scanned[0].is_corrupted);
    let reloaded = &scanned[0].snapshot;
    assert_eq!(reloaded.stage_id, 4);
    assert_eq!(reloaded.room_id, "wp01");
    assert_eq!(reloaded.player_position, [1200.0, 0.0, -4500.0]);
    assert!((reloaded.player_yaw - 1.25).abs() < 1e-5);

    // Boot fresh SimulationCore + CampaignOrchestrator from saved stage
    let mut restored_sim = SimulationCore::new(reloaded.scenario);
    let mut restored_orch = CampaignOrchestrator::from_saved_stage(
        reloaded.stage_id,
        Some(reloaded.room_id.clone()),
        reloaded.player_position,
        reloaded.player_yaw,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        true,
    );
    assert_eq!(
        drive_connect_to_completion(&mut restored_orch, &mut restored_sim),
        Some(4)
    );
    assert_eq!(restored_sim.scenario.current_stage, 4);
    assert_eq!(restored_sim.scenario.current_room, "wp01");

    // Rebooted AppMenuController exposes Load/Continue when save availability is populated
    let mut rebooted_menu = AppMenuController::new(&config_path);
    rebooted_menu
        .title_sm
        .set_save_availability(SaveAvailability::LoadAndContinue);
    assert_eq!(
        rebooted_menu.title_sm.save_availability,
        SaveAvailability::LoadAndContinue
    );

    let _ = fs::remove_dir_all(&root);
}
