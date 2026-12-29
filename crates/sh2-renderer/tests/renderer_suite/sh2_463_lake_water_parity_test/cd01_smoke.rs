//! Optional retail Stage 38 `cd01.map` pier/fog no-regression smoke check (`SH2-463`).
//!
//! Exercises `toluca_water_pipeline` (`forest_pond.wgsl`) + `scene/water_pass.rs` (`clip_plane`).
//! Skips cleanly when the retail rip is absent in GitHub CI.

use std::path::Path;

use glam::{Mat4, Vec3};
use sh2_assets::TextureLoader;
use sh2_core::config::WaterQualityMode;
use sh2_core::effects::{
    water_base_uv_offset, water_dudv_uv_addition, water_room_profile, TolucaLakeWaterSim,
    FOREST_WATER_DEFAULT_SPOTLIGHT_RGB, LAKE_WATER_AMBIENT_RGBA, LAKE_WATER_GRID_SPACING_MM,
    LAKE_WATER_LIGHT_ALPHA, LAKE_WATER_LIGHT_BASE_RGB, LAKE_WATER_LIGHT_DIR, ROOM_TOWN_LAKE,
    WATER_WORLD_SCALE,
};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::water::ForestWaterUniforms;
use sh2_renderer::RenderContext;

use super::super::harness::{readback_ldr_rgba8, save_png_rgba, upload_map_for_tier};
use super::stitch_side_by_side;

pub(super) fn render_retail_stage38_proof(ctx: &RenderContext, w: u32, h: u32) {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let map_rel = "bg/cd/cd01.map";
    if !resolver.data_dir.is_dir() || !resolver.data_dir.join(map_rel).is_file() {
        return;
    }
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let (gpu_map, tex_bgs) = upload_map_for_tier(ctx, &loader, map_rel, "cd01", false);

    // Real retail Stage 38 pier camera (from `sh2_428` / live `pier2_trace.jsonl`).
    let eye = Vec3::new(-5_442.584, 2_425.0, -101_132.86);
    let target = Vec3::new(-5_442.584, 3_800.0, -98_000.0);
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(59.49_f32.to_radians(), 50.0, 25_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    ctx.lake_water_enabled
        .store(false, std::sync::atomic::Ordering::Relaxed);

    let fog_color = [70.0 / 255.0, 70.0 / 255.0, 70.0 / 255.0, 1.0];
    ctx.update_fog(&FogUniforms {
        fog_color,
        fog_near: 6_000.0,
        fog_far: 22_000.0,
        density: 1.0,
        ..FogUniforms::default()
    });
    let mut sim = TolucaLakeWaterSim::new();
    for _ in 0..30 {
        sim.step(1.0 / 60.0, [-5_442.584, -99_000.0], false);
    }
    let origin = sim.grid_origin_mm(false);
    let profile = water_room_profile(ROOM_TOWN_LAKE, 0).unwrap();
    let timer_ms = 1_500_i64;
    let base_uv_off = water_base_uv_offset(ROOM_TOWN_LAKE, 0, timer_ms, [origin[0], origin[2]]);

    let mut frames = Vec::new();
    for (mode, reflect, label) in [
        (WaterQualityMode::ClassicPs2, false, "classic"),
        (WaterQualityMode::EnhancedEdition, false, "enhanced"),
        (WaterQualityMode::NativeEnhanced, true, "native"),
    ] {
        let u = ForestWaterUniforms {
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
            fog_color,
            params: [6_000.0, 22_000.0, if reflect { 1.0 } else { 0.0 }, 0.75],
            enhance_params: [
                mode.shader_mode(),
                water_dudv_uv_addition(timer_ms),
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
        ctx.update_toluca_water(u, sim.heights_mm(), reflect);
        ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
        let rgba = readback_ldr_rgba8(ctx);
        if let Ok(dir) = std::env::var("SH2_PREVIEW_OUT") {
            save_png_rgba(
                &Path::new(&dir).join(format!("sh2_463_cd01_{label}.png")),
                w,
                h,
                &rgba,
            );
        }
        frames.push(rgba);
    }
    ctx.disable_toluca_water();
    if let Ok(dir) = std::env::var("SH2_PREVIEW_OUT") {
        let strip =
            stitch_side_by_side(&[(&frames[0], w, h), (&frames[1], w, h), (&frames[2], w, h)]);
        save_png_rgba(
            &Path::new(&dir).join("sh2_463_cd01_side_by_side.png"),
            w * 3,
            h,
            &strip,
        );
    }
}
