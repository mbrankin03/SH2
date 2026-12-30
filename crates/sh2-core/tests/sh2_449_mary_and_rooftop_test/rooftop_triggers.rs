use glam::Vec3;
use sh2_core::campaign::{tick_stage_runtime, CampaignEffects};
use sh2_core::events::stagemdl::{
    StageModelManager, StageModelTickInput, FLAG_ROOFTOP_BED_DROP_PHASE1,
    FLAG_ROOFTOP_BED_DROP_PHASE2, ROOFTOP_BED_PHASE1_BONES, ROOFTOP_BED_PHASE2_BONES,
};
use sh2_core::events::stageparts::StagePartsState;
use sh2_core::events::EventFlags;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

use crate::DT_60HZ;

#[test]
fn sh2_449_rooftop_stairwell_flags_503_504_and_lsi_bone_drops() {
    let mut mgr = StageModelManager::new();
    let mut flags = EventFlags::new();
    let tick_pos = |mgr: &mut StageModelManager, flags: &EventFlags, pos: [f32; 3], dt: f32| {
        mgr.tick(&StageModelTickInput {
            stage_id: 48,
            dt_secs: dt,
            flags,
            enable_sh2ee_fixes: false,
            sixty_fps_mode: true,
            room_id: Some(73),
            camera_pos_mm: None,
            player_pos_mm: Some(pos),
            retract_doorway_piston: false,
        })
    };

    // 1. Pre-seed timers and verify `!flag(503)` resets both (`sh2pc.exe` `0x0043f732..0x0043f752`).
    mgr.rooftop_bed_frame.phase1_secs = 2.0;
    mgr.rooftop_bed_frame.phase2_secs = 3.0;
    let out_eq_11200 = tick_pos(&mut mgr, &flags, [62_000.0, -11_200.0, 55_500.0], DT_60HZ);
    assert!(out_eq_11200.set_flags.is_empty());
    assert_eq!(mgr.rooftop_bed_frame.phase1_secs, 0.0);
    assert_eq!(mgr.rooftop_bed_frame.phase2_secs, 0.0);

    // 2. Strict `< -11200.0` sets Flag `503`.
    let out_503 = tick_pos(&mut mgr, &flags, [62_000.0, -11_201.0, 55_500.0], DT_60HZ);
    assert_eq!(out_503.set_flags, vec![FLAG_ROOFTOP_BED_DROP_PHASE1]);
    flags.set(FLAG_ROOFTOP_BED_DROP_PHASE1, true);

    // 3. Inside landing box `[61400, 62700] x [55000, 56250]` (including exact boundary edges)
    //    and `y == -16000.0` outside must NOT fire Flag `504`.
    for pos in [
        [62_000.0, -16_005.0, 55_500.0],
        [61_400.0, -16_005.0, 55_000.0],
        [62_700.0, -16_005.0, 56_250.0],
        [61_400.0, -16_005.0, 56_250.0],
        [62_700.0, -16_005.0, 55_000.0],
        [60_000.0, -16_000.0, 60_000.0],
    ] {
        let out = tick_pos(&mut mgr, &flags, pos, DT_60HZ);
        assert!(
            !out.set_flags.contains(&FLAG_ROOFTOP_BED_DROP_PHASE2),
            "Flag 504 must NOT fire at {pos:?}"
        );
    }

    // 4. Outside landing box on all 4 sides + playtest note `131610` coords fires Flag `504`.
    for pos in [
        [61_399.0, -16_005.0, 55_500.0],
        [62_701.0, -16_005.0, 55_500.0],
        [62_000.0, -16_005.0, 54_999.0],
        [62_000.0, -16_005.0, 56_251.0],
        [62_496.383, -16_005.0, 58_516.29],
    ] {
        let out = tick_pos(&mut mgr, &flags, pos, DT_60HZ);
        assert_eq!(
            out.set_flags,
            vec![FLAG_ROOFTOP_BED_DROP_PHASE2],
            "Flag 504 must fire at {pos:?}"
        );
    }

    // 5. End-to-end live `tick_stage_runtime` sets Flags `503`/`504`, drops `lsi.mdl` bones,
    //    and pushes `W_END_F503`/`W_END_F504` dynamic walls into `sim.collision`.
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut stage_parts = StagePartsState::default();
    let mut stage_models = StageModelManager::new();
    let mut effects = CampaignEffects::default();
    sim.scenario.player_position = Vec3::new(62_496.383, -16_005.0, 58_516.29);

    tick_stage_runtime(
        &mut sim,
        &mut stage_parts,
        &mut stage_models,
        48,
        73,
        0.5,
        false,
        &[],
        &[],
        &mut effects,
    );
    assert!(sim.scenario.flags.get(FLAG_ROOFTOP_BED_DROP_PHASE1));
    assert!(sim.scenario.flags.get(FLAG_ROOFTOP_BED_DROP_PHASE2));
    assert_eq!(sim.collision.dynamic_walls.len(), 0);

    tick_stage_runtime(
        &mut sim,
        &mut stage_parts,
        &mut stage_models,
        48,
        73,
        0.5,
        false,
        &[],
        &[],
        &mut effects,
    );
    assert!(sim.collision.dynamic_walls.len() >= 2);
    let inst = &effects.active_stage_models[0];
    assert_eq!(inst.model_kind_id, 0x0517);
    assert_eq!(inst.bone_overrides.len(), 8);
    for (idx, b) in ROOFTOP_BED_PHASE1_BONES
        .iter()
        .chain(ROOFTOP_BED_PHASE2_BONES.iter())
        .enumerate()
    {
        assert_eq!(inst.bone_overrides[idx].bone_index, *b);
        assert!(
            (inst.bone_overrides[idx].translation_mm[1] - 250.0).abs() < 1e-3,
            "expected 0.5^2 * 1000 = 250.0 mm drop, got {}",
            inst.bone_overrides[idx].translation_mm[1]
        );
    }
}
