use super::*;
use sh2_assets::formats::kg::{parse_kg2, KgBoundingSphere, KgPart, KgStrip, KgStripGeometry};

fn vertical_bar_part(strip_type: u16) -> KgPart {
    KgPart {
        bone_or_object_id: 1,
        bounding_sphere: KgBoundingSphere {
            cx: 0,
            cy: -1000,
            cz: 0,
            radius: 1200,
        },
        world_matrix: Mat4::IDENTITY.to_cols_array_2d(),
        strips: vec![KgStrip {
            vertex_count: 4,
            strip_type,
            bounding_sphere: KgBoundingSphere {
                cx: 0,
                cy: -1000,
                cz: 0,
                radius: 1200,
            },
            geometry: KgStripGeometry::PlanarPolygon {
                normal: [0.0, 0.0, -1.0],
                vertices: vec![[-20, -2000, 0], [20, -2000, 0], [20, 0, 0], [-20, 0, 0]],
            },
        }],
    }
}

#[test]
fn kg2_strip_type_3_billboard_rotates_dynamically_toward_light_around_y_axis() {
    let part = vertical_bar_part(3);
    let mut scratch = ShadowVolumeScratch::default();

    // Light on +X axis (`(2000, -1000, 0)`): billboard must rotate the local XY bar so its width
    // spans Z (`[-20, +20]`) and its shadow extrudes along `-X` (never degenerate edge-on!).
    let mut out_x = Vec::new();
    let ctx_x = BgPartExtrudeContext {
        light_pos_mm: Vec3::new(2000.0, -1000.0, 0.0),
        light_dir: Vec3::NEG_X,
        view_pos_mm: Vec3::new(2500.0, -1000.0, 500.0),
        is_spotlight: true,
        spot_cam_angle: -0.5,
        spot_outer_cos: 0.707,
        env_flag: SHADOW_ENV_FLAG_FORCE_DRAW,
        extrude_dist_mm: 8000.0,
    };
    extrude_kg2_part_into(&part, Mat4::IDENTITY, &ctx_x, &mut scratch, &mut out_x);
    assert_eq!(out_x.len(), 36, "single quad bar -> 12 closed-volume tris");
    // Front cap vertices sit at x ≈ -4.0 (ray bias), z ∈ [-20.04, +20.04]; back cap extrudes to x ≈ -8000.
    let front_z_span = out_x[..6]
        .iter()
        .map(|v| v.position[2])
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), z| {
            (lo.min(z), hi.max(z))
        });
    let expected_z_span = 40.0 * ((2000.0 + FRONT_CAP_RAY_BIAS_MM) / 2000.0);
    assert!(
        (front_z_span.1 - front_z_span.0 - expected_z_span).abs() < 1e-2,
        "bar illuminated from +X must billboard its biased width along Z, got span {front_z_span:?} vs {expected_z_span}"
    );
    let min_x = out_x
        .iter()
        .map(|v| v.position[0])
        .fold(f32::INFINITY, f32::min);
    assert!(min_x < -7000.0, "shadow must extrude away from +X light");

    // Light on +Z axis (`(0, -1000, 2000)`): width spans X (`[-20, +20]`) and extrudes along `-Z`.
    let mut out_z = Vec::new();
    let ctx_z = BgPartExtrudeContext {
        light_pos_mm: Vec3::new(0.0, -1000.0, 2000.0),
        light_dir: Vec3::NEG_Z,
        ..ctx_x
    };
    extrude_kg2_part_into(&part, Mat4::IDENTITY, &ctx_z, &mut scratch, &mut out_z);
    assert_eq!(out_z.len(), 36);
    let front_x_span = out_z[..6]
        .iter()
        .map(|v| v.position[0])
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        });
    let expected_x_span = 40.0 * ((2000.0 + FRONT_CAP_RAY_BIAS_MM) / 2000.0);
    assert!(
        (front_x_span.1 - front_x_span.0 - expected_x_span).abs() < 1e-2,
        "bar illuminated from +Z must billboard its biased width along X, got span {front_x_span:?} vs {expected_x_span}"
    );
}

#[test]
fn kg2_strip_type_1_wall_culls_by_stored_away_normal_and_type_2_clamps_y_for_flag_888() {
    // Wall at z = 0 with stored normal (0, 0, -1) pointing INTO the shadowed (-Z) side:
    // casts shadow ONLY when light is on +Z (`(v0 - L) · N >= 0`), culled when light is on -Z!
    let wall_part = KgPart {
        bone_or_object_id: 12,
        bounding_sphere: KgBoundingSphere {
            cx: 0,
            cy: -1000,
            cz: 0,
            radius: 1500,
        },
        world_matrix: Mat4::IDENTITY.to_cols_array_2d(),
        strips: vec![KgStrip {
            vertex_count: 4,
            strip_type: 2,
            bounding_sphere: KgBoundingSphere {
                cx: 0,
                cy: -1000,
                cz: 0,
                radius: 1500,
            },
            geometry: KgStripGeometry::PlanarPolygon {
                normal: [0.0, 0.0, -1.0],
                vertices: vec![[-500, -2000, 0], [500, -2000, 0], [500, 0, 0], [-500, 0, 0]],
            },
        }],
    };
    let mut scratch = ShadowVolumeScratch::default();

    // Light on -Z (shadowed side) -> culled (`0` verts)
    let mut out_back = Vec::new();
    let ctx_back = BgPartExtrudeContext {
        light_pos_mm: Vec3::new(0.0, -1200.0, -1000.0),
        light_dir: Vec3::Z,
        view_pos_mm: Vec3::new(0.0, -1200.0, 1000.0),
        is_spotlight: true,
        spot_cam_angle: 0.9,
        spot_outer_cos: 0.707,
        env_flag: SHADOW_ENV_FLAG_FORCE_DRAW,
        extrude_dist_mm: 6000.0,
    };
    extrude_kg2_part_into(
        &wall_part,
        Mat4::IDENTITY,
        &ctx_back,
        &mut scratch,
        &mut out_back,
    );
    assert!(
        out_back.is_empty(),
        "wall with stored normal pointing toward -Z must NOT cast when light is at -Z"
    );

    // Light on +Z (lit side) with `env_flag == 888` and `cam_in_front` (`spot_cam_angle > 0`):
    // `strip_type == 2` clamps top vertices `y = -2000` up to `light_local.y = -1200`!
    let mut out_front = Vec::new();
    let ctx_front = BgPartExtrudeContext {
        light_pos_mm: Vec3::new(0.0, -1200.0, 1000.0),
        light_dir: Vec3::NEG_Z,
        view_pos_mm: Vec3::new(0.0, -1200.0, -500.0),
        is_spotlight: true,
        spot_cam_angle: 0.9,
        spot_outer_cos: 0.707,
        env_flag: SHADOW_ENV_FLAG_FORCE_Y_CLAMP,
        extrude_dist_mm: 6000.0,
    };
    extrude_kg2_part_into(
        &wall_part,
        Mat4::IDENTITY,
        &ctx_front,
        &mut scratch,
        &mut out_front,
    );
    assert_eq!(out_front.len(), 36);
    let min_front_y = out_front[..6]
        .iter()
        .map(|v| v.position[1])
        .fold(f32::INFINITY, f32::min);
    assert!(
        (min_front_y - (-1200.0)).abs() < 1e-3,
        "flag == 888 strip_type == 2 must clamp front-cap top Y to light_local.y (-1200), got {min_front_y}"
    );
}

#[test]
fn kg2_env_flag_666_suppresses_all_geometry() {
    let part = vertical_bar_part(3);
    let mut scratch = ShadowVolumeScratch::default();
    let mut out = Vec::new();
    let ctx = BgPartExtrudeContext {
        light_pos_mm: Vec3::new(1000.0, -1000.0, 0.0),
        light_dir: Vec3::NEG_X,
        view_pos_mm: Vec3::new(1500.0, -1000.0, 0.0),
        is_spotlight: true,
        spot_cam_angle: -0.5,
        spot_outer_cos: 0.707,
        env_flag: SHADOW_ENV_FLAG_SUPPRESS,
        extrude_dist_mm: 6000.0,
    };
    extrude_kg2_part_into(&part, Mat4::IDENTITY, &ctx, &mut scratch, &mut out);
    assert!(out.is_empty());
}

#[test]
fn retail_ap104_and_hp37_kg2_extrude_billboard_bars_and_polarity_fixed_strips() {
    let root = sh2_assets::AssetPathResolver::resolve().game_root;
    let ap104_path = root.join("data/bg/ap/ap104.kg2");
    let hp37_path = root.join("data/bg/hp/hp37.kg2");
    if !ap104_path.exists() || !hp37_path.exists() {
        return;
    }

    // 1. `ap104.kg2` (kagikeri 3F stairwell with 48 `strip_type == 3` iron bars)
    let ap104 = parse_kg2(&std::fs::read(&ap104_path).unwrap()).expect("parse ap104.kg2");
    let bar_count = ap104
        .parts
        .iter()
        .flat_map(|p| &p.strips)
        .filter(|s| s.strip_type == 3)
        .count();
    assert_eq!(bar_count, 48, "retail ap104.kg2 has 48 strip_type=3 bars");

    let mut scratch = ShadowVolumeScratch::default();
    let mut out = Vec::new();
    let ctx = BgPartExtrudeContext {
        light_pos_mm: Vec3::new(59_400.0, -1200.0, 14_500.0),
        light_dir: Vec3::new(0.0, 0.0, -1.0),
        view_pos_mm: Vec3::new(59_400.0, -1500.0, 16_000.0),
        is_spotlight: true,
        spot_cam_angle: -0.9,
        spot_outer_cos: 0.707,
        env_flag: SHADOW_ENV_FLAG_FORCE_DRAW,
        extrude_dist_mm: 8000.0,
    };
    for part in &ap104.parts {
        let mat = if part.has_embedded_matrix() {
            Mat4::from_cols_array_2d(&part.world_matrix)
        } else {
            Mat4::IDENTITY
        };
        extrude_kg2_part_into(part, mat, &ctx, &mut scratch, &mut out);
    }
    assert!(
        out.len() >= 48 * 36,
        "all 48 billboard bars in ap104.kg2 must emit closed shadow volumes, got {} verts",
        out.len()
    );

    // 2. `hp37.kg2` (17 `strip_type == 3` bars + 27 `strip_type == 5` inverted strips)
    let hp37 = parse_kg2(&std::fs::read(&hp37_path).unwrap()).expect("parse hp37.kg2");
    out.clear();
    let first_p = &hp37.parts[0];
    let hp_light = Vec3::new(
        first_p.world_matrix[3][0] + 1000.0,
        first_p.world_matrix[3][1] - 1200.0,
        first_p.world_matrix[3][2] + 1000.0,
    );
    let hp_ctx = BgPartExtrudeContext {
        light_pos_mm: hp_light,
        light_dir: Vec3::new(-0.7, 0.0, -0.7).normalize(),
        view_pos_mm: hp_light + Vec3::new(500.0, 0.0, 500.0),
        is_spotlight: true,
        spot_cam_angle: -0.5,
        spot_outer_cos: 0.707,
        env_flag: SHADOW_ENV_FLAG_FORCE_DRAW,
        extrude_dist_mm: 6000.0,
    };
    for part in &hp37.parts {
        let mat = if part.has_embedded_matrix() {
            Mat4::from_cols_array_2d(&part.world_matrix)
        } else {
            Mat4::IDENTITY
        };
        extrude_kg2_part_into(part, mat, &hp_ctx, &mut scratch, &mut out);
    }
    assert!(out.len() >= 17 * 36);
}

#[test]
fn part_vs_strip_spot_cull_matches_sh2pc_00444960_and_filters_tri_strips() {
    let cos_outer = 0.707_f32;
    let sin_outer = (1.0 - cos_outer * cos_outer).sqrt();
    let light_pos = Vec3::ZERO;
    let light_dir = Vec3::Z;

    // Large room-sized sphere centered slightly behind the light plane (`proj = -100`, `r = 2500`):
    // - Part-level (`0x00444a40..0x00444b08`) has NO `proj < 0` reject and uses 2D XZ dist -> PASS.
    // - Strip-level (`0x00444bc9..0x00444dc1`) rejects `proj < 0` -> CULL.
    let behind_room_sphere = KgBoundingSphere {
        cx: 0,
        cy: 0,
        cz: -100,
        radius: 2500,
    };
    assert!(part_passes_bg_spot_cull(
        behind_room_sphere,
        Mat4::IDENTITY,
        light_pos,
        light_dir,
        cos_outer,
        sin_outer
    ));
    assert!(!strip_passes_bg_spot_cull(
        behind_room_sphere,
        Mat4::IDENTITY,
        light_pos,
        light_dir,
        cos_outer,
        sin_outer
    ));

    // Sphere inside the 45-deg cone and 2D XZ range (`horiz = 4500 <= 5200`),
    // yet outside 3D range (`sqrt(3500^2 + 4500^2) = 5700.9 > 5200`):
    // - Part-level uses 2D XZ distance (`_DAT_00932afc`) -> PASS.
    // - Strip-level uses 3D distance (`5700.9 > 5200`) -> CULL.
    let high_y_sphere = KgBoundingSphere {
        cx: 0,
        cy: 3500,
        cz: 4500,
        radius: 200,
    };
    assert!(part_passes_bg_spot_cull(
        high_y_sphere,
        Mat4::IDENTITY,
        light_pos,
        light_dir,
        cos_outer,
        sin_outer
    ));
    assert!(!strip_passes_bg_spot_cull(
        high_y_sphere,
        Mat4::IDENTITY,
        light_pos,
        light_dir,
        cos_outer,
        sin_outer
    ));

    // Two closed `strip_type == 6` triangles in one part: one in front inside cone (`z=+1000`),
    // one behind the light (`z=-1000`). Only the front strip must extrude!
    let make_tri_strip = |cz: i16| KgStrip {
        vertex_count: 3,
        strip_type: 6,
        bounding_sphere: KgBoundingSphere {
            cx: 0,
            cy: 0,
            cz,
            radius: 150,
        },
        geometry: KgStripGeometry::TriangleStrip {
            vertices: vec![[-100, -100, cz], [-100, 100, cz], [100, 0, cz]],
            face_normals: vec![[0.0, 0.0, -1.0]],
        },
    };
    let part = KgPart {
        bone_or_object_id: 7,
        bounding_sphere: KgBoundingSphere {
            cx: 0,
            cy: 0,
            cz: 0,
            radius: 2000,
        },
        world_matrix: Mat4::IDENTITY.to_cols_array_2d(),
        strips: vec![make_tri_strip(1000), make_tri_strip(-1000)],
    };
    let mut scratch = ShadowVolumeScratch::default();
    let mut out = Vec::new();
    let ctx = BgPartExtrudeContext {
        light_pos_mm: light_pos,
        light_dir,
        view_pos_mm: Vec3::new(0.0, 0.0, -500.0),
        is_spotlight: true,
        spot_cam_angle: -1.0,
        spot_outer_cos: cos_outer,
        env_flag: 0,
        extrude_dist_mm: 4000.0,
    };
    extrude_kg2_part_into(&part, Mat4::IDENTITY, &ctx, &mut scratch, &mut out);
    // 1 triangle extruded = 1 front + 1 back + 3 side quads (6 tris) = 8 tris = 24 verts.
    assert_eq!(
        out.len(),
        24,
        "only the front strip_type=6 strip may extrude"
    );
    assert!(out.iter().all(|v| v.position[2] >= 1000.0));
}

#[test]
fn planar_wall_shifts_inward_along_stored_normal_and_stays_watertight() {
    let wall = KgPart {
        bone_or_object_id: 3,
        bounding_sphere: KgBoundingSphere {
            cx: 0,
            cy: 0,
            cz: 0,
            radius: 1000,
        },
        world_matrix: Mat4::IDENTITY.to_cols_array_2d(),
        strips: vec![KgStrip {
            vertex_count: 4,
            strip_type: 1,
            bounding_sphere: KgBoundingSphere {
                cx: 0,
                cy: 0,
                cz: 0,
                radius: 1000,
            },
            geometry: KgStripGeometry::PlanarPolygon {
                normal: [0.0, 0.0, -1.0],
                vertices: vec![
                    [-500, -500, 0],
                    [500, -500, 0],
                    [500, 500, 0],
                    [-500, 500, 0],
                ],
            },
        }],
    };
    let mut scratch = ShadowVolumeScratch::default();
    let mut out = Vec::new();
    let ctx = BgPartExtrudeContext {
        light_pos_mm: Vec3::new(0.0, 0.0, 1000.0),
        light_dir: Vec3::NEG_Z,
        view_pos_mm: Vec3::new(0.0, 0.0, 2000.0),
        is_spotlight: true,
        spot_cam_angle: -1.0,
        spot_outer_cos: 0.5,
        env_flag: SHADOW_ENV_FLAG_FORCE_DRAW,
        extrude_dist_mm: 4000.0,
    };
    extrude_kg2_part_into(&wall, Mat4::IDENTITY, &ctx, &mut scratch, &mut out);
    assert_eq!(out.len(), 36);
    // Front cap (indices 0..6) must shift inward along N_stored = (0, 0, -1) by 2.0 mm -> z = -2.0.
    for v in &out[..6] {
        assert!((v.position[2] - (-PLANAR_FRONT_CAP_INWARD_BIAS_MM)).abs() < 1e-4);
    }
    // Side-quad near vertices must match z = -2.0 (watertight with front cap).
    let near_side_z: Vec<f32> = out[12..]
        .iter()
        .map(|v| v.position[2])
        .filter(|&z| z > -100.0)
        .collect();
    assert!(!near_side_z.is_empty());
    assert!(near_side_z
        .iter()
        .all(|&z| (z - (-PLANAR_FRONT_CAP_INWARD_BIAS_MM)).abs() < 1e-4));
}

#[test]
fn part_and_strip_spot_cull_guard_degenerate_sin_outer_without_nan_or_panic() {
    let sphere = KgBoundingSphere {
        cx: 0,
        cy: 0,
        cz: 1000,
        radius: 250,
    };
    let light_pos = Vec3::ZERO;
    let light_dir = Vec3::Z;

    for sin_outer in [0.0_f32, -0.0_f32, 1e-7_f32, f32::NAN, f32::INFINITY] {
        // Sphere directly along spotlight axis with degenerate cone (`cos_outer = 1.0`):
        // must evaluate cleanly to `true` without `inf`/`NaN` turning the dot check false.
        assert!(part_passes_bg_spot_cull(
            sphere,
            Mat4::IDENTITY,
            light_pos,
            light_dir,
            1.0,
            sin_outer
        ));
        assert!(strip_passes_bg_spot_cull(
            sphere,
            Mat4::IDENTITY,
            light_pos,
            light_dir,
            1.0,
            sin_outer
        ));
    }

    // Off-axis sphere well outside a tight cone (`cos_outer = 1.0`, `sin_outer = 0.0`) still culls.
    let off_axis = KgBoundingSphere {
        cx: 2000,
        cy: 0,
        cz: 1000,
        radius: 10,
    };
    assert!(!part_passes_bg_spot_cull(
        off_axis,
        Mat4::IDENTITY,
        light_pos,
        light_dir,
        1.0,
        0.0
    ));
    assert!(!strip_passes_bg_spot_cull(
        off_axis,
        Mat4::IDENTITY,
        light_pos,
        light_dir,
        1.0,
        0.0
    ));
}
