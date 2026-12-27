//! Layer 4 offscreen visual proof test for SH2-251 Act 2B Lakeview Hotel Normal (`rr25.map`),
//! Lakeview Hotel Otherworld (`ru33.map`), and Final Boss Rooftop (`ru73.map`).

use std::path::PathBuf;
use std::sync::Arc;

use sh2_assets::formats::map::MapFile;
use sh2_assets::formats::texture::TextureLoader;
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::{GpuMap, RenderContext, RendererConfig};

use super::harness::{mean_luma, readback_ldr_rgba8, save_png_rgba};

fn game_root() -> Option<PathBuf> {
    let p = PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    p.exists().then_some(p)
}

/// Computes the world-space axis-aligned bounding box of a parsed `.map` file.
fn map_aabb(map: &MapFile) -> (glam::Vec3, glam::Vec3) {
    let mut min = glam::Vec3::splat(f32::INFINITY);
    let mut max = glam::Vec3::splat(f32::NEG_INFINITY);
    for batch in &map.batches {
        for &pos in &batch.positions {
            let p = glam::Vec3::from_array(pos);
            min = min.min(p);
            max = max.max(p);
        }
    }
    (min, max)
}

fn render_act2b_room(
    ctx: &RenderContext,
    loader: &TextureLoader,
    map_rel: &str,
    room_code: &str,
    area_prefix: &str,
    room_no: u16,
    out_file: Option<PathBuf>,
) -> f32 {
    let map = loader
        .load_vanilla_map(map_rel, room_code)
        .unwrap_or_else(|e| panic!("load {map_rel}: {e}"));
    let gpu_map = GpuMap::from_map(&ctx.device, &map);
    let tex_bgs: Vec<Arc<wgpu::BindGroup>> = map
        .materials
        .iter()
        .enumerate()
        .map(|(i, mat)| {
            if let Some(tex) = map.textures.get(&u32::from(mat.texture_id)) {
                if let Ok(rgba) = tex.to_rgba() {
                    return ctx.create_texture_bind_group(
                        tex.width as u32,
                        tex.height as u32,
                        &rgba,
                        Some(&format!("{room_code}_mat_{i}")),
                    );
                }
            }
            Arc::clone(&ctx.default_texture_bind_group)
        })
        .collect();

    // Place camera near room center looking slightly downward across the interior architecture.
    let (bmin, bmax) = map_aabb(&map);
    let center = (bmin + bmax) * 0.5;
    let extent = bmax - bmin;
    let eye = glam::Vec3::new(
        center.x - extent.x * 0.08,
        bmax.y - (extent.y * 0.42).min(2000.0),
        center.z - extent.z * 0.08,
    );
    let target = glam::Vec3::new(
        center.x + extent.x * 0.18,
        bmax.y - (extent.y * 0.22).min(1100.0),
        center.z + extent.z * 0.18,
    );

    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let proj = sh2_renderer::perspective_rh_reverse_z(
        58.0_f32.to_radians(),
        640.0 / 360.0,
        25.0,
        120_000.0,
    );
    ctx.update_camera(proj * view, proj.inverse(), eye);

    let draw_env = sh2_core::lighting::lookup_draw_env(area_prefix, room_no);
    let mut pool = CharacterLightPool::new();
    let mut spot = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env,
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 1.5,
            is_dark_room: false,
            cam_eye: eye,
            actor_pos: target,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );
    let fwd = (target - eye).normalize();
    spot.position = [eye.x, eye.y, eye.z, 1.0];
    spot.direction_inner = [fwd.x, fwd.y, fwd.z, 0.82];
    spot.color_outer = [1.0, 0.96, 0.88, 0.55];
    spot.ambient_tint = [0.65, 0.63, 0.60, 1.5];
    spot.fill_and_range = [0.075, 16_000.0, 1.0, 0.0];
    ctx.update_spotlight(&spot);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);

    let rgba = readback_ldr_rgba8(ctx);
    let luma = mean_luma(&rgba);
    if let Some(path) = out_file {
        save_png_rgba(&path, ctx.config.width, ctx.config.height, &rgba);
    }
    luma
}

#[test]
fn sh2_251_act2b_hotel_normal_otherworld_and_final_boss_visual_proof() {
    let Some(root) = game_root() else {
        return;
    };
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_fog: false,
        enable_post: true,
        ..Default::default()
    }) else {
        return;
    };
    ctx.set_room_clear_color(true, None);
    let out_dir = std::env::var("SH2_PREVIEW_OUT").ok().map(PathBuf::from);

    let luma_normal = render_act2b_room(
        &ctx,
        &loader,
        "bg/rr/rr25.map",
        "rr25",
        "RR",
        25,
        out_dir
            .as_ref()
            .map(|d| d.join("sh2_251_hotel_normal_rr25.png")),
    );
    let luma_ow = render_act2b_room(
        &ctx,
        &loader,
        "bg/ru/ru33.map",
        "ru33",
        "RU",
        33,
        out_dir
            .as_ref()
            .map(|d| d.join("sh2_251_hotel_otherworld_ru33.png")),
    );
    let luma_boss = render_act2b_room(
        &ctx,
        &loader,
        "bg/ru/ru73.map",
        "ru73",
        "RU",
        73,
        out_dir
            .as_ref()
            .map(|d| d.join("sh2_251_final_boss_ru73.png")),
    );

    println!(
        "SH2-251 visual proof mean luma: rr25={luma_normal:.2}, ru33={luma_ow:.2}, ru73={luma_boss:.2}"
    );
    assert!(luma_normal > 5.0, "rr25 frame must render visible geometry");
    assert!(luma_ow > 5.0, "ru33 frame must render visible geometry");
    assert!(luma_boss > 5.0, "ru73 frame must render visible geometry");
}
