//! `SH2-415` `cc74..cc77` fog-matched abyss floor GPU rasterization, Reverse-Z depth, and
//! `ambient_fog_coupling` verification + visual proof renders (`#18` `cc77`).

use std::sync::Arc;

use glam::Vec3;
use sh2_assets::formats::map::{parse_map, BatchGroup};
use sh2_assets::AssetPathResolver;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::gpu_map::{
    cc_pier_abyss_tile_xz_bounds, CC_PIER_ABYSS_FLOOR_Y_MM, MAP_SHADER_FLAG_FOG_MATCHED_ABYSS,
};
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::{GpuMap, MapDrawItem, RenderContext, RendererConfig};

use super::{proof_out_dir, readback_ldr_rgba, save_png};

fn load_cc_pier_maps(
    ctx: &RenderContext,
    data_dir: &std::path::Path,
) -> (Vec<GpuMap>, Vec<Vec<Arc<wgpu::BindGroup>>>) {
    let mut maps = Vec::new();
    let mut bgs_all = Vec::new();
    for stem in ["cc74", "cc75", "cc76", "cc77"] {
        let rel = format!("bg/cc/{stem}.map");
        let bytes = std::fs::read(data_dir.join(&rel)).expect("read cc map");
        let map = parse_map(&bytes, &rel).expect("parse cc map");
        let gpu_map = GpuMap::from_map(&ctx.device, &map);
        let (x0, x1, z0, z1) = cc_pier_abyss_tile_xz_bounds(&rel).expect("bounds");
        let abyss_batches: Vec<_> = gpu_map
            .batches_for_group(BatchGroup::Opaque)
            .iter()
            .filter(|b| {
                b.num_indices == 6
                    && b.bounds_min[1] == CC_PIER_ABYSS_FLOOR_Y_MM
                    && b.bounds_max[1] == CC_PIER_ABYSS_FLOOR_Y_MM
                    && b.bounds_min[0] <= x0
                    && b.bounds_max[0] >= x1
                    && b.bounds_min[2] <= z0
                    && b.bounds_max[2] >= z1
            })
            .collect();
        assert_eq!(
            abyss_batches.len(),
            1,
            "{stem} must inject exactly one opaque abyss floor cap at Y=+2750 mm"
        );
        let bgs: Vec<Arc<wgpu::BindGroup>> = map
            .materials
            .iter()
            .map(|m| {
                if let Some(tex) = map.textures.get(&u32::from(m.texture_id)) {
                    if let Ok(rgba) = tex.to_rgba() {
                        return ctx.create_mipmapped_texture_bind_group_with_wrap(
                            tex.width as u32,
                            tex.height as u32,
                            &rgba,
                            true,
                            true,
                            None,
                        );
                    }
                }
                Arc::clone(&ctx.default_texture_bind_group)
            })
            .collect();
        assert!(gpu_map.all_batches_within_material_table(bgs.len()));
        const { assert!(MAP_SHADER_FLAG_FOG_MATCHED_ABYSS == 0x200) };
        maps.push(gpu_map);
        bgs_all.push(bgs);
    }
    (maps, bgs_all)
}

fn lower_band_mean_rgb(rgba: &[u8], w: usize, h: usize) -> [f32; 3] {
    let mut sum = [0.0f32; 3];
    let mut cnt = 0usize;
    for y in 400..h.min(520) {
        for x in 100..w.min(860) {
            let i = (y * w + x) * 4;
            sum[0] += f32::from(rgba[i]);
            sum[1] += f32::from(rgba[i + 1]);
            sum[2] += f32::from(rgba[i + 2]);
            cnt += 1;
        }
    }
    let inv = 1.0 / cnt.max(1) as f32;
    [sum[0] * inv, sum[1] * inv, sum[2] * inv]
}

#[test]
fn sh2_415_cc74_to_cc77_abyss_floor_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/cc/cc77.map").exists() {
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 960,
        height: 540,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    let (maps, bgs_all) = load_cc_pier_maps(&ctx, &resolver.data_dir);
    let draw_items: Vec<MapDrawItem<'_>> = maps
        .iter()
        .zip(bgs_all.iter())
        .map(|(m, b)| MapDrawItem::new(m, Some(b.as_slice())))
        .collect();
    let out_dir = proof_out_dir();

    let fps_eye = Vec3::new(68_464.49, -815.72046, -59_866.297);
    let fps_target = Vec3::new(68_464.49, 2750.0, -59_825.0);
    let rail_eye = Vec3::new(66_000.0, -1800.0, -57_000.0);
    let rail_target = Vec3::new(68_428.34, 0.0, -59_825.06);

    let spot = SpotlightUniforms {
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        map_ambient_c19: [0.45, 0.45, 0.45, 1.0],
        color_outer: [0.0, 0.0, 0.0, -1.0],
        direction_inner: [0.0, 1.0, 0.0, -1.0],
        ..Default::default()
    };

    let (w, h) = (ctx.config.width as usize, ctx.config.height as usize);
    let mut abyss_means = Vec::new();
    for (tag, eye, target, fog_rgb, amb_rgb) in [
        (
            "cc77_fps_down_day",
            fps_eye,
            fps_target,
            [0.58, 0.60, 0.60],
            [0.45, 0.45, 0.45],
        ),
        (
            "cc77_fps_down_sunset",
            fps_eye,
            fps_target,
            [0.62, 0.36, 0.24],
            [0.42, 0.26, 0.20],
        ),
        (
            "cc77_fps_down_night",
            fps_eye,
            fps_target,
            [0.03, 0.035, 0.045],
            [0.04, 0.045, 0.06],
        ),
        (
            "cc77_rail_day",
            rail_eye,
            rail_target,
            [0.58, 0.60, 0.60],
            [0.45, 0.45, 0.45],
        ),
    ] {
        ctx.update_spotlight(&SpotlightUniforms {
            map_ambient_c19: [amb_rgb[0], amb_rgb[1], amb_rgb[2], 1.0],
            ..spot
        });
        ctx.update_fog(&FogUniforms {
            fog_color: [fog_rgb[0], fog_rgb[1], fog_rgb[2], 1.0],
            fog_near: 477.8213,
            fog_far: 4327.8213,
            density: 1.0,
            step_count: 1,
            ambient_fog_coupling: 0.0,
            ..Default::default()
        });
        let view = glam::Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
        let (proj, inv_proj) = ctx.perspective_projection(55.0_f32.to_radians(), 10.0, 30_000.0);
        ctx.update_camera_with_mode(proj * view, inv_proj, eye, 0.0);
        ctx.render_scene_multi_map(&draw_items, &[]);
        let rgba = readback_ldr_rgba(&ctx);
        let rgb = lower_band_mean_rgb(&rgba, w, h);
        abyss_means.push((tag, rgb));
        if let Some(ref d) = out_dir {
            save_png(
                d,
                &format!("sh2_415_{tag}.png"),
                ctx.config.width,
                ctx.config.height,
                &rgba,
            );
        }
    }
    assert!(
        abyss_means[1].1[0] - abyss_means[1].1[2]
            > abyss_means[0].1[0] - abyss_means[0].1[2] + 20.0,
        "sunset abyss must be warmer than day: {abyss_means:?}"
    );
    assert!(
        abyss_means[2].1[0] < abyss_means[0].1[0] * 0.35,
        "night abyss must be much darker than day: {abyss_means:?}"
    );
    println!("[SH2-415] cc77 fog-matched abyss floor lower-band mean RGB: {abyss_means:?}");

    // Exercise non-zero `ambient_fog_coupling = 1.0` with cool blue `ambient_tint` (Nit #6).
    ctx.update_spotlight(&SpotlightUniforms {
        ambient_tint: [0.25, 0.50, 1.00, 1.0],
        map_ambient_c19: [0.45, 0.45, 0.45, 1.0],
        ..spot
    });
    ctx.update_fog(&FogUniforms {
        fog_color: [0.80, 0.80, 0.80, 1.0],
        fog_near: 477.8213,
        fog_far: 4327.8213,
        density: 1.0,
        step_count: 1,
        ambient_fog_coupling: 1.0,
        ..Default::default()
    });
    let view = glam::Mat4::look_at_rh(fps_eye, fps_target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(55.0_f32.to_radians(), 10.0, 30_000.0);
    ctx.update_camera_with_mode(proj * view, inv_proj, fps_eye, 0.0);
    ctx.render_scene_multi_map(&draw_items, &[]);
    let coupled_rgba = readback_ldr_rgba(&ctx);
    let coupled_rgb = lower_band_mean_rgb(&coupled_rgba, w, h);
    assert!(
        coupled_rgb[2] > coupled_rgb[0] + 40.0,
        "ambient_fog_coupling=1.0 must tint abyss floor strongly blue: {coupled_rgb:?}"
    );
    if let Some(ref d) = out_dir {
        save_png(
            d,
            "sh2_415_cc77_fps_down_coupled_tint.png",
            ctx.config.width,
            ctx.config.height,
            &coupled_rgba,
        );
    }
    println!("[SH2-415] cc77 coupled tint lower-band mean RGB: {coupled_rgb:?}");
}

/// Proves the `cc74..cc77` abyss floor quad actually rasterizes in `fs_opaque` (NOT back-face
/// culled) by rendering with `enable_fog: false` and vivid magenta `fog_color` (`SH2-415` Blocker #1).
#[test]
fn sh2_415_cc77_abyss_floor_rasterizes_without_fog_pass() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/cc/cc77.map").exists() {
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 960,
        height: 540,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };

    let (maps, bgs_all) = load_cc_pier_maps(&ctx, &resolver.data_dir);
    let draw_items: Vec<MapDrawItem<'_>> = maps
        .iter()
        .zip(bgs_all.iter())
        .map(|(m, b)| MapDrawItem::new(m, Some(b.as_slice())))
        .collect();
    let fps_eye = Vec3::new(68_464.49, -815.72046, -59_866.297);
    let fps_target = Vec3::new(68_464.49, 2750.0, -59_825.0);
    ctx.update_spotlight(&SpotlightUniforms {
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        map_ambient_c19: [0.45, 0.45, 0.45, 1.0],
        color_outer: [0.0, 0.0, 0.0, -1.0],
        direction_inner: [0.0, 1.0, 0.0, -1.0],
        ..Default::default()
    });
    ctx.update_fog(&FogUniforms {
        fog_color: [0.90, 0.15, 0.90, 1.0],
        fog_near: 477.8213,
        fog_far: 4327.8213,
        density: 1.0,
        step_count: 1,
        ambient_fog_coupling: 0.0,
        ..Default::default()
    });
    let view = glam::Mat4::look_at_rh(fps_eye, fps_target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(55.0_f32.to_radians(), 10.0, 30_000.0);
    ctx.update_camera_with_mode(proj * view, inv_proj, fps_eye, 0.0);
    ctx.render_scene_multi_map(&draw_items, &[]);
    let rgba = readback_ldr_rgba(&ctx);
    let (w, h) = (ctx.config.width as usize, ctx.config.height as usize);
    let rgb = lower_band_mean_rgb(&rgba, w, h);
    if let Some(ref d) = proof_out_dir() {
        save_png(
            d,
            "sh2_415_cc77_fps_down_nofog_magenta.png",
            ctx.config.width,
            ctx.config.height,
            &rgba,
        );
    }
    assert!(
        rgb[0] > 90.0 && rgb[2] > 90.0 && rgb[1] < 40.0,
        "cc77 abyss floor must rasterize vivid magenta directly in fs_opaque with enable_fog=false (got {rgb:?})"
    );
    println!("[SH2-415] cc77 no-fog direct fs_opaque rasterization lower-band RGB: {rgb:?}");
}
