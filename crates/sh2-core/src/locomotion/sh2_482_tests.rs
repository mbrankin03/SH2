//! Deterministic golden-vector and live `SimulationCore` parity tests for `SH2-482`:
//! 1. Live `wall_head_hit`, `wall_normal_dot`, and `wall_ahead` probing across all 3
//!    `prepare_locomotion_for_camera()` builders, plus Maria `750.0` mm vs James `900.0` mm ray length.
//! 2. 2D James `WallF` offset-flip parity (`lower_wall_f_2d` `0x001132c0` / `FUN_00547eb0` `0x00547eb0`)
//!    vs 3D (`lower_wall_f_3d` `0x0011a170` / `FUN_0054e310` `0x0054e310`) and variable-`dt` frame-4 crossing.
//! 3. Playable Maria (`0x10e`) footstep & upper-body SFX dispatch (`FUN_0054b590` `0x0054b590`,
//!    `FUN_00549500` `0x00549500`, `FUN_005498b0` `0x005498b0`).

use std::f32::consts::{FRAC_PI_2, PI};

use glam::Vec3;
use sh2_assets::formats::cld::HitPolyPlane;

use super::*;
use crate::collision::{CollisionWorld, PLAYER_STRAIGHT_LINE_LEN_MARIA_MM};
use crate::input::ControlScheme;
use crate::modern_camera::GameplayCameraMode;
use crate::scenario::ScenarioKind;
use crate::simulation::SimulationCore;

fn make_wall_world_z(wall_z: f32, y_top: f32, y_bottom: f32) -> CollisionWorld {
    let mut world = CollisionWorld::new();
    world.raw_walls.push(HitPolyPlane {
        kind: 1,
        shape: 1,
        wall_id: 0,
        weight: 0,
        material: 0,
        flg: 0,
        p: [
            [-5000.0, y_top, wall_z, 1.0],
            [5000.0, y_top, wall_z, 1.0],
            [5000.0, y_bottom, wall_z, 1.0],
            [-5000.0, y_bottom, wall_z, 1.0],
        ],
    });
    world
}

fn setup_sim_facing_wall(
    kind: ScenarioKind,
    wall_z: f32,
    mode: GameplayCameraMode,
    scheme: ControlScheme,
    ready_weapon: bool,
    modern_fps: bool,
) -> SimulationCore {
    let mut sim = SimulationCore::new(kind);
    sim.collision = make_wall_world_z(wall_z, -2500.0, 200.0);
    sim.modern_camera.active_mode = mode;
    sim.modern_camera.enable_modern_fps_aiming = modern_fps;
    sim.input.set_control_scheme(scheme);
    sim.input.state.ready_weapon_pressed = ready_weapon;
    sim.snap_player_transform(Vec3::ZERO, 0.0);
    sim.modern_camera.reset_to_player(
        sim.scenario.character,
        Vec3::ZERO,
        0.0,
        &sim.camera.curr_snapshot,
    );
    sim.camera.curr_snapshot.eye = Vec3::new(0.0, -1000.0, -2500.0);
    sim.camera.curr_snapshot.target = Vec3::new(0.0, -1000.0, 0.0);
    sim.input.state.left_stick_y = 1.0;
    sim.input.state.is_running = true;
    sim.locomotion.enter_state(LocomotionState::Run2);
    sim.locomotion.speed_mps = 3.5;
    sim
}

#[test]
fn sh2_482_wall_probe_uses_maria_750mm_vs_james_900mm_and_head_y_minus_830() {
    // Wall at Z = 820 mm lies beyond playable Maria's 750 mm ray (`FUN_00536dd0` `0x443b8000`)
    // but within James's 900 mm ray (`0x44610000`).
    let world = make_wall_world_z(820.0, -2500.0, 200.0);
    let base_query = WallProbeQuery {
        player_pos: Vec3::ZERO,
        player_yaw: 0.0,
        camera_yaw: 0.0,
        stick_x: 0.0,
        stick_y: 1.0,
        strafe_left: false,
        strafe_right: false,
        is_tank: true,
        is_playable_maria: false,
        current_state: LocomotionState::Run2,
        current_direction_offset: 0.0,
    };

    let james_probe = probe_locomotion_wall(&world, base_query);
    assert!(james_probe.wall_head_hit);
    assert!(james_probe.wall_normal_dot <= WALL_F_NORMAL_DOT_THRESHOLD);
    assert!(!james_probe.wall_ahead);

    let maria_query = WallProbeQuery {
        is_playable_maria: true,
        ..base_query
    };
    let maria_probe = probe_locomotion_wall(&world, maria_query);
    assert!(
        !maria_probe.wall_head_hit,
        "Maria ray ({PLAYER_STRAIGHT_LINE_LEN_MARIA_MM} mm) must not reach Z=820 mm"
    );

    // Wall at Z = 200 mm (< 250 mm) sets wall_ahead = true for both.
    let close_world = make_wall_world_z(200.0, -2500.0, 200.0);
    assert!(probe_locomotion_wall(&close_world, base_query).wall_ahead);
    assert!(probe_locomotion_wall(&close_world, maria_query).wall_ahead);

    // Wall strictly below head_y = -830 mm (y_top = -600 mm) must NOT set wall_head_hit.
    let low_world = make_wall_world_z(500.0, -600.0, 200.0);
    assert!(!probe_locomotion_wall(&low_world, base_query).wall_head_hit);
}

#[test]
fn sh2_482_sim_bridge_wires_wall_probe_across_all_three_builders() {
    let dt = 1.0 / 60.0;
    let wall_z = 600.0;

    for (label, mode, scheme, ready_weapon, modern_fps) in [
        (
            "modern_fps_strafe",
            GameplayCameraMode::FirstPerson,
            ControlScheme::AnalogDirectional,
            false,
            true,
        ),
        (
            "body_locked_strafe",
            GameplayCameraMode::OverTheShoulder,
            ControlScheme::AnalogDirectional,
            true,
            false,
        ),
        (
            "classic_ps2_tank",
            GameplayCameraMode::ClassicPs2Rail,
            ControlScheme::Tank,
            false,
            false,
        ),
        (
            "classic_ps2_2d",
            GameplayCameraMode::ClassicPs2Rail,
            ControlScheme::AnalogDirectional,
            false,
            false,
        ),
    ] {
        let mut sim_j = setup_sim_facing_wall(
            ScenarioKind::LetterFromSilentHeaven,
            wall_z,
            mode,
            scheme,
            ready_weapon,
            modern_fps,
        );
        let (j_in, j_tank) = sim_j.prepare_locomotion_for_camera();
        assert!(j_in.wall_head_hit, "{label}: James missing wall_head_hit");
        assert!(
            j_in.wall_normal_dot <= WALL_F_NORMAL_DOT_THRESHOLD,
            "{label}: James normal_dot {}",
            j_in.wall_normal_dot
        );
        assert!(
            !j_in.wall_ahead,
            "{label}: Z=600 mm must not set wall_ahead"
        );
        let j_out = sim_j
            .locomotion
            .update(&j_in, &mut sim_j.scenario.player_yaw, dt, j_tank);
        assert_eq!(j_out.state, LocomotionState::WallF, "{label}: James WallF");

        let mut sim_m = setup_sim_facing_wall(
            ScenarioKind::BornFromAWish,
            wall_z,
            mode,
            scheme,
            ready_weapon,
            modern_fps,
        );
        let (m_in, m_tank) = sim_m.prepare_locomotion_for_camera();
        assert!(m_in.wall_head_hit, "{label}: Maria missing wall_head_hit");
        let m_out = sim_m
            .locomotion
            .update(&m_in, &mut sim_m.scenario.player_yaw, dt, m_tank);
        assert_eq!(m_out.state, LocomotionState::WallF);
        for _ in 0..18 {
            let (step_in, step_tank) = sim_m.prepare_locomotion_for_camera();
            sim_m
                .locomotion
                .update(&step_in, &mut sim_m.scenario.player_yaw, dt, step_tank);
        }
        assert_eq!(
            sim_m.locomotion.speed_mps, 0.0,
            "{label}: playable Maria must skip WallF recoil"
        );
    }

    // Live `SimulationCore::tick()` exits `WallF` cleanly back to `Stand` once `WALL_F` completes.
    let mut sim = setup_sim_facing_wall(
        ScenarioKind::LetterFromSilentHeaven,
        wall_z,
        GameplayCameraMode::ClassicPs2Rail,
        ControlScheme::Tank,
        false,
        false,
    );
    sim.tick();
    assert_eq!(sim.locomotion.state, LocomotionState::WallF);
    for _ in 0..80 {
        sim.tick();
    }
    assert_ne!(sim.locomotion.state, LocomotionState::WallF);
}

#[test]
fn sh2_482_2d_james_wall_f_preserves_offset_and_moves_along_yaw() {
    let dt = 1.0 / 60.0;
    for prev in [
        LocomotionState::Run2,
        LocomotionState::StrafeLeftRun,
        LocomotionState::StrafeRightRun,
    ] {
        // 2D (`lower_wall_f_2d` `0x001132c0` / `FUN_00547eb0` `0x00547eb0`): no offset flip,
        // and `FUN_00548fa0` translates along `current_yaw`.
        let mut ctrl_2d = PlayerLocomotionController::new();
        ctrl_2d.state = prev;
        ctrl_2d.enter_state(LocomotionState::WallF);
        ctrl_2d.speed_mps = 3.2;
        ctrl_2d.direction_offset = 0.25;
        let mut yaw_2d = 0.0f32;
        let mut last_out_2d = None;
        for _ in 0..15 {
            last_out_2d = Some(ctrl_2d.update(&LocomotionInput::default(), &mut yaw_2d, dt, false));
        }
        assert!((ctrl_2d.direction_offset - 0.25).abs() < 1e-5);
        let out_2d = last_out_2d.unwrap();
        assert!(out_2d.delta_position.z > 0.0 && out_2d.delta_position.x.abs() < 1e-4);

        // 3D (`lower_wall_f_3d` `0x0011a170` / `FUN_0054e310` `0x0054e310`): flips offset on frames 5..=9.
        let mut ctrl_3d = PlayerLocomotionController::new();
        ctrl_3d.state = prev;
        ctrl_3d.enter_state(LocomotionState::WallF);
        ctrl_3d.speed_mps = 3.2;
        let mut yaw_3d = 0.0f32;
        for _ in 0..15 {
            ctrl_3d.update(&LocomotionInput::default(), &mut yaw_3d, dt, true);
        }
        let expected_3d = match prev {
            LocomotionState::StrafeLeftRun => FRAC_PI_2,
            LocomotionState::StrafeRightRun => -FRAC_PI_2,
            _ => -PI,
        };
        assert!((ctrl_3d.direction_offset - expected_3d).abs() < 1e-5);
    }
}

#[test]
fn sh2_482_wall_f_variable_dt_zeroes_speed_when_crossing_frame_4() {
    for &dt in &[1.0_f32 / 60.0, 1.0_f32 / 30.0, 0.05_f32] {
        let mut ctrl = PlayerLocomotionController::new();
        ctrl.state = LocomotionState::Run2;
        ctrl.enter_state(LocomotionState::WallF);
        ctrl.speed_mps = 3.8;
        let mut yaw = 0.0f32;
        let mut saw_zero = false;
        let mut max_recoil = 0.0f32;
        for _ in 0..20 {
            ctrl.update(&LocomotionInput::default(), &mut yaw, dt, true);
            if ctrl.speed_mps == 0.0 {
                saw_zero = true;
            } else if saw_zero {
                max_recoil = max_recoil.max(ctrl.speed_mps);
            }
        }
        assert!(saw_zero, "dt={dt}: WallF must zero speed at frame 4");
        assert!(max_recoil > 0.0 && max_recoil <= 1.2 + 1e-5);
    }

    // Jump directly across frame 4 (`3.5 -> 5.6`, skipping integer `4`).
    let mut ctrl = PlayerLocomotionController::new();
    ctrl.state = LocomotionState::Run2;
    ctrl.enter_state(LocomotionState::WallF);
    ctrl.speed_mps = 3.8;
    let mut yaw = 0.0f32;
    ctrl.update(&LocomotionInput::default(), &mut yaw, 3.5 / 30.0, true);
    ctrl.update(&LocomotionInput::default(), &mut yaw, 2.1 / 30.0, true);
    assert_eq!(ctrl.speed_mps, 3.8);
    ctrl.update(&LocomotionInput::default(), &mut yaw, 1.0 / 30.0, true);
    assert_eq!(ctrl.speed_mps, 0.0);
    ctrl.update(&LocomotionInput::default(), &mut yaw, 1.0 / 30.0, true);
    assert!((ctrl.speed_mps - (5.0 / 30.0)).abs() < 1e-5);
}

#[test]
fn sh2_482_maria_lower_footstep_and_cld_switch_golden_vectors() {
    assert_eq!(
        dispatch_player_footstep_sfx(true),
        PlayerFootstepDispatch::Maria
    );
    assert_eq!(
        dispatch_player_footstep_sfx(false),
        PlayerFootstepDispatch::James
    );

    let expected_cld: [(u32, u16); 13] = [
        (0, 0x4a57),
        (1, 0x4a5b),
        (2, 0x4a58),
        (3, 0x4a57),
        (4, 0x4a57),
        (5, 0x4a5e),
        (6, 0x4a5d),
        (7, 0x4a5c),
        (8, 0x4a59),
        (9, 0x4a57),
        (10, 0x4a5a),
        (11, 0x4a57),
        (12, 0x4a57),
    ];
    for (cld_mat, se_id) in expected_cld {
        assert_eq!(maria_footstep_se_id_for_cld_material(cld_mat), se_id);
    }

    assert_eq!(maria_wall_f_foot_slots(LocomotionState::Run2), [1, 2, 1, 2]);
    assert_eq!(
        maria_wall_f_foot_slots(LocomotionState::StrafeLeftRun),
        [2, 1, 1, 2]
    );
    assert_eq!(
        maria_wall_f_foot_slots(LocomotionState::StrafeRightRun),
        [1, 2, 2, 1]
    );
    let wf_sched = maria_lower_footstep_schedule(LocomotionState::WallF, LocomotionState::Run3);
    assert_eq!(
        wf_sched.map(|s| s.map(|v| (v.frame, v.foot, v.volume))),
        [
            Some((1, 1, 0.9)),
            Some((3, 2, 0.8)),
            Some((12, 1, 0.6)),
            Some((16, 2, 0.4)),
        ]
    );

    // Live Maria WallF fires exactly at frames 1, 3, 12, 16 with volumes [0.9, 0.8, 0.6, 0.4].
    let mut maria = PlayerLocomotionController::new();
    maria.state = LocomotionState::Run2;
    maria.enter_state(LocomotionState::WallF);
    maria.speed_mps = 3.2;
    let mut yaw = 0.0f32;
    let m_in = LocomotionInput {
        is_playable_maria: true,
        ..Default::default()
    };
    let vols: Vec<f32> = (0..38)
        .filter_map(|_| {
            let out = maria.update(&m_in, &mut yaw, 1.0 / 60.0, true);
            out.footstep_triggered.then_some(out.footstep_volume)
        })
        .collect();
    assert_eq!(vols, vec![0.9, 0.8, 0.6, 0.4]);

    // Maria ignores Great Knife heel-strike frames [3, 14] and uses standard [5, 17].
    let (mut maria_gk, mut james_gk) = (
        PlayerLocomotionController::new(),
        PlayerLocomotionController::new(),
    );
    let (mut m_yaw, mut j_yaw) = (0.0f32, 0.0f32);
    let gk_m = LocomotionInput {
        stick_y: 1.0,
        is_great_knife: true,
        is_playable_maria: true,
        ..Default::default()
    };
    let gk_j = LocomotionInput {
        is_playable_maria: false,
        ..gk_m
    };
    let m_first = (0..60).find(|_| {
        maria_gk
            .update(&gk_m, &mut m_yaw, 1.0 / 60.0, true)
            .footstep_triggered
    });
    let j_first = (0..60).find(|_| {
        james_gk
            .update(&gk_j, &mut j_yaw, 1.0 / 60.0, true)
            .footstep_triggered
    });
    assert!(m_first.unwrap() > j_first.unwrap());
}

#[test]
fn sh2_482_maria_upper_sfx_dispatch_golden_vectors() {
    let q = |state, raw_cld_material| MariaUpperSfxQuery {
        state,
        raw_cld_material,
    };
    assert_eq!(
        maria_upper_sfx_events(q(MariaUpperSfxState::Tired, 0)).map(|e| e.map(|v| (
            v.se_id,
            v.frame,
            v.volume,
            v.sets_loud_flag
        ))),
        [Some((0x4a5f, 1, 0.3, false)), None]
    );
    for (mat, se_id) in [(7, 0x2b1b), (9, 0x2b1c), (11, 0x2b1c), (0, 0x2b1a)] {
        let ev = maria_upper_sfx_events(q(MariaUpperSfxState::WallF, mat))[0].unwrap();
        assert_eq!((ev.se_id, ev.frame, ev.sets_loud_flag), (se_id, 4, false));
    }
    for (mat, se_id) in [
        (0, 0x427e),
        (1, 0x4284),
        (2, 0x4282),
        (5, 0x427f),
        (6, 0x4281),
        (8, 0x4283),
        (10, 0x4280),
        (12, 0x427e),
    ] {
        let ev = maria_upper_sfx_events(q(MariaUpperSfxState::FallOrDown, mat))[0].unwrap();
        assert_eq!((ev.se_id, ev.frame, ev.volume), (se_id, 1, 0.5));
    }
    assert_eq!(
        maria_upper_sfx_events(q(MariaUpperSfxState::Guard, 0))[0]
            .unwrap()
            .se_id,
        0x4285
    );
    assert_eq!(
        maria_upper_sfx_events(q(MariaUpperSfxState::Die, 0)).map(|e| e.map(|v| (
            v.se_id,
            v.frame,
            v.volume,
            v.sets_loud_flag
        ))),
        [Some((0x4289, 1, 0.7, true)), Some((0x2b3e, 1, 0.7, true))]
    );
    assert_eq!(
        maria_upper_sfx_events(q(MariaUpperSfxState::Damage { is_dead: false }, 0))
            .map(|e| e.map(|v| (v.se_id, v.frame, v.volume))),
        [Some((0x4a60, 1, 0.7)), Some((0x2b3d, 1, 0.7))]
    );
    assert_eq!(
        maria_upper_sfx_events(q(MariaUpperSfxState::Damage { is_dead: true }, 0))
            .map(|e| e.map(|v| (v.se_id, v.frame, v.volume))),
        [Some((0x4a61, 1, 0.7)), None]
    );
    assert_eq!(
        maria_upper_sfx_events(q(MariaUpperSfxState::RevolverReload { anim_id: 0x5275 }, 0))[0]
            .map(|v| (v.se_id, v.frame, v.volume)),
        Some((0x2b15, 21, 0.8))
    );
    assert_eq!(
        maria_upper_sfx_events(q(MariaUpperSfxState::RevolverReload { anim_id: 0x5276 }, 0))[0]
            .map(|v| (v.se_id, v.frame, v.volume)),
        Some((0x2b15, 26, 0.8))
    );
    let c3 = maria_upper_sfx_events(q(
        MariaUpperSfxState::CleaverAttack {
            combo_step: 3,
            hit_target: false,
            rand_byte: 0,
            rand_unit: 0.5,
            has_swing_frames: true,
        },
        0,
    ));
    assert_eq!((c3[0].unwrap().se_id, c3[0].unwrap().frame), (0x428a, 11));
    assert_eq!(c3[1].unwrap().se_id, 0x4288);
    assert!((c3[1].unwrap().volume - 0.35).abs() < 1e-5);
    assert_eq!(
        maria_upper_sfx_events(q(MariaUpperSfxState::KickOrStomp { combo_step: 6 }, 0))[0]
            .map(|v| (v.se_id, v.frame, v.volume)),
        Some((0x4288, 8, 0.9))
    );
    assert_eq!(
        maria_upper_sfx_events(q(MariaUpperSfxState::KickOrStomp { combo_step: 7 }, 0))[0]
            .map(|v| (v.se_id, v.frame, v.volume)),
        Some((0x4288, 4, 0.9))
    );
}
