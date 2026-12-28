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

    // 2. NativeEnhanced gameplay (`clustered = true, is_cutscene = false`): STILL populates
    //    `point_positions` because `sync_clustered_lights` no longer uploads `draw_env` point lights
    //    to BG geometry (`sh2gfw_LightSet_ForBG` `0x0017daf0`, `SH2-412`).
    let clustered_gp = apply_character_light_pool_to_uniforms_with_scratch(
        base_u,
        &base_pool,
        &mut scratch,
        char_pos,
        true,
        false,
        true,
    );
    assert!(
        clustered_gp.point_colors[0][3] > clustered_gp.point_positions[0][3],
        "Clustered gameplay must preserve character-only point lights"
    );
    assert_eq!(clustered_gp.point_positions, vanilla_gp.point_positions);
    assert_eq!(clustered_gp.point_colors, vanilla_gp.point_colors);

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

#[test]
fn sh2_407_fake_point_lights_are_character_only_and_preserved_when_dir0_is_zero() {
    use crate::light::{build_cutscene_light_uniforms_with_profile, CutsceneLightInput};

    // 1. `ru73` stairwell (`cam_y > -16000.0`, `sh2pc.exe` `0x004408bf..0x004408eb`):
    //    `dir[0] = [0; 3]`, `dir[1] = [0; 3]`, `dir[2] = [1.7; 3]`, and `RU[15]` `fpt[0]` is
    //    `(60000, 600, 60000)` `col = [0.4, 0.42, 0.46]` `4000..8000` mm.
    let mut ru73_stair = *sh2_core::lighting::lookup_draw_env("RU", 73).expect("RU[15] ru73");
    let mut hook_state = sh2_core::lighting::stage_draw_hooks::StageDrawHookState::default();
    let predraw = sh2_core::lighting::stage_draw_hooks::evaluate_stage_predraw_hooks(
        &mut hook_state,
        &sh2_core::lighting::stage_draw_hooks::StagePreDrawInput {
            packed_map_id: sh2_core::lighting::stage_draw_hooks::MAP_ID_RU73,
            cam_pos_mm: [60_000.0, -4_000.0, 58_000.0],
            ..Default::default()
        },
    );
    predraw.apply_to_draw_env(&mut ru73_stair);
    assert_eq!(ru73_stair.directional_lights[0].color, [0.0; 3]);
    assert_eq!(ru73_stair.directional_lights[1].color, [0.0; 3]);
    assert!((ru73_stair.directional_lights[2].color[0] - 1.7).abs() < 1e-4);

    let char_pos = glam::Vec3::new(60_000.0, -1_400.0, 60_000.0); // 2000 mm from fpt[0] (< 4000 near)
    let mut pool = CharacterLightPool::new();
    let u_bg = build_cutscene_light_uniforms_with_profile(
        &mut pool,
        &CutsceneLightInput {
            draw_env: Some(&ru73_stair),
            demo_lights: &[],
            ambient_tint: [1.0; 4],
            base_amb_scale: 1.0,
            is_dark_room: false,
            cam_eye: glam::Vec3::new(60_000.0, -4_000.0, 58_000.0),
            actor_pos: char_pos,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
        None,
        0.0,
        sh2_core::config::LightingProfile::Ps2Authentic,
    );

    // (a) BG `.map` `SpotlightUniforms` must NOT leak `fpt[0]` into slot 1, and must keep `dir[2]` in slot 2.
    assert_eq!(u_bg.parallel_dirs[1][3], 0.0);
    assert_eq!(u_bg.parallel_colors[1], [0.0; 4]);
    assert_eq!(u_bg.parallel_dirs[2][3], 1.0);
    assert!((u_bg.parallel_colors[2][0] - 1.7).abs() < 1e-4);

    // (b) `CharacterLightPool` evaluated for skeletal James MUST emit `fpt[0]` `[0.4, 0.42, 0.46]`
    //     in `u.parallel_colors[1]` AND `dir[2]` `[1.7; 3]` in `u.parallel_colors[2]` even though
    //     `dir[0] == [0; 3]` (slot 0 stays reserved so column compaction never drops `fpt[0]`).
    let u_char = apply_character_light_pool_to_uniforms(u_bg, &pool, char_pos, false, false);
    assert_eq!(u_char.parallel_dirs[0][3], 0.0);
    assert_eq!(u_char.parallel_dirs[1][3], 1.0);
    assert!((u_char.parallel_colors[1][0] - 0.4).abs() < 1e-4);
    assert!((u_char.parallel_colors[1][1] - 0.42).abs() < 1e-4);
    assert!((u_char.parallel_colors[1][2] - 0.46).abs() < 1e-4);
    assert_eq!(u_char.parallel_dirs[2][3], 1.0);
    assert!((u_char.parallel_colors[2][0] - 1.7).abs() < 1e-4);
    assert!((u_char.parallel_colors[2][1] - 1.7).abs() < 1e-4);
    assert!((u_char.parallel_colors[2][2] - 1.7).abs() < 1e-4);

    // 2. `ps189` (`PS[16]` Eddie freezer 1): BG `SpotlightUniforms` does NOT leak `fpt[0]`
    //    `[0.8, 2.0, 1.6]`, while `apply_character_light_pool_to_uniforms` DOES emit it on characters.
    let ps189 = sh2_core::lighting::lookup_draw_env("PS", 189).expect("PS[16] ps189");
    let mut ps_pool = CharacterLightPool::new();
    let ps_fpt_pos = glam::Vec3::from_array(ps189.fake_point_lights[0].position);
    let u_ps_bg = build_cutscene_light_uniforms_with_profile(
        &mut ps_pool,
        &CutsceneLightInput {
            draw_env: Some(ps189),
            demo_lights: &[],
            ambient_tint: [1.0; 4],
            base_amb_scale: 1.0,
            is_dark_room: true,
            cam_eye: ps_fpt_pos + glam::Vec3::new(0.0, -500.0, 2_000.0),
            actor_pos: ps_fpt_pos,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
        None,
        0.0,
        sh2_core::config::LightingProfile::Ps2Authentic,
    );
    for color in &u_ps_bg.parallel_colors {
        assert!(
            color[1] < 1.9,
            "ps189 BG must not leak character-only fpt[0] [0.8, 2.0, 1.6]: {color:?}"
        );
    }
    let u_ps_char =
        apply_character_light_pool_to_uniforms(u_ps_bg, &ps_pool, ps_fpt_pos, true, false);
    assert_eq!(u_ps_char.parallel_dirs[1][3], 1.0);
    assert!((u_ps_char.parallel_colors[1][0] - 0.8).abs() < 1e-4);
    assert!((u_ps_char.parallel_colors[1][1] - 2.0).abs() < 1e-4);
    assert!((u_ps_char.parallel_colors[1][2] - 1.6).abs() < 1e-4);
}

#[test]
fn sh2_424_jms_gun_light_override_subtracts_base_offset() {
    let base = SpotlightUniforms {
        gun_and_dark_trim: [0.0, 0.25, 0.0, 1.0],
        ..Default::default()
    };
    // Idle `sh2gfw_Get_JmsGunLight` returns `0.075`, and `<= 0.001` above `0.075` stays disabled
    // (`SLUS_202.28` `0x00130050:575`, `0x001303b0:702`, `0x00130710:824`; `sh2pc.exe`
    // `0x00508410:5539-5541`, `0x005087a0:5689-5690`, `0x00508a40:5823-5824`).
    let idle =
        super::apply_jms_gun_light_override(base, true, crate::light::GUN_LIGHT_JMS_BASE_OFFSET);
    assert_eq!(idle.gun_and_dark_trim[0], 0.0);
    let sub_epsilon = super::apply_jms_gun_light_override(
        base,
        true,
        crate::light::GUN_LIGHT_JMS_BASE_OFFSET + 0.0005,
    );
    assert_eq!(sub_epsilon.gun_and_dark_trim[0], 0.0);
    let above_epsilon = super::apply_jms_gun_light_override(
        base,
        true,
        crate::light::GUN_LIGHT_JMS_BASE_OFFSET + 0.002,
    );
    assert!((above_epsilon.gun_and_dark_trim[0] - 0.001).abs() < 1e-6);

    // Firing (`0.75 + 0.075`) subtracts `0.075` and scales by `0.5` -> `0.375` for James only.
    let firing = super::apply_jms_gun_light_override(
        base,
        true,
        0.75 + crate::light::GUN_LIGHT_JMS_BASE_OFFSET,
    );
    assert!((firing.gun_and_dark_trim[0] - 0.375).abs() < 1e-6);

    let non_james = super::apply_jms_gun_light_override(
        base,
        false,
        0.75 + crate::light::GUN_LIGHT_JMS_BASE_OFFSET,
    );
    assert_eq!(non_james.gun_and_dark_trim[0], 0.0);
}
