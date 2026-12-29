//! Unit tests for `SH2-474`: canonical `sh2pc.exe` `0x008d0518`/`0x008d0578` piston tables,
//! `PistonRoom.cpp:50..56` (`0x005814d9`) doorway piston retraction, and Stage 35 live
//! `DramaDemo` stepping vs. Stage 34 frozen invariance.

use std::f32::consts::TAU;

use super::*;
use crate::campaign::{CampaignOrchestrator, CampaignPhase};
use crate::cutscene::{DOORWAY_PISTON_INDEX, PISTON_DOORWAY_PROP_OFFSET};
use crate::events::EventFlags;
use crate::simulation::SimulationCore;

/// Exact 6-decimal floats extracted from retail `sh2pc.exe` `0x008d0518..0x008d0578`.
const SH2PC_0X008D0518_SPEEDS: [f32; 24] = [
    0.846_213, 0.461_351, 0.854_768, 0.987_341, 0.768_454, 0.846_245, 0.564_845, 0.874_651,
    0.213_578, 0.987_544, 0.246_870, 0.674_534, 0.443_547, 0.687_412, 0.789_654, 0.687_840,
    0.454_878, 0.157_684, 0.654_875, 0.526_464, 0.984_671, 0.548_721, 0.784_525, 0.487_146,
];

/// Exact 24 axis direction bytes extracted from retail `sh2pc.exe` `0x008d0578..0x008d0590`.
const SH2PC_0X008D0578_DIRS: [u8; 24] = [
    2, 0, 0, 0, 1, 0, 0, 1, 2, 2, 1, 1, 3, 3, 3, 0, 1, 3, 3, 1, 2, 2, 1, 1,
];

#[test]
fn test_sh2_474_canonical_piston_tables_match_sh2pc_0x008d0518_and_0x008d0578() {
    assert_eq!(ABSTRACT_DADDY_PISTON_SPEEDS, SH2PC_0X008D0518_SPEEDS);
    assert_eq!(ABSTRACT_DADDY_PISTON_DIRS, SH2PC_0X008D0578_DIRS);
    assert_eq!(ABSTRACT_DADDY_PISTON_SPEED_SCALE, 3.0);
    assert_eq!(ABSTRACT_DADDY_PISTON_AMPLITUDE_MM, 212.5);
    assert_eq!(ABSTRACT_DADDY_PISTON_DIRS[0], 2);
    assert_eq!(ABSTRACT_DADDY_PISTON_DIRS[DOORWAY_PISTON_INDEX], 0);
}

#[test]
fn test_sh2_474_stage35_doorway_piston_matches_sh2pc_and_piston_room_cpp() {
    let flags = EventFlags::new();
    let dt = 0.25_f32;
    let delta0 = dt * SH2PC_0X008D0518_SPEEDS[0] * ABSTRACT_DADDY_PISTON_SPEED_SCALE;
    let delta1 = dt * SH2PC_0X008D0518_SPEEDS[1] * ABSTRACT_DADDY_PISTON_SPEED_SCALE;

    // 1. Vanilla (`enable_sh2ee_fixes = false`) preserves exact `sh2pc.exe` `0x005814a3..0x0058156b`
    // sinusoidal motion even if `retract_doorway_piston = true`.
    let mut mgr_vanilla = StageModelManager::new();
    mgr_vanilla.abstract_daddy_piston_phases[DOORWAY_PISTON_INDEX] = 0.75;
    let out_vanilla = mgr_vanilla.tick(&StageModelTickInput {
        stage_id: 35,
        dt_secs: dt,
        flags: &flags,
        enable_sh2ee_fixes: false,
        sixty_fps_mode: true,
        room_id: Some(0x8a),
        camera_pos_mm: None,
        player_pos_mm: None,
        retract_doorway_piston: true,
    });
    let exp_van_phase1 = (0.75_f32 + delta1).rem_euclid(TAU);
    let exp_van_disp1 = (exp_van_phase1.sin() + 1.0) * ABSTRACT_DADDY_PISTON_AMPLITUDE_MM;
    assert!(
        (mgr_vanilla.abstract_daddy_piston_phases[DOORWAY_PISTON_INDEX] - exp_van_phase1).abs()
            < 1e-6
    );
    assert!(
        (out_vanilla.instances[0].bone_overrides[DOORWAY_PISTON_INDEX].translation_mm[0]
            - exp_van_disp1)
            .abs()
            < 1e-3
    );

    // 2. SH2:EE enabled but `retract_doorway_piston = false` also preserves exact `sh2pc.exe` motion.
    let mut mgr_ee_idle = StageModelManager::new();
    mgr_ee_idle.abstract_daddy_piston_phases[DOORWAY_PISTON_INDEX] = 0.75;
    let _ = mgr_ee_idle.tick(&StageModelTickInput {
        stage_id: 35,
        dt_secs: dt,
        flags: &flags,
        enable_sh2ee_fixes: true,
        sixty_fps_mode: true,
        room_id: Some(0x8a),
        camera_pos_mm: None,
        player_pos_mm: None,
        retract_doorway_piston: false,
    });
    assert!(
        (mgr_ee_idle.abstract_daddy_piston_phases[DOORWAY_PISTON_INDEX] - exp_van_phase1).abs()
            < 1e-6
    );

    // 3. SH2:EE `PistonRoom.cpp:50..56` (`0x005814d9`): replaces `phase[1]` addend with `2.50f`
    // while leaving bones `0` and `2..24` on exact `sh2pc.exe` sinusoidal motion.
    let mut mgr_ee_retract = StageModelManager::new();
    mgr_ee_retract.abstract_daddy_piston_phases[DOORWAY_PISTON_INDEX] = 0.75;
    let out_ee = mgr_ee_retract.tick(&StageModelTickInput {
        stage_id: 35,
        dt_secs: dt,
        flags: &flags,
        enable_sh2ee_fixes: true,
        sixty_fps_mode: true,
        room_id: Some(0x8a),
        camera_pos_mm: None,
        player_pos_mm: None,
        retract_doorway_piston: true,
    });
    let exp_ee_phase1 = (PISTON_DOORWAY_PROP_OFFSET + delta1).rem_euclid(TAU);
    let exp_ee_disp1 = (exp_ee_phase1.sin() + 1.0) * ABSTRACT_DADDY_PISTON_AMPLITUDE_MM;
    assert!(
        (mgr_ee_retract.abstract_daddy_piston_phases[DOORWAY_PISTON_INDEX] - exp_ee_phase1).abs()
            < 1e-6
    );
    assert!(
        (out_ee.instances[0].bone_overrides[DOORWAY_PISTON_INDEX].translation_mm[0] - exp_ee_disp1)
            .abs()
            < 1e-3
    );
    assert!((mgr_ee_retract.abstract_daddy_piston_phases[0] - delta0).abs() < 1e-6);

    // 4. Frozen `dt == 0.0`: latches bone `1` cleanly at `phase = 2.50f`.
    let out_frozen = mgr_ee_retract.tick(&StageModelTickInput {
        stage_id: 35,
        dt_secs: 0.0,
        flags: &flags,
        enable_sh2ee_fixes: true,
        sixty_fps_mode: true,
        room_id: Some(0x8a),
        camera_pos_mm: None,
        player_pos_mm: None,
        retract_doorway_piston: true,
    });
    assert!(
        (mgr_ee_retract.abstract_daddy_piston_phases[DOORWAY_PISTON_INDEX]
            - PISTON_DOORWAY_PROP_OFFSET)
            .abs()
            < 1e-6
    );
    let exp_frozen_disp =
        (PISTON_DOORWAY_PROP_OFFSET.sin() + 1.0) * ABSTRACT_DADDY_PISTON_AMPLITUDE_MM;
    assert!(
        (out_frozen.instances[0].bone_overrides[DOORWAY_PISTON_INDEX].translation_mm[0]
            - exp_frozen_disp)
            .abs()
            < 1e-3
    );
}

#[test]
fn test_sh2_474_drama_demo_advances_stage35_only_and_freezes_stage34() {
    let mut orch = CampaignOrchestrator::new_game(
        crate::scenario::ScenarioKind::LetterFromSilentHeaven,
        crate::config::ActionDifficulty::Normal,
        crate::config::RiddleDifficulty::Normal,
        crate::config::OutdoorStreamingMode::default(),
        false,
    );
    orch.phase = CampaignPhase::DramaDemo {
        demo_no: 68,
        post_pos: None,
        post_yaw: None,
        restore_policy: crate::event_camera::PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        chain_cursor: 0,
    };

    let mut sim35 = SimulationCore::default();
    sim35.scenario.current_stage = 35;
    let _ = orch.step(
        &mut sim35,
        &crate::campaign::CampaignTickInput {
            drama_demo_dt_secs: Some(0.25),
            ..Default::default()
        },
        0.25,
    );
    assert!(
        orch.stage_models.abstract_daddy_piston_phases[0] > 0.0,
        "Stage 35 pistons must advance with drama_demo_dt_secs during DramaDemo"
    );

    let mut sim34 = SimulationCore::default();
    sim34.scenario.current_stage = 34;
    let fan_before = orch.stage_models.labyrinth_fan_yaw_rad;
    let _ = orch.step(
        &mut sim34,
        &crate::campaign::CampaignTickInput {
            drama_demo_dt_secs: Some(0.25),
            ..Default::default()
        },
        0.25,
    );
    assert_eq!(
        orch.stage_models.labyrinth_fan_yaw_rad, fan_before,
        "Non-Stage-35 stage models must remain frozen during DramaDemo"
    );
}
