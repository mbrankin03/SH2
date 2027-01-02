//! 1:1 PS2/PC parity tests for `SH2-364` and `SH2-365`:
//!
//! - `SH2-364` Item 1: Melee wall-bounce ("dink") recoil difficulty gate (`SLUS_202.28`
//!   `Chacter/m3_play.c:1348-1429`, `sh2pc.exe` `0x005355b6`) and interactive/event wall
//!   `_CL_HITPOLY_PLANE` `+0x02` (`wall_id != 0`) wiring (`shBattleGetResult` `0x001233a0`,
//!   `FUN_00544f90` `0x00544f90`).
//! - `SH2-364` Item 2: Dormant `MknState::Event` Mannequin (`ap30` Room 205) stand-up clip `0x17`
//!   (`471..=514`) and wake SFX `0x30d9..=0x30dc` (`enMKNCtrlMannequin2` `0x00153e40`,
//!   `sh2pc.exe` `FUN_004a8be0(2, 1)`).
//! - `SH2-365` Item 1: `EvSubItemGetAndAnim` (`0x001ac470` / `0x004a2440`) live crouch/pause/SFX/
//!   restart/finish lifecycle for Stage 9 `#3` (`ap104` Fire-Escape Key) and Stage 12 `#4` (`ap26`
//!   Canned Juice).
//! - `SH2-365` Item 2: `ap10` stairwell entry `.cld` floor grounding + `vcGetNearestNEAR_ROAD_DATA`
//!   (`0x001988b0`, `view/vc_main.c:1791`) `<=` tie-breaking selecting 2F `rec[6]` without panning
//!   upward from 1F `rec[2]`.

use std::path::PathBuf;

use glam::Vec3;
use sh2_assets::formats::cam::parse_cam;
use sh2_assets::formats::cld::{parse_cld, HitPolyPlane};
use sh2_core::ai::creatures::anim::CreatureAnimStateKind;
use sh2_core::ai::creatures::mannequin::{MannequinController, MknState};
use sh2_core::ai::creatures::StagePlace;
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::ai::{ActiveEnemy, EnemyActor};
use sh2_core::collision::CollisionWorld;
use sh2_core::combat::attack_list::SE_PLANK_WALL_HIT;
use sh2_core::combat::{CombatArena, CombatInputSnapshot, CombatMode, WeaponGrip};
use sh2_core::config::RiddleDifficulty;
use sh2_core::cutaway::CutawayOverlayEngine;
use sh2_core::events::engine::PlayerAnimSignal;
use sh2_core::events::stage_programs::PickupAnimContext;
use sh2_core::events::sub::{ANIM_ID_PICKUP_CROUCH, SE_ID_ITEM_GET};
use sh2_core::events::{EventFlags, PuzzleState, StageProgramRunner, PROG_KEY_A};
use sh2_core::inventory::InventoryManager;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

fn retail_bg_path(rel: &str) -> Option<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.parent()?.parent()?;
    let p = workspace_root
        .join("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip")
        .join("Silent Hill 2")
        .join("data")
        .join("bg")
        .join(rel);
    p.exists().then_some(p)
}

fn make_wall_world(wall_id: u16) -> CollisionWorld {
    let mut world = CollisionWorld::new();
    // Vertical wall directly ahead of James at Z = +400 mm spanning X in [-1000, 1000], Y in [-2500, 200].
    world.raw_walls.push(HitPolyPlane {
        kind: 1,
        shape: 1,
        wall_id,
        weight: 0,
        material: 0,
        flg: 0,
        p: [
            [-1000.0, 200.0, 400.0, 1.0],
            [-1000.0, -2500.0, 400.0, 1.0],
            [1000.0, -2500.0, 400.0, 1.0],
            [1000.0, 200.0, 400.0, 1.0],
        ],
    });
    world
}

fn swing_plank_into_wall(difficulty: DifficultyLevel, wall_id: u16) -> (CombatArena, bool, bool) {
    let mut arena = CombatArena::new();
    arena.ai.enemies.clear();
    arena.ai.difficulty = difficulty;
    arena.player.weapon = WeaponGrip::WoodenPlank;
    arena.player_position = Vec3::ZERO;
    arena.player_yaw = 0.0; // Facing +Z toward wall at Z = +400 mm
    let world = make_wall_world(wall_id);
    let ready = CombatInputSnapshot {
        ready_held: true,
        difficulty: difficulty.as_index() as u8,
        ..Default::default()
    };
    for _ in 0..30 {
        arena.tick_with_collision_input(ready, Some(&world), 1.0 / 60.0);
        if arena.player.mode == CombatMode::Ready {
            break;
        }
    }
    let mut saw_rumble = false;
    let mut saw_event_wall = false;

    // Press Action while Ready to initiate wooden plank horizontal swing.
    arena.tick_with_collision_input(
        CombatInputSnapshot {
            action_pressed: true,
            action_held: true,
            ..ready
        },
        Some(&world),
        1.0 / 60.0,
    );
    saw_rumble |= arena.wall_hit_rumble_pending;
    saw_event_wall |= arena.event_wall_hit_active;
    // Advance through the swing hit window (`frames 5..=14` @ 30 Hz) until wall contact.
    for _ in 0..60 {
        arena.tick_with_collision_input(ready, Some(&world), 1.0 / 60.0);
        saw_rumble |= arena.wall_hit_rumble_pending;
        saw_event_wall |= arena.event_wall_hit_active;
        if arena.player.mode == CombatMode::Rebound {
            break;
        }
    }
    (arena, saw_rumble, saw_event_wall)
}

#[test]
fn sh2_364_melee_wall_rebound_difficulty_gate_and_event_wall_id_wiring() {
    // 1. Static wall (`wall_id == 0`) on Normal (`diff == 2`): rumble only, NO rebound/clank
    //    (`SLUS_202.28` `m3_play.c:1348-1429`, `sh2pc.exe` `0x005355b6`).
    let (normal_static, saw_rumble, saw_event_wall) =
        swing_plank_into_wall(DifficultyLevel::Normal, 0);
    assert!(
        saw_rumble,
        "Static wall hit on Normal must still trigger heavy rumble (DAT_003c8379 = 4)"
    );
    assert!(!saw_event_wall);
    assert_ne!(
        normal_static.player.mode,
        CombatMode::Rebound,
        "Static wall on Normal must NOT trigger rebound (Hard-only 1:1 parity)"
    );

    // 2. Static wall (`wall_id == 0`) on Hard (`diff == 3`): triggers rebound + plank clank SFX.
    let (hard_static, _, _) = swing_plank_into_wall(DifficultyLevel::Hard, 0);
    assert_eq!(hard_static.player.mode, CombatMode::Rebound);
    assert_eq!(hard_static.player.pending_sfx, Some(SE_PLANK_WALL_HIT));

    // 3. Interactive/event wall (`wall_id != 0`) on Normal (`diff == 2`): triggers rebound + clank
    //    SFX via `EyeRayHit::wall_id` -> `event_wall_hit_active` (`sh2pc.exe` `FUN_00544f90` / `FUN_00545380`).
    let (mut normal_event, _, saw_event) = swing_plank_into_wall(DifficultyLevel::Normal, 7);
    assert!(saw_event);
    assert_eq!(normal_event.player.mode, CombatMode::Rebound);
    assert_eq!(normal_event.player.pending_sfx, Some(SE_PLANK_WALL_HIT));

    // 4. Regression: after rebounding off an event wall (`wall_id = 7`), a subsequent swing into
    //    a static wall (`wall_id = 0`) on Normal MUST clear `event_wall_hit_active` and NOT rebound
    //    (`shBattleInitAttackQueue` `0x00123720` + `shBattleGetResult` `0x001233a0`).
    let static_world = make_wall_world(0);
    let ready = CombatInputSnapshot {
        ready_held: true,
        difficulty: DifficultyLevel::Normal.as_index() as u8,
        ..Default::default()
    };
    for _ in 0..90 {
        normal_event.tick_with_collision_input(ready, Some(&static_world), 1.0 / 60.0);
        if normal_event.player.mode == CombatMode::Ready {
            break;
        }
    }
    assert_eq!(normal_event.player.mode, CombatMode::Ready);
    normal_event.player.pending_sfx = None;
    normal_event.tick_with_collision_input(
        CombatInputSnapshot {
            action_pressed: true,
            action_held: true,
            ..ready
        },
        Some(&static_world),
        1.0 / 60.0,
    );
    let mut saw_second_rebound = false;
    for _ in 0..60 {
        normal_event.tick_with_collision_input(ready, Some(&static_world), 1.0 / 60.0);
        if normal_event.player.mode == CombatMode::Rebound {
            saw_second_rebound = true;
        }
    }
    assert!(!normal_event.event_wall_hit_active);
    assert!(
        !saw_second_rebound,
        "Static wall after an event wall must NOT inherit event_wall_hit_active on Normal"
    );
}

#[test]
fn sh2_364_cld_parser_preserves_plane_wall_id_offset_0x02() {
    // Minimal valid 372-byte `_CL_CLDHEADER` + one 80-byte `_CL_HITPOLY_PLANE` with `+0x02 = 0x002a`.
    let mut buf = vec![0u8; 372 + 80];
    buf[12..16].copy_from_slice(&80i32.to_le_bytes()); // b1size (wld) = 80
    buf[0x164..0x168].copy_from_slice(&372u32.to_le_bytes()); // wldofs = 372
    buf[372] = 1; // kind = 1
    buf[373] = 1; // shape = 1 (quad)
    buf[374..376].copy_from_slice(&0x002au16.to_le_bytes()); // +0x02 wall_id = 42
    let cld = parse_cld(&buf).expect("synthetic .cld parses cleanly");
    assert_eq!(cld.raw_walls.len(), 1);
    assert_eq!(cld.raw_walls[0].wall_id, 0x002a);
}

#[test]
fn sh2_364_mannequin_event_wake_plays_standup_clip_and_wake_sfx() {
    let mut arena = CombatArena::new();
    arena.ai.enemies.clear();
    arena.ai.difficulty = DifficultyLevel::Normal;
    let mkn = MannequinController::new_with_subtype(
        1,
        Vec3::new(-20_045.0, 0.0, 21_047.0),
        0.0,
        DifficultyLevel::Normal,
        9, // `MknState::Event` (Room 205 `ap30`)
        StagePlace::Default,
    );
    assert_eq!(mkn.state, MknState::Event);
    arena
        .ai
        .enemies
        .push(EnemyActor::new(ActiveEnemy::Mannequin(mkn)));
    arena.ai.enemies[0].is_sleeping = true;

    // Trigger Stage 7 #14 Room 205 Flashlight wake (`FUN_004a8be0(2, 1)`).
    arena.ai.apply_enemy_wake_kind(2, 1);
    assert!(!arena.ai.enemies[0].is_sleeping);
    match &arena.ai.enemies[0].controller {
        ActiveEnemy::Mannequin(m) => {
            assert_eq!(
                m.state,
                MknState::Event,
                "Must remain in MknState::Event to play stand-up clip 0x17 instead of snapping to Chase"
            );
            assert!(m.event_triggered);
        }
        _ => panic!("expected Mannequin"),
    }

    // Step 1 tick: transitions `sub_state 1 -> 2`, plays stand-up clip `0x17` (`Recovery`,
    // frames `471..=514`), and emits wake SFX `0x30d9..=0x30dc`.
    arena.player_position = Vec3::new(-20_045.0, 0.0, 20_000.0);
    arena.tick_with_collision_input(CombatInputSnapshot::default(), None, 1.0 / 60.0);
    let wake_sfx = arena
        .pending_enemy_sfx
        .iter()
        .find(|ev| (0x30d9..=0x30dc).contains(&ev.se_id))
        .map(|ev| ev.se_id)
        .expect("Mannequin wake must emit enSoundCall 0x30d9..=0x30dc");
    assert!(
        (0x30d9..=0x30dc).contains(&wake_sfx),
        "Expected wake SFX in 0x30d9..=0x30dc, got 0x{wake_sfx:04x}"
    );
    match &arena.ai.enemies[0].controller {
        ActiveEnemy::Mannequin(m) => {
            assert_eq!(m.state, MknState::Event);
            assert_eq!(m.sub_state, 2);
            assert_eq!(m.anim.state(), CreatureAnimStateKind::Recovery);
            assert_eq!(m.anim.current_clip().start_frame, 471);
            assert_eq!(m.anim.current_clip().end_frame, 514);
        }
        _ => panic!("expected Mannequin"),
    }

    // Advance ~3.5 seconds so the 44-frame stand-up clip completes -> `MknState::Precaution` (or `Chase`).
    for _ in 0..210 {
        arena.tick_with_collision_input(CombatInputSnapshot::default(), None, 1.0 / 60.0);
    }
    match &arena.ai.enemies[0].controller {
        ActiveEnemy::Mannequin(m) => {
            assert_ne!(
                m.state,
                MknState::Event,
                "Mannequin must exit MknState::Event once stand-up clip finishes"
            );
            assert!(!m.stats.no_damage);
        }
        _ => panic!("expected Mannequin"),
    }
}

#[test]
fn sh2_365_fire_escape_key_and_canned_juice_crouch_pause_sfx_and_finish() {
    // --- A. Stage 9 #3 (`ap104` Fire-Escape Key, `item 30`, `chara 0x0732`, `Y = -3.4 mm`) ---
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::new();
    let mut puzzle = PuzzleState::new();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();

    runner.start(9, 3, 0);
    // Tick 1: starts crouch `0x4e21`, locks player, does NOT display message or grant item before frame 9.
    runner.set_pickup_anim_context(PickupAnimContext {
        player_y: 0.0,
        anim_success_frame: false,
        anim_ended: false,
        live_sim: true,
        ..PickupAnimContext::default()
    });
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
    assert_eq!(
        runner.take_player_pickup_anim(),
        Some(ANIM_ID_PICKUP_CROUCH)
    );
    assert_eq!(runner.active_message_id(), None);
    assert!(runner.sound_effects().is_empty());
    assert!(!inv.has_item(30));

    // Tick 2: reaches frame 9 (`anim_success_frame = true`) -> Pause + msg 2 + `SE_ID_ITEM_GET` (`0x2b21`).
    runner.set_pickup_anim_context(PickupAnimContext {
        player_y: 0.0,
        anim_success_frame: true,
        anim_ended: false,
        live_sim: true,
        ..PickupAnimContext::default()
    });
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
    assert_eq!(
        runner.take_player_anim_signal(),
        Some(PlayerAnimSignal::Pause)
    );
    assert_eq!(runner.active_message_id(), Some(2));
    assert_eq!(runner.sound_effects(), &[SE_ID_ITEM_GET]);

    // Tick 3: dismiss message -> grants key, deletes `0x0732`, emits Restart, stays locked until frame 19!
    assert!(runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Easy,
    ));
    assert!(inv.has_item(30));
    assert_eq!(runner.take_deleted_item_model(), Some(0x0732));
    assert_eq!(
        runner.take_player_anim_signal(),
        Some(PlayerAnimSignal::Restart)
    );
    assert!(runner.is_running());
    assert!(runner.is_player_locked());

    // Tick 4 & 5: crouch animation finishes (`anim_ended = true`) -> step `8 -> 0xb` -> completes + sets Easy flag 1656.
    runner.set_pickup_anim_context(PickupAnimContext {
        player_y: 0.0,
        anim_success_frame: true,
        anim_ended: true,
        live_sim: true,
        ..PickupAnimContext::default()
    });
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
    assert!(!runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Easy,
    ));
    assert!(!runner.is_player_locked());
    assert!(flags.get(1656));

    // --- B. Stage 12 #4 (`ap26` Canned Juice, `item 49`, `chara 0x072d`, `Y = -30.0 mm`) ---
    runner.start(12, 4, 0);
    runner.set_pickup_anim_context(PickupAnimContext {
        player_y: 0.0,
        anim_success_frame: false,
        anim_ended: false,
        live_sim: true,
        ..PickupAnimContext::default()
    });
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
    assert_eq!(
        runner.take_player_pickup_anim(),
        Some(ANIM_ID_PICKUP_CROUCH),
        "Canned Juice at Y = -30 mm (player_y - item_y = 30 < 100 mm) must play crouch 0x4e21"
    );
}

#[test]
fn sh2_365_ap10_stairwell_camera_tiebreak_and_floor_grounding_selects_2f_rec6() {
    let Some(cam_path) = retail_bg_path("ap/ap10.cam") else {
        return;
    };
    let Some(cld_path) = retail_bg_path("ap/ap10.cld") else {
        return;
    };
    let cam = parse_cam(&std::fs::read(cam_path).expect("read ap10.cam")).expect("parse ap10.cam");
    let cld = parse_cld(&std::fs::read(cld_path).expect("read ap10.cld")).expect("parse ap10.cld");

    // 1. At exact 1F/2F overlap Y = -1600 (`rec[2]` sw_hy=[50, -1600], `rec[6]` sw_hy=[-1550, -3000]):
    //    `vcGetNearestNEAR_ROAD_DATA` (`0x001988b0`, `<=`) must select later 2F `rec[6]`.
    let active = cam
        .find_active_record([-60_210.0, -1600.0, -21_765.0], 0.0)
        .expect("active ap10 record");
    assert_eq!(active.lim_sw.min_hy, -1550.0);
    assert_eq!(active.lim_sw.max_hy, -3000.0);

    // 2. `SimulationCore::ground_player_and_reset_cameras_on_room_load()` grounds Y to `ap10.cld`
    //    2F floor (~ -1610 mm) and snaps directly to `rec[6]` with zero upward pan on tick 1.
    let mut sim = SimulationCore::new(ScenarioKind::default());
    sim.collision = CollisionWorld::from_cld(&cld);
    sim.camera.cam_file = Some(cam);
    sim.snap_player_transform(Vec3::new(-60_210.0, -1600.0, -21_765.0), 0.0);
    sim.ground_player_and_reset_cameras_on_room_load();

    assert!(
        (sim.scenario.player_position.y - (-1610.0)).abs() < 25.0,
        "Expected ap10 2F floor near -1610 mm, got {}",
        sim.scenario.player_position.y
    );
    assert_eq!(sim.camera.active_road_index, Some(6));
    let initial_eye_y = sim.camera.curr_snapshot.eye.y;
    sim.camera
        .tick(sim.scenario.player_position, 0.0, 0.0, 1.0 / 60.0);
    assert_eq!(sim.camera.active_road_index, Some(6));
    assert!(
        (sim.camera.curr_snapshot.eye.y - initial_eye_y).abs() < 10.0,
        "Camera must not pan upward from 1F on tick 1 (initial_y={initial_eye_y}, tick1_y={})",
        sim.camera.curr_snapshot.eye.y
    );
}
