use super::*;

fn identity_skin() -> [[[f32; 4]; 4]; 1] {
    [[
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]]
}

#[test]
fn quantize_ndc_z_matches_sh2pc_4096_buckets() {
    assert_eq!(quantize_ndc_z_to_ot_bucket(-0.1, 1.0), 0);
    assert_eq!(quantize_ndc_z_to_ot_bucket(0.0, 1.0), 0);
    assert_eq!(quantize_ndc_z_to_ot_bucket(0.5, 1.0), 2048);
    assert_eq!(quantize_ndc_z_to_ot_bucket(1.0, 1.0), 4095);
    assert_eq!(quantize_ndc_z_to_ot_bucket(1.5, 1.0), 4095);
    assert_eq!(quantize_ndc_z_to_ot_bucket(0.5, -1.0), 0);

    // Reverse-Z maps near (`ndc_z = 1.0`) -> bucket `0` and far (`ndc_z = 0.0`) -> bucket `4095`.
    assert_eq!(quantize_reverse_z_to_far_ot_bucket(1.0, 1.0), 0);
    assert_eq!(quantize_reverse_z_to_far_ot_bucket(0.0, 1.0), 4095);
    assert!(
        quantize_reverse_z_to_far_ot_bucket(0.2, 1.0)
            > quantize_reverse_z_to_far_ot_bucket(0.8, 1.0)
    );
}

#[test]
fn sorts_triangles_strictly_far_to_near_by_farthest_vertex_and_coalesces_runs() {
    // Camera at origin looking down -Z (`proj * view` maps `-z` from 100..5000 mm to `[0, 1]`).
    let view = glam::Mat4::look_at_rh(glam::Vec3::ZERO, glam::Vec3::NEG_Z, glam::Vec3::Y);
    let proj = glam::Mat4::perspective_rh(45.0f32.to_radians(), 1.0, 100.0, 5000.0);
    let vp = proj * view;

    // 3 triangles:
    // - tri 0 (prim 0, near): z = -300
    // - tri 1 (prim 1, far):  z = -2000 (one vertex at -2500 -> max depth wins)
    // - tri 2 (prim 1, mid):  z = -900
    let positions = [
        // tri 0 (indices 0,1,2)
        [-10.0, 0.0, -300.0],
        [10.0, 0.0, -300.0],
        [0.0, 10.0, -300.0],
        // tri 1 (indices 3,4,5)
        [-10.0, 0.0, -2000.0],
        [10.0, 0.0, -2000.0],
        [0.0, 10.0, -2500.0],
        // tri 2 (indices 6,7,8)
        [-10.0, 0.0, -900.0],
        [10.0, 0.0, -900.0],
        [0.0, 10.0, -900.0],
    ];
    let bones = [[0u16; 4]; 9];
    let weights = [[1.0, 0.0, 0.0, 0.0]; 9];

    let mut data = TransparentSortData::default();
    let mut map = HashMap::new();
    data.push_primitive_triangles(
        0,
        &[[0, 1, 2]],
        false,
        &positions,
        &bones,
        &weights,
        &mut map,
    );
    data.push_primitive_triangles(
        1,
        &[[3, 4, 5], [6, 7, 8]],
        false,
        &positions,
        &bones,
        &weights,
        &mut map,
    );

    let mut scratch = TransparentSortScratch::default();
    sort_transparent_triangles(
        &data,
        &identity_skin(),
        &vp,
        &[true, true],
        PlayerMeshVisibility::FullBody,
        false,
        &mut scratch,
    );

    // Far-to-near order: tri 1 (3,4,5) -> tri 2 (6,7,8) -> tri 0 (0,1,2)
    // Winding of every triangle is preserved verbatim.
    assert_eq!(scratch.sorted_indices, vec![3, 4, 5, 6, 7, 8, 0, 1, 2]);
    // Contiguous prim 1 triangles (tri 1 + tri 2) coalesce into a single 6-index run.
    assert_eq!(
        scratch.sorted_runs,
        vec![
            SortedTransparentRun {
                prim_idx: 1,
                first_index: 0,
                index_count: 6,
            },
            SortedTransparentRun {
                prim_idx: 0,
                first_index: 6,
                index_count: 3,
            },
        ]
    );
}

#[test]
fn respects_hide_head_only_and_force_full_body_for_mirrors() {
    let view = glam::Mat4::look_at_rh(glam::Vec3::ZERO, glam::Vec3::NEG_Z, glam::Vec3::Y);
    let proj = glam::Mat4::perspective_rh(45.0f32.to_radians(), 1.0, 100.0, 5000.0);
    let vp = proj * view;

    let positions = [
        [-10.0, 0.0, -500.0],
        [10.0, 0.0, -500.0],
        [0.0, 10.0, -500.0],
        [-10.0, 0.0, -800.0],
        [10.0, 0.0, -800.0],
        [0.0, 10.0, -800.0],
    ];
    let bones = [[0u16; 4]; 6];
    let weights = [[1.0, 0.0, 0.0, 0.0]; 6];

    let mut data = TransparentSortData::default();
    let mut map = HashMap::new();
    data.push_primitive_triangles(
        0,
        &[[0, 1, 2]],
        false,
        &positions,
        &bones,
        &weights,
        &mut map,
    );
    data.push_primitive_triangles(
        0,
        &[[3, 4, 5]],
        true,
        &positions,
        &bones,
        &weights,
        &mut map,
    );

    let mut scratch = TransparentSortScratch::default();
    sort_transparent_triangles(
        &data,
        &identity_skin(),
        &vp,
        &[true],
        PlayerMeshVisibility::HideHeadOnly,
        false,
        &mut scratch,
    );
    assert_eq!(scratch.sorted_indices, vec![0, 1, 2]);

    sort_transparent_triangles(
        &data,
        &identity_skin(),
        &vp,
        &[true],
        PlayerMeshVisibility::HideHeadOnly,
        true,
        &mut scratch,
    );
    assert_eq!(scratch.sorted_indices, vec![3, 4, 5, 0, 1, 2]);
}

#[test]
fn sh2_223_sorts_lifo_in_colliding_bucket_and_resolves_cutscene_head_depth() {
    // Cutscene camera looking down -Z (`near = 25 mm`, `far = 45000 mm`) at a 200 mm head
    // around 2000 mm distance: perspective `ndc_z * 4096` would crush 1995 mm vs 2005 mm into
    // the SAME bucket, whereas per-mesh linear `clip_w` bucketing separates them cleanly.
    let view = glam::Mat4::look_at_rh(glam::Vec3::ZERO, glam::Vec3::NEG_Z, glam::Vec3::Y);
    let proj = glam::Mat4::perspective_rh(45.0f32.to_radians(), 1.0, 25.0, 45_000.0);
    let vp = proj * view;

    let positions = [
        // tri 0 (near, z = -1900)
        [-10.0, 0.0, -1900.0],
        [10.0, 0.0, -1900.0],
        [0.0, 10.0, -1900.0],
        // tri 1 (mid-near, z = -1995)
        [-10.0, 0.0, -1995.0],
        [10.0, 0.0, -1995.0],
        [0.0, 10.0, -1995.0],
        // tri 2 (mid-far, z = -2005)
        [-10.0, 0.0, -2005.0],
        [10.0, 0.0, -2005.0],
        [0.0, 10.0, -2005.0],
        // tri 3 (far A, z = -2100) and tri 4 (far B, exact same z = -2100 -> LIFO tie-break)
        [-10.0, 0.0, -2100.0],
        [10.0, 0.0, -2100.0],
        [0.0, 10.0, -2100.0],
        [-12.0, 0.0, -2100.0],
        [12.0, 0.0, -2100.0],
        [0.0, 12.0, -2100.0],
    ];
    let bones = [[0u16; 4]; 15];
    let weights = [[1.0, 0.0, 0.0, 0.0]; 15];

    let mut data = TransparentSortData::default();
    let mut map = HashMap::new();
    data.push_primitive_triangles(
        0,
        &[[0, 1, 2], [3, 4, 5], [6, 7, 8], [9, 10, 11], [12, 13, 14]],
        false,
        &positions,
        &bones,
        &weights,
        &mut map,
    );

    let mut scratch = TransparentSortScratch::default();
    sort_transparent_triangles(
        &data,
        &identity_skin(),
        &vp,
        &[true],
        PlayerMeshVisibility::FullBody,
        false,
        &mut scratch,
    );

    // Exact expected order:
    // - Far bucket (-2100): LIFO head-insertion (`FUN_005041c0`) emits tri 4 [12,13,14] before tri 3 [9,10,11]
    // - Mid-far (-2005): tri 2 [6,7,8] strictly before mid-near (-1995) tri 1 [3,4,5]
    // - Near (-1900): tri 0 [0,1,2] last
    assert_eq!(
        scratch.sorted_indices,
        vec![12, 13, 14, 9, 10, 11, 6, 7, 8, 3, 4, 5, 0, 1, 2]
    );
}
