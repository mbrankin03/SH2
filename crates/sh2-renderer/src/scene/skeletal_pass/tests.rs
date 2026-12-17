use super::*;
use crate::light::{CharacterLightPool, SpotlightUniforms, CHARACTER_POOL_LINEAR_SCALE};

#[test]
fn character_light_pool_skips_parallel_slot_0_and_clears_stale_slots() {
    // Seed stale auxiliary parallel slots 0..3 to verify they are cleared.
    let base = SpotlightUniforms {
        parallel_dirs: [
            [1.0, 0.0, 0.0, 1.0],
            [0.0, 1.0, 0.0, 1.0],
            [0.0, 0.0, 1.0, 1.0],
        ],
        parallel_colors: [[0.5; 4]; 3],
        ..Default::default()
    };

    // Pool with 2 parallel lights: slot 0 stays disabled (`w == 0.0`, already in `color_outer`),
    // slot 1 is populated (`w == 1.0`), and stale slot 2 is cleared (`w == 0.0`).
    let mut pool = CharacterLightPool::new();
    pool.set_parallel(0, glam::Vec3::Y, glam::Vec3::new(0.8, 0.8, 0.8));
    pool.set_parallel(1, glam::Vec3::X, glam::Vec3::new(0.4, 0.5, 0.6));
    let u2 = apply_character_light_pool_to_uniforms(base, &pool, glam::Vec3::ZERO, false, false);
    assert_eq!(u2.parallel_dirs[0][3], 0.0);
    assert_eq!(u2.parallel_colors[0], [0.0; 4]);
    assert_eq!(u2.parallel_dirs[1][3], 1.0);
    assert!((u2.parallel_colors[1][0] - 0.4 * CHARACTER_POOL_LINEAR_SCALE).abs() < 1e-6);
    assert_eq!(u2.parallel_dirs[2][3], 0.0);
    assert_eq!(u2.parallel_colors[2], [0.0; 4]);

    // When pool shrinks to 1 parallel light, auxiliary slot 1 is also cleared.
    let mut pool1 = CharacterLightPool::new();
    pool1.set_parallel(0, glam::Vec3::Y, glam::Vec3::ONE);
    let u1 = apply_character_light_pool_to_uniforms(u2, &pool1, glam::Vec3::ZERO, false, false);
    assert_eq!(u1.parallel_dirs[0][3], 0.0);
    assert_eq!(u1.parallel_dirs[1][3], 0.0);
    assert_eq!(u1.parallel_dirs[2][3], 0.0);
    assert_eq!(u1.parallel_colors, [[0.0; 4]; 3]);
}

#[test]
fn reflected_skin_matrices_detects_negative_determinant_without_pointer_aliasing() {
    let identity = [glam::Mat4::IDENTITY.to_cols_array_2d()];
    assert!(
        !is_reflected_skin_matrices(&identity),
        "identity/standard enemy matrices must NOT flip backface culling"
    );

    let rotated_translated =
        [
            (glam::Mat4::from_translation(glam::Vec3::new(-47_725.0, 0.0, 1295.0))
                * glam::Mat4::from_rotation_y(1.23))
            .to_cols_array_2d(),
        ];
    assert!(
        !is_reflected_skin_matrices(&rotated_translated),
        "standard rotated/translated Lying Figure must NOT flip backface culling"
    );

    let mirror_x = [glam::Mat4::from_scale(glam::Vec3::new(-1.0, 1.0, 1.0)).to_cols_array_2d()];
    assert!(
        is_reflected_skin_matrices(&mirror_x),
        "negative-determinant planar mirror reflection MUST flip backface culling"
    );
}

#[test]
fn transparent_sort_pool_isolates_multiple_non_reflected_instances_of_same_mesh() {
    use sh2_assets::formats::mdls::{ModelFile, ModelPrimitive, ModelVertices};
    use std::collections::HashMap;

    let Some(ctx) = RenderContext::new_headless(crate::RendererConfig {
        width: 64,
        height: 64,
        ..Default::default()
    }) else {
        return;
    };

    // Synthetic 1-bone model with 1 transparent primitive (`is_transparent = true`, 2 triangles).
    let id_mat = glam::Mat4::IDENTITY.to_cols_array_2d();
    let model = ModelFile {
        chara_id: 0,
        bone_count: 1,
        parents: vec![255],
        initial_matrices: vec![id_mat],
        inv_initial_matrices: vec![id_mat],
        pairs: vec![],
        pair_matrices: vec![],
        primitives: vec![ModelPrimitive {
            bone_indices: vec![0],
            pair_indices: vec![],
            texture_index: 0,
            start: 0,
            length: 4,
            pose_index: 0,
            material_type: 2,
            backface_culling: 0,
            diffuse: [1.0; 3],
            ambient: [1.0; 3],
            specular: [0.0; 3],
            specular_scale: 0.0,
            envmap_coeff: 0,
            is_transparent: true,
        }],
        strip_indices: vec![0, 1, 2, 3],
        vertices: ModelVertices {
            positions: vec![
                [0.0, 0.0, 0.0],
                [100.0, 0.0, 0.0],
                [0.0, 100.0, 0.0],
                [100.0, 100.0, 200.0],
            ],
            normals: vec![[0.0, 0.0, 1.0]; 4],
            uvs: vec![[0.5, 0.5]; 4],
            bone_indices: vec![[0, 0, 0, 0]; 4],
            weights: vec![[1.0, 0.0, 0.0, 0.0]; 4],
        },
        textures: HashMap::new(),
        dxt4_texture_ids: std::collections::HashSet::new(),
        clusters: vec![],
    };

    let gpu_mesh = GpuSkeletalMesh::from_model(
        &ctx.device,
        &ctx.skeletal_pipeline.bone_bind_group_layout,
        &ctx.skeletal_pipeline.material_bind_group_layout,
        &model,
    );

    let mat_a = [
        glam::Mat4::from_translation(glam::Vec3::new(-500.0, 0.0, 0.0))
            .transpose()
            .to_cols_array_2d(),
    ];
    let mat_b = [
        glam::Mat4::from_translation(glam::Vec3::new(500.0, 0.0, 0.0))
            .transpose()
            .to_cols_array_2d(),
    ];
    let draw_items: [SkeletalDrawItem<'_>; 2] =
        [(&gpu_mesh, &mat_a, None), (&gpu_mesh, &mat_b, None)];

    let view = glam::Mat4::look_at_rh(
        glam::Vec3::new(0.0, 0.0, 2000.0),
        glam::Vec3::ZERO,
        glam::Vec3::new(0.0, -1.0, 0.0),
    );
    let proj = crate::perspective_rh_reverse_z(45.0_f32.to_radians(), 1.0, 10.0, 20_000.0);
    let vp = proj * view;

    ctx.prepare_skeletal_transparent_sort(&draw_items, &vp);

    let mut runs_0 = Vec::new();
    let mut runs_1 = Vec::new();
    assert!(ctx.copy_pooled_transparent_runs(0, false, &mut runs_0));
    assert!(ctx.copy_pooled_transparent_runs(1, false, &mut runs_1));
    assert_eq!(runs_0.len(), 1);
    assert_eq!(runs_1.len(), 1);
    assert_eq!(runs_0[0].first_index, 0);
    assert_eq!(runs_0[0].index_count, 6);
    assert_eq!(
        runs_1[0].first_index, 6,
        "second non-reflected instance must occupy a disjoint index range without clobbering instance 0"
    );
    assert_eq!(runs_1[0].index_count, 6);
}

#[test]
fn sh2_356_clustered_gameplay_zeroes_character_point_slots_but_cutscene_and_vanilla_preserve_them()
{
    let mut base_pool = crate::light::CharacterLightPool::new();
    base_pool.set_point(
        3,
        glam::Vec3::new(100.0, -500.0, 200.0),
        glam::Vec3::new(0.8, 0.7, 0.6),
        200.0,
        3000.0,
    );
    let base_u = crate::light::SpotlightUniforms::default();
    let mut scratch = base_pool.clone();
    let char_pos = glam::Vec3::new(100.0, 0.0, 200.0);

    // 1. Vanilla gameplay (`clustered = false, is_cutscene = false`): populates `point_positions`.
    let vanilla_gp = apply_character_light_pool_to_uniforms_with_scratch(
        base_u,
        &base_pool,
        &mut scratch,
        char_pos,
        true,
        false,
        false,
    );
    assert!(
        vanilla_gp.point_colors[0][3] > vanilla_gp.point_positions[0][3],
        "Vanilla gameplay must populate per-character room point light"
    );

    // 2. NativeEnhanced gameplay (`clustered = true, is_cutscene = false`): zeroes `point_positions`
    //    because `sync_clustered_lights` already uploads room `draw_env` point lights.
    let clustered_gp = apply_character_light_pool_to_uniforms_with_scratch(
        base_u,
        &base_pool,
        &mut scratch,
        char_pos,
        true,
        false,
        true,
    );
    assert_eq!(
        clustered_gp.point_positions, [[0.0; 4]; 3],
        "Clustered gameplay must zero point_positions to prevent 2x double-lighting in skinning.wgsl"
    );
    assert_eq!(clustered_gp.point_colors, [[0.0; 4]; 3]);

    // 3. NativeEnhanced cutscene (`clustered = true, is_cutscene = true`): preserves character-only
    //    `.dds`/room point lights since `sync_clustered_lights` excludes them during cutscenes.
    let clustered_cs = apply_character_light_pool_to_uniforms_with_scratch(
        base_u,
        &base_pool,
        &mut scratch,
        char_pos,
        true,
        true,
        true,
    );
    assert!(
        clustered_cs.point_colors[0][3] > clustered_cs.point_positions[0][3],
        "Clustered cutscene must preserve character-only point lights"
    );
}
