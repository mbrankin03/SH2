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
