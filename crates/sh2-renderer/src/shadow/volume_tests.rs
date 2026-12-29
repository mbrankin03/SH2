use super::*;
use sh2_assets::formats::kg::{KgBoundingSphere, KgPart, KgStrip, KgStripGeometry};

fn single_quad_kg() -> KgFile {
    KgFile {
        header_flags: 0,
        header_type: 0,
        parts: vec![KgPart {
            bone_or_object_id: 0,
            bounding_sphere: KgBoundingSphere::default(),
            world_matrix: Mat4::IDENTITY.to_cols_array_2d(),
            strips: vec![KgStrip {
                vertex_count: 4,
                strip_type: 4,
                bounding_sphere: KgBoundingSphere::default(),
                geometry: KgStripGeometry::PlanarPolygon {
                    normal: [0.0, 0.0, 1.0],
                    vertices: vec![
                        [-100, -100, 0],
                        [100, -100, 0],
                        [100, 100, 0],
                        [-100, 100, 0],
                    ],
                },
            }],
        }],
    }
}

#[test]
fn extrude_kg1_produces_closed_volume_with_caps_and_sides() {
    let kg = single_quad_kg();
    let mats = [Mat4::IDENTITY.to_cols_array_2d()];
    let verts = extrude_kg1_stencil_volume(&kg, &mats, Vec3::new(0.0, 0.0, 1000.0), 5000.0);
    // 2 front-cap tris + 2 back-cap tris + 4 silhouette edges * 2 tris = 12 tris = 36 verts
    assert_eq!(verts.len(), 36);
    assert!(verts.iter().all(|v| v.position[2] <= 1.0));
}

#[test]
fn flatten_kg1_drop_shadow_projects_onto_floor_plane() {
    let kg = single_quad_kg();
    let mats = [Mat4::IDENTITY.to_cols_array_2d()];
    let verts = flatten_kg1_drop_shadow(&kg, &mats, 500.0, Vec3::new(0.0, 1.0, 0.0));
    assert_eq!(verts.len(), 6);
    for v in &verts {
        assert!((v.position[1] - (500.0 - DROP_SHADOW_FLOOR_BIAS_MM)).abs() < 1e-3);
    }
    assert_eq!(DROP_SHADOW_FLOOR_BIAS_MM, 10.0);
    assert_eq!(PC_DROP_SHADOW_FLOOR_BIAS_MM, 16.0);
    assert_eq!(DEFAULT_BG_SHADOW_EXTRUDE_DIST_MM, 6_000.0);
    assert_eq!(DEFAULT_CHR_SHADOW_EXTRUDE_DIST_MM, 4_000.0);
}

#[test]
fn flatten_kg1_drop_shadow_with_pc_bias_places_ru73_mary_shadow_at_neg_16011() {
    let kg = single_quad_kg();
    let mats = [Mat4::from_translation(Vec3::new(0.0, -16_800.0, 0.0)).to_cols_array_2d()];
    let verts = flatten_kg1_drop_shadow_with_bias(
        &kg,
        &mats,
        -15_995.0,
        Vec3::Y,
        Some(0x109),
        0x58,
        &[],
        PC_DROP_SHADOW_FLOOR_BIAS_MM,
    );
    assert_eq!(verts.len(), 6);
    for v in &verts {
        assert!(
            (v.position[1] - (-16_011.0)).abs() < 1e-3,
            "expected target_y = -15995.0 - 16.0 = -16011.0, got {}",
            v.position[1]
        );
    }
}

#[test]
fn flatten_kg1_drop_shadow_matches_unclamped_sce_vu0_drop_shadow_matrix() {
    let kg = single_quad_kg();
    let mats = [Mat4::IDENTITY.to_cols_array_2d()];
    let light_dir = Vec3::new(1.0, 0.1, 0.0);
    let dir = light_dir.normalize();
    let floor_y = 5000.0;
    let target_y = floor_y - DROP_SHADOW_FLOOR_BIAS_MM;
    let verts = flatten_kg1_drop_shadow(&kg, &mats, floor_y, light_dir);
    let expected_t = (target_y - (-100.0)) / dir.y;
    let expected_x = -100.0 + dir.x * expected_t;
    assert!(expected_t > 2500.0);
    assert!((verts[0].position[0] - expected_x).abs() < 1e-2);
    assert!((verts[0].position[1] - target_y).abs() < 1e-3);
}

#[test]
fn extrude_dist_guard_rejects_non_positive_or_non_finite_and_preserves_small_positive() {
    let kg = single_quad_kg();
    let mats = [Mat4::IDENTITY.to_cols_array_2d()];
    let light = Vec3::new(0.0, 0.0, 1000.0);

    for bad in [0.0, -100.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(
            extrude_kg1_stencil_volume(&kg, &mats, light, bad).is_empty(),
            "kg1 must emit 0 verts for bad extrude_dist_mm={bad}"
        );
        assert!(
            extrude_kg2_stencil_volume(&kg, light, bad).is_empty(),
            "kg2 must emit 0 verts for bad extrude_dist_mm={bad}"
        );
    }

    let small = extrude_kg1_stencil_volume(&kg, &mats, light, 100.0);
    assert_eq!(small.len(), 36);
    let min_z = small
        .iter()
        .map(|v| v.position[2])
        .fold(f32::INFINITY, f32::min);
    assert!(
        min_z > -150.0 && min_z < -50.0,
        "expected ~-100 mm extrusion without 500 mm clamp, got min_z={min_z}"
    );
}

#[test]
fn flatten_kg1_drop_shadow_fallback_matches_negated_slus_1871_slope() {
    let kg = single_quad_kg();
    let mats = [Mat4::IDENTITY.to_cols_array_2d()];
    let floor_y = 1000.0;
    let target_y = floor_y - DROP_SHADOW_FLOOR_BIAS_MM;

    for degenerate_dir in [Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0)] {
        let verts = flatten_kg1_drop_shadow(&kg, &mats, floor_y, degenerate_dir);
        assert_eq!(verts.len(), 6);
        let dy = target_y - (-100.0);
        let expected_x = -100.0 + (-0.1) * dy;
        let expected_z = 0.0 + (-0.1) * dy;
        assert!(
            (verts[0].position[0] - expected_x).abs() < 1e-3,
            "expected x={expected_x}, got {}",
            verts[0].position[0]
        );
        assert!(
            (verts[0].position[2] - expected_z).abs() < 1e-3,
            "expected z={expected_z}, got {}",
            verts[0].position[2]
        );
    }
}

#[test]
fn front_cap_ray_bias_clamps_to_quarter_extrude_dist_and_matches_side_near_edges() {
    let kg = single_quad_kg();
    let mats = [Mat4::IDENTITY.to_cols_array_2d()];
    let light = Vec3::new(0.0, 0.0, 1000.0);

    // Normal extrusion (4000 mm): front cap biased by full `FRONT_CAP_RAY_BIAS_MM` (4.0 mm) away from light (`z < 0`).
    let normal = extrude_kg1_stencil_volume(&kg, &mats, light, 4000.0);
    assert_eq!(normal.len(), 36);
    // `extrude_part_triangles` interleaves (front, back) per triangle: `[0..3]` & `[6..9]` are
    // front caps, `[3..6]` & `[9..12]` are back caps, and `[12..]` are side quads.
    let front_verts = [&normal[0..3], &normal[6..9]].concat();
    let front_max_z = front_verts
        .iter()
        .map(|v| v.position[2])
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        front_max_z < -3.9 && front_max_z > -4.1,
        "expected front cap biased ~-4.0 mm along ray, got max_z={front_max_z}"
    );
    // Side-quad near vertices must match front-cap vertices identically (watertight).
    let front_pts: Vec<[i32; 3]> = front_verts
        .iter()
        .map(|v| v.position.map(|c| (c * 100.0).round() as i32))
        .collect();
    for v in &normal[12..] {
        if v.position[2] > -100.0 {
            let key = v.position.map(|c| (c * 100.0).round() as i32);
            assert!(
                front_pts.contains(&key),
                "side-quad near vertex {key:?} must match a front-cap vertex"
            );
        }
    }

    // Tiny extrusion (8.0 mm): ray bias must clamp to `0.25 * 8.0 = 2.0` mm.
    let short = extrude_kg1_stencil_volume(&kg, &mats, light, 8.0);
    let short_front_max_z = [&short[0..3], &short[6..9]]
        .concat()
        .iter()
        .map(|v| v.position[2])
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        short_front_max_z < -1.9 && short_front_max_z > -2.1,
        "expected clamped ray bias ~-2.0 mm for 8 mm extrusion, got {short_front_max_z}"
    );
}

#[test]
fn drop_shadow_distance_fade_and_weapon_inheritance_match_sh2pc() {
    // `SLUS_202.28` `0x001a4eb0:1553-1571` / `sh2pc.exe` `FUN_005a7560:2202-2220`
    assert_eq!(evaluate_drop_shadow_distance_fade(0.0), 1.0);
    assert_eq!(evaluate_drop_shadow_distance_fade(4000.0), 1.0);
    assert!((evaluate_drop_shadow_distance_fade(4500.0) - 0.5).abs() < 1e-5);
    assert!((evaluate_drop_shadow_distance_fade(4700.0) - 0.3).abs() < 1e-5);
    assert!((evaluate_drop_shadow_distance_fade(6000.0) - 0.3).abs() < 1e-5);
    assert!((evaluate_drop_shadow_distance_fade(12000.0) - 0.3).abs() < 1e-5);
    assert!((evaluate_drop_shadow_distance_fade(f32::NAN) - 0.3).abs() < 1e-5);

    // Unlisted `chara_id` (`0x0108` Eddie) falls back to `FUN_005a9740:3594` `(-700, 0)`.
    let kg = single_quad_kg(); // vertices at y = -100..+100
    let mats = [Mat4::from_translation(Vec3::new(0.0, -350.0, 0.0)).to_cols_array_2d()];
    let unlisted = flatten_kg1_drop_shadow_with_options(
        &kg,
        &mats,
        0.0,
        Vec3::Y,
        Some(0x0108),
        0x48,
        &[],
        PC_DROP_SHADOW_FLOOR_BIAS_MM,
        0.5,
        None,
    );
    assert_eq!(unlisted.len(), 6);
    // Vertex at y=-450 -> height_alpha = (-450 - (-700)) / 700 = 250/700, * fade 0.5
    let expected_top = (250.0 / 700.0) * 0.5;
    assert!((unlisted[0].alpha - expected_top).abs() < 1e-4);

    // Inherited `height_range_override` for weapon (`0x800..=0x80a`, `FUN_005aa620:4195-4203`)
    let weapon = flatten_kg1_drop_shadow_with_options(
        &kg,
        &mats,
        0.0,
        Vec3::Y,
        Some(0x0802),
        0x48,
        &[],
        PC_DROP_SHADOW_FLOOR_BIAS_MM,
        0.8,
        Some((-1000.0, -300.0)),
    );
    // Vertex at y=-250 >= -300 -> height_alpha = 1.0, * 0.8 = 0.8
    let max_alpha = weapon.iter().map(|v| v.alpha).fold(0.0f32, f32::max);
    assert!((max_alpha - 0.8).abs() < 1e-5);
}

#[test]
fn drop_shadow_tilted_ground_plane_and_drop_env_alpha_match_ps2_and_sh2pc() {
    // 1. Tilted ground-normal projection (`sh2shd_make_drop_shadow_plane` `0x001a5660` +
    //    `FUN_005a4b50` `0x005a4b50`): plane through `(0, -10, 0)` with normal `(0.5, -0.8660254, 0)`.
    let plane_origin = Vec3::new(0.0, -10.0, 0.0);
    let normal = Vec3::new(0.5, -0.866_025_4, 0.0).normalize();
    let wp = Vec3::new(200.0, -500.0, 100.0);
    let projected = evaluate_drop_shadow_plane_projection(wp, plane_origin, normal, Vec3::Y);
    // Projected point MUST lie exactly on `dot(n, Q - plane_origin) == 0`.
    assert!(
        normal.dot(projected - plane_origin).abs() < 1e-4,
        "projected point {projected:?} must lie on tilted plane"
    );
    // Since `light_dir = (0, 1, 0)`, X and Z are unchanged and Y solves `0.5*200 - 0.8660254*(y + 10) = 0`.
    assert!((projected.x - 200.0).abs() < 1e-4);
    assert!((projected.z - 100.0).abs() < 1e-4);
    let expected_y = -10.0 + (0.5 * 200.0) / 0.866_025_4;
    assert!((projected.y - expected_y).abs() < 1e-3);

    // 2. `FUN_004445c0` (`0x004445c0:0x4445f0..0x44479a`) `DropShadowEnv` per-vertex alpha:
    //    `ap84` (`param1 = 32.0, radius_or_alpha = 32.0`) -> uniform `64.0 / 255.0 ≈ 0.251`.
    let ap84_env = super::super::shadow_env::sh2shd_get_drop_shadow_env(9, 0x54, 0.0, 0.0);
    let a_head = evaluate_drop_shadow_env_alpha(-700.0, -700.0, 0.0, ap84_env, 1.0);
    let a_feet = evaluate_drop_shadow_env_alpha(0.0, -700.0, 0.0, ap84_env, 1.0);
    assert!((a_head - 64.0 / 255.0).abs() < 1e-5);
    assert!((a_feet - 64.0 / 255.0).abs() < 1e-5);

    //    `default_drop_env` (`param1 = 0.0, radius_or_alpha = 32.0`) -> `0.0` head, `64/255` feet.
    let def_env = super::super::shadow_env::DEFAULT_DROP_ENV;
    assert_eq!(
        evaluate_drop_shadow_env_alpha(-700.0, -700.0, 0.0, def_env, 1.0),
        0.0
    );
    assert!(
        (evaluate_drop_shadow_env_alpha(0.0, -700.0, 0.0, def_env, 1.0) - 64.0 / 255.0).abs()
            < 1e-5
    );
    //    `demo_id == 3` (`high_y == low_y`) -> `128.0 / 255.0 ≈ 0.502`.
    assert!(
        (evaluate_drop_shadow_env_alpha(-500.0, 0.0, 0.0, def_env, 1.0) - 128.0 / 255.0).abs()
            < 1e-5
    );
}

#[test]
fn self_parallel_planar_volume_projects_back_cap_to_ground_plus_100() {
    let kg = single_quad_kg(); // vertices at y = -100..+100
    let mats = [Mat4::from_translation(Vec3::new(0.0, -500.0, 0.0)).to_cols_array_2d()];
    let mut scratch = ShadowVolumeScratch::default();
    let mut out = Vec::new();
    // Light offset above character (`y = -1500.0`), plane at `ground_y + 100.0 = 100.0`.
    extrude_kg1_self_parallel_planar_volume_into(
        &kg,
        &mats,
        Vec3::new(0.0, -1500.0, 300.0),
        100.0,
        &[],
        &mut scratch,
        &mut out,
    );
    assert!(!out.is_empty());
    let max_y = out
        .iter()
        .map(|v| v.position[1])
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        (max_y - 100.0).abs() < 1e-3,
        "self-parallel back-cap must project to plane y = 100.0, got {max_y}"
    );
}

#[test]
fn sh2_445_drop_shadow_clamps_below_plane_orthogonally_without_backward_inversion() {
    // Planted sole at `y = 0.0` with `PC_DROP_SHADOW_FLOOR_BIAS_MM = 16.0` gives `plane_origin.y = -16.0`.
    // In PS2 Y-down (`n = (0, -1, 0)`), `t < 0.0` must clamp orthogonally to `(x, -16.0, z)` instead
    // of projecting backward/upward along `-dir`.
    let plane_origin = Vec3::new(0.0, -PC_DROP_SHADOW_FLOOR_BIAS_MM, 0.0);
    let light_dir = Vec3::from_array(PS2_DEFAULT_DROP_SHADOW_LIGHT_DIR).normalize();
    let planted = Vec3::new(79_078.0, 0.0, -59_547.0);
    let clamped =
        evaluate_drop_shadow_plane_projection(planted, plane_origin, Vec3::NEG_Y, light_dir);
    assert!((clamped.x - planted.x).abs() < 1e-4);
    assert!((clamped.y - (-PC_DROP_SHADOW_FLOOR_BIAS_MM)).abs() < 1e-4);
    assert!((clamped.z - planted.z).abs() < 1e-4);

    // Above-plane vertices (`t > 0`) still project identically along `light_dir`.
    let knee = Vec3::new(79_078.0, -500.0, -59_547.0);
    let proj = evaluate_drop_shadow_plane_projection(knee, plane_origin, Vec3::NEG_Y, light_dir);
    assert!((proj.y - (-16.0)).abs() < 1e-4);
    assert!(proj.x < knee.x, "light_dir.x < 0 must shift knee shadow -X");
}

#[test]
fn sh2_445_kg1_spotlight_culling_respects_flag_and_native_enhanced_behind_hemisphere() {
    let kg = KgFile {
        header_flags: 0,
        header_type: 0,
        parts: vec![KgPart {
            bone_or_object_id: 0,
            bounding_sphere: KgBoundingSphere {
                cx: 0,
                cy: -500,
                cz: -1200, // behind light pointing +Z
                radius: 200,
            },
            world_matrix: Mat4::IDENTITY.to_cols_array_2d(),
            strips: vec![KgStrip {
                vertex_count: 4,
                strip_type: 4,
                bounding_sphere: KgBoundingSphere {
                    cx: 0,
                    cy: -500,
                    cz: -1200,
                    radius: 200,
                },
                geometry: KgStripGeometry::PlanarPolygon {
                    normal: [0.0, 0.0, 1.0],
                    vertices: vec![
                        [-100, -600, -1200],
                        [100, -600, -1200],
                        [100, -400, -1200],
                        [-100, -400, -1200],
                    ],
                },
            }],
        }],
    };
    let mats = [Mat4::IDENTITY.to_cols_array_2d()];
    let light_pos = Vec3::new(0.0, -1000.0, 0.0);
    let mut scratch = ShadowVolumeScratch::default();
    let mut out = Vec::new();

    // `flag == 0`: `FUN_00444960` culls behind-spotlight part/strip.
    extrude_kg1_stencil_volume_with_spot_cull_into(
        &kg,
        &mats,
        light_pos,
        4000.0,
        &[],
        Some(ChrSpotCullContext {
            light_dir: Vec3::Z,
            spot_outer_cos: std::f32::consts::FRAC_1_SQRT_2,
            env_flag: 0,
            cull_behind_hemisphere_when_forced: false,
        }),
        &mut scratch,
        &mut out,
    );
    assert!(
        out.is_empty(),
        "flag=0 must cull .kg1 behind spotlight plane"
    );

    // `flag == 999` + `cull_behind_hemisphere_when_forced == false` (`Ps2Authentic` parity): emits!
    out.clear();
    extrude_kg1_stencil_volume_with_spot_cull_into(
        &kg,
        &mats,
        light_pos,
        4000.0,
        &[],
        Some(ChrSpotCullContext {
            light_dir: Vec3::Z,
            spot_outer_cos: std::f32::consts::FRAC_1_SQRT_2,
            env_flag: 999,
            cull_behind_hemisphere_when_forced: false,
        }),
        &mut scratch,
        &mut out,
    );
    assert!(
        !out.is_empty(),
        "flag=999 strict retail parity must bypass cull"
    );

    // `flag == 999` + `cull_behind_hemisphere_when_forced == true` (`NativeEnhanced`, `ps97`): culls!
    out.clear();
    extrude_kg1_stencil_volume_with_spot_cull_into(
        &kg,
        &mats,
        light_pos,
        4000.0,
        &[],
        Some(ChrSpotCullContext {
            light_dir: Vec3::Z,
            spot_outer_cos: std::f32::consts::FRAC_1_SQRT_2,
            env_flag: 999,
            cull_behind_hemisphere_when_forced: true,
        }),
        &mut scratch,
        &mut out,
    );
    assert!(
        out.is_empty(),
        "NativeEnhanced must cull behind-hemisphere .kg1 even when flag=999"
    );
}
