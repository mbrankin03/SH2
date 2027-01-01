//! Layer 3 & Layer 4 headless GPU visual proof tests (`SH2-394`):
//! - Verifies all 13 indoor water rooms (`HH_Class_Water_01, 03..09, 10..15`) resolve and decode
//!   their exact retail `.tbn2` textures from disk (`_TextureInfomeation_Table` `0x00371420`).
//! - Renders Hotel Otherworld Flooded Bar (`0xB6`, `HH_Class_Water_11` + `bar00.tbn2`),
//!   Labyrinth Bottom H (`0x7A`, `HH_Class_Water_06` + `psground02.tbn2`), and Toluca Lake
//!   (`0x0E`, `HH_Class_Water_80` 35×35 wave grid) under both `ClassicPs2` (Vanilla) and
//!   `NativeEnhanced` modes, asserting visible water contribution against water-disabled frames.

use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::campaign::stage_loader::resolve_room_id_for_stage_pos;
use sh2_core::config::{LightingProfile, WaterQualityMode, WorldTextureQuality};
use sh2_core::effects::{
    indoor_water_spec_for_room, water_base_uv_offset, water_dudv_uv_addition, water_room_profile,
    TolucaLakeWaterSim, FOREST_WATER_DEFAULT_SPOTLIGHT_RGB, LAKE_WATER_AMBIENT_RGBA,
    LAKE_WATER_GRID_SPACING_MM, LAKE_WATER_LIGHT_ALPHA, LAKE_WATER_LIGHT_BASE_RGB,
    LAKE_WATER_LIGHT_DIR, ROOM_FINAL_BOSS_RM, ROOM_HTL_ALT_BAR, ROOM_HTL_ALT_BAR_KITCHEN,
    ROOM_HTL_ALT_ELEVATOR, ROOM_HTL_ALT_EMPLOYEE_HALL_BF, ROOM_HTL_ALT_EMPLOYEE_STAIRS,
    ROOM_LAB_BOTTOM_C, ROOM_LAB_BOTTOM_E, ROOM_LAB_BOTTOM_F, ROOM_LAB_BOTTOM_G, ROOM_LAB_BOTTOM_H,
    ROOM_LAB_BOTTOM_I, ROOM_STRANGE_AREA_2_B, ROOM_TOWN_LAKE, WATER_WORLD_SCALE,
};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::water::{ForestWaterUniforms, IndoorWaterUniforms};
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig};

use super::harness::{readback_ldr, save_preview_png_in_env_dir};

fn pixel_diff_count(a: &[u8], b: &[u8]) -> usize {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0.iter())
        .filter(|(p, q)| {
            p[0].abs_diff(q[0]) > 2 || p[1].abs_diff(q[1]) > 2 || p[2].abs_diff(q[2]) > 2
        })
        .count()
}

#[allow(clippy::too_many_arguments)]
fn render_indoor_water_room(
    ctx: &mut RenderContext,
    tex_loader: &TextureLoader,
    rel_map: &str,
    room_code: &str,
    room_id: u32,
    eye: glam::Vec3,
    target: glam::Vec3,
    quality: WaterQualityMode,
    enable_water: bool,
    out_png: Option<&str>,
) -> Vec<u8> {
    use crate::assets::{load_map_for_quality_from_roots, MapTierAssets};

    let map = load_map_for_quality_from_roots(rel_map, room_code, WorldTextureQuality::OriginalPs2)
        .expect("load retail map");
    let assets = MapTierAssets::from_map(ctx, map);

    ctx.set_room_clear_color(true, Some([5, 5, 8, 255]));
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, 35_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);

    let fwd = (target - eye).normalize_or(glam::Vec3::Z);
    let spot = SpotlightUniforms {
        position: [eye.x, eye.y, eye.z, 1.0],
        direction_inner: [fwd.x, fwd.y, fwd.z, 0.92],
        color_outer: [1.05, 1.05, 1.05, 0.707],
        fill_and_range: [0.08, 8_000.0, 1.0, 0.0],
        ..Default::default()
    };
    ctx.update_spotlight(&spot);
    ctx.update_fog(&FogUniforms::default());

    if enable_water {
        let spec = indoor_water_spec_for_room(room_id).expect("indoor water spec");
        ctx.set_indoor_water_room_mesh(spec, 1.0);
        let decoded = tex_loader
            .load_texture_for_quality(spec.texture_rel_path, false, false)
            .expect("decode retail indoor water tbn2");
        ctx.upload_indoor_water_base_texture(
            decoded.width as u32,
            decoded.height as u32,
            &decoded.rgba,
        );
        let mut uniforms = IndoorWaterUniforms::for_room(
            spec,
            quality,
            1_500,
            true,
            FOREST_WATER_DEFAULT_SPOTLIGHT_RGB,
            [0.3, 0.3, 0.3],
        );
        uniforms.spot_pos_and_cos = [eye.x, eye.y, eye.z, 0.707];
        uniforms.spot_dir_and_range = [fwd.x, fwd.y, fwd.z, 8_000.0];
        ctx.update_indoor_water(uniforms);
    } else {
        ctx.disable_indoor_water();
    }

    let draw_item = MapDrawItem {
        gpu_map: &assets.gpu_map,
        texture_bind_groups: Some(&assets.texture_bind_groups),
    };
    ctx.render_scene_multi_map(&[draw_item], &[]);
    let pixels = readback_ldr(ctx, "sh2_394_indoor_water");
    if let Some(name) = out_png {
        save_preview_png_in_env_dir("SH2_PREVIEW_OUT", name, &pixels, 640, 360);
    }
    ctx.disable_indoor_water();
    pixels
}

#[test]
fn retail_all_13_indoor_water_rooms_decode_tbn2_and_render_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("pic/effect/bar00.tbn2").exists() {
        eprintln!("Skipping SH2-394 visual proof: retail rip not present");
        return;
    }
    let tex_loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());

    // 1. Verify all 13 indoor water room specs decode their exact retail `.tbn2` texture.
    let all_rooms = [
        ROOM_STRANGE_AREA_2_B,
        ROOM_LAB_BOTTOM_E,
        ROOM_LAB_BOTTOM_I,
        ROOM_LAB_BOTTOM_H,
        ROOM_LAB_BOTTOM_G,
        ROOM_LAB_BOTTOM_F,
        ROOM_LAB_BOTTOM_C,
        ROOM_FINAL_BOSS_RM,
        ROOM_HTL_ALT_BAR,
        ROOM_HTL_ALT_BAR_KITCHEN,
        ROOM_HTL_ALT_EMPLOYEE_STAIRS,
        ROOM_HTL_ALT_ELEVATOR,
        ROOM_HTL_ALT_EMPLOYEE_HALL_BF,
    ];
    for room_id in all_rooms {
        let spec = indoor_water_spec_for_room(room_id).expect("spec must exist");
        let tex = tex_loader
            .load_texture_for_quality(spec.texture_rel_path, false, false)
            .unwrap_or_else(|e| panic!("failed to decode {}: {e}", spec.texture_rel_path));
        assert!(tex.width >= 64 && tex.height >= 64, "room {room_id:#x}");
    }

    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("Skipping SH2-394 GPU proof: no headless wgpu adapter");
        return;
    };

    // 2. Hotel Otherworld Flooded Bar (`0xB6`, `HH_Class_Water_11` + `bar00.tbn2`).
    let bar_spec = indoor_water_spec_for_room(ROOM_HTL_ALT_BAR).unwrap();
    let bar_center = glam::Vec3::new(
        bar_spec.areas[0].origin_mm[0] + bar_spec.areas[0].size_xz_mm[0] * 0.5,
        bar_spec.areas[0].origin_mm[1],
        bar_spec.areas[0].origin_mm[2] + bar_spec.areas[0].size_xz_mm[1] * 0.5,
    );
    if let Some(bar_room_code) = resolve_room_id_for_stage_pos(43, bar_center.to_array()) {
        let bar_map = format!("bg/ru/{bar_room_code}.map");
        if resolver.data_dir.join(&bar_map).exists() {
            let eye = bar_center + glam::Vec3::new(-900.0, -1_300.0, -1_200.0);
            let no_water = render_indoor_water_room(
                &mut ctx,
                &tex_loader,
                &bar_map,
                &bar_room_code,
                ROOM_HTL_ALT_BAR,
                eye,
                bar_center,
                WaterQualityMode::ClassicPs2,
                false,
                None,
            );
            let ps2 = render_indoor_water_room(
                &mut ctx,
                &tex_loader,
                &bar_map,
                &bar_room_code,
                ROOM_HTL_ALT_BAR,
                eye,
                bar_center,
                WaterQualityMode::ClassicPs2,
                true,
                Some("sh2_394_hotel_bar_vanilla.png"),
            );
            let enhanced = render_indoor_water_room(
                &mut ctx,
                &tex_loader,
                &bar_map,
                &bar_room_code,
                ROOM_HTL_ALT_BAR,
                eye,
                bar_center,
                WaterQualityMode::EnhancedEdition,
                true,
                Some("sh2_394_hotel_bar_enhanced.png"),
            );
            assert!(
                pixel_diff_count(&no_water, &ps2) > 500,
                "Hotel Bar Water_11 should visibly render over the flooded floor"
            );
            assert!(
                pixel_diff_count(&no_water, &enhanced) > 500,
                "Hotel Bar Water_11 enhanced should visibly render over the flooded floor"
            );
        }
    }

    // 3. Labyrinth Bottom H (`0x7A`, `HH_Class_Water_06` + `psground02.tbn2`).
    let lab_spec = indoor_water_spec_for_room(ROOM_LAB_BOTTOM_H).unwrap();
    let lab_center = glam::Vec3::new(
        lab_spec.areas[0].origin_mm[0] + lab_spec.areas[0].size_xz_mm[0] * 0.5,
        lab_spec.areas[0].origin_mm[1],
        lab_spec.areas[0].origin_mm[2] + lab_spec.areas[0].size_xz_mm[1] * 0.5,
    );
    if let Some(lab_room_code) = resolve_room_id_for_stage_pos(34, lab_center.to_array()) {
        let lab_map = format!("bg/ps/{lab_room_code}.map");
        if resolver.data_dir.join(&lab_map).exists() {
            let eye = lab_center + glam::Vec3::new(-900.0, -1_300.0, -1_200.0);
            let no_water = render_indoor_water_room(
                &mut ctx,
                &tex_loader,
                &lab_map,
                &lab_room_code,
                ROOM_LAB_BOTTOM_H,
                eye,
                lab_center,
                WaterQualityMode::ClassicPs2,
                false,
                None,
            );
            let ps2 = render_indoor_water_room(
                &mut ctx,
                &tex_loader,
                &lab_map,
                &lab_room_code,
                ROOM_LAB_BOTTOM_H,
                eye,
                lab_center,
                WaterQualityMode::ClassicPs2,
                true,
                Some("sh2_394_labyrinth_water06_vanilla.png"),
            );
            let enhanced = render_indoor_water_room(
                &mut ctx,
                &tex_loader,
                &lab_map,
                &lab_room_code,
                ROOM_LAB_BOTTOM_H,
                eye,
                lab_center,
                WaterQualityMode::EnhancedEdition,
                true,
                Some("sh2_394_labyrinth_water06_enhanced.png"),
            );
            assert!(
                pixel_diff_count(&no_water, &ps2) > 500,
                "Labyrinth Water_06 should visibly render over the flooded corridor"
            );
            assert!(
                pixel_diff_count(&no_water, &enhanced) > 500,
                "Labyrinth Water_06 enhanced should visibly render over the flooded corridor"
            );
        }
    }

    // 4. Toluca Lake (`0x0E`, `HH_Class_Water_80` 35×35 wave grid).
    let mut lake_sim = TolucaLakeWaterSim::new();
    let lake_pos = [-10_000.0_f32, -25_000.0_f32];
    for _ in 0..90 {
        lake_sim.step(1.0 / 30.0, lake_pos, false);
    }
    let origin = lake_sim.grid_origin_mm(false);
    let eye = glam::Vec3::new(lake_pos[0], origin[1] - 1_400.0, lake_pos[1] + 2_500.0);
    let target = glam::Vec3::new(lake_pos[0], origin[1], lake_pos[1] - 2_000.0);
    ctx.set_room_clear_color(false, Some([70, 70, 70, 255]));
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, 45_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    let mut spot = SpotlightUniforms::default();
    if let Some(env) = sh2_core::lighting::lookup_draw_env("CD", 0) {
        spot.set_draw_env_constants(env, 0.0, 0.0, false, LightingProfile::Ps2Authentic);
    }
    ctx.update_spotlight(&spot);
    ctx.disable_toluca_water();
    ctx.render_scene(None, None, &[]);
    let lake_empty = readback_ldr(&ctx, "sh2_394_lake_empty");

    let profile = water_room_profile(ROOM_TOWN_LAKE, 0).unwrap();
    let base_uv_off = water_base_uv_offset(ROOM_TOWN_LAKE, 0, 3_000, [origin[0], origin[2]]);
    for (quality, name) in [
        (
            WaterQualityMode::ClassicPs2,
            "sh2_394_toluca_lake_vanilla.png",
        ),
        (
            WaterQualityMode::EnhancedEdition,
            "sh2_394_toluca_lake_enhanced.png",
        ),
    ] {
        let uniforms = ForestWaterUniforms {
            origin_spacing: [origin[0], origin[1], origin[2], LAKE_WATER_GRID_SPACING_MM],
            light_dir: [
                LAKE_WATER_LIGHT_DIR[0],
                LAKE_WATER_LIGHT_DIR[1],
                LAKE_WATER_LIGHT_DIR[2],
                0.0,
            ],
            light_rgba: [
                FOREST_WATER_DEFAULT_SPOTLIGHT_RGB[0] * LAKE_WATER_LIGHT_BASE_RGB[0],
                FOREST_WATER_DEFAULT_SPOTLIGHT_RGB[1] * LAKE_WATER_LIGHT_BASE_RGB[1],
                FOREST_WATER_DEFAULT_SPOTLIGHT_RGB[2] * LAKE_WATER_LIGHT_BASE_RGB[2],
                LAKE_WATER_LIGHT_ALPHA,
            ],
            ambient_rgba: LAKE_WATER_AMBIENT_RGBA,
            fog_color: [70.0 / 255.0, 70.0 / 255.0, 70.0 / 255.0, 1.0],
            params: [4_000.0, 22_000.0, 0.0, 0.75],
            enhance_params: [
                quality.shader_mode(),
                water_dudv_uv_addition(3_000),
                profile.dudv_scale,
                profile.dudv_spec_scale,
            ],
            caustics_and_shore: [
                profile.spec_mult,
                profile.spec_uv_mult,
                profile.shoreline_depth_mm,
                0.0,
            ],
            base_uv_offset: [base_uv_off[0], base_uv_off[1], WATER_WORLD_SCALE, 0.0],
            ..ForestWaterUniforms::default()
        };
        ctx.update_toluca_water(
            uniforms,
            lake_sim.heights_mm(),
            quality == WaterQualityMode::EnhancedEdition,
        );
        ctx.render_scene(None, None, &[]);
        let frame = readback_ldr(&ctx, "sh2_394_lake_frame");
        save_preview_png_in_env_dir("SH2_PREVIEW_OUT", name, &frame, 640, 360);
        assert!(
            pixel_diff_count(&lake_empty, &frame) > 5_000,
            "Toluca Lake Water_80 ({quality:?}) should visibly render across the viewport"
        );
    }
    ctx.disable_toluca_water();
}
