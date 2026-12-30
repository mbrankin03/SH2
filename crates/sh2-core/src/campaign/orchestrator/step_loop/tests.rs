//! Unit and retail-asset tests for `step_loop`, frozen resident stage models/room translations
//! across fade/overlay phases, Stage 34 `room_id == 0x78` init, and `ps66` pickup floor-clip fixes
//! (`SH2-335`, `SH2-453`).

use super::*;
use crate::campaign::stage_hooks::eval_room_init_hook;
use crate::campaign::stage_loader::resolve_stage_manifest;
use crate::config::{ActionDifficulty, OutdoorStreamingMode, RiddleDifficulty};
use crate::event_camera::PostSequenceRestorePolicy;
use crate::events::engine::StageTransitionCommand;
use crate::events::horror_triggers::StageEventDispatcher;
use crate::events::stagemdl::{
    StageModelKind, FLAG_LABYRINTH_ELEVATOR_OPEN, FLAG_LABYRINTH_ELEVATOR_PAUSE,
    LABYRINTH_ELEVATOR_BOTTOM_Y_MM, LABYRINTH_ELEVATOR_GATE_TRAVEL_MM,
    LABYRINTH_ELEVATOR_GATE_WAIT_SECS, LABYRINTH_SHAFT_ROOM_IDS,
};
use crate::events::{EventFlags, Sh2Rng};
use crate::scenario::ScenarioKind;

fn test_orchestrator() -> CampaignOrchestrator {
    CampaignOrchestrator::new_game(
        ScenarioKind::LetterFromSilentHeaven,
        ActionDifficulty::Normal,
        RiddleDifficulty::Normal,
        OutdoorStreamingMode::default(),
        false,
    )
}

fn arrived_labyrinth_ps66() -> (CampaignOrchestrator, SimulationCore) {
    let mut orch = test_orchestrator();
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 34;
    sim.scenario.current_room = "ps66".to_string();
    sim.scenario.player_position = glam::Vec3::new(-20_586.55, 0.0, -99_773.19);
    sim.scenario.flags.set(FLAG_LABYRINTH_ELEVATOR_OPEN, true);
    orch.active_manifest = Some(resolve_stage_manifest(34, Some("ps66"), false, false));
    orch.stage_models
        .on_room_init(34, 0x78, &mut sim.scenario.flags);
    orch.stage_models.labyrinth_fan_yaw_rad = 1.25;
    orch.phase = CampaignPhase::ActiveGameplay;
    orch.fade = crate::campaign::state::ScreenFadeState::new_clear();
    (orch, sim)
}

#[test]
fn sh2_335_tick_save_menu_fade_completes_red_fade_in_and_black_exit_fade_out() {
    let mut orch = test_orchestrator();
    orch.phase = CampaignPhase::OverlayMenu(OverlayMenuKind::Save);
    orch.fade
        .start_fade_in_colored(FadeColor::Red, SAVE_FADE_IN_RED_DURATION_SECS, false);
    assert!(!orch.fade.is_fully_clear());
    assert_eq!(orch.fade.rgb_u8(), [255, 0, 0]);

    // Zero/negative dt is a no-op.
    let alpha_before = orch.fade.black_alpha();
    orch.tick_save_menu_fade(0.0);
    assert_eq!(orch.fade.black_alpha(), alpha_before);

    // Advance 1.5s red fade-in to completion in 60 Hz steps.
    for _ in 0..95 {
        orch.tick_save_menu_fade(1.0 / 60.0);
    }
    assert!(
        orch.fade.is_fully_clear(),
        "1.5s red fade-in must clear so Save UI input unlocks"
    );
    assert_eq!(
        orch.phase,
        CampaignPhase::OverlayMenu(OverlayMenuKind::Save)
    );

    // Begin exit fade-out (`SaveMenuFadeOut`) and verify it reaches `ActiveGameplay`
    // with `player_locked = false` and starts the 1.2s black return fade-in.
    orch.active_save_point_name_id = Some(2);
    orch.player_locked = true;
    orch.begin_save_menu_exit();
    assert_eq!(orch.phase, CampaignPhase::SaveMenuFadeOut);

    for _ in 0..95 {
        orch.tick_save_menu_fade(1.0 / 60.0);
    }
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    assert!(!orch.player_locked);
    assert_eq!(orch.active_save_point_name_id, None);
    assert_eq!(orch.fade.rgb_u8(), [0, 0, 0]);
    assert!(!orch.fade.is_fully_clear());
}

#[test]
fn sh2_335_tick_save_menu_fade_is_noop_outside_save_phases() {
    let mut orch = test_orchestrator();
    orch.phase = CampaignPhase::ActiveGameplay;
    orch.fade
        .start_fade_in_colored(FadeColor::Black, 1.2, false);
    let alpha_before = orch.fade.black_alpha();
    orch.tick_save_menu_fade(0.5);
    assert_eq!(orch.fade.black_alpha(), alpha_before);
}

#[test]
fn sh2_453_frozen_stage_models_and_room_translations_persist_across_all_resident_phases() {
    let resident_phases = [
        CampaignPhase::DoorTransition {
            command: StageTransitionCommand {
                dest_stage: 0,
                stage_change_mode: 0,
                is_connected_stage: false,
                observation_mode: false,
                dest_pos: [20_000.0, 0.0, -99_000.0],
                dest_rot_y: 0.0,
            },
            resolved_room: "ps125".to_string(),
            connect_step: ConnectStep::StageOverlay,
            fade_out_complete: false,
            assets_ready: false,
            loading_screen_active: false,
        },
        CampaignPhase::SavePointFadeOut {
            save_point_name_id: 2,
        },
        CampaignPhase::SaveMenuFadeOut,
        CampaignPhase::OverlayMenu(OverlayMenuKind::Map),
        CampaignPhase::DramaDemo {
            demo_no: 1,
            post_pos: None,
            post_yaw: None,
            restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
            chain_cursor: 0,
        },
        CampaignPhase::FmvPlayback {
            movie_id: "open",
            post_stage: None,
            post_pos: None,
            post_yaw: None,
            post_demo: None,
            post_fmv: None,
            post_ending_stage: None,
            completion_flag: None,
            chain_cursor: 0,
            exit_state: crate::campaign::state::FmvExitState::Playing,
        },
        CampaignPhase::GameOverFadeOut,
        CampaignPhase::RoomLoading {
            target: crate::campaign::state::RoomLoadTarget {
                stage_id: 34,
                room_override: Some("ps66".to_string()),
                spawn_pos: [-20_586.55, 0.0, -99_773.19],
                spawn_yaw: 0.0,
                is_connected_stage: false,
                show_loading_screen: false,
            },
            connect_step: ConnectStep::WaitRoomSync,
            assets_ready: false,
        },
    ];

    let input = CampaignTickInput::default();
    for phase in resident_phases {
        let (mut orch, mut sim) = arrived_labyrinth_ps66();
        let fan_before = orch.stage_models.labyrinth_fan_yaw_rad;
        let rng_before = orch.stage_models.labyrinth_elevator.rng_state;
        let fade_before = orch.stage_models.labyrinth_elevator.audio_fade_secs;
        let phase_label = format!("{phase:?}");
        orch.phase = phase;
        orch.fade
            .start_fade_out(crate::campaign::state::PS2_DEFAULT_FADE_SPEED);

        let mut effects = CampaignEffects::default();
        orch.step_into(&mut sim, &input, 1.0 / 60.0, &mut effects);

        // `ps67..=ps69` stay at `-45600.0 mm` with zero drift.
        assert_eq!(
            effects.room_translations.len(),
            LABYRINTH_SHAFT_ROOM_IDS.len(),
            "missing room_translations in {phase_label}"
        );
        for rt in &effects.room_translations {
            assert_eq!(
                rt.offset_mm[1], LABYRINTH_ELEVATOR_BOTTOM_Y_MM,
                "room {} snapped in {phase_label}",
                rt.room_id
            );
        }
        // `b_ell.mdl`, `cub.mdl`, `fan.mdl` remain resident.
        let kinds: Vec<StageModelKind> =
            effects.active_stage_models.iter().map(|m| m.kind).collect();
        assert_eq!(
            kinds,
            vec![
                StageModelKind::LabyrinthElevatorGate,
                StageModelKind::LabyrinthRotatingCube,
                StageModelKind::LabyrinthFan,
            ],
            "stage models evicted in {phase_label}"
        );
        // Zero animation, RNG, or audio-fade mutation on frozen phases.
        assert_eq!(orch.stage_models.labyrinth_fan_yaw_rad, fan_before);
        assert_eq!(orch.stage_models.labyrinth_elevator.rng_state, rng_before);
        assert_eq!(
            orch.stage_models.labyrinth_elevator.audio_fade_secs,
            fade_before
        );
        assert!(effects.stage_positional_sounds.is_empty());
        assert!(effects.looping_se_volumes.is_empty());
    }
}

#[test]
fn sh2_453_stage34_room78_init_and_reentry_latch_elevator_state() {
    // 1. Flag 314 unset: zeroes all 10 DWORD writes (including unused `0x01d83600`) and resets
    //    gate state without setting pause flag 653.
    let mut flags = EventFlags::new();
    let mut horror = StageEventDispatcher::new();
    let mut rng = Sh2Rng::new(1);
    eval_room_init_hook(34, 0x78, &mut flags, &mut horror, &mut rng);
    assert!(!flags.get(FLAG_LABYRINTH_ELEVATOR_PAUSE));

    let mut mgr = crate::events::stagemdl::StageModelManager::new();
    mgr.labyrinth_elevator.cabin_y_mm = -12_345.0;
    mgr.labyrinth_elevator.audio_speed_frame_mm = 7.5;
    mgr.labyrinth_elevator.accel_dist_mm = -9_000.0;
    mgr.labyrinth_elevator.shake_xz_mm = [2.0, -3.0];
    mgr.labyrinth_elevator.gate_offset_mm = 200.0;
    mgr.labyrinth_elevator.gate_velocity_mm_per_sec = 400.0;
    mgr.labyrinth_elevator.close_wait_secs = 1.1;
    mgr.labyrinth_elevator.open_wait_secs = 0.7;
    mgr.labyrinth_elevator.descending = true;
    mgr.labyrinth_elevator.arrived = true;
    mgr.labyrinth_elevator.gate_open_ratio = 0.75;
    mgr.labyrinth_elevator.gate_target_open = true;
    mgr.on_room_init(34, 0x78, &mut flags);
    assert!(!flags.get(FLAG_LABYRINTH_ELEVATOR_PAUSE));
    assert_eq!(mgr.labyrinth_elevator.cabin_y_mm, 0.0);
    assert_eq!(mgr.labyrinth_elevator.audio_speed_frame_mm, 0.0);
    assert_eq!(mgr.labyrinth_elevator.accel_dist_mm, 0.0);
    assert_eq!(mgr.labyrinth_elevator.shake_xz_mm, [0.0, 0.0]);
    assert_eq!(mgr.labyrinth_elevator.gate_offset_mm, 0.0);
    assert_eq!(mgr.labyrinth_elevator.gate_velocity_mm_per_sec, 0.0);
    assert_eq!(mgr.labyrinth_elevator.close_wait_secs, 0.0);
    assert_eq!(mgr.labyrinth_elevator.open_wait_secs, 0.0);
    assert_eq!(mgr.labyrinth_elevator.gate_open_ratio, 0.0);
    assert!(!mgr.labyrinth_elevator.gate_target_open);
    assert!(!mgr.labyrinth_elevator.descending);
    assert!(!mgr.labyrinth_elevator.arrived);

    // 1b. Frozen tick (`dt_secs == 0.0`) with `flag(314)` set must not mutate cabin/descending/shake.
    let mut flags_open_frozen = EventFlags::new();
    flags_open_frozen.set(FLAG_LABYRINTH_ELEVATOR_OPEN, true);
    let mut mgr_frozen = crate::events::stagemdl::StageModelManager::new();
    mgr_frozen.labyrinth_elevator.cabin_y_mm = -12_345.0;
    mgr_frozen.labyrinth_elevator.descending = true;
    mgr_frozen.labyrinth_elevator.shake_xz_mm = [2.0, -3.0];
    let frozen_out = mgr_frozen.tick(&crate::events::stagemdl::StageModelTickInput {
        stage_id: 34,
        dt_secs: 0.0,
        flags: &flags_open_frozen,
        enable_sh2ee_fixes: false,
        sixty_fps_mode: true,
        room_id: Some(0x78),
        camera_pos_mm: None,
        player_pos_mm: None,
        retract_doorway_piston: false,
    });
    assert_eq!(mgr_frozen.labyrinth_elevator.cabin_y_mm, -12_345.0);
    assert!(mgr_frozen.labyrinth_elevator.descending);
    assert_eq!(mgr_frozen.labyrinth_elevator.shake_xz_mm, [2.0, -3.0]);
    assert!(frozen_out.audio_cues.is_empty());
    assert_eq!(
        frozen_out.room_translations[0].offset_mm,
        [2.0, -12_345.0, -3.0]
    );

    // 2. Flag 314 set: sets pause flag 653 and latches -45600 / 450 / 2.0 without audio replay.
    flags.set(FLAG_LABYRINTH_ELEVATOR_OPEN, true);
    eval_room_init_hook(34, 0x78, &mut flags, &mut horror, &mut rng);
    assert!(flags.get(FLAG_LABYRINTH_ELEVATOR_PAUSE));

    let mut flags2 = EventFlags::new();
    flags2.set(FLAG_LABYRINTH_ELEVATOR_OPEN, true);
    mgr.on_room_init(34, 0x78, &mut flags2);
    assert!(flags2.get(FLAG_LABYRINTH_ELEVATOR_PAUSE));
    assert_eq!(
        mgr.labyrinth_elevator.open_wait_secs,
        LABYRINTH_ELEVATOR_GATE_WAIT_SECS
    );
    assert_eq!(
        mgr.labyrinth_elevator.cabin_y_mm,
        LABYRINTH_ELEVATOR_BOTTOM_Y_MM
    );
    assert_eq!(
        mgr.labyrinth_elevator.gate_offset_mm,
        LABYRINTH_ELEVATOR_GATE_TRAVEL_MM
    );
    assert_eq!(mgr.labyrinth_elevator.gate_open_ratio, 1.0);
    assert!(mgr.labyrinth_elevator.arrived);

    let out = mgr.tick(&crate::events::stagemdl::StageModelTickInput {
        stage_id: 34,
        dt_secs: 1.0 / 60.0,
        flags: &flags2,
        enable_sh2ee_fixes: false,
        sixty_fps_mode: true,
        room_id: Some(0x78),
        camera_pos_mm: None,
        player_pos_mm: None,
        retract_doorway_piston: false,
    });
    assert!(out.audio_cues.is_empty());
    assert_eq!(out.room_translations.len(), 3);
    assert_eq!(
        out.room_translations[0].offset_mm,
        [0.0, LABYRINTH_ELEVATOR_BOTTOM_Y_MM, 0.0]
    );
}

#[test]
fn sh2_453_ps66_door_transition_roundtrip_and_pickup_floor_clip_gate() {
    let (mut orch, mut sim) = arrived_labyrinth_ps66();
    // 1. Vanilla mode keeps all 4 `ps66` `pos_y == 0` pickups untouched (`char_to_float2([0, 0])`).
    let vanilla_raw_zero = crate::types::event::char_to_float2([0, 0]);
    let vanilla_eff = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    for flag_id in [0x0463, 0x0465, 0x0467, 0x0469] {
        let p = vanilla_eff
            .active_room_pickups
            .iter()
            .find(|p| p.flag_id == flag_id)
            .expect("ps66 pickup present");
        assert_eq!(p.position_mm[1], vanilla_raw_zero);
    }

    // 2. `enable_sh2ee_world_fixes = true` applies exact `-model_bind_max_y`.
    let fixed_input = CampaignTickInput {
        enable_sh2ee_world_fixes: true,
        ..CampaignTickInput::default()
    };
    let fixed_eff = orch.step(&mut sim, &fixed_input, 1.0 / 60.0);
    for (flag_id, expected_y) in [
        (0x0463, -10.625_f32),
        (0x0465, -7.3125_f32),
        (0x0467, -8.0_f32),
        (0x0469, -17.375_f32),
    ] {
        let p = fixed_eff
            .active_room_pickups
            .iter()
            .find(|p| p.flag_id == flag_id)
            .expect("ps66 pickup present");
        assert_eq!(p.position_mm[1], expected_y);
    }

    // 3. Leaving `ps66` -> `ps125` keeps `ps67` at `-45600.0` during fade-out, and re-entering
    // `ps66` runs `StageModelManager::on_room_init(34, 0x78)` latching `flag 653` & `-45600.0`.
    orch.request_transition(
        34,
        StageTransitionCommand {
            dest_stage: 0,
            stage_change_mode: 0,
            is_connected_stage: false,
            observation_mode: false,
            dest_pos: [20_000.0, 0.0, -99_000.0],
            dest_rot_y: 0.0,
        },
        Some("ps125".to_string()),
    );
    let eff_fade = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    assert!(matches!(
        orch.phase,
        CampaignPhase::DoorTransition {
            fade_out_complete: false,
            ..
        }
    ));
    assert!(eff_fade
        .room_translations
        .iter()
        .any(|rt| rt.room_id == 67 && rt.offset_mm[1] == LABYRINTH_ELEVATOR_BOTTOM_Y_MM));

    sim.scenario.flags.set(FLAG_LABYRINTH_ELEVATOR_PAUSE, false);
    orch.request_transition(
        34,
        StageTransitionCommand {
            dest_stage: 0,
            stage_change_mode: 0,
            is_connected_stage: false,
            observation_mode: false,
            dest_pos: [-20_586.55, 0.0, -99_773.19],
            dest_rot_y: 0.0,
        },
        Some("ps66".to_string()),
    );
    for _ in 0..120 {
        if matches!(orch.phase, CampaignPhase::DoorTransition { .. }) {
            orch.notify_room_assets_loaded();
        }
        let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        if matches!(orch.phase, CampaignPhase::ActiveGameplay) {
            break;
        }
    }
    assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
    assert!(sim.scenario.flags.get(FLAG_LABYRINTH_ELEVATOR_PAUSE));
    assert_eq!(
        orch.stage_models.labyrinth_elevator.cabin_y_mm,
        LABYRINTH_ELEVATOR_BOTTOM_Y_MM
    );
    assert_eq!(
        orch.stage_models.labyrinth_elevator.gate_offset_mm,
        LABYRINTH_ELEVATOR_GATE_TRAVEL_MM
    );
}

#[test]
fn sh2_453_retail_mdl_bind_max_y_matches_floor_clip_table() {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data");
    if !base.exists() {
        return;
    }
    let checks = [
        (34, 0x0463, 0x0703, "chr/item/x_handbul.mdl", 10.625_f32),
        (34, 0x0465, 0x0723, "chr/item/x_riflebul.mdl", 7.3125_f32),
        (34, 0x0467, 0x0724, "chr/item/x_shotbul.mdl", 8.0_f32),
        (34, 0x0469, 0x0701, "chr/item/x_firstaid.mdl", 17.375_f32),
        (36, 0x0323, 0x0701, "chr/item/x_firstaid.mdl", 17.375_f32),
    ];
    for (stage_id, flag_id, chr_id, rel, expected_max_y) in checks {
        let bytes = std::fs::read(base.join(rel)).expect("retail pickup mdl exists");
        let model = sh2_assets::formats::mdls::parse_mdl(&bytes).expect("valid retail mdl");
        let bind_max_y = model
            .vertices
            .positions
            .iter()
            .map(|p| p[1])
            .fold(f32::NEG_INFINITY, f32::max);
        assert_eq!(bind_max_y, expected_max_y, "{rel} bind_max_y mismatch");
        assert_eq!(
            crate::campaign::prop_transform::sh2ee_floor_clip_pickup_target_y_mm(
                stage_id, flag_id, chr_id, 0.0, true
            ),
            Some(-bind_max_y)
        );
    }
}
