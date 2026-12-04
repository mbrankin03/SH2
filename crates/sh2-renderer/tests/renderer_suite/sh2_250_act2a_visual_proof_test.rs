//! Layer 4 headless GPU visual proof for Act 2A (`Stages 28..=38`) (`SH2-250`):
//! - Historical Society Underground Stairwell (`ps13.map`, Stage 29)
//! - Toluca Prison Courtyard (`ps29.map`, Stage 32)
//! - Labyrinth West / Rotating Face Cube (`ps66.map`, Stage 34)
//! - Meat Locker Eddie Boss Room 1 (`ps189.map`, Stage 37)
//! - Toluca Lake Beacon & Pier (`cd01.map`, Stage 38)
//!
//! Renders real retail `.map` + `.tex` assets via the shared `harness` and saves PNGs when
//! `SH2_PREVIEW_OUT` is set.

use std::path::PathBuf;
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_assets::formats::texture::TextureLoader;
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::{GpuMap, RenderContext, RendererConfig};

use super::harness::{mean_luma, readback_ldr_rgba8, save_png_rgba};

fn game_root() -> Option<PathBuf> {
    let p = PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    p.exists().then_some(p)
}

fn map_bounds(map: &sh2_assets::formats::map::MapFile) -> (Vec3, Vec3) {
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for b in &map.batches {
        for &pos in &b.positions {
            let p = Vec3::from_array(pos);
            min = min.min(p);
            max = max.max(p);
        }
    }
    if !min.is_finite() || !max.is_finite() {
        return (Vec3::ZERO, Vec3::ZERO);
    }
    (min, max)
}

fn render_act2a_room(
    ctx: &RenderContext,
    loader: &TextureLoader,
    map_rel: &str,
    room_code: &str,
    eye_override: Option<(Vec3, Vec3)>,
    is_outdoor: bool,
) -> Vec<u8> {
    let map = loader
        .load_vanilla_map(map_rel, room_code)
        .unwrap_or_else(|e| panic!("load {map_rel}: {e}"));
    let (bmin, bmax) = map_bounds(&map);
    eprintln!("{room_code}: bounds min={bmin:?} max={bmax:?}");
    let center = (bmin + bmax) * 0.5;
    let extent = (bmax - bmin).max(Vec3::splat(500.0));

    let (eye, target) = eye_override.unwrap_or_else(|| {
        // Place camera comfortably inside the room's bounding box looking across the center.
        let eye = Vec3::new(
            center.x - extent.x * 0.2,
            bmax.y - (extent.y * 0.4).min(1_500.0),
            center.z - extent.z * 0.2,
        );
        let target = Vec3::new(
            center.x + extent.x * 0.15,
            bmax.y - (extent.y * 0.35).min(1_200.0),
            center.z + extent.z * 0.15,
        );
        (eye, target)
    });

    ctx.set_room_clear_color(!is_outdoor, None);
    let gpu_map = GpuMap::from_map(&ctx.device, &map);
    let mut tex_bgs: Vec<Arc<wgpu::BindGroup>> = Vec::with_capacity(map.materials.len());
    for mat in &map.materials {
        let bg = if let Some(tex) = map.textures.get(&u32::from(mat.texture_id)) {
            if let Ok(rgba) = tex.to_rgba() {
                ctx.create_texture_bind_group(
                    tex.width as u32,
                    tex.height as u32,
                    &rgba,
                    Some(&format!("{room_code}_mat_{}", tex_bgs.len())),
                )
            } else {
                Arc::clone(&ctx.default_texture_bind_group)
            }
        } else {
            Arc::clone(&ctx.default_texture_bind_group)
        };
        tex_bgs.push(bg);
    }

    let up = Vec3::NEG_Y; // PS2 Y-down world coordinates
    let view = Mat4::look_at_rh(eye, target, up);
    let proj = sh2_renderer::perspective_rh_reverse_z(
        50.0f32.to_radians(),
        ctx.config.width as f32 / ctx.config.height as f32,
        100.0,
        250_000.0,
    );
    let vp = proj * view;
    ctx.update_camera(vp, proj.inverse(), eye);

    let mut pool = CharacterLightPool::new();
    let spot = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: sh2_core::lighting::lookup_draw_env("ER", 1),
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: if is_outdoor { 1.35 } else { 1.15 },
            is_dark_room: false,
            cam_eye: eye,
            actor_pos: target,
            flashlight_suppressed: false,
        },
    );
    ctx.update_spotlight(&spot);
    ctx.lake_water_enabled
        .store(is_outdoor, std::sync::atomic::Ordering::Relaxed);
    if is_outdoor {
        let mut uniforms = sh2_renderer::water::WaterUniforms {
            view_proj: vp.to_cols_array_2d(),
            cam_pos: [eye.x, eye.y, eye.z, 1.0],
            params: [3_690.0, 0.0, 0.0, 0.0],
            ..Default::default()
        };
        let ripples = sh2_renderer::water::WaterRippleBuffer::default();
        ctx.water_pipeline.update(&ctx.queue, &uniforms, &ripples);
        let _ = &mut uniforms;
    }

    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    readback_ldr_rgba8(ctx)
}

#[test]
fn sh2_250_act2a_five_showcase_rooms_render_non_empty() {
    let Some(root) = game_root() else {
        return;
    };
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_fog: false,
        enable_post: true,
        ..Default::default()
    }) else {
        eprintln!("Skipping SH2-250 visual proof: no headless wgpu adapter");
        return;
    };
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));
    let out_dir = std::env::var("SH2_PREVIEW_OUT").ok().map(PathBuf::from);

    struct ShowcaseRoom {
        map_rel: &'static str,
        room_code: &'static str,
        png_name: &'static str,
        cam_override: Option<(Vec3, Vec3)>,
        is_outdoor: bool,
    }

    let cases = [
        ShowcaseRoom {
            map_rel: "bg/ps/ps13.map",
            room_code: "ps13",
            png_name: "sh2_250_society_stairwell_ps13.png",
            cam_override: None,
            is_outdoor: false,
        },
        ShowcaseRoom {
            map_rel: "bg/ps/ps29.map",
            room_code: "ps29",
            png_name: "sh2_250_prison_courtyard_ps29.png",
            cam_override: None,
            is_outdoor: false,
        },
        ShowcaseRoom {
            map_rel: "bg/ps/ps66.map",
            room_code: "ps66",
            png_name: "sh2_250_labyrinth_cube_ps66.png",
            cam_override: None,
            is_outdoor: false,
        },
        ShowcaseRoom {
            map_rel: "bg/ps/ps189.map",
            room_code: "ps189",
            png_name: "sh2_250_eddie_meat_locker_ps189.png",
            cam_override: Some((
                Vec3::new(100_032.55, -1_400.0, -101_094.85),
                Vec3::new(99_969.0, -1_200.0, -99_538.1),
            )),
            is_outdoor: false,
        },
        ShowcaseRoom {
            map_rel: "bg/cd/cd01.map",
            room_code: "cd01",
            png_name: "sh2_250_toluca_lake_beacon_cd01.png",
            cam_override: Some((
                Vec3::new(-6_000.0, -1_200.0, -103_000.0),
                Vec3::new(-6_500.0, 400.0, -115_000.0),
            )),
            is_outdoor: true,
        },
    ];

    for case in &cases {
        let rgba = render_act2a_room(
            &ctx,
            &loader,
            case.map_rel,
            case.room_code,
            case.cam_override,
            case.is_outdoor,
        );
        let luma = mean_luma(&rgba);
        assert!(
            luma > 1.0,
            "{} rendered completely black (mean_luma={luma:.2})",
            case.room_code
        );
        if let Some(dir) = &out_dir {
            save_png_rgba(&dir.join(case.png_name), 640, 360, &rgba);
        }
    }
}
