//! Optional offscreen proof captures for `SH2-483` (gated on `SH2_PREVIEW_OUT`).

use std::path::PathBuf;

use glam::{Mat4, Vec3};
use sh2_assets::formats::map::MapFile;
use sh2_assets::TextureLoader;
use sh2_core::boat::WaterGridSim;
use sh2_core::config::WaterQualityMode;
use sh2_core::effects::{
    water_base_uv_offset, water_dudv_uv_addition, water_room_profile, TolucaLakeWaterSim,
    FOREST_WATER_DEFAULT_SPOTLIGHT_RGB, LAKE_WATER_AMBIENT_RGBA, LAKE_WATER_GRID_SPACING_MM,
    LAKE_WATER_LIGHT_ALPHA, LAKE_WATER_LIGHT_BASE_RGB, LAKE_WATER_LIGHT_DIR, ROOM_TOWN_LAKE,
    WATER_WORLD_SCALE,
};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::water::{ForestWaterUniforms, WaterRippleBuffer, DEFAULT_WATER_HEIGHT_MM};
use sh2_renderer::{GpuMap, RenderContext, RendererConfig};

use super::super::harness::{readback_ldr_rgba8, save_png_rgba, upload_map_for_tier};
use super::{avg_rgb, lake_uniforms, make_box, push_mat, push_quad, setup_bright_ambient};

/// Builds a shoreline test scene with a tan bank crossing `plane_y`, an above-water red pillar,
/// and a bright magenta submerged shelf `0.3..1.5 mm` below `plane_y` to expose any clip bias leak.
fn make_shoreline_bias_map(plane_y: f32) -> MapFile {
    let mut map = MapFile {
        name: "sh2_483_shoreline_bias".to_string(),
        ..Default::default()
    };
    let red_pillar = push_mat(&mut map, 0xffff_3020);
    let shore_tan = push_mat(&mut map, 0xffb8_a070);
    let sub_magenta = push_mat(&mut map, 0xffff_00ff);
    let deep_olive = push_mat(&mut map, 0xff40_5030);
    make_box(
        &mut map,
        red_pillar,
        Vec3::new(-1500.0, plane_y - 3500.0, 1200.0),
        Vec3::new(1500.0, plane_y, 2600.0),
    );
    make_box(
        &mut map,
        sub_magenta,
        Vec3::new(-4500.0, plane_y + 0.3, -2500.0),
        Vec3::new(4500.0, plane_y + 1.5, 4500.0),
    );
    make_box(
        &mut map,
        shore_tan,
        Vec3::new(-7500.0, plane_y - 600.0, 4200.0),
        Vec3::new(7500.0, plane_y + 200.0, 6200.0),
    );
    push_quad(
        &mut map,
        deep_olive,
        [
            [-11_000.0, plane_y + 250.0, -9_000.0],
            [11_000.0, plane_y + 250.0, -9_000.0],
            [11_000.0, plane_y + 250.0, 10_000.0],
            [-11_000.0, plane_y + 250.0, 10_000.0],
        ],
    );
    map
}

#[test]
fn sh2_483_capture_proof_snapshots_when_requested() {
    let Ok(dir_str) = std::env::var("SH2_PREVIEW_OUT") else {
        return;
    };
    let out_dir = PathBuf::from(dir_str);
    let _ = std::fs::create_dir_all(&out_dir);
    let tag = std::env::var("SH2_PROOF_TAG").unwrap_or_else(|_| "final".to_string());

    let (w, h) = (640u32, 360u32);
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };
    setup_bright_ambient(&ctx);

    let plane_y = DEFAULT_WATER_HEIGHT_MM;
    let shore_map = make_shoreline_bias_map(plane_y);
    let shore_gpu = GpuMap::from_map(&ctx.device, &shore_map);
    let eye = Vec3::new(0.0, plane_y - 700.0, -5_000.0);
    let target = Vec3::new(0.0, plane_y, 2_000.0);
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(48.0_f32.to_radians(), 100.0, 200_000.0);
    let vp = proj * view;
    ctx.update_camera(vp, inv_proj, eye);

    let mut grid = WaterGridSim::default();
    for (gx, gz, amp) in [(24, 24, 48.0), (20, 22, -32.0), (28, 25, 38.0)] {
        grid.add_impulse(gx, gz, amp);
    }
    for _ in 0..3 {
        grid.step();
    }
    let ripples = WaterRippleBuffer::default();
    for (mode, mode_name) in [
        (WaterQualityMode::ClassicPs2, "classic"),
        (WaterQualityMode::NativeEnhanced, "native"),
    ] {
        let u = lake_uniforms(vp, inv_proj, eye, plane_y, mode, true);
        ctx.update_lake_water(u, grid.heights(), &ripples, true);
        ctx.render_scene(Some(&shore_gpu), None, &[]);
        let px = readback_ldr_rgba8(&ctx);
        let avg = avg_rgb(&px, w, 180, 195, 460, 320);
        eprintln!("SH2-483 shore [{tag}] {mode_name}: avg_refl_rgb={avg:?}");
        save_png_rgba(
            &out_dir.join(format!("sh2_483_shore_{tag}_{mode_name}.png")),
            w,
            h,
            &px,
        );
    }

    // Ripple wave crest shot comparing central vs forward normal (`Object_Draw` `0x0025bd00`).
    let mut wave_grid = WaterGridSim::default();
    for (gx, gz, amp) in [
        (24, 24, 180.0),
        (20, 22, -130.0),
        (28, 23, 150.0),
        (24, 18, 120.0),
        (46, 24, 140.0),
    ] {
        wave_grid.add_impulse(gx, gz, amp);
    }
    for _ in 0..2 {
        wave_grid.step();
    }
    let w_eye = Vec3::new(0.0, plane_y - 2_200.0, -7_500.0);
    let w_view = Mat4::look_at_rh(w_eye, Vec3::new(0.0, plane_y, 0.0), Vec3::NEG_Y);
    let w_vp = proj * w_view;
    ctx.update_camera(w_vp, inv_proj, w_eye);
    for (mode, mode_name) in [
        (WaterQualityMode::ClassicPs2, "classic"),
        (WaterQualityMode::NativeEnhanced, "native"),
    ] {
        let mut u = lake_uniforms(w_vp, inv_proj, w_eye, plane_y, mode, true);
        u.light_dir = [0.05, -0.35, 0.935, 0.0];
        u.fog_and_spec[3] = 0.85;
        ctx.update_lake_water(u, wave_grid.heights(), &ripples, true);
        ctx.render_scene(Some(&shore_gpu), None, &[]);
        let px = readback_ldr_rgba8(&ctx);
        save_png_rgba(
            &out_dir.join(format!("sh2_483_ripples_{tag}_{mode_name}.png")),
            w,
            h,
            &px,
        );
    }

    // Retail Stage 38 `cd01.map` pier at grazing angle overlooking Toluca Lake water.
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let map_rel = "bg/cd/cd01.map";
    if resolver.data_dir.is_dir() && resolver.data_dir.join(map_rel).is_file() {
        let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
        let (gpu_map, tex_bgs) = upload_map_for_tier(&ctx, &loader, map_rel, "cd01", false);
        let p_eye = Vec3::new(-9_000.0, 2_800.0, -96_500.0);
        let p_target = Vec3::new(-5_442.0, 3_550.0, -101_000.0);
        let p_view = Mat4::look_at_rh(p_eye, p_target, Vec3::NEG_Y);
        let (p_proj, p_inv_proj) =
            ctx.perspective_projection(59.49_f32.to_radians(), 50.0, 30_000.0);
        ctx.update_camera(p_proj * p_view, p_inv_proj, p_eye);
        ctx.set_lake_water_enabled(false);
        ctx.update_fog(&FogUniforms {
            fog_color: [70.0 / 255.0, 70.0 / 255.0, 70.0 / 255.0, 1.0],
            fog_near: 6_000.0,
            fog_far: 22_000.0,
            density: 1.0,
            ..FogUniforms::default()
        });
        let mut sim = TolucaLakeWaterSim::new();
        for _ in 0..30 {
            sim.step(1.0 / 60.0, [-7_000.0, -99_000.0], false);
        }
        let origin = sim.grid_origin_mm(false);
        let profile = water_room_profile(ROOM_TOWN_LAKE, 0).unwrap();
        let base_uv_off = water_base_uv_offset(ROOM_TOWN_LAKE, 0, 1_500, [origin[0], origin[2]]);
        for (mode, mode_name) in [
            (WaterQualityMode::ClassicPs2, "classic"),
            (WaterQualityMode::NativeEnhanced, "native"),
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
                fog_color: [70.0 / 255.0, 70.0 / 255.0, 70.0 / 255.0, 1.0],
                params: [6_000.0, 22_000.0, 1.0, 0.75],
                enhance_params: [
                    mode.shader_mode(),
                    water_dudv_uv_addition(1_500),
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
            ctx.update_toluca_water(u, sim.heights_mm(), true);
            ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
            let px = readback_ldr_rgba8(&ctx);
            save_png_rgba(
                &out_dir.join(format!("sh2_483_cd01_{tag}_{mode_name}.png")),
                w,
                h,
                &px,
            );
        }
        ctx.disable_toluca_water();
    }
}
