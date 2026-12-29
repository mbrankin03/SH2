use super::*;

fn brute_test_planes(
    origin: Vec3,
    target: Vec3,
    mode: EyeRayMode,
    planes: &[HitPolyPlane],
    best_dist_sq: &mut f32,
    best_hit: &mut Option<EyeRayHit>,
) {
    for plane in planes {
        if should_skip_material_for_mode(plane.material, mode) {
            continue;
        }
        if let Some((t, point, normal)) = cl_check_sub_line_to_plane(origin, target, plane) {
            let dist_sq = origin.distance_squared(point);
            if dist_sq < *best_dist_sq {
                *best_dist_sq = dist_sq;
                *best_hit = Some(EyeRayHit {
                    kind: EyeHitKind::Plane,
                    point,
                    normal,
                    t,
                    dist_sq,
                    material: plane.material,
                    wall_id: plane.wall_id,
                    character_id: None,
                });
            }
        }
    }
}

fn brute_test_columns(
    origin: Vec3,
    target: Vec3,
    cols: &[HitPolyColumn],
    best_dist_sq: &mut f32,
    best_hit: &mut Option<EyeRayHit>,
) {
    for col in cols {
        if let Some((t, point)) = intersect_segment_bg_column(origin, target, col) {
            let dist_sq = origin.distance_squared(point);
            if dist_sq < *best_dist_sq {
                *best_dist_sq = dist_sq;
                *best_hit = Some(EyeRayHit {
                    kind: EyeHitKind::BgColumn,
                    point,
                    normal: Vec3::ZERO,
                    t,
                    dist_sq,
                    material: 0,
                    wall_id: col.wall_id,
                    character_id: None,
                });
            }
        }
    }
}

/// Brute-force reference `clCheckHitEyes` scanning all enabled sectors linearly without `SpatialGrid`.
fn brute_force_check_hit_eyes(
    world: &CollisionWorld,
    origin: Vec3,
    target: Vec3,
    mode: EyeRayMode,
) -> Option<EyeRayHit> {
    let mut best_dist_sq = origin.distance_squared(target);
    let mut best_hit: Option<EyeRayHit> = None;

    if !world.sectors.is_empty() {
        for s in &world.sectors {
            if s.disable != 0 {
                continue;
            }
            brute_test_planes(
                origin,
                target,
                mode,
                &world.raw_floors[s.raw_floor_offset..s.raw_floor_offset + s.raw_floor_len],
                &mut best_dist_sq,
                &mut best_hit,
            );
            brute_test_planes(
                origin,
                target,
                mode,
                &world.raw_walls[s.raw_wall_offset..s.raw_wall_offset + s.raw_wall_len],
                &mut best_dist_sq,
                &mut best_hit,
            );
            if mode == EyeRayMode::AllNoThru {
                brute_test_planes(
                    origin,
                    target,
                    mode,
                    &world.raw_side_walls
                        [s.raw_side_wall_offset..s.raw_side_wall_offset + s.raw_side_wall_len],
                    &mut best_dist_sq,
                    &mut best_hit,
                );
            }
            brute_test_planes(
                origin,
                target,
                mode,
                &world.raw_ceilings[s.raw_ceiling_offset..s.raw_ceiling_offset + s.raw_ceiling_len],
                &mut best_dist_sq,
                &mut best_hit,
            );
            brute_test_columns(
                origin,
                target,
                &world.columns[s.column_offset..s.column_offset + s.column_len],
                &mut best_dist_sq,
                &mut best_hit,
            );
        }
    } else if world.disable == 0 {
        brute_test_planes(
            origin,
            target,
            mode,
            &world.raw_floors,
            &mut best_dist_sq,
            &mut best_hit,
        );
        brute_test_planes(
            origin,
            target,
            mode,
            &world.raw_walls,
            &mut best_dist_sq,
            &mut best_hit,
        );
        if mode == EyeRayMode::AllNoThru {
            brute_test_planes(
                origin,
                target,
                mode,
                &world.raw_side_walls,
                &mut best_dist_sq,
                &mut best_hit,
            );
        }
        brute_test_planes(
            origin,
            target,
            mode,
            &world.raw_ceilings,
            &mut best_dist_sq,
            &mut best_hit,
        );
        brute_test_columns(
            origin,
            target,
            &world.columns,
            &mut best_dist_sq,
            &mut best_hit,
        );
    }

    best_hit
}

fn assert_eye_hit_eq(label: &str, actual: Option<EyeRayHit>, expected: Option<EyeRayHit>) {
    match (actual, expected) {
        (None, None) => {}
        (Some(a), Some(e)) => {
            assert_eq!(a.kind, e.kind, "{label}: kind mismatch");
            assert_eq!(a.material, e.material, "{label}: material mismatch");
            assert!(
                (a.t - e.t).abs() < 1e-4,
                "{label}: t mismatch actual={} expected={}",
                a.t,
                e.t
            );
            assert!(
                a.point.distance(e.point) < 1e-2,
                "{label}: point mismatch actual={:?} expected={:?}",
                a.point,
                e.point
            );
            assert!(
                a.normal.distance(e.normal) < 1e-3,
                "{label}: normal mismatch actual={:?} expected={:?}",
                a.normal,
                e.normal
            );
        }
        (a, e) => panic!("{label}: hit presence mismatch actual={a:?} expected={e:?}"),
    }
}

fn verify_world_raycast_parity(world: &CollisionWorld, label: &str) {
    let [min_x, min_z, max_x, max_z] = if !world.sectors.is_empty() {
        let mut bounds = [
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ];
        for s in &world.sectors {
            if s.disable == 0 && s.grid.block_aabb_xz[0] <= s.grid.block_aabb_xz[2] {
                bounds[0] = bounds[0].min(s.grid.block_aabb_xz[0]);
                bounds[1] = bounds[1].min(s.grid.block_aabb_xz[1]);
                bounds[2] = bounds[2].max(s.grid.block_aabb_xz[2]);
                bounds[3] = bounds[3].max(s.grid.block_aabb_xz[3]);
            }
        }
        bounds
    } else {
        world.grid.block_aabb_xz
    };
    assert!(min_x <= max_x && min_z <= max_z, "{label}: empty bounds");

    let cx = (min_x + max_x) * 0.5;
    let cz = (min_z + max_z) * 0.5;
    let span_x = (max_x - min_x).max(2000.0);
    let span_z = (max_z - min_z).max(2000.0);

    // Deterministic LCG ray suite: interior, long diagonal, vertical, and exact cell-boundary grazing rays.
    let mut seed: u32 = 0x5EED_0178;
    let mut next_unit = || -> f32 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((seed >> 8) as f32) / ((1u32 << 24) as f32)
    };

    let mut rays: Vec<(Vec3, Vec3)> = Vec::with_capacity(96);
    for _ in 0..80 {
        let ox = min_x - 1000.0 + next_unit() * (span_x + 2000.0);
        let oz = min_z - 1000.0 + next_unit() * (span_z + 2000.0);
        let oy = -2200.0 + next_unit() * 2400.0;
        let tx = min_x - 1000.0 + next_unit() * (span_x + 2000.0);
        let tz = min_z - 1000.0 + next_unit() * (span_z + 2000.0);
        let ty = -2200.0 + next_unit() * 2400.0;
        rays.push((Vec3::new(ox, oy, oz), Vec3::new(tx, ty, tz)));
    }
    // Add exact 5000 mm cell-boundary grazing rays and vertical floor probes
    for i in 0..4 {
        let gx = world.origin[0] + (i as f32) * 5000.0;
        let gz = world.origin[1] + (i as f32) * 5000.0;
        rays.push((
            Vec3::new(gx, -1000.0, min_z - 500.0),
            Vec3::new(gx, -1000.0, max_z + 500.0),
        ));
        rays.push((
            Vec3::new(min_x - 500.0, -1000.0, gz),
            Vec3::new(max_x + 500.0, -1000.0, gz),
        ));
        rays.push((
            Vec3::new(cx + (i as f32 - 1.5) * 2500.0, -2000.0, cz),
            Vec3::new(cx + (i as f32 - 1.5) * 2500.0, 2000.0, cz),
        ));
    }

    let enabled_walls: Vec<WallSegment> = if !world.sectors.is_empty() {
        world
            .sectors
            .iter()
            .filter(|s| s.disable == 0)
            .flat_map(|s| &world.walls[s.wall_offset..s.wall_offset + s.wall_len])
            .copied()
            .collect()
    } else if world.disable == 0 {
        world.walls.clone()
    } else {
        Vec::new()
    };
    let enabled_floors: Vec<FloorTriangle> = if !world.sectors.is_empty() {
        world
            .sectors
            .iter()
            .filter(|s| s.disable == 0)
            .flat_map(|s| &world.floors[s.floor_offset..s.floor_offset + s.floor_len])
            .copied()
            .collect()
    } else if world.disable == 0 {
        world.floors.clone()
    } else {
        Vec::new()
    };

    for (i, &(origin, target)) in rays.iter().enumerate() {
        for mode in [EyeRayMode::Thru, EyeRayMode::NoThru, EyeRayMode::AllNoThru] {
            let accel = world.check_hit_eyes(origin, target, mode, None, &[]);
            let brute = brute_force_check_hit_eyes(world, origin, target, mode);
            assert_eye_hit_eq(&format!("{label} ray#{i} mode={mode:?}"), accel, brute);
        }

        // AI LOS parity (`check_ai_los` vs brute-force `clCheckHitEyes(..., AllNoThru)`)
        let ai_accel = world.check_ai_los(origin, target);
        let total_dist = (target - origin).length();
        let ai_brute =
            match brute_force_check_hit_eyes(world, origin, target, EyeRayMode::AllNoThru) {
                Some(hit) if total_dist > 1e-4 => total_dist * hit.t,
                _ => -total_dist,
            };
        assert!(
            (ai_accel - ai_brute).abs() < 1e-2,
            "{label} ray#{i}: AI LOS mismatch accel={ai_accel} brute={ai_brute}"
        );

        // Acoustic occlusion parity
        let ac_accel = world.raycast_acoustic_occlusion(origin, target);
        let ac_brute =
            brute_acoustic_occlusion(origin, target, enabled_walls.iter(), enabled_floors.iter());
        assert_eq!(
            ac_accel.wall_hit_count, ac_brute.wall_hit_count,
            "{label} ray#{i}: acoustic wall_hit_count mismatch"
        );
        assert_eq!(
            ac_accel.slab_hit_count, ac_brute.slab_hit_count,
            "{label} ray#{i}: acoustic slab_hit_count mismatch"
        );
        assert!(
            (ac_accel.closest_t - ac_brute.closest_t).abs() < 1e-4,
            "{label} ray#{i}: acoustic closest_t mismatch"
        );
        assert!(
            (ac_accel.barrier_density - ac_brute.barrier_density).abs() < 1e-3,
            "{label} ray#{i}: acoustic barrier_density mismatch"
        );
    }
}

#[test]
fn spatial_grid_raycast_parity_on_retail_indoor_and_merged_outdoor_cld() {
    let Some(er01) = load_retail_cld("bg/er/er01.cld") else {
        return; // Retail assets absent in CI
    };
    verify_world_raycast_parity(&er01, "er01");

    if let Some(ap01) = load_retail_cld("bg/ap/ap01.cld") {
        verify_world_raycast_parity(&ap01, "ap01");
    }

    if let (Some(cb28), Some(cb29), Some(cb27), Some(cb36)) = (
        load_retail_cld("bg/cb/cb28.cld"),
        load_retail_cld("bg/cb/cb29.cld"),
        load_retail_cld("bg/cb/cb27.cld"),
        load_retail_cld("bg/cb/cb36.cld"),
    ) {
        verify_world_raycast_parity(&cb28, "cb28");

        let mut merged = CollisionWorld::merge(&[&cb28, &cb29, &cb27, &cb36]);
        assert_eq!(merged.sectors.len(), 4);
        verify_world_raycast_parity(&merged, "merged_cb_4tiles");

        // Disable sector 1 (`cb29`) and confirm `sector.disable != 0` skips only that sector
        merged.sectors[1].disable = 1;
        verify_world_raycast_parity(&merged, "merged_cb_sector1_disabled");
    }
}

#[test]
fn intersect_segment_xz_t_matches_intersect_segment_xz_and_clamp_camera() {
    let wall = WallSegment::new([-500.0, 1000.0], [500.0, 1000.0], -2000.0, 200.0, 1, 0);
    let t_only = intersect_segment_xz_t(0.0, 0.0, 0.0, 2000.0, &wall).expect("hit");
    let (t_full, _norm) = intersect_segment_xz(0.0, 0.0, 0.0, 2000.0, &wall).expect("hit");
    assert!((t_only - t_full).abs() < 1e-6);
    assert!((t_only - 0.5).abs() < 1e-6);

    let mut world = CollisionWorld::new();
    world.walls.push(wall);
    let clamped = world.clamp_camera(
        Vec3::new(0.0, -1000.0, 0.0),
        Vec3::new(0.0, -1000.0, 2000.0),
        &RaycastFilter::default(),
    );
    assert!((clamped.z - 1000.0).abs() < 1e-3);
}
