use super::*;

#[test]
fn outdoor_tile_streamer_cache_and_zero_alloc_room_id_match() {
    let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
    // First evaluation must report changed=true
    let p1 = streamer
        .plan_if_changed(5, -48_000.0, -8_000.0)
        .expect("initial plan");
    assert_eq!(p1.area, Some(OutdoorArea::Cb));
    assert!(!p1.load_queue.is_empty());

    // Same cell, same quadrant, same cutoff mask -> cache hit (None, zero alloc)
    assert!(streamer.plan_if_changed(5, -48_050.0, -8_050.0).is_none());

    // Marking a tile resident invalidates cache and removes it from load_queue
    let first_block = p1.load_queue[0].tile.block_no;
    streamer.mark_resident(first_block);
    let p2 = streamer
        .plan_if_changed(5, -48_050.0, -8_050.0)
        .expect("replan after mark_resident");
    assert!(p2
        .load_queue
        .iter()
        .all(|req| req.tile.block_no != first_block));

    // Mode change invalidates cache
    streamer.set_mode(OutdoorStreamingMode::Native5x5Grid);
    assert!(streamer.plan_if_changed(5, -48_050.0, -8_050.0).is_some());

    // Zero-alloc room ID matching
    let (area, block_no) = resolve_outdoor_area_block(5, [-48_000.0, 0.0, -8_000.0]).expect("cb28");
    assert_eq!(area, OutdoorArea::Cb);
    assert_eq!(block_no, 28);
    assert!(room_id_matches_outdoor_block("cb28", area, block_no));
    assert!(room_id_matches_outdoor_block("CB28", area, block_no));
    assert!(!room_id_matches_outdoor_block("cb29", area, block_no));
    assert!(!room_id_matches_outdoor_block("ca28", area, block_no));
    assert!(!room_id_matches_outdoor_block("cb", area, block_no));
}

#[test]
fn ev_pos_shape_polyline_is_copy_and_decodes_up_to_7_vertices() {
    let mut buf = Vec::new();
    buf.extend_from_slice(&100.0f32.to_le_bytes());
    buf.extend_from_slice(&float_to_char2(0.0));
    buf.extend_from_slice(&200.0f32.to_le_bytes());
    for i in 1..=6 {
        buf.extend_from_slice(&float_to_char2((i * 100) as f32));
        buf.extend_from_slice(&float_to_char2((i * 50) as f32));
    }

    let shape = decode_ev_pos_shape(&buf, 0, EventShapeKind::Polyline7).expect("Polyline7");
    let copy_check: EvPosShape = shape; // proves `EvPosShape: Copy`
    let verts = copy_check.polyline_vertices().expect("polyline vertices");
    assert_eq!(verts.len(), 7);
    assert_eq!(verts[0], [100.0, 200.0]);
    assert_eq!(verts[6], [700.0, 500.0]);

    // Verify look raycast against the polyline front face (directed `(100,200)->(200,250)`
    // is intersected from `(150, 350)` looking `-Z`, `rot_y = PI`)
    assert!(event_check_look(
        &buf,
        0,
        EventShapeKind::Polyline7,
        [150.0, 0.0, 350.0],
        std::f32::consts::PI,
    ));
}

#[test]
fn character_light_top3_selection_preserves_stable_descending_order() {
    let env = lookup_draw_env("AP", 12).expect("AP");
    let mk_point = |strength: f32, z: f32| CharacterLightCandidate {
        kind: CharacterLightKind::FakePoint,
        position: Vec3::new(0.0, 0.0, z),
        direction: Vec3::Y,
        color: Vec3::splat(strength),
        near_dist: 5000.0,
        far_dist: 10_000.0,
        outer_cos: -1.0,
    };
    let extras = [
        mk_point(2.0, 100.0),
        mk_point(5.0, 200.0),
        mk_point(5.0, -200.0), // tie with 5.0 -> earlier candidate must stay ahead
        mk_point(9.0, 300.0),
        mk_point(4.0, 400.0),
    ];
    let res = evaluate_character_lighting(Vec3::ZERO, env, &extras, 1.0, 1.0);
    let l0 = res.lights[0].expect("l0");
    let l1 = res.lights[1].expect("l1");
    let l2 = res.lights[2].expect("l2");
    assert!((l0.strength - 9.0).abs() < 1e-4);
    assert!((l1.strength - 5.0).abs() < 1e-4);
    assert!((l2.strength - 5.0).abs() < 1e-4);
    // Stable tie-break: z=+200 (+Z) comes before z=-200 (-Z)
    assert!(l1.to_light.z > 0.0);
    assert!(l2.to_light.z < 0.0);
}

#[test]
fn combat_targeting_stack_top20_handles_more_than_20_candidates() {
    let mut candidates = Vec::new();
    for i in 0..25usize {
        candidates.push(TargetCandidate {
            index: i,
            position: Vec3::new(
                if i % 2 == 0 { 100.0 } else { -100.0 },
                0.0,
                (25 - i) as f32 * 100.0,
            ),
            is_downed: i == 24,
            is_dead: false,
        });
    }
    // Index 24 is nearest (z=100) but downed; index 23 (z=200) is nearest upright!
    assert_eq!(
        select_auto_aim_target(Vec3::ZERO, &candidates, 5000.0, |_| true),
        Some(23)
    );
    // Stomp target within 600mm is index 24 (downed, dist ~ 141mm)
    assert_eq!(
        find_near_deadly_target(Vec3::ZERO, &candidates, |_| true),
        Some(24)
    );
    // Cycle right (+1) from 23 picks nearest on +X side (index 24, x=+100)
    assert_eq!(
        cycle_auto_aim_target(Vec3::ZERO, 0.0, Some(23), 1, &candidates, 5000.0, |_| true),
        Some(24)
    );
}

#[test]
fn blood_system_vecdeque_eviction_and_empty_room_archive_skip() {
    let mut blood = BloodEffectSystem::new();
    // Transition across empty rooms with persistent_room_decals=true should not crash or retain ghosts
    blood.on_room_change("er01", "ob01", true);
    assert_eq!(blood.active_counts(), (0, 0, 0, 0));

    // Overflow particles & stains beyond caps to exercise O(1) VecDeque pop_front
    for i in 0..(MAX_BLOOD_DROPS + 20) {
        blood.post_impact(ImpactDescriptor {
            kind: ImpactKind::BloodParticle,
            position_mm: Vec3::new(i as f32, -500.0, 0.0),
            velocity_mm_s: Vec3::new(0.0, -100.0, 0.0),
            yaw_rad: 0.0,
            mode: 0,
        });
    }
    for i in 0..(MAX_BLOOD_STAINS + 10) {
        blood.post_impact(ImpactDescriptor {
            kind: ImpactKind::FloorStain,
            position_mm: Vec3::new(i as f32, 0.0, 0.0),
            velocity_mm_s: Vec3::ZERO,
            yaw_rad: 0.0,
            mode: 0,
        });
    }
    let (p_cnt, s_cnt, _, _) = blood.active_counts();
    assert_eq!(p_cnt, MAX_BLOOD_DROPS);
    assert_eq!(s_cnt, MAX_BLOOD_STAINS);

    blood.step(
        1.0 / 60.0,
        |_| 0.0,
        Vec3::ZERO,
        0.0,
        false,
        BloodSystemConfig::default(),
    );
    // Non-empty room archives and restores cleanly
    blood.on_room_change("ob01", "er01", true);
    assert_eq!(blood.active_counts(), (0, 0, 0, 0));
    blood.on_room_change("er01", "ob01", true);
    assert_eq!(blood.active_counts().1, MAX_BLOOD_STAINS);
}

#[test]
fn maria_vecdeque_trail_and_fx_into_helpers() {
    let mut maria = MariaCompanionController::default();
    maria.spawn(Vec3::ZERO, 0.0);
    for i in 1..=80 {
        maria.record_breadcrumb(Vec3::new(i as f32 * 300.0, 0.0, 0.0), 0.0);
    }
    assert_eq!(maria.trail.len(), 64);
    assert!((maria.trail.front().unwrap().position.x - 17.0 * 300.0).abs() < 1e-3);
    assert!((maria.trail.back().unwrap().position.x - 80.0 * 300.0).abs() < 1e-3);

    // Lens flare `_into` helper matches allocating variant
    let proj = Mat4::perspective_rh(60f32.to_radians(), 16.0 / 9.0, 50.0, 20_000.0);
    let view = Mat4::look_at_rh(Vec3::ZERO, Vec3::new(0.0, 0.0, -1000.0), Vec3::Y);
    let src = LensFlareSource {
        position: Vec3::new(100.0, -100.0, -2500.0),
        color: Vec3::ONE,
        max_distance: 10_000.0,
        intensity: 1.0,
    };
    let alloc = evaluate_lens_flares(&[src], proj * view, Vec3::ZERO, 16.0 / 9.0);
    let mut scratch = Vec::new();
    evaluate_lens_flares_into(&[src], proj * view, Vec3::ZERO, 16.0 / 9.0, &mut scratch);
    assert_eq!(alloc.len(), LENS_FLARE_SPRITE_COUNT);
    assert_eq!(alloc, scratch);

    // ImpactSparkSystem `active_flash_lights_into`
    let mut rng = FxRng::new(7);
    let mut sparks = ImpactSparkSystem::default();
    sparks.spawn_impact(Vec3::new(10.0, -50.0, 20.0), true, &mut rng);
    let mut flash_buf = Vec::new();
    sparks.active_flash_lights_into(true, &mut flash_buf);
    assert_eq!(flash_buf, sparks.active_flash_lights(true));
    sparks.active_flash_lights_into(false, &mut flash_buf);
    assert!(flash_buf.is_empty());
}
