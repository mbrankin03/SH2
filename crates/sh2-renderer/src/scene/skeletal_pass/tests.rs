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

    // 2. NativeEnhanced gameplay (`clustered = true, is_cutscene = false`): skips Point entries
    //    (now unified via `CLUSTER_LIGHT_FLAG_CHARACTER_ONLY` in `cluster_lights`, `SH2-513`)
    //    to avoid double-counting and retires `map_ambient_c19..c22` overflow aliasing.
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
        clustered_gp.point_colors[0][3], 0.0,
        "Clustered gameplay must route point lights via CLUSTER_LIGHT_FLAG_CHARACTER_ONLY"
    );
    assert_eq!(clustered_gp.char_light_flags[2], 0.0);

    // 3. NativeEnhanced cutscene (`clustered = true, is_cutscene = true`): likewise routes `.dds`
    //    and `draw_env` point lights through `CLUSTER_LIGHT_FLAG_CHARACTER_ONLY`.
    let clustered_cs = apply_character_light_pool_to_uniforms_with_scratch(
        base_u,
        &base_pool,
        &mut scratch,
        char_pos,
        true,
        true,
        true,
    );
    assert_eq!(
        clustered_cs.point_colors[0][3], 0.0,
        "Clustered cutscene must route point lights via CLUSTER_LIGHT_FLAG_CHARACTER_ONLY"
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
    //     in `u.parallel_colors[0]` AND `dir[2]` `[1.7; 3]` in `u.parallel_colors[1]` while
    //     keeping `u.color_outer` zeroed (no `dir[0]` leaked onto indoor characters, `SH2-439`).
    let u_char = apply_character_light_pool_to_uniforms(u_bg, &pool, char_pos, false, false);
    assert_eq!(u_char.color_outer[0], 0.0);
    assert_eq!(u_char.parallel_dirs[0][3], 1.0);
    assert!((u_char.parallel_colors[0][0] - 0.4).abs() < 1e-4);
    assert!((u_char.parallel_colors[0][1] - 0.42).abs() < 1e-4);
    assert!((u_char.parallel_colors[0][2] - 0.46).abs() < 1e-4);
    assert_eq!(u_char.parallel_dirs[1][3], 1.0);
    assert!((u_char.parallel_colors[1][0] - 1.7).abs() < 1e-4);
    assert!((u_char.parallel_colors[1][1] - 1.7).abs() < 1e-4);
    assert!((u_char.parallel_colors[1][2] - 1.7).abs() < 1e-4);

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
    assert_eq!(u_ps_char.parallel_dirs[0][3], 1.0);
    assert!((u_ps_char.parallel_colors[0][0] - 0.8).abs() < 1e-4);
    assert!((u_ps_char.parallel_colors[0][1] - 2.0).abs() < 1e-4);
    assert!((u_ps_char.parallel_colors[0][2] - 1.6).abs() < 1e-4);
}

#[test]
fn sh2_439_jms_light_vs_other_light_and_0516_and_directional_gun_flash() {
    use crate::light::character_pool::{
        populate_common_character_lights, CharacterLightFrameContext, CharacterSpotSnapshot,
    };
    let hp137 = sh2_core::lighting::lookup_draw_env("HP", 137).expect("HP 137");
    let mut pool = CharacterLightPool::new();
    populate_common_character_lights(&mut pool, Some(hp137), true, glam::Vec3::Z, &[], &[]);
    let fl_dir = glam::Vec3::new(0.0, 0.0, -1.0);
    pool.frame_ctx = CharacterLightFrameContext {
        active: true,
        james_flashlight: Some(CharacterSpotSnapshot {
            position: glam::Vec3::new(0.0, -1200.0, 0.0),
            direction: fl_dir,
            color: glam::Vec3::splat(7.0),
            inner_cos: 1.0,
            outer_cos: std::f32::consts::FRAC_1_SQRT_2,
            near_mm: 1500.0,
            far_mm: 6000.0,
        }),
        bg_spot: None,
        demo_spot: None,
        has_flashlight: false,
        is_bfw_maria: false,
        room_name_id: 0,
        is_day_outdoor: false,
        fake_spot_num: 0,
    };
    let base = SpotlightUniforms {
        char_global_ambient: [0.3, 0.3, 0.3, 1.0],
        ..Default::default()
    };
    let mut scratch = pool.clone();

    // 1. James (`sh2gfw_set_JmsLIGHT` 0x00130050): Slot 0 suppressed, Slot 1 = -fl_dir * (7.0 * 0.075 = 0.525).
    let u_jms = apply_character_light_pool_for_actor(
        base,
        &pool,
        &mut scratch,
        glam::Vec3::ZERO,
        true,
        false,
        CharacterLightActorKind::FlashlightCarrier,
        false,
        crate::light::GUN_LIGHT_JMS_BASE_OFFSET,
        false,
    );
    assert_eq!(
        u_jms.color_outer[0], 0.0,
        "James must suppress Slot 0 self-spot"
    );
    assert_eq!(
        u_jms.gun_and_dark_trim[0], 0.0,
        "No omnidirectional gun_boost"
    );
    assert!(
        (u_jms.parallel_dirs[0][2] - 1.0).abs() < 1e-5,
        "Reversed bounce dir = -fl_dir"
    );
    assert!(
        (u_jms.parallel_colors[0][0] - 0.525).abs() < 1e-4,
        "Bounce color = 7.0 * 0.075"
    );

    // 2. James firing (`0.75 + 0.075`): adds [7,7,7] * 0.75 = 5.25 to Slot 1 bounce -> 5.775.
    let u_jms_gun = apply_character_light_pool_for_actor(
        base,
        &pool,
        &mut scratch,
        glam::Vec3::ZERO,
        true,
        false,
        CharacterLightActorKind::FlashlightCarrier,
        false,
        0.75 + crate::light::GUN_LIGHT_JMS_BASE_OFFSET,
        false,
    );
    assert_eq!(u_jms_gun.gun_and_dark_trim[0], 0.0);
    assert!((u_jms_gun.parallel_colors[0][0] - 5.775).abs() < 1e-4);

    // 3. Non-James (`sh2gfw_set_OtherLIGHT` 0x00130710): receives raw [7,7,7] Slot 0 (+ 5.25 gun flash).
    let u_other = apply_character_light_pool_for_actor(
        base,
        &pool,
        &mut scratch,
        glam::Vec3::ZERO,
        true,
        false,
        CharacterLightActorKind::Other,
        false,
        0.75 + crate::light::GUN_LIGHT_JMS_BASE_OFFSET,
        false,
    );
    assert!((u_other.color_outer[0] - 12.25).abs() < 1e-4);
    assert_eq!(u_other.gun_and_dark_trim[0], 0.0);

    // 4. Wood Side Rm 205 item `0x516` (`mne.mdl`) uncollected: fixed dir (0, -0.1788, -0.9839), col (1,1,1).
    let u_0516 = apply_character_light_pool_for_actor(
        base,
        &pool,
        &mut scratch,
        glam::Vec3::ZERO,
        true,
        false,
        CharacterLightActorKind::UncollectedFlashlightProp,
        false,
        0.0,
        false,
    );
    assert!((u_0516.parallel_dirs[0][1] - (-0.1788)).abs() < 1e-3);
    assert!((u_0516.parallel_dirs[0][2] - (-0.9839)).abs() < 1e-3);
    assert!((u_0516.parallel_colors[0][0] - 1.0).abs() < 1e-4);
}

#[test]
fn sh2_439_er01_indoor_gates_dir0_wires_fake_spot_and_reverse_light_mirrors_x_and_z() {
    use crate::light::character_pool::{
        populate_common_character_lights, CharacterLightFrameContext,
    };
    let er01 = sh2_core::lighting::lookup_draw_env("ER", 1).expect("ER 1");
    let mut pool = CharacterLightPool::new();
    populate_common_character_lights(&mut pool, Some(er01), false, glam::Vec3::Z, &[], &[]);
    pool.frame_ctx = CharacterLightFrameContext {
        active: true,
        room_name_id: 1,
        ..Default::default()
    };
    pool.update_reflections(glam::Vec3::Z, glam::Vec3::NEG_Y);
    // Daytime reflection seeded from dir[2] at 0.5 (`0x00130d20:1020-1023`).
    assert!((pool.reflection_color().x - 0.5).abs() < 1e-5);

    let base = SpotlightUniforms {
        char_global_ambient: [1.0, 1.0, 1.0, 1.0],
        ..Default::default()
    };
    let mut scratch = pool.clone();
    // Stand in er01 mirror cone: pos=(-18000, 0, 21000) is +3300 mm along +X from fspot (-21300, 0, 21000).
    let pos = glam::Vec3::new(-18_000.0, 0.0, 21_000.0);
    let u_day = apply_character_light_pool_for_actor(
        base,
        &pool,
        &mut scratch,
        pos,
        false,
        false,
        CharacterLightActorKind::FlashlightCarrier,
        false,
        0.0,
        false,
    );
    // `dir[0]` (0.5) must NOT leak onto indoor daytime characters (`color_outer == 0`).
    assert_eq!(u_day.color_outer[0], 0.0);
    // `er01` `fake_spot_lights[0]` (`col = 2.0`, `near = 3200`, `far = 6600`) must be active!
    assert!(
        u_day.parallel_colors[0][0] > 1.5,
        "er01 fake_spot[0] must illuminate James"
    );

    // Reflected James (`Reverse_Light` 0x0012ff30): X mirrored around -20000 -> -40000 - (-19250) = -20750.
    let u_refl = apply_character_light_pool_for_actor(
        base,
        &pool,
        &mut scratch,
        glam::Vec3::new(-22_000.0, 0.0, 21_000.0),
        false,
        false,
        CharacterLightActorKind::FlashlightCarrier,
        true,
        0.0,
        false,
    );
    assert!((u_refl.point_positions[0][0] - (-20_750.0)).abs() < 1.0);
}

#[test]
fn sh2_439_ap84_para_num_bypass_and_six_extras_forwarded() {
    use crate::light::character_pool::populate_common_character_lights;
    // 1. `ap84` (`para_num == 1`): characters bypass BG zeroing of `dir[2]` (`Get_NowPallarelCol` 0x00251000).
    let ap84 = sh2_core::lighting::lookup_draw_env("AP", 84).expect("AP 84");
    assert_eq!(ap84.para_num, 1);
    assert_eq!(ap84.effective_directional_light_color(2), [0.0; 3]);
    let mut pool = CharacterLightPool::new();
    populate_common_character_lights(&mut pool, Some(ap84), false, glam::Vec3::Z, &[], &[]);
    pool.frame_ctx.active = true;
    let mut scratch = pool.clone();
    let u_ap84 = apply_character_light_pool_for_actor(
        SpotlightUniforms::default(),
        &pool,
        &mut scratch,
        glam::Vec3::ZERO,
        false,
        false,
        CharacterLightActorKind::Other,
        false,
        0.0,
        false,
    );
    assert!(
        (u_ap84.parallel_colors[1][0] - ap84.directional_lights[2].color[0]).abs() < 1e-4,
        "ap84 character lighting must bypass para_num==1 BG zeroing on dir[2]"
    );

    // 2. 5 point lights + 1 primary spot = 6 UpdateExtras lights forwarded without dropping slots 4 & 5.
    let ap22 = sh2_core::lighting::lookup_draw_env("AP", 22).expect("AP 22 (5 point lights)");
    assert_eq!(ap22.point_light_count, 5);
    let mut pool5 = CharacterLightPool::new();
    populate_common_character_lights(&mut pool5, Some(ap22), true, glam::Vec3::Z, &[], &[]);
    pool5.frame_ctx.active = true;
    let base = SpotlightUniforms {
        char_global_ambient: [0.3, 0.3, 0.3, 1.0],
        ..Default::default()
    };
    let mut scratch5 = pool5.clone();
    // Place all 5 points near origin so all 5 have positive influence.
    for s in 5..10 {
        pool5.set_point(
            s,
            glam::Vec3::new((s as f32) * 100.0, 0.0, 0.0),
            glam::Vec3::ONE,
            500.0,
            5000.0,
        );
    }
    let u5 = apply_character_light_pool_for_actor(
        base,
        &pool5,
        &mut scratch5,
        glam::Vec3::ZERO,
        true,
        false,
        CharacterLightActorKind::Other,
        false,
        0.0,
        false,
    );
    assert_eq!(u5.char_global_ambient[3], 2.0);
    assert!(u5.point_colors[0][3] > 0.0);
    assert!(u5.point_colors[1][3] > 0.0);
    assert!(u5.point_colors[2][3] > 0.0);
    assert!(
        u5.map_base_color_c20[3] > 0.0,
        "4th point light must pack into map_ambient_c19/c20"
    );
    assert!(
        u5.map_vertex_ambient_c22[3] > 0.0,
        "5th point light must pack into map_base_ambient_c21/c22"
    );
}
