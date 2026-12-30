//! Deterministic Campaign Integration & Retail-Asset Tests for **SH2-255**:
//! - Maria Companion AI (`0x0105`, `Chacter/m3_maria_sub.c`, `pmaria_anim` `0x00397090`) across
//!   Stages 14 -> 15 -> 16 -> 18 -> 20, `MariaInitOnConnect` (`0x00227e30`) 500 mm placement,
//!   enemy attacks, `0.1x` friendly fire (`MariaCheckDamage` `0x002270d0`), Room S3 resting Maria
//!   (`0x0106`, `flag(186)`), and `PlayerEventMariaDeadly` (`0x00283880`) -> `GameOverFadeOut` +
//!   `SE_GAME_OVER` (`0x3f4`).
//! - Stage 38 Toluca Lake (`cd01`, `sh2pc.exe` `0x0057e5d0`/`0x0057db50`/`0x0057dc70`/`0x0057e690`)
//!   parked at pier -> `demo 76` boarding -> rowing (`DualStick3D`, `SingleStick2D`,
//!   `enable_analog_trigger_rowing`, oar splash SFX `0x3cf1`/`0x3cf2`, `PlayingInfo`) -> `demo 77`
//!   Hotel dock disembark -> Stage 39 (`rr01`) transition + retail `.mdl`/`.anm` asset parsing.

use std::fs;
use std::path::Path;

use glam::Vec3;
use sh2_assets::formats::anm::parse_anm;
use sh2_assets::formats::mdls::parse_mdl;
use sh2_core::ai::creatures::anim::MariaAnimClips;
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::maria::{MariaMainState, MariaState, MARIA_CONNECT_OFFSET_MM};
use sh2_core::boat::{
    BoatRowMode, RowboatControlMode, RowboatInput, FLAG_ENTERED_ROWBOAT, SFX_BOAT_OAR_LEFT,
    SFX_BOAT_OAR_RIGHT,
};
use sh2_core::campaign::{
    boat_anim_frame_range, evaluate_stage_room_npcs, james_boat_anim_frame_range,
    CampaignBoatPhase, CampaignOrchestrator, CampaignPhase, CampaignTickInput, DramaDemoTrigger,
    MariaConnectSync, BOAT_ANM_REL_PATH, BOAT_MDL_REL_PATH, FLAG_LAKE_ARRIVED_HOTEL,
    FLAG_LAKE_BOARDED_BOAT, JAMES_BOAT_ANM_REL_PATH, LAKE_BOAT_HOTEL_PARKED_POS_MM,
    LAKE_BOAT_HOTEL_PARKED_YAW_RAD, LAKE_BOAT_PIER_PARKED_POS_MM, LAKE_BOAT_PIER_PARKED_YAW_RAD,
    LAKE_BOAT_ROW_START_POS_MM, LAKE_BOAT_ROW_START_YAW_RAD, LAKE_JAMES_HOTEL_DISEMBARK_POS_MM,
    LAKE_JAMES_HOTEL_DISEMBARK_YAW_RAD, SE_GAME_OVER, STAGE_LAKE_ID,
};
use sh2_core::combat::CombatArena;
use sh2_core::config::OutdoorStreamingMode;
use sh2_core::event_camera::PostSequenceRestorePolicy;
use sh2_core::events::engine::StageTransitionCommand;
use sh2_core::events::stagemdl::{
    FLAG_MARIA_RESTING_ROOM_S3, MARIA_ROOM_S3_POS_MM, MODEL_KIND_MARIA_RESTING,
};
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

const RETAIL_ROOT: &str = "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2";

/// Drives `CampaignOrchestrator` through `connectMain` until `ActiveGameplay`, returning any
/// `MariaConnectSync` emitted during `ConnectStep::PlacePlayer`.
fn drive_connect_to_gameplay(
    orch: &mut CampaignOrchestrator,
    sim: &mut SimulationCore,
) -> Option<MariaConnectSync> {
    let mut last_maria_sync = None;
    let input = CampaignTickInput::default();
    for _ in 0..32 {
        let eff = orch.step(sim, &input, 1.0 / 60.0);
        if eff.maria_connect_sync.is_some() {
            last_maria_sync = eff.maria_connect_sync;
        }
        if eff.load_room.is_some() {
            orch.notify_room_assets_loaded();
        }
        if matches!(orch.phase, CampaignPhase::ActiveGameplay) {
            break;
        }
    }
    last_maria_sync
}

#[test]
fn sh2_255_maria_flag15_persistence_connect_500mm_and_room_s3_resting() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        14, // Town West / Rosewater Park
        None,
        [1000.0, 0.0, 2000.0],
        std::f32::consts::FRAC_PI_2,
        OutdoorStreamingMode::default(),
        false,
    );

    // Before `flag(15)` is set, room connect emits `MariaConnectSync::Despawn`.
    let sync_before = drive_connect_to_gameplay(&mut orch, &mut sim);
    assert_eq!(sync_before, Some(MariaConnectSync::Despawn));
    assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));

    // Set `flag(152)` (Rosewater Park met) + `flag(15)` (`ACT1_FLAG_MARIA_ACCOMPANYING`):
    // - Entering Stage 15 (Pete's Bowl-O-Rama): `EvStageInit` (`0x00591bd0`) clears `flag(15)` -> `Despawn` (Maria waits outside).
    // - Exiting back to Stage 14 (Town West): `EvStageInit` (`0x00593b3d`) re-sets `flag(15)` -> `SpawnOrTeleport` (Maria rejoins).
    // - Continuing through Stages 16 (Heaven's Night) -> 18 (Hospital 1F) -> 20 (Hospital 3F): `SpawnOrTeleport` persists.
    sim.scenario.flags.set(152, true);
    sim.scenario.flags.set(15, true);
    let mut arena = CombatArena::new();
    for &(dest_stage, dest_pos, dest_yaw, expect_present) in &[
        (15u8, [2000.0f32, 0.0, 3000.0], 0.0f32, false),
        (14u8, [1000.0, 0.0, 2000.0], 0.0, true),
        (
            16u8,
            [500.0, 0.0, -500.0],
            std::f32::consts::FRAC_PI_2,
            true,
        ),
        (18u8, [1200.0, 0.0, 800.0], std::f32::consts::PI, true),
        (
            20u8,
            [3000.0, -100.0, 4000.0],
            -std::f32::consts::FRAC_PI_2,
            true,
        ),
    ] {
        let cur = sim.scenario.current_stage;
        orch.request_transition(
            cur,
            StageTransitionCommand {
                dest_stage,
                dest_pos,
                dest_rot_y: dest_yaw,
                is_connected_stage: false,
                stage_change_mode: 0,
                observation_mode: false,
            },
            None,
        );
        // Step through fade-out + connectMain.
        let mut sync_cmd = None;
        for _ in 0..120 {
            let eff = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
            if eff.maria_connect_sync.is_some() {
                sync_cmd = eff.maria_connect_sync;
            }
            if eff.load_room.is_some() {
                orch.notify_room_assets_loaded();
            }
            if matches!(orch.phase, CampaignPhase::ActiveGameplay) {
                break;
            }
        }
        assert_eq!(sim.scenario.current_stage, u16::from(dest_stage));
        if expect_present {
            assert_eq!(
                sync_cmd,
                Some(MariaConnectSync::SpawnOrTeleport {
                    james_pos: dest_pos,
                    james_yaw: dest_yaw,
                })
            );
            arena
                .ai
                .maria
                .teleport_on_room_connect(Vec3::from_array(dest_pos), dest_yaw);
            let dist = (arena.ai.maria.position - Vec3::from_array(dest_pos)).length();
            assert!(
                (dist - MARIA_CONNECT_OFFSET_MM).abs() < 1e-2,
                "MariaInitOnConnect must place Maria 500mm from James, got {dist}"
            );
        } else {
            assert_eq!(sync_cmd, Some(MariaConnectSync::Despawn));
            arena.ai.maria.reset();
            assert!(!arena.ai.maria.is_present);
        }
    }

    // Room S3 resting Maria (`0x0106`, `flag(186)` on Stage 20):
    sim.scenario.flags.set(15, false);
    sim.scenario.flags.set(FLAG_MARIA_RESTING_ROOM_S3, true);
    let npcs = evaluate_stage_room_npcs(20, &sim.scenario.flags);
    assert_eq!(npcs.len(), 1);
    assert_eq!(npcs[0].chara_kind, MODEL_KIND_MARIA_RESTING);
    assert_eq!(npcs[0].position_mm, MARIA_ROOM_S3_POS_MM);
}

#[test]
fn sh2_255_maria_friendly_fire_enemy_damage_and_death_triggers_game_over() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        14,
        None,
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    sim.scenario.flags.set(15, true);
    let _ = drive_connect_to_gameplay(&mut orch, &mut sim);
    assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));

    // Spawn Maria right in front of James and verify 0.1x friendly fire via `receive_damage`
    // and full enemy damage -> `MariaState::Dead`.
    let mut arena = CombatArena::new();
    arena.ai.maria.spawn(Vec3::new(0.0, 0.0, 500.0), 0.0);
    arena.ai.maria.health = 80.0;
    arena.ai.maria.receive_damage(100.0, true);
    assert!((arena.ai.maria.health - 70.0).abs() < 1e-4);
    arena.ai.maria.main_state = MariaMainState::Stand;
    arena.ai.maria.invuln_timer = 0.0;
    arena.ai.maria.receive_damage(80.0, false);
    assert!(arena.ai.maria.is_fatal_latched());
    assert!(!arena.ai.maria.is_death_anim_finished());
    assert!(arena.ai.maria.is_dead());
    assert_eq!(arena.ai.maria.state, MariaState::Downed);

    // Step Maria's fatal damage clip (`mar_sub_damage` `0x00225690`) to completion before
    // asserting `MariaState::Dead` (`DAT_003c8410 = 2`).
    for _ in 0..180 {
        arena.ai.maria.update(Vec3::ZERO, 0.0, &[], 1.0 / 60.0);
        if arena.ai.maria.is_death_anim_finished() {
            break;
        }
    }
    assert!(arena.ai.maria.is_death_anim_finished());
    assert_eq!(arena.ai.maria.state, MariaState::Dead);

    // Also verify enemy attack & separation wiring doesn't panic with Maria present.
    arena.ai.spawn_enemy(
        EnemySpecies::LyingFigure,
        1,
        Vec3::new(0.0, 0.0, 600.0),
        0.0,
    );
    arena.tick(false, false, false, 1.0 / 60.0);

    // Feed `maria_dead = true` into `CampaignOrchestrator` -> `GameOverFadeOut` + `SE_GAME_OVER` (`0x3f4`).
    let input = CampaignTickInput {
        maria_distance_mm: Some(500.0),
        maria_dead: true,
        ..Default::default()
    };
    let eff = orch.step(&mut sim, &input, 1.0 / 60.0);
    assert!(matches!(orch.phase, CampaignPhase::GameOverFadeOut));
    assert!(eff.sound_effects.contains(&SE_GAME_OVER));
    assert!(eff.clear_message);
}

#[test]
fn sh2_255_stage38_toluca_lake_boat_lifecycle_and_stage39_arrival() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        STAGE_LAKE_ID,
        Some("cd01".to_string()),
        [-5_000.0, 174.62, -99_500.0],
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    let _ = drive_connect_to_gameplay(&mut orch, &mut sim);
    assert_eq!(sim.scenario.current_stage, STAGE_LAKE_ID);

    // 1. Before boarding (`!flag(379)`): boat is parked at starting pier with `BoatSetHeight`
    //    (`sh2pc.exe` `FUN_0053efa0`: `7.38 * 500.0 = 3690.0` mm, `SH2-428`).
    let eff_pier = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    let boat_pier = eff_pier.boat_state.expect("Stage 38 parked boat state");
    assert_eq!(boat_pier.phase, CampaignBoatPhase::ParkedAtPier);
    assert_eq!(
        boat_pier.position_mm,
        [
            LAKE_BOAT_PIER_PARKED_POS_MM[0],
            3_690.0,
            LAKE_BOAT_PIER_PARKED_POS_MM[2],
        ]
    );
    assert_eq!(boat_pier.yaw_rad, LAKE_BOAT_PIER_PARKED_YAW_RAD);

    // 2. Trigger boarding cutscene `demo 76` (`ev_prog[1]` `0x0057db50`) and complete it.
    let mut demo_eff = Default::default();
    orch.start_drama_demo(
        DramaDemoTrigger {
            demo_no: 76,
            demo_id: None,
            post_pos: Some(LAKE_BOAT_ROW_START_POS_MM),
            post_yaw: Some(LAKE_BOAT_ROW_START_YAW_RAD),
            restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        },
        &mut demo_eff,
    );
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert!(sim.scenario.flags.get(FLAG_LAKE_BOARDED_BOAT));
    assert!(sim.scenario.flags.get(FLAG_ENTERED_ROWBOAT));
    assert_eq!(
        sim.scenario.player_position,
        Vec3::from_array(LAKE_BOAT_ROW_START_POS_MM)
    );

    // 3. Rowing phase: step `RowboatController::tick_full` in `SingleStick2D`, `DualStick3D`,
    //    and `enable_analog_trigger_rowing`, verifying forward travel, `PlayingInfo`, and oar SFX.
    let start_pos = sim.rowboat.position;
    let mut saw_oar_sfx = false;
    for tick in 0..180 {
        let input = if tick < 60 {
            RowboatInput {
                left_stick_y: 1.0,
                control_mode: RowboatControlMode::SingleStick2D,
                full_power_mode: true,
                current_boat_anim_id: 0x20,
                ..Default::default()
            }
        } else if tick < 120 {
            let phase = (tick as f32) * 0.25;
            RowboatInput {
                left_stick_x: phase.cos(),
                left_stick_y: phase.sin(),
                right_stick_x: phase.cos(),
                right_stick_y: -phase.sin(),
                control_mode: RowboatControlMode::DualStick3D,
                full_power_mode: true,
                current_boat_anim_id: 0x20,
                ..Default::default()
            }
        } else {
            RowboatInput {
                left_trigger: 1.0,
                right_trigger: 1.0,
                enable_analog_trigger_rowing: true,
                full_power_mode: true,
                current_boat_anim_id: 0x20,
                ..Default::default()
            }
        };
        let out = sim
            .rowboat
            .tick_full(&input, Some(&mut sim.scenario.playing_info), true);
        for ev in &out.oar_events {
            if ev.sfx_id == SFX_BOAT_OAR_LEFT || ev.sfx_id == SFX_BOAT_OAR_RIGHT {
                saw_oar_sfx = true;
            }
        }
    }
    assert!(
        (sim.rowboat.position - start_pos).length() > 500.0,
        "Rowing must move the boat across Toluca Lake"
    );
    assert!(sim.scenario.playing_info.boat_clear_time > 2.5);
    assert!(sim.scenario.playing_info.boat_max_speed > 0.1);
    assert!(saw_oar_sfx, "Rowing must emit 0x3cf1/0x3cf2 oar splash SFX");

    let eff_row = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    assert_eq!(
        eff_row.boat_state.expect("Rowing boat state").phase,
        CampaignBoatPhase::Rowing
    );

    // 4. Hotel dock arrival `demo 77` (`ev_prog[2]` `0x0057dc70`): disembark James & park boat.
    orch.start_drama_demo(
        DramaDemoTrigger {
            demo_no: 77,
            demo_id: None,
            post_pos: Some(LAKE_JAMES_HOTEL_DISEMBARK_POS_MM),
            post_yaw: Some(LAKE_JAMES_HOTEL_DISEMBARK_YAW_RAD),
            restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        },
        &mut demo_eff,
    );
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert!(sim.scenario.flags.get(FLAG_LAKE_ARRIVED_HOTEL));
    assert_eq!(
        sim.scenario.player_position,
        Vec3::from_array(LAKE_JAMES_HOTEL_DISEMBARK_POS_MM)
    );
    let eff_dock = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    let boat_dock = eff_dock.boat_state.expect("Hotel dock parked boat");
    assert_eq!(boat_dock.phase, CampaignBoatPhase::ParkedAtHotelDock);
    assert_eq!(
        boat_dock.position_mm,
        [
            LAKE_BOAT_HOTEL_PARKED_POS_MM[0],
            3_690.0,
            LAKE_BOAT_HOTEL_PARKED_POS_MM[2],
        ]
    );
    assert_eq!(boat_dock.yaw_rad, LAKE_BOAT_HOTEL_PARKED_YAW_RAD);

    // 5. Transition from Stage 38 (`cd01`) -> Stage 39 (`rr01` Lakeview Hotel Garden).
    orch.request_transition(
        STAGE_LAKE_ID,
        StageTransitionCommand {
            dest_stage: 39,
            dest_pos: [-9_560.6, 0.0, -18_665.95],
            dest_rot_y: 0.0,
            is_connected_stage: false,
            stage_change_mode: 0,
            observation_mode: false,
        },
        Some("rr01".to_string()),
    );
    for _ in 0..120 {
        let eff = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        if eff.load_room.is_some() {
            orch.notify_room_assets_loaded();
        }
        if matches!(orch.phase, CampaignPhase::ActiveGameplay) {
            break;
        }
    }
    assert_eq!(sim.scenario.current_stage, 39);
    let eff_hotel = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    assert_eq!(eff_hotel.boat_state, None);
}

#[test]
fn sh2_255_retail_maria_and_boat_assets_match_binary_anim_tables() {
    let root = Path::new(RETAIL_ROOT);
    if !root.exists() {
        return;
    }

    // 1. Companion Maria (`lll_mar.mdl` + `lll_mar.anm`) vs `pmaria_anim` (`0x00397090`)
    let mar_mdl = parse_mdl(&fs::read(root.join("data/chr/mar/lll_mar.mdl")).unwrap()).unwrap();
    let mar_anm = parse_anm(
        &fs::read(root.join("data/chr/mar/lll_mar.anm")).unwrap(),
        mar_mdl.bone_count,
        &mar_mdl.parents,
    )
    .unwrap();
    assert_eq!(MariaAnimClips::STAND.start_frame, 0);
    assert_eq!(MariaAnimClips::STAND.end_frame, 9);
    assert_eq!(MariaAnimClips::WALK.start_frame, 10);
    assert_eq!(MariaAnimClips::WALK.end_frame, 33);
    assert_eq!(MariaAnimClips::RUN.start_frame, 34);
    assert_eq!(MariaAnimClips::RUN.end_frame, 57);
    assert_eq!(MariaAnimClips::TIRED.start_frame, 58);
    assert_eq!(MariaAnimClips::TIRED.end_frame, 77);
    assert_eq!(MariaAnimClips::COWER_PANIC.start_frame, 78);
    assert_eq!(MariaAnimClips::COWER_PANIC.end_frame, 108);
    assert_eq!(MariaAnimClips::FLINCH_DOWNED.start_frame, 204);
    assert_eq!(MariaAnimClips::FLINCH_DOWNED.end_frame, 218);
    assert_eq!(MariaAnimClips::DOWNED_HEAVY.start_frame, 264);
    assert_eq!(MariaAnimClips::DOWNED_HEAVY.end_frame, 293);
    assert!(MariaAnimClips::DOWNED_HEAVY.end_frame < mar_anm.frames.len() as u32);

    // 2. Toluca Lake Rowboat (`boat.mdl` + `boat.anm`) vs `boat_anim` (`0x0039a610`, 474 frames)
    let boat_mdl = parse_mdl(&fs::read(root.join(BOAT_MDL_REL_PATH)).unwrap()).unwrap();
    let boat_anm = parse_anm(
        &fs::read(root.join(BOAT_ANM_REL_PATH)).unwrap(),
        boat_mdl.bone_count,
        &boat_mdl.parents,
    )
    .unwrap();
    let (_, parked_end) = boat_anim_frame_range(None);
    let (_, left_end) = boat_anim_frame_range(Some(BoatRowMode::Left));
    assert!(
        parked_end < boat_anm.frames.len() as u32,
        "boat_anim[4] parked end {} must fit in boat.anm ({} frames)",
        parked_end,
        boat_anm.frames.len()
    );
    assert!(left_end < boat_anm.frames.len() as u32);

    // 3. Seated rowing James (`jms_stg_lake.anm`: 470 frames = 20 base stage frames `0x4e21` +
    // 3 × 150 rowing frames `0x4e24`/`0x4e25`/`0x4e26` matching `BoatPlayerCheckAnime` `0x0010ec40`
    // and `sh2pc.exe` `0x008cc708..0x008cc738`)
    let jms_mdl = parse_mdl(&fs::read(root.join("data/chr/jms/hhh_jms.mdl")).unwrap()).unwrap();
    let jms_boat_anm = parse_anm(
        &fs::read(root.join(JAMES_BOAT_ANM_REL_PATH)).unwrap(),
        jms_mdl.bone_count,
        &jms_mdl.parents,
    )
    .unwrap();
    let (_, james_left_end) = james_boat_anim_frame_range(BoatRowMode::Left);
    assert_eq!(jms_boat_anm.frames.len(), 470);
    assert!(james_left_end < jms_boat_anm.frames.len() as u32);
}
