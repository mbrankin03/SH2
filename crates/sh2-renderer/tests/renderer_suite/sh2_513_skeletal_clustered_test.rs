//! Unit and headless GPU stress tests for `SH2-513`:
//! - Unified dynamic-offset `skeletal_light_buffer` + single Group-0 bind group across 24+ actors
//!   (and geometric growth past initial `INITIAL_SKELETAL_LIGHT_SLOTS = 64`).
//! - `CLUSTER_LIGHT_FLAG_CHARACTER_ONLY` (`2u`) isolating `.map` BG geometry and volumetric fog
//!   from `DrawEnvData::point_lights` / `.dds` `DemoLightKind::Point`.
//! - Dynamic `arrayLength(&cluster_lights)` culling past the legacy `64u` ceiling (`MAX_CLUSTER_LIGHTS = 256`).
//! - Retiring `SH2-439` `map_ambient_c19..c22` overflow aliasing in `NativeEnhanced` while
//!   preserving exact `Ps2Authentic` / `Sh2ee` parity.

use std::collections::{HashMap, HashSet};

use sh2_assets::formats::map::{BatchGroup, MapBatch, MapFile, MapMaterial};
use sh2_assets::formats::mdls::{ModelFile, ModelPrimitive, ModelVertices};
use sh2_renderer::light::character_pool::CharacterLightFrameContext;
use sh2_renderer::light::{
    pack_clustered_lights_and_atlas, CharacterLightPool, ClusterLightKind, ClusteredLightInput,
    SpotlightUniforms, CLUSTER_LIGHT_FLAG_CHARACTER_ONLY, CLUSTER_LIGHT_FLAG_PRIMARY_FLASHLIGHT,
    MAX_CLUSTER_LIGHTS, SHADOW_SLOT_NONE,
};
use sh2_renderer::{GpuMap, GpuSkeletalMesh, RenderContext, RendererConfig, SkeletalDrawItem};

use super::harness::readback_ldr_rgba8;

pub(super) fn make_lit_quad_skeletal_mesh(ctx: &RenderContext) -> GpuSkeletalMesh {
    let id_mat = glam::Mat4::IDENTITY.to_cols_array_2d();
    // Single 100×100 quad facing +Z (CCW winding looking from +Z toward origin).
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
            is_transparent: false,
        }],
        strip_indices: vec![0, 1, 2, 3],
        vertices: ModelVertices {
            positions: vec![
                [-50.0, -50.0, 0.0],
                [50.0, -50.0, 0.0],
                [-50.0, 50.0, 0.0],
                [50.0, 50.0, 0.0],
            ],
            normals: vec![[0.0, 0.0, 1.0]; 4],
            uvs: vec![[0.5, 0.5]; 4],
            bone_indices: vec![[0, 0, 0, 0]; 4],
            weights: vec![[1.0, 0.0, 0.0, 0.0]; 4],
        },
        textures: HashMap::new(),
        dxt4_texture_ids: HashSet::new(),
        clusters: vec![],
    };
    GpuSkeletalMesh::from_model(
        &ctx.device,
        &ctx.skeletal_pipeline.bone_bind_group_layout,
        &ctx.skeletal_pipeline.material_bind_group_layout,
        &model,
    )
}

pub(super) fn make_lit_quad_map(
    ctx: &RenderContext,
    center_x: f32,
    half_w: f32,
    half_h: f32,
) -> GpuMap {
    let positions = vec![
        [center_x - half_w, -half_h, 0.0],
        [center_x + half_w, -half_h, 0.0],
        [center_x + half_w, half_h, 0.0],
        [center_x - half_w, half_h, 0.0],
    ];
    let map = MapFile {
        name: "sh2_513_quad".to_string(),
        materials: vec![MapMaterial {
            mode: 1, // Lit `VS[5]` shader_mode == 1
            texture_id: 0,
            color: 0xffff_ffff,
            overlay: 0,
            specularity: 0.0,
        }],
        textures: HashMap::new(),
        batches: vec![MapBatch {
            group: BatchGroup::Opaque,
            material_index: 0,
            geo_id: 0,
            bounds_min: [center_x - half_w, -half_h, -10.0],
            bounds_max: [center_x + half_w, half_h, 10.0],
            positions,
            uvs: vec![[0.5, 0.5]; 4],
            colors: vec![[255, 255, 255, 255]; 4],
            normals: vec![[0.0, 0.0, 1.0]; 4],
            indices: vec![0, 2, 1, 0, 3, 2],
        }],
    };
    GpuMap::from_map(&ctx.device, &map)
}

pub(super) fn sample_rect_mean_rgb(
    rgba: &[u8],
    w: u32,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
) -> [f32; 3] {
    let mut sum = [0.0f64; 3];
    let mut n = 0.0f64;
    for y in y0..y1 {
        for x in x0..x1 {
            let idx = ((y * w + x) * 4) as usize;
            sum[0] += f64::from(rgba[idx]);
            sum[1] += f64::from(rgba[idx + 1]);
            sum[2] += f64::from(rgba[idx + 2]);
            n += 1.0;
        }
    }
    let denom = n.max(1.0);
    [
        (sum[0] / denom) as f32,
        (sum[1] / denom) as f32,
        (sum[2] / denom) as f32,
    ]
}

pub(super) fn max_abs_rgb_diff_rect(
    a: &[u8],
    b: &[u8],
    w: u32,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
) -> u8 {
    let mut max_d = 0u8;
    for y in y0..y1 {
        for x in x0..x1 {
            let idx = ((y * w + x) * 4) as usize;
            for c in 0..3 {
                max_d = max_d.max(a[idx + c].abs_diff(b[idx + c]));
            }
        }
    }
    max_d
}

#[test]
fn sh2_513_cluster_light_flags_and_packing_past_64_lights() {
    assert_eq!(CLUSTER_LIGHT_FLAG_PRIMARY_FLASHLIGHT, 1);
    assert_eq!(CLUSTER_LIGHT_FLAG_CHARACTER_ONLY, 2);
    const { assert!(MAX_CLUSTER_LIGHTS >= 256) };

    let mut inputs = Vec::with_capacity(85);
    // Insert 5 zero-color inactive lights before active lights to ensure inactive entries do not
    // consume slots inside `MAX_CLUSTER_LIGHTS`.
    for _ in 0..5 {
        inputs.push(ClusteredLightInput {
            kind: ClusterLightKind::Point,
            color: [0.0; 3],
            far_mm: 1000.0,
            ..Default::default()
        });
    }
    for i in 0..80 {
        let char_only = i >= 64;
        inputs.push(ClusteredLightInput {
            kind: if i == 0 {
                ClusterLightKind::Spot
            } else {
                ClusterLightKind::Point
            },
            position_mm: [i as f32 * 100.0, 0.0, 0.0],
            color: [1.0, 0.5, 0.25],
            near_mm: 200.0,
            far_mm: 2000.0,
            casts_shadow: char_only,
            casts_volumetric: char_only,
            is_primary_flashlight: i == 0,
            character_only: char_only,
            ..Default::default()
        });
    }

    let packed = pack_clustered_lights_and_atlas(&inputs, true);
    assert_eq!(
        packed.gpu_lights.len(),
        80,
        "clustered packer must keep all 80 active lights past the legacy 64 cap"
    );
    assert_eq!(
        packed.gpu_lights[0].meta[3],
        CLUSTER_LIGHT_FLAG_PRIMARY_FLASHLIGHT
    );
    for l in &packed.gpu_lights[1..64] {
        assert_eq!(l.meta[3], 0);
    }
    for l in &packed.gpu_lights[64..80] {
        assert_eq!(l.meta[3], CLUSTER_LIGHT_FLAG_CHARACTER_ONLY);
        assert_eq!(l.meta[1], SHADOW_SLOT_NONE);
        assert_eq!(
            l.meta[2], 0,
            "character-only lights must not cast volumetrics"
        );
    }
}

#[test]
fn sh2_513_gpu_stress_24_skeletal_actors_retain_own_light_slots() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 240,
        height: 160,
        enable_fog: false,
        enable_post: true,
        ..RendererConfig::default()
    }) else {
        return;
    };
    let mesh = make_lit_quad_skeletal_mesh(&ctx);

    // Orthographic-like distant perspective looking at the 6x4 grid centered at origin.
    let view = glam::Mat4::look_at_rh(
        glam::Vec3::new(0.0, 0.0, 1800.0),
        glam::Vec3::ZERO,
        glam::Vec3::new(0.0, -1.0, 0.0),
    );
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, 10_000.0);
    ctx.update_camera(proj * view, inv_proj, glam::Vec3::new(0.0, 0.0, 1800.0));

    // BG `spotlight_buffer` is strictly pitch black so any actor falling back to it renders black.
    let bg_black = SpotlightUniforms {
        position: [0.0, 0.0, 1000.0, 0.0],
        direction_inner: [0.0, 0.0, -1.0, -1.0],
        color_outer: [0.0, 0.0, 0.0, -1.0],
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        char_global_ambient: [0.0, 0.0, 0.0, 1.0],
        ..Default::default()
    };
    ctx.update_spotlight(&bg_black);
    ctx.update_post(&sh2_renderer::post::PostUniforms {
        grain_intensity: 0.0,
        ..Default::default()
    });

    // 24 skeletal actors arranged in a 6x4 grid; actor 23 is reflected (`det < 0`) so it exercises
    // `Reverse_Light` (`0x0012ff30`) alongside Matrix 1 (`UpdateParallels` `0x00126d30`).
    let cols = 6usize;
    let rows = 4usize;
    let mut matrices: Vec<[[[f32; 4]; 4]; 1]> = Vec::with_capacity(cols * rows);
    for idx in 0..(cols * rows) {
        let cx = (idx % cols) as f32;
        let ry = (idx / cols) as f32;
        let x = (cx - 2.5) * 260.0;
        let y = (ry - 1.5) * 220.0;
        let scale_x = if idx == 23 { -1.0 } else { 1.0 };
        let m = glam::Mat4::from_translation(glam::Vec3::new(x, y, 0.0))
            * glam::Mat4::from_scale(glam::Vec3::new(scale_x, 1.0, 1.0));
        matrices.push([m.transpose().to_cols_array_2d()]);
    }
    let items: Vec<SkeletalDrawItem<'_>> = matrices.iter().map(|m| (&mesh, &m[..], None)).collect();

    // Baseline with no character light pool -> BG fallback renders black across all cells.
    ctx.update_gameplay_character_light_pool(None);
    ctx.set_clustered_lighting_enabled(false);
    ctx.render_scene(None, None, &items);
    let fallback_rgba = readback_ldr_rgba8(&ctx);

    // CharacterLightPool with 7 parallel slots (Matrix 1 slot 3 shines bright teal onto +Z normals)
    // plus a localized blue FakePoint right in front of actor 0 so actor 0 differs sharply from
    // actors 16, 20, and 23 (catching any stuck `dyn_offset = 0` regression).
    let mut pool = CharacterLightPool::new();
    pool.frame_ctx = CharacterLightFrameContext {
        active: true,
        room_name_id: 1,
        ..Default::default()
    };
    pool.set_parallel(1, glam::Vec3::NEG_Z, glam::Vec3::new(0.1, 0.0, 0.0));
    // Actor 0 sits at `((-2.5)*260, (-1.5)*220, 0) = (-650, -330, 0)`. Place a tight blue
    // FakePoint (`far = 420 mm`) right in front of it so actors 16/20/23 stay outside range.
    pool.set_fake_point(
        2,
        glam::Vec3::new(-650.0, -330.0, 200.0),
        glam::Vec3::new(0.0, 0.0, 1.0),
        100.0,
        420.0,
    );
    pool.set_parallel(3, glam::Vec3::NEG_Z, glam::Vec3::new(0.1, 0.0, 0.0));
    pool.set_parallel(4, glam::Vec3::NEG_Z, glam::Vec3::new(0.0, 0.45, 0.0));
    pool.set_reflection(5, glam::Vec3::NEG_Z, glam::Vec3::ONE);
    ctx.update_gameplay_character_light_pool(Some((pool, true, false)));
    ctx.set_clustered_lighting_enabled(true);
    ctx.render_scene(None, None, &items);
    let lit_rgba = readback_ldr_rgba8(&ctx);

    // Measure projected screen centers of actors 0, 16, 20, and 23 (reflected).
    let vp = proj * view;
    let sample_actor = |idx: usize| -> ([f32; 3], [f32; 3]) {
        let cx = (idx % cols) as f32;
        let ry = (idx / cols) as f32;
        let world = glam::Vec4::new((cx - 2.5) * 260.0, (ry - 1.5) * 220.0, 0.0, 1.0);
        let clip = vp * world;
        let ndc_x = clip.x / clip.w;
        let ndc_y = clip.y / clip.w;
        let px = ((ndc_x * 0.5 + 0.5) * 240.0).round() as u32;
        let py = ((0.5 - ndc_y * 0.5) * 160.0).round() as u32;
        (
            sample_rect_mean_rgb(&fallback_rgba, 240, px - 2, py - 2, px + 3, py + 3),
            sample_rect_mean_rgb(&lit_rgba, 240, px - 2, py - 2, px + 3, py + 3),
        )
    };
    let (fb0, lit0) = sample_actor(0);
    assert!(
        fb0[1] < 5.0 && fb0[2] < 5.0,
        "actor 0 BG fallback should be dark, got {fb0:?}"
    );
    assert!(
        lit0[2] > 80.0 && lit0[2] > lit0[1] + 50.0,
        "actor 0 must be distinctly blue from its local FakePoint (got {lit0:?})"
    );
    for idx in [16usize, 20, 23] {
        let (fb, lit) = sample_actor(idx);
        assert!(
            fb[1] < 5.0 && fb[2] < 5.0,
            "actor {idx} BG fallback should be dark, got {fb:?}"
        );
        assert!(
            lit[1] > 80.0 && lit[2] < 10.0,
            "actor {idx} must retain its own green Matrix-1 dynamic-offset slot distinct from blue actor 0 (got {lit:?} vs actor0={lit0:?})"
        );
    }
}

#[test]
fn sh2_513_gpu_character_only_isolates_bg_and_culls_past_64_lights() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 128,
        height: 128,
        enable_fog: false,
        enable_post: true,
        ..RendererConfig::default()
    }) else {
        return;
    };

    // With SH2 Y-down `up = (0, -1, 0)` looking from `+Z` toward origin, screen right is `-X`.
    // Left half (`+X`): static BG `.map` wall quad (`shader_mode = 1`).
    // Right half (`-X`): white skeletal quad (`mat_type = 2`).
    let bg_map = make_lit_quad_map(&ctx, 120.0, 100.0, 120.0);
    let skel_mesh = make_lit_quad_skeletal_mesh(&ctx);
    let skel_mat = [
        glam::Mat4::from_translation(glam::Vec3::new(-120.0, 0.0, 0.0))
            .transpose()
            .to_cols_array_2d(),
    ];
    let items: [SkeletalDrawItem<'_>; 1] = [(&skel_mesh, &skel_mat, None)];

    let view = glam::Mat4::look_at_rh(
        glam::Vec3::new(0.0, 0.0, 650.0),
        glam::Vec3::ZERO,
        glam::Vec3::new(0.0, -1.0, 0.0),
    );
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 25.0, 10_000.0);
    let vp = proj * view;
    ctx.update_camera(vp, inv_proj, glam::Vec3::new(0.0, 0.0, 650.0));
    let project_center = |wx: f32, wy: f32| -> (u32, u32) {
        let clip = vp * glam::Vec4::new(wx, wy, 0.0, 1.0);
        let px = ((clip.x / clip.w * 0.5 + 0.5) * 128.0).round() as u32;
        let py = ((0.5 - clip.y / clip.w * 0.5) * 128.0).round() as u32;
        (px, py)
    };
    let (bg_x, bg_y) = project_center(120.0, 0.0);
    let (sk_x, sk_y) = project_center(-120.0, 0.0);

    let dim_spot = SpotlightUniforms {
        position: [0.0, 0.0, 500.0, 0.0],
        direction_inner: [0.0, 0.0, -1.0, -1.0],
        color_outer: [0.0, 0.0, 0.0, -1.0],
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        map_ambient_c19: [0.05, 0.05, 0.05, 1.0],
        char_global_ambient: [0.05, 0.05, 0.05, 1.0],
        ..Default::default()
    };
    ctx.update_spotlight(&dim_spot);
    ctx.update_gameplay_character_light_pool(None);

    // 1. Baseline with clustered_lighting OFF (`Ps2Authentic` / `Sh2ee`).
    ctx.set_clustered_lighting_enabled(false);
    ctx.render_scene(Some(&bg_map), None, &items);
    let baseline_off = readback_ldr_rgba8(&ctx);

    // 2. Baseline with clustered_lighting ON and 0 lights.
    ctx.set_clustered_lighting_enabled(true);
    ctx.update_clustered_lights(&[]);
    ctx.render_scene(Some(&bg_map), None, &items);
    let baseline_on_empty = readback_ldr_rgba8(&ctx);

    // 3. Single bright red `CHARACTER_ONLY` point light positioned symmetrically in front of BOTH quads.
    ctx.update_clustered_lights(&[ClusteredLightInput {
        kind: ClusterLightKind::Point,
        position_mm: [0.0, 0.0, 180.0],
        color: [1.0, 0.0, 0.0],
        near_mm: 200.0,
        far_mm: 1500.0,
        character_only: true,
        ..Default::default()
    }]);
    ctx.render_scene(Some(&bg_map), None, &items);
    let char_only_red = readback_ldr_rgba8(&ctx);

    let bg_diff_red = max_abs_rgb_diff_rect(
        &baseline_on_empty,
        &char_only_red,
        128,
        bg_x - 8,
        bg_y - 8,
        bg_x + 8,
        bg_y + 8,
    );
    assert_eq!(
        bg_diff_red, 0,
        "CHARACTER_ONLY light must produce ZERO pixel diff on .map BG geometry"
    );
    let skel_empty = sample_rect_mean_rgb(
        &baseline_on_empty,
        128,
        sk_x - 4,
        sk_y - 4,
        sk_x + 4,
        sk_y + 4,
    );
    let skel_red =
        sample_rect_mean_rgb(&char_only_red, 128, sk_x - 4, sk_y - 4, sk_x + 4, sk_y + 4);
    assert!(
        skel_red[0] - skel_empty[0] > 80.0 && (skel_red[1] - skel_empty[1]).abs() < 2.0,
        "CHARACTER_ONLY red light must illuminate skeletal actor: empty={skel_empty:?}, red={skel_red:?}"
    );

    // 4. 80 active dynamic lights: slots 0..79 placed far outside camera frustum; slot 79 is a
    //    bright green CHARACTER_ONLY point light right in front of both quads (proves no 64u truncation).
    let mut lights80 = Vec::with_capacity(80);
    for i in 0..79 {
        lights80.push(ClusteredLightInput {
            kind: ClusterLightKind::Point,
            position_mm: [50_000.0 + (i as f32) * 10.0, 0.0, 0.0],
            color: [1.0, 0.0, 1.0],
            near_mm: 100.0,
            far_mm: 500.0,
            character_only: false,
            ..Default::default()
        });
    }
    lights80.push(ClusteredLightInput {
        kind: ClusterLightKind::Point,
        position_mm: [0.0, 0.0, 180.0],
        color: [0.0, 1.0, 0.0],
        near_mm: 200.0,
        far_mm: 1500.0,
        character_only: true,
        ..Default::default()
    });
    ctx.update_clustered_lights(&lights80);
    ctx.render_scene(Some(&bg_map), None, &items);
    let light79_green = readback_ldr_rgba8(&ctx);

    let bg_diff_79 = max_abs_rgb_diff_rect(
        &baseline_on_empty,
        &light79_green,
        128,
        bg_x - 8,
        bg_y - 8,
        bg_x + 8,
        bg_y + 8,
    );
    assert_eq!(
        bg_diff_79, 0,
        "light index 79 (CHARACTER_ONLY) must still produce ZERO diff on BG .map"
    );
    let skel_green =
        sample_rect_mean_rgb(&light79_green, 128, sk_x - 4, sk_y - 4, sk_x + 4, sk_y + 4);
    assert!(
        skel_green[1] - skel_empty[1] > 80.0 && (skel_green[0] - skel_empty[0]).abs() < 2.0,
        "light index 79 must cull and illuminate skeletal actor without 64u truncation: empty={skel_empty:?}, green={skel_green:?}"
    );

    // 5. Turning clustered_lighting back OFF restores exact zero-diff Ps2Authentic/Sh2ee output.
    ctx.set_clustered_lighting_enabled(false);
    ctx.render_scene(Some(&bg_map), None, &items);
    let restored_off = readback_ldr_rgba8(&ctx);
    let restore_diff = max_abs_rgb_diff_rect(&baseline_off, &restored_off, 128, 0, 0, 128, 128);
    assert_eq!(
        restore_diff, 0,
        "Ps2Authentic/Sh2ee (clustered_lighting=false) must match baseline identically"
    );
}
