use super::*;

#[test]
fn test_ai_subsystem_lifecycle_and_radio() {
    let mut ai = AiSubsystem::default();
    let player_pos = Vec3::new(0.0, 0.0, 0.0);

    // Spawn Lying Figure 1000 units away
    ai.spawn_enemy(
        EnemySpecies::LyingFigure,
        1,
        Vec3::new(0.0, 0.0, 1000.0),
        std::f32::consts::PI,
    );
    assert_eq!(ai.enemies.len(), 1);

    // Tick AI enough frames for the 2.5s `RadioNoise` (`0x001ab300`) volume ramp to settle
    for _ in 0..200 {
        ai.update(player_pos, 0.0, true, false, true, 0.016);
    }

    // Radio static should be active and audible at 1000 units (`cos(1000/12500 * pi/2) ≈ 0.992`)
    assert!(ai.radio_output.volume > 0.8);
    assert!(ai.radio_output.nearest_enemy_dist < 12_500.0);
}

#[test]
fn test_sh2_167_ai_radio_subtype_ducking_volume_and_wvs() {
    use crate::ai::radio::RadioDuckingState;
    use crate::camera::ps2_wvs_matrix_from_look_at;

    let mut ai = AiSubsystem::default();
    // Spawn Blue Creek Pyramid Head (`sub_type == 6` -> silent in `enSetRadioVolume` `0x00143890`)
    ai.spawn_enemy_with_variant(
        EnemySpecies::PyramidHead,
        1,
        Vec3::new(0.0, 0.0, 1000.0),
        0.0,
        EnemySpawnVariant {
            sub_type: 6,
            is_dark_nurse: false,
            ..Default::default()
        },
    );
    let cam_pos = Vec3::new(0.0, -1600.0, -2000.0);
    let wvs = ps2_wvs_matrix_from_look_at(cam_pos, Vec3::new(0.0, -1600.0, 0.0), -Vec3::Y);
    ai.set_radio_listener(cam_pos, wvs);
    for _ in 0..60 {
        ai.step_radio_only(true, Vec3::ZERO, 1.0 / 60.0);
    }
    assert_eq!(
        ai.radio_output.volume, 0.0,
        "Pyramid Head sub_type == 6 must not emit radio static"
    );

    // Now spawn a Lying Figure straight ahead (+Z) and verify ducking (0.5 / 0.25) & volume_level scaling.
    ai.enemies.clear();
    ai.spawn_enemy(
        EnemySpecies::LyingFigure,
        2,
        Vec3::new(750.0, 0.0, 1000.0),
        0.0,
    );
    ai.radio_evaluator.ducking_state = RadioDuckingState::MapOrMemo;
    ai.radio_evaluator.volume_level = 15;
    for _ in 0..200 {
        ai.step_radio_only(true, Vec3::ZERO, 0.05);
    }
    assert!(
        (ai.radio_output.global_duck - 0.25).abs() < 1e-4,
        "MapOrMemo radio ducking must settle at 0.25, got {}",
        ai.radio_output.global_duck
    );
    let vol_15 = ai.radio_output.driver_volumes[0];
    assert!(vol_15 > 20);
    // Forward sound with PS2 WVS matrix must pan to center (driver pan 64).
    assert_eq!(ai.radio_output.driver_pans[0], 64);

    ai.radio_evaluator.volume_level = 0;
    ai.step_radio_only(true, Vec3::ZERO, 0.016);
    assert_eq!(ai.radio_output.driver_volumes[0], 0);
}

#[test]
fn test_sh2_176_mandarin_floor_probe_passes_x_z_y_order() {
    use crate::collision::CollisionWorld;
    use sh2_assets::FloorTriangle;

    let push_floor_quad =
        |world: &mut CollisionWorld, cx: f32, cz: f32, y: f32, half: f32, material: u32| {
            let p0 = [cx - half, y, cz - half];
            let p1 = [cx + half, y, cz - half];
            let p2 = [cx + half, y, cz + half];
            let p3 = [cx - half, y, cz + half];
            world.floors.push(FloorTriangle {
                v: [p0, p1, p2],
                material,
            });
            world.floors.push(FloorTriangle {
                v: [p0, p2, p3],
                material,
            });
        };

    // Place Mandarin far from z == 0 (z = 5000.0, y = 0.0) facing +Z (yaw = 0.0)
    // so swapping (y, z) would probe z = 0.0 and miss the floor at z = 5000 + forward_offset.
    let mandarin_pos = Vec3::new(0.0, 0.0, 5000.0);
    let player_pos = Vec3::new(0.0, 0.0, 5500.0);

    // 1. Solid concrete floor (material = 1) at probe XZ -> over_grating must be false -> sub_state == 2 (not 3 attack)
    let mut solid_world = CollisionWorld::new();
    push_floor_quad(&mut solid_world, 0.0, 5500.0, 0.0, 1000.0, 1);

    let mut ai_solid = AiSubsystem::default();
    ai_solid.spawn_enemy(EnemySpecies::Mandarin, 1, mandarin_pos, 0.0);
    ai_solid.update_filtered_with_collision(
        player_pos,
        0.0,
        true,
        false,
        false,
        None,
        Some(&solid_world),
        1.0 / 60.0,
    );
    match &ai_solid.enemies[0].controller {
        ActiveEnemy::Mandarin(m) => {
            assert_ne!(
                m.sub_state, 3,
                "Solid floor at probe XZ must prevent Mandarin grating attack (sub_state 3)"
            );
            assert_eq!(m.sub_state, 2);
        }
        _ => panic!("Expected Mandarin"),
    }

    // 2. Grating floor (material = 9) at the exact same probe XZ -> over_grating == true -> sub_state == 3 (attack)
    let mut grating_world = CollisionWorld::new();
    push_floor_quad(&mut grating_world, 0.0, 5500.0, 0.0, 1000.0, 9);

    let mut ai_grating = AiSubsystem::default();
    ai_grating.spawn_enemy(EnemySpecies::Mandarin, 2, mandarin_pos, 0.0);
    ai_grating.update_filtered_with_collision(
        player_pos,
        0.0,
        true,
        false,
        false,
        None,
        Some(&grating_world),
        1.0 / 60.0,
    );
    match &ai_grating.enemies[0].controller {
        ActiveEnemy::Mandarin(m) => {
            assert_eq!(
                m.sub_state, 3,
                "Grating floor (material 9) at probe XZ must permit Mandarin attack (sub_state 3)"
            );
        }
        _ => panic!("Expected Mandarin"),
    }
}

#[test]
fn test_sh2_241_enemy_cld_wall_collision_chase_crawl_hitback_and_waitcar_exemption() {
    use crate::collision::CollisionWorld;
    use sh2_assets::formats::cld::WallSegment;

    let mut world = CollisionWorld::new();
    // Outward normal faces `-Z` (towards enemies approaching from `z < 1000.0`).
    world.add_extra_wall(WallSegment {
        start: [-2000.0, 1000.0],
        end: [2000.0, 1000.0],
        y_top: -2000.0,
        y_bottom: 200.0,
        group: 1,
        material: 0,
    });
    let dt = 1.0 / 60.0;

    // 1. Standing Chase: blocked at `z <= 1000.0 - 150.0` (150 mm standing cylinder).
    let mut ai = AiSubsystem::default();
    ai.spawn_enemy(
        EnemySpecies::LyingFigure,
        1,
        Vec3::new(0.0, 0.0, 750.0),
        0.0,
    );
    if let ActiveEnemy::LyingFigure(e) = &mut ai.enemies[0].controller {
        e.state = creatures::lying_figure::ScuState::Chase;
    }
    let player_pos = Vec3::new(0.0, 0.0, 2000.0);
    for _ in 0..90 {
        ai.update_filtered_with_collision(
            player_pos,
            0.0,
            true,
            false,
            false,
            None,
            Some(&world),
            dt,
        );
    }
    assert!(
        ai.enemies[0].position().z <= 851.0,
        "Chasing Lying Figure must not clip through .cld wall at z=1000 (z={})",
        ai.enemies[0].position().z
    );

    // 2. Prone Crawl: uses `250.0` mm prone cylinder (`enSetNewSize(250, 200, 100, 200)`)
    //    and is blocked at `z <= 1000.0 - 250.0`.
    let mut ai_crawl = AiSubsystem::default();
    ai_crawl.spawn_enemy(
        EnemySpecies::LyingFigure,
        2,
        Vec3::new(0.0, 0.0, 600.0),
        0.0,
    );
    if let ActiveEnemy::LyingFigure(e) = &mut ai_crawl.enemies[0].controller {
        e.state = creatures::lying_figure::ScuState::Crawl;
        e.is_crawling = true;
    }
    assert_eq!(ai_crawl.enemies[0].size().radius, 250.0);
    for _ in 0..45 {
        ai_crawl.update_filtered_with_collision(
            player_pos,
            0.0,
            true,
            false,
            false,
            None,
            Some(&world),
            dt,
        );
    }
    assert!(
        ai_crawl.enemies[0].position().z <= 751.0,
        "Crawling Lying Figure must be stopped by .cld wall with 250mm radius (z={})",
        ai_crawl.enemies[0].position().z
    );

    // 3. `step_hitback()` cannot knock a standing enemy through a `.cld` wall.
    let mut ai_hb = AiSubsystem::default();
    ai_hb.spawn_enemy(
        EnemySpecies::LyingFigure,
        3,
        Vec3::new(0.0, 0.0, 800.0),
        0.0,
    );
    ai_hb.enemies[0].stats_mut().set_hit_back([0.0, 1.0], 200.0);
    for _ in 0..10 {
        ai_hb.update_filtered_with_collision(
            Vec3::new(0.0, 0.0, -3000.0),
            0.0,
            false,
            false,
            false,
            None,
            Some(&world),
            dt,
        );
    }
    assert!(
        ai_hb.enemies[0].position().z <= 851.0,
        "Hitback must not push enemy through .cld wall (z={})",
        ai_hb.enemies[0].position().z
    );

    // 4. `WaitCar` with `under_vehicle_collision_bit == true` (`work+0x10 & 8`) skips `.cld`
    //    pushout while hiding under a vehicle (`enSetHitColumn` `0x001440c0:2223`).
    let mut ai_car = AiSubsystem::default();
    let car_scu = creatures::lying_figure::LyingFigureController::new_for_stage_with_subtype(
        4,
        Vec3::new(0.0, 0.0, 1000.0),
        0.0,
        DifficultyLevel::Normal,
        creatures::StagePlace::Default,
        8,
    );
    ai_car
        .enemies
        .push(EnemyActor::new(ActiveEnemy::LyingFigure(car_scu)));
    assert!(!ai_car.enemies[0].should_resolve_world_collision());
    ai_car.update_filtered_with_collision(
        Vec3::new(0.0, 0.0, -3000.0),
        0.0,
        false,
        false,
        false,
        None,
        Some(&world),
        dt,
    );
    assert_eq!(ai_car.enemies[0].position(), Vec3::new(0.0, 0.0, 1000.0));

    // 5. Ceiling/insect species skip `.cld` wall pushout; hovering `MaryBoss` (`+400.0`, `SH2-409`)
    //    and under-grate `Mandarin` (`+1000.0`, `y in [pos.y+500, pos.y+1000]`, `SH2-417`) resolve
    //    `.cld` walls (`enSetHitColumn` `0x001440c0:2253-2279`) while skipping floor snapping.
    for species in [EnemySpecies::FleshLips, EnemySpecies::RoomInsect] {
        let mut ai_ex = AiSubsystem::default();
        ai_ex.spawn_enemy(species, 10, Vec3::ZERO, 0.0);
        assert!(
            !ai_ex.enemies[0].should_resolve_world_collision(),
            "{species:?} must be exempt from grounded .cld wall resolution"
        );
    }
    let mut ai_arm = AiSubsystem::default();
    ai_arm.spawn_enemy(EnemySpecies::Mandarin, 12, Vec3::ZERO, 0.0);
    assert!(ai_arm.enemies[0].should_resolve_world_collision());
    assert!(!ai_arm.enemies[0].should_snap_to_floor());
    assert!(
        (ai_arm.enemies[0].world_collision_y_bottom_offset() - MANDARIN_COL_Y_BOTTOM_OFFSET_MM)
            .abs()
            < 1e-4
    );
    let mut ai_mary = AiSubsystem::default();
    ai_mary.spawn_enemy(EnemySpecies::MaryBoss, 11, Vec3::ZERO, 0.0);
    assert!(ai_mary.enemies[0].should_resolve_world_collision());
    assert!(!ai_mary.enemies[0].should_snap_to_floor());
    assert!((ai_mary.enemies[0].world_collision_y_bottom_offset() - 400.0).abs() < 1e-4);
}

/// Regression test for `SH2-320`: Pyramid Head `enREDInitData` (`SLUS_202.28` `0x0015d410` /
/// `sh2pc.exe` `0x004bf760`) maps raw `Enemy_List` `sub_type` to `enLocalWork[5]`/`[4]` (`work_variant`),
/// which `enSetRadioVolume` (`0x00143890`) / `FUN_004a7170` (`0x004a7170`) checks for radio static:
/// - `0x0c` (12, Wood Side `ap50` behind bars) -> `work_variant == 0` -> static ON
/// - `0x0f` (15, Hospital roof) -> `work_variant == 1` -> silent
/// - `6` (Blue Creek stairwell boss) -> `work_variant == 2` -> silent
/// - `0` (Labyrinth / Hospital roaming) -> `work_variant == 0` -> static ON
#[test]
fn test_sh2_320_pyramid_head_subtype_work_variant_radio_parity() {
    let ap50_player = Vec3::new(-99_356.0, -5.0, 28_769.0);
    let ap50_ph = Vec3::new(-99_400.0, 0.0, 31_650.0);

    let cases: [(i16, u8, bool); 4] = [
        (0x0c, 0, true),  // Wood Side `ap50` behind bars: static ON
        (0x0f, 1, false), // Hospital roof event: silent
        (6, 2, false),    // Blue Creek stairwell boss: silent
        (0, 0, true),     // Labyrinth / Hospital roaming: static ON
    ];

    for (raw_sub_type, expected_work_variant, expect_static) in cases {
        let mut ai = AiSubsystem::default();
        ai.spawn_enemy_with_variant(
            EnemySpecies::PyramidHead,
            5,
            ap50_ph,
            0.0,
            EnemySpawnVariant {
                sub_type: raw_sub_type,
                ..Default::default()
            },
        );
        let ActiveEnemy::PyramidHead(ph) = &ai.enemies[0].controller else {
            panic!("expected PyramidHead controller");
        };
        assert_eq!(
            ph.work_variant, expected_work_variant,
            "raw sub_type {raw_sub_type:#x} must map to enLocalWork work_variant {expected_work_variant}"
        );

        for _ in 0..180 {
            ai.step_radio_only(true, ap50_player, 1.0 / 60.0);
        }

        if expect_static {
            assert!(
                ai.radio_output.volume > 0.5,
                "Pyramid Head sub_type {raw_sub_type:#x} must emit strong radio static at 2.88m, got {}",
                ai.radio_output.volume
            );
            assert!(
                ai.radio_output.track_volumes[3] > 0.5,
                "Pyramid Head threat score (9) must activate track 3 static, got {:?}",
                ai.radio_output.track_volumes
            );
        } else {
            assert_eq!(
                ai.radio_output.volume, 0.0,
                "Pyramid Head sub_type {raw_sub_type:#x} must remain silent on Pocket Radio"
            );
        }
    }

    // Sleeping/inactive `0x0c` Pyramid Head must be silent (`sh2pc.exe` `FUN_004a7170` `(flags & 0x10) == 0`).
    let mut ai_sleep = AiSubsystem::default();
    ai_sleep.spawn_enemy_with_variant(
        EnemySpecies::PyramidHead,
        5,
        ap50_ph,
        0.0,
        EnemySpawnVariant {
            sub_type: 0x0c,
            ..Default::default()
        },
    );
    ai_sleep.enemies[0].is_sleeping = true;
    for _ in 0..60 {
        ai_sleep.step_radio_only(true, ap50_player, 1.0 / 60.0);
    }
    assert_eq!(
        ai_sleep.radio_output.volume, 0.0,
        "inactive/sleeping Pyramid Head must not emit radio static"
    );
}
