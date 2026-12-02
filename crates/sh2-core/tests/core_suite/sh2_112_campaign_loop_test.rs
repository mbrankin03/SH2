//! Integration & state-machine parity tests for the Unified Campaign Game Loop (`SH2-112`,
//! `gamemain.c` / `PlayableMain` `0x0020b3c0` / `connectMain` `0x0020bf80`).

use sh2_core::campaign::{
    resolve_stage_manifest, room_area_dir, CampaignOrchestrator, CampaignPhase, CampaignTickInput,
    FmvTrigger, OverlayMenuKind, ScreenFadeState, MAIN_SCENARIO_START_STAGE,
    PS2_DEFAULT_FADE_SPEED, SE_GAME_OVER, SH2EE_DELAYED_FADE_IN_START, WISH_SCENARIO_START_STAGE,
};
use sh2_core::config::{ActionDifficulty, OutdoorStreamingMode, RiddleDifficulty};
use sh2_core::cutscene::{CS_INTRO_BATHROOM_DEMO_NO, CS_OB_VIEW_NEIGHBORHOOD_DEMO_NO};
use sh2_core::events::StageTransitionCommand;
use sh2_core::scenario::{PlayableCharacter, ScenarioKind};
use sh2_core::simulation::SimulationCore;

/// Helper that drives `RoomLoading` / `DoorTransition` through all `connectMain` steps (`0..=7`),
/// simulating the thin `sh2-app` shell acknowledging `load_room`.
fn drive_connect_to_completion(
    orch: &mut CampaignOrchestrator,
    sim: &mut SimulationCore,
    dt_sec: f32,
) -> (bool, bool, Option<u16>) {
    let mut saw_loading_screen = false;
    let mut saw_load_room = false;
    let mut loaded_stage = None;
    let input = CampaignTickInput {
        prefer_sh2ee: true,
        ..CampaignTickInput::default()
    };

    for _ in 0..48 {
        let eff = orch.step(sim, &input, dt_sec);
        if eff.show_loading_screen.is_some() {
            saw_loading_screen = true;
        }
        if let Some(manifest) = eff.load_room {
            saw_load_room = true;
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
    (saw_loading_screen, saw_load_room, loaded_stage)
}

#[test]
fn main_scenario_prologue_loads_stage2_triggers_first_toilet_and_hands_off_without_smear() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::new_game(
        ScenarioKind::LetterFromSilentHeaven,
        ActionDifficulty::Normal,
        RiddleDifficulty::Normal,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        true,
    );

    assert!(matches!(orch.phase, CampaignPhase::Prologue { .. }));
    let (saw_loading, saw_load_room, loaded_stage) =
        drive_connect_to_completion(&mut orch, &mut sim, 1.0 / 60.0);

    assert!(
        !saw_loading,
        "New Game must go straight from black screen to toilet.bik without NowLoading (SH2-150)"
    );
    assert!(saw_load_room, "connectMain must emit RoomLoadManifest");
    assert_eq!(loaded_stage, Some(MAIN_SCENARIO_START_STAGE));
    assert_eq!(sim.scenario.current_stage, MAIN_SCENARIO_START_STAGE);
    assert_eq!(sim.scenario.current_room, "er01");

    // Stage 2 (`stg_toilet.c` / `sh2pc.exe` `0x005a14a0`) automatically triggers `toilet.bik`
    // FMV first, followed by `first_toilet` (`demo_no == 1`).
    assert!(
        matches!(
            orch.phase,
            CampaignPhase::FmvPlayback {
                movie_id: "toilet",
                ..
            }
        ),
        "Expected automatic toilet.bik FmvPlayback, got {:?}",
        orch.phase
    );

    // Natural FMV EOF transitions into `first_toilet` (`demo_no == 1`).
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            prefer_sh2ee: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    assert!(
        matches!(
            orch.phase,
            CampaignPhase::DramaDemo { demo_no, .. } if demo_no == u32::from(CS_INTRO_BATHROOM_DEMO_NO)
        ),
        "Expected automatic first_toilet DramaDemo after toilet.bik, got {:?}",
        orch.phase
    );

    // Finish the cutscene and verify zero-smear post-cutscene `CharaSetPos` + camera snap.
    let finish_input = CampaignTickInput {
        drama_demo_finished: true,
        prefer_sh2ee: true,
        ..CampaignTickInput::default()
    };
    let eff = orch.step(&mut sim, &finish_input, 1.0 / 60.0);
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    assert!(eff.allow_gameplay_sim);
    assert!(sim.scenario.flags.get(0x0020));
    assert_eq!(sim.prev_player_position, sim.scenario.player_position);
    assert_eq!(sim.camera.prev_snapshot, sim.camera.curr_snapshot);
}

#[test]
fn born_from_a_wish_starts_in_heavens_night_as_maria() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::new_game(
        ScenarioKind::BornFromAWish,
        ActionDifficulty::Hard,
        RiddleDifficulty::Extra,
        OutdoorStreamingMode::NativeWholeTown,
        false,
    );

    let (_, saw_load_room, loaded_stage) =
        drive_connect_to_completion(&mut orch, &mut sim, 1.0 / 60.0);
    assert!(saw_load_room);
    assert_eq!(loaded_stage, Some(WISH_SCENARIO_START_STAGE));
    assert_eq!(sim.scenario.character, PlayableCharacter::Maria);
    assert_eq!(sim.scenario.current_room, "th09");
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
}

#[test]
fn skipping_toilet_fmv_skips_first_toilet_demo_and_sets_flag_0x20() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::new_game(
        ScenarioKind::LetterFromSilentHeaven,
        ActionDifficulty::Normal,
        RiddleDifficulty::Normal,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        true,
    );

    let _ = drive_connect_to_completion(&mut orch, &mut sim, 1.0 / 60.0);
    assert!(matches!(
        orch.phase,
        CampaignPhase::FmvPlayback {
            movie_id: "toilet",
            ..
        }
    ));

    // Skipping `toilet.bik` (`sh2pc.exe` `0x005a1584` -> `0x005a161f`) skips `first_toilet.dds`,
    // sets flag `0x0020`, and places James in gameplay at the post-mirror pose.
    let eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            cancel_pressed: true,
            prefer_sh2ee: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    assert!(eff.allow_gameplay_sim);
    assert!(sim.scenario.flags.get(0x0020));
    assert!((sim.scenario.player_position.x - (-19_606.6)).abs() < 1e-3);
}

#[test]
fn hybrid_drama_demo_sequence_chain_advances_through_fmv_and_part_b() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        10,
        Some("wp01".to_string()),
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        true,
    );
    let _ = drive_connect_to_completion(&mut orch, &mut sim, 1.0 / 60.0);

    // Start `SEQ_DEAI` (`stg_town_west.c` `0x00592710`):
    // `deai.bik` (`0x005927a7`) -> demo 21 (`mar_deai_c`) -> `flash.bik` (`0x00592867`) ->
    // demo 22 (`mar_deai`) -> ActiveGameplay.
    let mut eff = Default::default();
    orch.start_drama_demo(
        sh2_core::campaign::DramaDemoTrigger {
            demo_no: 21,
            demo_id: Some("deai_c"),
            post_pos: None,
            post_yaw: None,
            restore_policy:
                sh2_core::event_camera::PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        },
        &mut eff,
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::FmvPlayback {
            movie_id: "deai",
            ..
        }
    ));
    assert_eq!(eff.start_fmv.as_ref().map(|f| f.movie_id), Some("deai"));

    let eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::DramaDemo { demo_no: 21, .. }
    ));
    assert_eq!(eff.start_drama_demo.as_ref().map(|d| d.demo_no), Some(21));

    let eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::FmvPlayback {
            movie_id: "flash",
            ..
        }
    ));
    assert_eq!(eff.start_fmv.as_ref().map(|f| f.movie_id), Some("flash"));

    let eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::DramaDemo { demo_no: 22, .. }
    ));
    assert_eq!(eff.start_drama_demo.as_ref().map(|d| d.demo_no), Some(22));

    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
}

#[test]
fn seq_leave_ending_demo_and_fmv_transition_to_ending_credits() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        48,
        Some("ru73".to_string()),
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        true,
    );
    let _ = drive_connect_to_completion(&mut orch, &mut sim, 1.0 / 60.0);

    // 1. Natural `SEQ_LEAVE_ENDING` flow: demo 88 -> FmvMovie("end", track 3) -> FmvMovie("credits") -> EndingCredits(48).
    let mut eff = Default::default();
    orch.start_drama_demo(
        sh2_core::campaign::DramaDemoTrigger {
            demo_no: 88,
            demo_id: Some("mry_yarinaoshi_a"),
            post_pos: None,
            post_yaw: None,
            restore_policy:
                sh2_core::event_camera::PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        },
        &mut eff,
    );
    let eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::FmvPlayback {
            movie_id: "end",
            ..
        }
    ));
    assert_eq!(eff.start_fmv.as_ref().and_then(|f| f.audio_track), Some(3));
    let mut eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::FmvPlayback {
            movie_id: "credits",
            ..
        }
    ));
    assert_eq!(eff.start_fmv.as_ref().map(|f| f.movie_id), Some("credits"));
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(
        orch.phase,
        CampaignPhase::EndingCredits {
            ending_stage: 48,
            showing_results: false
        }
    );

    // 2. Skipping demo 88 directly also enters EndingCredits(48).
    orch.start_drama_demo(
        sh2_core::campaign::DramaDemoTrigger {
            demo_no: 88,
            demo_id: Some("mry_yarinaoshi_a"),
            post_pos: None,
            post_yaw: None,
            restore_policy:
                sh2_core::event_camera::PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        },
        &mut eff,
    );
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            cancel_pressed: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(
        orch.phase,
        CampaignPhase::EndingCredits {
            ending_stage: 48,
            showing_results: false
        }
    );
}

#[test]
fn door_transition_resolves_connected_stage_pair_and_triggers_outdoor_observation_demo() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        2,
        Some("er01".to_string()),
        [-19_606.6, 0.0, 20_429.55],
        -std::f32::consts::FRAC_PI_2,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        true,
    );
    // Mark opening restroom demo already seen so we land directly in ActiveGameplay.
    sim.scenario.flags.set(0x0020, true);
    let _ = drive_connect_to_completion(&mut orch, &mut sim, 1.0 / 60.0);
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);

    // Transition Stage 2 (Restroom) -> Stage 3 (Observation Deck) via EventExecMove command.
    let cmd = StageTransitionCommand {
        dest_stage: 3,
        stage_change_mode: 3,
        is_connected_stage: false,
        observation_mode: false,
        dest_pos: [1500.0, 0.0, -2500.0],
        dest_rot_y: 0.0,
    };
    orch.request_transition(2, cmd, None);
    assert!(matches!(orch.phase, CampaignPhase::DoorTransition { .. }));

    // Step through fade-out (~1s) + connectMain.
    let (saw_loading, saw_load_room, loaded_stage) =
        drive_connect_to_completion(&mut orch, &mut sim, 0.1);
    assert!(saw_loading);
    assert!(saw_load_room);
    assert_eq!(loaded_stage, Some(3));
    assert_eq!(sim.scenario.current_room, "ob01");
    assert!(matches!(
        orch.phase,
        CampaignPhase::DramaDemo { demo_no, .. } if demo_no == u32::from(CS_OB_VIEW_NEIGHBORHOOD_DEMO_NO)
    ));

    // Connected sub-stage pair check: Wood Side Apartments 1F (6) -> 2F (7).
    let apt_cmd = StageTransitionCommand {
        dest_stage: 7,
        stage_change_mode: 7,
        is_connected_stage: false,
        observation_mode: false,
        dest_pos: [0.0, 0.0, 0.0],
        dest_rot_y: 0.0,
    };
    orch.request_transition(6, apt_cmd, None);
    let _ = drive_connect_to_completion(&mut orch, &mut sim, 0.1);
    let manifest = orch.active_manifest.as_ref().expect("manifest populated");
    assert_eq!(manifest.stage_id, 7);
    assert!(
        manifest.is_connected_stage,
        "(6, 7) must be detected as a CONNECT_STAGE_PAIRS pair"
    );
    assert!(
        !manifest.enemy_spawns.is_empty() || !manifest.room_pickups.is_empty(),
        "Wood Side Apartments 2F manifest must populate retail entities"
    );
}

#[test]
fn delayed_fade_in_fix_holds_black_before_ramping_while_vanilla_ps2_ramps_immediately() {
    let mut enhanced = ScreenFadeState::new_black();
    enhanced.start_fade_in(PS2_DEFAULT_FADE_SPEED, true);
    assert_eq!(enhanced.black_alpha(), 1.0);
    // Advance less than |SH2EE_DELAYED_FADE_IN_START| / PS2_DEFAULT_FADE_SPEED (~0.111s):
    enhanced.tick(0.05);
    assert_eq!(
        enhanced.black_alpha(),
        1.0,
        "SH2:EE DelayedFadeIn ({SH2EE_DELAYED_FADE_IN_START}) must stay opaque black during pre-roll"
    );
    enhanced.tick(0.20);
    assert!(enhanced.black_alpha() < 1.0);

    let mut vanilla = ScreenFadeState::new_black();
    vanilla.start_fade_in(PS2_DEFAULT_FADE_SPEED, false);
    vanilla.tick(0.05);
    assert!(
        vanilla.black_alpha() < 1.0,
        "1:1 vanilla PS2 fade-in must ramp immediately on the first tick"
    );
}

#[test]
fn fmv_overlay_gameover_and_ending_credits_lifecycle() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.flags.set(0x0020, true);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        2,
        Some("er01".to_string()),
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    let _ = drive_connect_to_completion(&mut orch, &mut sim, 0.1);

    // 1. OverlayMenu: Map advances play_time_secs, Pause does not.
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            overlay_toggle: Some(OverlayMenuKind::Map),
            ..Default::default()
        },
        0.016,
    );
    assert_eq!(orch.phase, CampaignPhase::OverlayMenu(OverlayMenuKind::Map));
    let t_before_map = orch.play_time_secs;
    let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0);
    assert!(orch.play_time_secs > t_before_map);
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            overlay_toggle: Some(OverlayMenuKind::Map),
            ..Default::default()
        },
        0.016,
    );
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);

    // 2. FMV Playback -> returns cleanly to ActiveGameplay.
    let mut dummy_eff = Default::default();
    orch.start_fmv(
        FmvTrigger {
            movie_id: "murder",
            post_stage: None,
            post_pos: None,
            post_yaw: None,
            post_demo: None,
            post_fmv: None,
            audio_track: None,
            post_ending_stage: None,
            completion_flag: None,
            chain_cursor: 0,
        },
        &mut dummy_eff,
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::FmvPlayback {
            movie_id: "murder",
            ..
        }
    ));
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..Default::default()
        },
        0.016,
    );
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);

    // 3. EndingCredits -> Results -> Return to Title.
    orch.trigger_ending(52);
    assert_eq!(
        orch.phase,
        CampaignPhase::EndingCredits {
            ending_stage: 52,
            showing_results: false
        }
    );
    let eff_res = orch.step(
        &mut sim,
        &CampaignTickInput {
            confirm_terminal_exit: true,
            ..Default::default()
        },
        0.016,
    );
    assert!(!eff_res.return_to_title);
    assert_eq!(
        orch.phase,
        CampaignPhase::EndingCredits {
            ending_stage: 52,
            showing_results: true
        }
    );
    let eff_exit = orch.step(
        &mut sim,
        &CampaignTickInput {
            confirm_terminal_exit: true,
            ..Default::default()
        },
        0.016,
    );
    assert!(eff_exit.return_to_title);

    // 4. 2-stage death flow (`SLUS_202.28` `EventMain` `0x001a785c`, `SH2-226`):
    //    - While `player_death_anim_in_progress == true` (`PlayerEventJamesDeadly`), player is
    //      locked in `ActiveGameplay` so the death collapse animation plays out.
    //    - Once `player_death_anim_in_progress == false` (`PlayerEventDeadAnimeFinish`),
    //      `SE_GAME_OVER` (`0x3f4`) fires and `GameOverFadeOut` fades to black before `GameOver`.
    orch.phase = CampaignPhase::ActiveGameplay;
    sim.scenario.health = 0.0;
    let eff_dying = orch.step(
        &mut sim,
        &CampaignTickInput {
            player_death_anim_in_progress: true,
            ..Default::default()
        },
        0.016,
    );
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    assert!(orch.player_locked);
    assert!(
        eff_dying.allow_gameplay_sim,
        "3D sim must stay unpaused while CombatMode::Dying plays DEATH_COLLAPSE"
    );
    assert!(eff_dying.sound_effects.is_empty());

    let eff_dead = orch.step(&mut sim, &CampaignTickInput::default(), 0.016);
    assert_eq!(orch.phase, CampaignPhase::GameOverFadeOut);
    assert!(eff_dead.sound_effects.contains(&SE_GAME_OVER));
    assert!(eff_dead.allow_gameplay_sim);

    // Step fade-out to completion -> enters `CampaignPhase::GameOver`.
    for _ in 0..80 {
        if orch.phase == CampaignPhase::GameOver {
            break;
        }
        orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    }
    assert_eq!(orch.phase, CampaignPhase::GameOver);

    // Natural `GameOverScreen` completion (`gameover_finished == true`) returns to Title.
    let eff_go_done = orch.step(
        &mut sim,
        &CampaignTickInput {
            gameover_finished: true,
            ..Default::default()
        },
        0.016,
    );
    assert!(eff_go_done.return_to_title);
}

#[test]
fn delayed_fade_in_option_integrates_with_enhanced_presets() {
    let mut cfg = sh2_core::config::AppConfig::default();
    cfg.apply_enhanced_preset(sh2_core::config::EnhancedPreset::Ps2Authentic);
    assert!(!cfg.game.enable_delayed_fade_in);
    assert_eq!(
        cfg.detect_enhanced_preset(),
        sh2_core::config::EnhancedPreset::Ps2Authentic
    );

    cfg.game.enable_delayed_fade_in = true;
    assert_eq!(
        cfg.detect_enhanced_preset(),
        sh2_core::config::EnhancedPreset::Custom
    );

    cfg.apply_enhanced_preset(sh2_core::config::EnhancedPreset::Sh2ee);
    assert!(cfg.game.enable_delayed_fade_in);
    assert_eq!(
        cfg.detect_enhanced_preset(),
        sh2_core::config::EnhancedPreset::Sh2ee
    );
}

#[test]
fn walking_into_restroom_exit_trigger_transitions_to_observation_deck() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        2,
        Some("er01".to_string()),
        [-19_606.6, 0.0, 20_429.55],
        -std::f32::consts::FRAC_PI_2,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    sim.scenario.flags.set(0x0020, true);
    let _ = drive_connect_to_completion(&mut orch, &mut sim, 0.1);
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);

    // Walk James through the open restroom exit archway (`ev[1]` rectangle: x=[-20000,-19500], z=[21000,21500]).
    sim.snap_player_transform(glam::Vec3::new(-19_750.0, 0.0, 21_100.0), 0.0);
    let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    assert!(
        matches!(
            orch.phase,
            CampaignPhase::DoorTransition { command, .. } if command.dest_stage == 3
        ),
        "Walking into retail ev[1] exit rect must trigger DoorTransition to Stage 3 (ob01), got {:?}",
        orch.phase
    );

    let (_, saw_load_room, loaded_stage) = drive_connect_to_completion(&mut orch, &mut sim, 0.1);
    assert!(saw_load_room);
    assert_eq!(loaded_stage, Some(3));
    assert_eq!(sim.scenario.current_room, "ob01");
    // Case 2 (`SLUS_202.28` `0x001a983c`, `sh2pc.exe` `0x0048b888`):
    // `x = x0 - p0/2 = 21100 - 250 = 20850`, `z = z0 - 250 = -4300 - 250 = -4550`.
    assert!((sim.scenario.player_position.x - 20_850.0).abs() < 1.0);
    assert!((sim.scenario.player_position.z - (-4_550.0)).abs() < 1.0);
}

#[test]
fn retail_er01_cld_allows_james_to_walk_through_restroom_exit_corridor() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let Some(cld_path) = resolver.resolve_file("bg/er/er01.cld") else {
        return; // Skip gracefully in CI without retail assets
    };
    let bytes = std::fs::read(&cld_path).expect("read er01.cld");
    let cld = sh2_assets::formats::cld::parse_cld(&bytes).expect("parse er01.cld");
    let world = sh2_core::collision::CollisionWorld::from_cld(&cld);
    let cfg = sh2_core::collision::CollisionConfig::default();
    assert_eq!(cfg.radius, 175.0);
    assert_eq!(cfg.height, 800.0);

    // Walk in 30 mm increments along the L-shaped exit corridor:
    // 1. North from (-19025, 20600) -> (-19025, 21250) through 450 mm entrance (X=-19250..-18800)
    let mut pos = glam::Vec3::new(-19_025.0, 0.0, 20_600.0);
    for _ in 0..30 {
        pos = world.resolve_character_movement(pos, pos + glam::Vec3::new(0.0, 0.0, 30.0), &cfg);
    }
    assert!(
        pos.z >= 21_200.0,
        "James must pass through er01.cld 450mm entrance (stuck at {:?})",
        pos
    );

    // 2. West from (-19025, 21250) -> (-19650, 21250) through 400 mm exit hallway (Z=21050..21450)
    for _ in 0..30 {
        pos = world.resolve_character_movement(pos, pos + glam::Vec3::new(-30.0, 0.0, 0.0), &cfg);
    }
    assert!(
        pos.x <= -19_550.0 && pos.z >= 21_000.0 && pos.z <= 21_500.0,
        "James must reach ev[1] exit trigger rect [-20000..-19500, 21000..21500] (stuck at {:?})",
        pos
    );
}

#[test]
fn all_58_retail_stages_resolve_valid_manifests() {
    assert_eq!(room_area_dir("ma01"), "bg2/ma");
    assert_eq!(room_area_dir("er01"), "bg/er");
    for stage_id in 1..=58 {
        let m = resolve_stage_manifest(stage_id, None, false, true);
        assert_eq!(m.stage_id, stage_id);
        assert!(m.map_rel_path.ends_with(".map"));
        assert!(m.cld_rel_path.ends_with(".cld"));
        assert!(m.cam_rel_path.ends_with(".cam"));
    }
}

#[test]
fn observation_deck_steps_resolve_forest_ca04_outdoor_tile() {
    // Retail `ACT1_OBSERVATION_EVENT_LIST[10]` destination (`ev_pos @ 0x7a`) spawns James in
    // Stage 4 (`ca`, Forest Trail) at `(25184.4, -99054.2)` -> `BlockNumber` 20,000 mm grid
    // `(1, -5)` -> `ca04.map` (`CA_OUTDOOR_BLOCKS` `SLUS_202.28` `0x002b9df0`).
    let dest = [25_184.4, 0.0, -99_054.2];
    let room = sh2_core::campaign::resolve_outdoor_room_id(4, dest);
    assert_eq!(room.as_deref(), Some("ca04"));

    // Drive full `request_transition(3 -> 4)` through `connectMain` and verify `ca04` is loaded
    // directly with zero intermediate `ca11` fallback load.
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        3,
        Some("ob01".to_string()),
        [2_247.8, 0.0, -54.2],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    let _ = drive_connect_to_completion(&mut orch, &mut sim, 1.0 / 60.0);
    let cmd = StageTransitionCommand {
        dest_stage: 4,
        dest_pos: dest,
        dest_rot_y: 0.0,
        stage_change_mode: 0,
        observation_mode: false,
        is_connected_stage: true,
    };
    orch.request_transition(3, cmd, None);
    let (_, saw_load_room, loaded_stage) =
        drive_connect_to_completion(&mut orch, &mut sim, 1.0 / 60.0);
    assert!(saw_load_room);
    assert_eq!(loaded_stage, Some(4));
    assert_eq!(sim.scenario.current_room, "ca04");
}

#[test]
fn observation_forest_event_result_move_position_matches_ps2_1to1() {
    use sh2_core::campaign::retail_events::decode_retail_move_destination;
    use sh2_core::events::stages_act1::{act1_stage_descriptor, Act1StageId};
    use std::f32::consts::{FRAC_PI_2, PI};

    let obs = act1_stage_descriptor(Act1StageId::Observation as u8).unwrap();
    let forest = act1_stage_descriptor(Act1StageId::Forest as u8).unwrap();

    // 1. Observation Deck -> Forest (`ACT1_OBSERVATION_EVENT_LIST[10]`, `ev_pos @ 0x7a`,
    //    `dest_shape = 3`, `SLUS_202.28` `0x001a9890`, `sh2pc.exe` `0x0048b8bb`):
    //    `x = x0 + 250 = 25434.43`, `y = -13616.0`, `z = z0 - p0/2 = -99554.23` (dead-center on
    //    `ca04.cld` stairs `floor[0]` `Z = -99988..-99018`), `rot_y = +PI/2`.
    let obs_to_forest = obs.event_list[10];
    let (pos, yaw) = decode_retail_move_destination(
        obs.ev_pos,
        obs_to_forest.dest_ev_pos_offset(),
        obs_to_forest.dest_shape_kind().unwrap(),
    )
    .unwrap();
    assert!((pos[0] - 25_434.43).abs() < 0.1, "x={}", pos[0]);
    assert!((pos[1] - (-13_616.0)).abs() < 0.1, "y={}", pos[1]);
    assert!((pos[2] - (-99_554.23)).abs() < 0.1, "z={}", pos[2]);
    assert!((yaw - FRAC_PI_2).abs() < 1e-4, "yaw={yaw}");

    // 2. Observation Deck -> Restroom (`ACT1_OBSERVATION_EVENT_LIST[9]`, `ev_pos @ 0x60`,
    //    `dest_shape = 3`): `(-19250.0, 0.0, 21250.0)`, `rot_y = +PI/2`.
    let obs_to_restroom = obs.event_list[9];
    let (pos, yaw) = decode_retail_move_destination(
        obs.ev_pos,
        obs_to_restroom.dest_ev_pos_offset(),
        obs_to_restroom.dest_shape_kind().unwrap(),
    )
    .unwrap();
    assert!((pos[0] - (-19_250.0)).abs() < 0.1, "x={}", pos[0]);
    assert!((pos[1] - 0.0).abs() < 0.1, "y={}", pos[1]);
    assert!((pos[2] - 21_250.0).abs() < 0.1, "z={}", pos[2]);
    assert!((yaw - FRAC_PI_2).abs() < 1e-4, "yaw={yaw}");

    // 3. Forest -> Observation Deck (`ACT1_FOREST_EVENT_LIST[0]`, `ev_pos @ 0x0e`,
    //    `dest_shape = 2`, `SLUS_202.28` `0x001a983c`, `sh2pc.exe` `0x0048b888`):
    //    `x = x0 - p0/2 = 2741.18`, `y = 690.0`, `z = z0 - 250 = -304.25`, `rot_y = PI`.
    let forest_to_obs = forest.event_list[0];
    let (pos, yaw) = decode_retail_move_destination(
        forest.ev_pos,
        forest_to_obs.dest_ev_pos_offset(),
        forest_to_obs.dest_shape_kind().unwrap(),
    )
    .unwrap();
    assert!((pos[0] - 2_741.18).abs() < 0.1, "x={}", pos[0]);
    assert!((pos[1] - 690.0).abs() < 0.1, "y={}", pos[1]);
    assert!((pos[2] - (-304.25)).abs() < 0.1, "z={}", pos[2]);
    assert!((yaw.abs() - PI).abs() < 1e-4, "yaw={yaw}");
}

#[test]
fn retail_er01_cam_rail_is_not_clamped_onto_player_in_doorway_alcove() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let Some(cld_path) = resolver.resolve_file("bg/er/er01.cld") else {
        return; // Skip gracefully in CI without retail assets
    };
    let cld = sh2_assets::formats::cld::parse_cld(&std::fs::read(&cld_path).unwrap()).unwrap();

    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.collision = sh2_core::collision::CollisionWorld::from_cld(&cld);
    let loaded_cam = sim.transition_stage_with_camera(
        2,
        "stg_toilet",
        Some("er01"),
        glam::Vec3::new(-19_390.2, 0.0, 21_250.0),
        -1.39,
        true,
    );
    assert!(loaded_cam, "er01.cam must load from retail assets");

    sim.tick();
    let eye = sim.camera.curr_snapshot.eye;
    // `SLUS_202.28` `vcMoveAndSetCamera` (`0x0019df50`) makes zero `clCheckHitEyes` calls:
    // `er01.cam` Record #1's authored `lim_rd` (`X=[-19700..-19591]`, `Z=[18618..18735]`, `Y=-213`)
    // must NOT be yanked onto James's doorway position `(-19390.2, 0.0, 21250.0)`.
    assert!(
        (-19_705.0..=-19_585.0).contains(&eye.x) && (18_610.0..=18_740.0).contains(&eye.z),
        "er01.cam Record #1 eye must stay inside authored lim_rd rail, got {eye:?}"
    );
    assert!((eye.y - (-213.0)).abs() < 1.0, "eye.y={}", eye.y);
}

#[test]
fn test_sh2_150_fmv_exit_and_skip_fade_envelopes() {
    use sh2_core::campaign::{FadeDirection, FmvExitState};

    // 1. Real retail `toilet.bik` end-to-end decode to true EOF -> `first_toilet` fade-in
    //    (SH2:EE `DelayedFadeIn.cpp` `-0.133334f` black hold vs strict Vanilla PS2 `0.0 -> 1.0`).
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let retail_toilet = [
        resolver.game_root.join("sh2e/movie/toilet.bik"),
        resolver.game_root.join("data/movie/toilet.bik"),
    ]
    .into_iter()
    .find(|p| p.exists());

    let mut decoded_frames = 0u32;
    if let Some(ref toilet_path) = retail_toilet {
        let mut stream = sh2_assets::formats::bink::BinkVideoStream::open(toilet_path)
            .expect("retail toilet.bik should open cleanly");
        while stream.next_frame().is_some() {
            decoded_frames += 1;
        }
        assert!(
            decoded_frames >= 550,
            "retail toilet.bik must decode full movie to true EOF, got only {decoded_frames} frames"
        );
    }

    for delayed_fade in [true, false] {
        let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
        let mut orch = CampaignOrchestrator::new_game(
            ScenarioKind::LetterFromSilentHeaven,
            ActionDifficulty::Normal,
            RiddleDifficulty::Normal,
            OutdoorStreamingMode::ClassicPs2LoadBg2x2,
            delayed_fade,
        );
        // Drive Prologue -> RoomLoading -> automatic `toilet` FmvPlayback
        for _ in 0..16 {
            let eff = orch.step(
                &mut sim,
                &CampaignTickInput {
                    prefer_sh2ee: delayed_fade,
                    ..Default::default()
                },
                1.0 / 60.0,
            );
            if eff.load_room.is_some() {
                orch.notify_room_assets_loaded();
            }
            if matches!(orch.phase, CampaignPhase::FmvPlayback { .. }) {
                break;
            }
        }
        assert!(matches!(
            orch.phase,
            CampaignPhase::FmvPlayback {
                movie_id: "toilet",
                exit_state: FmvExitState::Playing,
                ..
            }
        ));

        // Let the initial fade-in finish so we are clearly visible during FMV playback
        for _ in 0..90 {
            let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        }
        assert!(orch.fade.black_alpha() < 0.01);

        // Natural EOF hands off seamlessly to preloaded `first_toilet` DramaDemo without an
        // extra 0.83s black fade-in (`SLUS_202.28` `gamemain.c:593-610` & SH2:EE).
        let eff_eof = orch.step(
            &mut sim,
            &CampaignTickInput {
                fmv_finished: true,
                prefer_sh2ee: delayed_fade,
                ..Default::default()
            },
            1.0 / 60.0,
        );
        assert!(matches!(
            orch.phase,
            CampaignPhase::DramaDemo { demo_no, .. } if demo_no == u32::from(CS_INTRO_BATHROOM_DEMO_NO)
        ));
        assert_eq!(eff_eof.fade_alpha, 0.0);

        // Standalone FMV (no chained `post_demo`) returning directly to `ActiveGameplay`
        // starts `FadeDirection::FadeInFromBlack` (respecting `delayed_fade_in_fix`).
        let mut dummy_eff = sh2_core::campaign::CampaignEffects::default();
        orch.start_fmv(
            FmvTrigger {
                movie_id: "murder",
                post_stage: None,
                post_pos: None,
                post_yaw: None,
                post_demo: None,
                post_fmv: None,
                audio_track: None,
                post_ending_stage: None,
                completion_flag: None,
                chain_cursor: 0,
            },
            &mut dummy_eff,
        );
        let eff_gameplay_eof = orch.step(
            &mut sim,
            &CampaignTickInput {
                fmv_finished: true,
                prefer_sh2ee: delayed_fade,
                ..Default::default()
            },
            1.0 / 60.0,
        );
        assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
        assert_eq!(orch.fade.direction, FadeDirection::FadeInFromBlack);
        assert_eq!(eff_gameplay_eof.fade_alpha, 1.0);

        // After 1 tick (1/60s): SH2:EE delayed fade-in still holds black (`-0.133334 + 0.02 < 0`),
        // while strict Vanilla PS2 immediately starts ramping down (`1.0 - 0.02 = 0.98`).
        let eff_t1 = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        if delayed_fade {
            assert_eq!(
                eff_t1.fade_alpha, 1.0,
                "SH2:EE DelayedFadeIn must hold black for ~4 frames"
            );
        } else {
            assert!(
                eff_t1.fade_alpha < 0.99,
                "Vanilla PS2 fade-in must ramp immediately"
            );
        }
        // After ~1.2s total, fade-in completes cleanly to transparent
        for _ in 0..75 {
            let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        }
        assert_eq!(orch.fade.black_alpha(), 0.0);
    }

    // 2. Mid-FMV skip (`cancel_pressed`) fades smoothly to black (`FadingOutSkip`) before
    //    handing off to `ActiveGameplay` with a fresh `FadeInFromBlack` (zero hard pop).
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::new_game(
        ScenarioKind::LetterFromSilentHeaven,
        ActionDifficulty::Normal,
        RiddleDifficulty::Normal,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        true,
    );
    for _ in 0..16 {
        let eff = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        if eff.load_room.is_some() {
            orch.notify_room_assets_loaded();
        }
        if matches!(orch.phase, CampaignPhase::FmvPlayback { .. }) {
            break;
        }
    }
    for _ in 0..90 {
        let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    }
    assert_eq!(orch.fade.black_alpha(), 0.0);

    // Press Cancel mid-FMV -> must enter FadingOutSkip, NOT hard-pop to ActiveGameplay
    let eff_skip = orch.step(
        &mut sim,
        &CampaignTickInput {
            cancel_pressed: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::FmvPlayback {
            movie_id: "toilet",
            exit_state: FmvExitState::FadingOutSkip,
            ..
        }
    ));
    assert_eq!(orch.fade.direction, FadeDirection::FadeOutToBlack);
    assert!(!eff_skip.allow_gameplay_sim);

    // Advance fade-out at PS2_DEFAULT_FADE_SPEED (1.2/s => ~0.833s = 50 ticks @ 60 Hz)
    let mut handed_off = false;
    for _ in 0..60 {
        let eff = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        if orch.phase == CampaignPhase::ActiveGameplay {
            assert_eq!(orch.fade.direction, FadeDirection::FadeInFromBlack);
            assert_eq!(eff.fade_alpha, 1.0);
            assert!(eff.allow_gameplay_sim);
            assert!(sim.scenario.flags.get(0x0020));
            handed_off = true;
            break;
        }
    }
    assert!(
        handed_off,
        "FadingOutSkip must hand off to ActiveGameplay once fade reaches black"
    );
}
