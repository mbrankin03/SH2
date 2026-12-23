//! Deterministic unit tests verifying 1:1 `sh2pc.exe` `clChangeActWall` (`0x00522c90`) and
//! `clChangeActFloor` (`0x00522cc0`) dynamic blockers across all ported stages.

use crate::collision::CollisionWorld;
use crate::events::EventFlags;

use super::apply_stage_dynamic_collision;

fn eval(stage_id: u16, room_id: u16, pos_xz: [f32; 2], flags: &EventFlags) -> CollisionWorld {
    let mut world = CollisionWorld::new();
    apply_stage_dynamic_collision(stage_id, room_id, pos_xz, flags, &mut world);
    world
}

#[test]
fn test_outdoor_dynamic_walls_stages_4_5_14_54() {
    let mut flags = EventFlags::new();

    // Stage 4: Flag 12 adds 2 + 5 = 7 wall quads (`0x8e7168` + `0x8e7258`).
    assert_eq!(eval(4, 0, [0.0, 0.0], &flags).dynamic_walls.len(), 0);
    flags.set(12, true);
    let w4 = eval(4, 0, [0.0, 0.0], &flags);
    assert_eq!(w4.dynamic_walls.len(), 7);
    assert_eq!(w4.dynamic_walls[0].segment.material, 12);

    // Stage 5: Town East 3x3 neighborhood around (17, 17) (`x=35000, z=27000`):
    // !flag(251) -> `0x8e52c8` (9 quads); flag(251) -> `0x8e5188` (3 quads).
    let w5_off = eval(5, 0, [35_000.0, 27_000.0], &flags);
    assert_eq!(w5_off.dynamic_walls.len(), 9);
    flags.set(251, true);
    let w5_on = eval(5, 0, [35_000.0, 27_000.0], &flags);
    assert_eq!(w5_on.dynamic_walls.len(), 3);

    // Stage 5: (14, 15) (`x=-30000, z=-5000`), flag(251)=true, flag(43)=false:
    // 3x3 hits (14,14)=1, (14,15)=9, (14,16)=9, (15,15)=6, (15,16)=7 => 32 quads.
    let w5_west = eval(5, 0, [-30_000.0, -5_000.0], &flags);
    assert_eq!(w5_west.dynamic_walls.len(), 1 + 9 + 9 + 6 + 7);

    // Stage 14: Town West (14, 18) (`x=-23500, z=52000`) -> flag(11) adds `0x8dbad8` (4 quads).
    assert_eq!(
        eval(14, 0, [-23_500.0, 52_000.0], &flags)
            .dynamic_walls
            .len(),
        0
    );
    flags.set(11, true);
    assert_eq!(
        eval(14, 0, [-23_500.0, 52_000.0], &flags)
            .dynamic_walls
            .len(),
        4
    );

    // Stage 14: center around (15, 14) (`x=-5000, z=-22000`) hits (15,14)=9, (15,15)=12, (16,14)=2, (16,15)=7 => 30 quads.
    assert_eq!(
        eval(14, 0, [-5_000.0, -22_000.0], &flags)
            .dynamic_walls
            .len(),
        30
    );

    // Stage 54: BFW Town (`x=1000, z=41000` -> tile (16,18)): 3x3 hits (15,18)=4 and (16,18)=2 => 6 quads.
    assert_eq!(
        eval(54, 0, [1_000.0, 41_000.0], &flags).dynamic_walls.len(),
        6
    );
}

#[test]
fn test_indoor_dynamic_walls_stages_21_26_30_35_42_43_48_51() {
    let mut flags = EventFlags::new();

    // Stage 21 room 0x2b: mat 9 when !flag(203), mat 12 when flag(203) (3 walls + 2 floor tris)
    let w21_off = eval(21, 0x2b, [0.0, 0.0], &flags);
    assert_eq!(w21_off.dynamic_walls.len(), 3);
    assert_eq!(w21_off.dynamic_walls[0].segment.material, 9);
    assert_eq!(w21_off.dynamic_floors.len(), 2);
    flags.set(203, true);
    let w21_on = eval(21, 0x2b, [0.0, 0.0], &flags);
    assert_eq!(w21_on.dynamic_walls[0].segment.material, 12);

    // Stage 26 room 0x59: `0x8d5120` (x=19520) vs `0x8d5260` (x=19985)
    assert_eq!(eval(26, 0x59, [0.0, 0.0], &flags).dynamic_walls.len(), 3);
    flags.set(223, true);
    let w26_on = eval(26, 0x59, [0.0, 0.0], &flags);
    assert_eq!(w26_on.dynamic_walls.len(), 3);
    assert!((w26_on.dynamic_walls[0].segment.start[0] - 19_985.0).abs() < 0.01);

    // Stage 30: room 0x62 (2 vs 9 quads), room 0x64 (0 vs 1 quad)
    assert_eq!(eval(30, 0x62, [0.0, 0.0], &flags).dynamic_walls.len(), 2);
    flags.set(268, true);
    assert_eq!(eval(30, 0x62, [0.0, 0.0], &flags).dynamic_walls.len(), 9);
    assert_eq!(eval(30, 0x64, [0.0, 0.0], &flags).dynamic_walls.len(), 0);
    flags.set(271, true);
    assert_eq!(eval(30, 0x64, [0.0, 0.0], &flags).dynamic_walls.len(), 1);

    // Stage 35 room 0x8a: !flag(335) -> 3+1=4 quads, flag(335) -> 2 quads
    assert_eq!(eval(35, 0x8a, [0.0, 0.0], &flags).dynamic_walls.len(), 4);
    flags.set(335, true);
    assert_eq!(eval(35, 0x8a, [0.0, 0.0], &flags).dynamic_walls.len(), 2);

    // Stage 42 room 0xa3 (!flag 473) & Stage 43 room 0xb8 (!flag 478)
    assert_eq!(eval(42, 0xa3, [0.0, 0.0], &flags).dynamic_walls.len(), 1);
    flags.set(473, true);
    assert_eq!(eval(42, 0xa3, [0.0, 0.0], &flags).dynamic_walls.len(), 0);
    assert_eq!(eval(43, 0xb8, [0.0, 0.0], &flags).dynamic_walls.len(), 1);
    flags.set(478, true);
    assert_eq!(eval(43, 0xb8, [0.0, 0.0], &flags).dynamic_walls.len(), 0);

    // Stages 48..=51: Flags 507 (3), 503 (1), 504 (1) => 5 quads
    flags.set(507, true);
    flags.set(503, true);
    flags.set(504, true);
    for stg in 48..=51 {
        assert_eq!(eval(stg, 0x49, [0.0, 0.0], &flags).dynamic_walls.len(), 5);
    }
}

#[test]
fn test_stage34_rotating_cube_floors_and_stage36_hangman_walls() {
    let mut flags = EventFlags::new();

    // Stage 34 room 0x87: esi=0, edi=0 -> all 4 floors active (4 quads = 8 floor triangles), 2 walls
    let w34_00 = eval(34, 0x87, [0.0, 0.0], &flags);
    assert_eq!(w34_00.dynamic_walls.len(), 2);
    assert_eq!(w34_00.dynamic_floors.len(), 8);

    // esi=2 (flag 318), edi=1 (flag 319) -> South + North active (4 floor tris), East + West omitted!
    flags.set(318, true);
    flags.set(319, true);
    let w34_21 = eval(34, 0x87, [0.0, 0.0], &flags);
    assert_eq!(w34_21.dynamic_floors.len(), 4);

    // esi=2 (flag 318), edi=2 (flag 320) -> East + West active (4 floor tris), South + North omitted!
    flags.set(319, false);
    flags.set(320, true);
    let w34_22 = eval(34, 0x87, [0.0, 0.0], &flags);
    assert_eq!(w34_22.dynamic_floors.len(), 4);

    // Stage 36 room 0x8b Hangman: all 6 flags unset -> 10 * 4 = 40 wall quads
    assert_eq!(eval(36, 0x8b, [0.0, 0.0], &flags).dynamic_walls.len(), 40);
    for f in 343..=348 {
        flags.set(f, true);
    }
    assert_eq!(eval(36, 0x8b, [0.0, 0.0], &flags).dynamic_walls.len(), 0);
}

#[test]
fn test_tick_stage_runtime_wires_stageparts_and_dynamic_collision_end_to_end() {
    use crate::campaign::io::CampaignEffects;
    use crate::campaign::stage_runtime::tick_stage_runtime;
    use crate::events::stagemdl::StageModelManager;
    use crate::events::stageparts::StagePartsState;
    use crate::scenario::ScenarioKind;
    use crate::simulation::SimulationCore;

    let mut sim = SimulationCore::new(ScenarioKind::default());
    sim.scenario.flags = EventFlags::new();
    let mut sp = StagePartsState::default();
    let mut sm = StageModelManager::new();
    let mut fx = CampaignEffects::default();

    // Stage 34 room 0x87 (Labyrinth Rotating Cube): live tick_stage_runtime must populate
    // both `map_visibility_filter` (rooms 0x79, 0x7a, 0x7b) and `sim.collision` (2 walls + 8 floor tris).
    tick_stage_runtime(
        &mut sim,
        &mut sp,
        &mut sm,
        34,
        0x87,
        1.0 / 60.0,
        false,
        &[],
        &[],
        &mut fx,
    );
    let filter = fx
        .map_visibility_filter
        .as_ref()
        .expect("Stage 34 visibility filter");
    assert_eq!(filter.room_mask(0x79), Some(1 << 0));
    assert_eq!(filter.room_mask(0x7a), Some(1 << 1));
    assert_eq!(filter.room_mask(0x7b), Some(1 << 1));
    assert_eq!(sim.collision.dynamic_walls.len(), 2);
    assert_eq!(sim.collision.dynamic_floors.len(), 8);

    // Stage 36 room 0x8b (Hangman): setting flags 343..=348 clears all 40 dynamic walls
    // and flips all 6 bits of `0x6d` ON.
    tick_stage_runtime(
        &mut sim,
        &mut sp,
        &mut sm,
        36,
        0x8b,
        1.0 / 60.0,
        false,
        &[],
        &[],
        &mut fx,
    );
    assert_eq!(sim.collision.dynamic_walls.len(), 40);
    assert_eq!(
        fx.map_visibility_filter.as_ref().unwrap().room_mask(0x6d),
        Some(0)
    );

    for f in 343..=348 {
        sim.scenario.flags.set(f, true);
    }
    tick_stage_runtime(
        &mut sim,
        &mut sp,
        &mut sm,
        36,
        0x8b,
        1.0 / 60.0,
        false,
        &[],
        &[],
        &mut fx,
    );
    assert_eq!(sim.collision.dynamic_walls.len(), 0);
    assert_eq!(
        fx.map_visibility_filter.as_ref().unwrap().room_mask(0x6d),
        Some(0b11_1111)
    );
}

#[test]
fn test_evaluate_map_visibility_filter_forwards_live_cutscene_frame() {
    use crate::campaign::stage_runtime::evaluate_map_visibility_filter;
    use crate::events::stageparts::StagePartsState;
    use crate::scenario::ScenarioKind;
    use crate::simulation::SimulationCore;

    let sim = SimulationCore::new(ScenarioKind::default());
    let mut sp = StagePartsState::default();

    // Stage 35 Room 0x8a cutscene 0x44 (`sh2pc.exe` `0x005813e2..0x00581406`):
    // frame < 951.0 -> hidden (0); 951.0..=1651.0 -> 0x63=0b11, 0x64=0b11_1111; > 1651.0 -> hidden.
    let before =
        evaluate_map_visibility_filter(&sim, &mut sp, 35, 0x8a, 0x44, 950.0, 0.0, false, &[])
            .expect("stage 35 filter");
    assert_eq!(before.room_mask(0x63), Some(0));
    assert_eq!(before.room_mask(0x64), Some(0));

    let during =
        evaluate_map_visibility_filter(&sim, &mut sp, 35, 0x8a, 0x44, 951.0, 0.0, false, &[])
            .expect("stage 35 filter");
    assert_eq!(during.room_mask(0x63), Some(0b11));
    assert_eq!(during.room_mask(0x64), Some(0b11_1111));

    let after =
        evaluate_map_visibility_filter(&sim, &mut sp, 35, 0x8a, 0x44, 1652.0, 0.0, false, &[])
            .expect("stage 35 filter");
    assert_eq!(after.room_mask(0x63), Some(0));

    // Stage 36 Room 0x89 (`sh2pc.exe` `0x0058006e..0x00580088`, threshold 830.0):
    let s36_before =
        evaluate_map_visibility_filter(&sim, &mut sp, 36, 0x89, 1, 829.0, 0.0, false, &[])
            .expect("stage 36 filter");
    assert_eq!(s36_before.room_mask(0x56), None);
    assert_eq!(s36_before.room_mask(0x55), Some(1 << 0));

    let s36_at = evaluate_map_visibility_filter(&sim, &mut sp, 36, 0x89, 1, 830.0, 0.0, false, &[])
        .expect("stage 36 filter");
    assert_eq!(s36_at.room_mask(0x56), Some(1 << 0));
    assert_eq!(s36_at.room_mask(0x55), Some(1 << 0));
}
