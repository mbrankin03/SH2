//! Layer 4 headless offscreen visual proof test for Act 1B (`SH2-249`):
//! - Town West / Rosewater Park (`Stage 14`, `bg/cc/cc07.map`)
//! - Brookhaven Hospital 1F Normal (`Stage 18`, `bg/hp/hp01.map`)
//! - Brookhaven Hospital Otherworld (`Stage 22`, `bg/hp/hp101.map`)

use std::path::PathBuf;
use std::sync::Arc;

use sh2_assets::formats::cam::parse_cam;
use sh2_assets::formats::texture::TextureLoader;
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::{GpuMap, RenderContext, RendererConfig};

use super::harness::{mean_luma, readback_ldr_rgba8, save_png_rgba};

fn game_root() -> Option<PathBuf> {
    let p = PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    p.exists().then_some(p)
}

#[allow(clippy::too_many_arguments)]
fn render_act1b_room(
    ctx: &RenderContext,
    loader: &TextureLoader,
    root: &std::path::Path,
    map_rel: &str,
    cam_rel: &str,
    room_code: &str,
    draw_env_area: &str,
    draw_env_room: u16,
    is_dark: bool,
) -> Vec<u8> {
    let map = loader
        .load_vanilla_map(map_rel, room_code)
        .unwrap_or_else(|e| panic!("load {map_rel}: {e:?}"));
    let gpu_map = GpuMap::from_map(&ctx.device, &map);

    let mut map_tex_bgs: Vec<Arc<wgpu::BindGroup>> = Vec::with_capacity(map.materials.len());
    for mat in &map.materials {
        let bg = if let Some(tex) = map.textures.get(&u32::from(mat.texture_id)) {
            if let Ok(rgba) = tex.to_rgba() {
                ctx.create_texture_bind_group(
                    tex.width as u32,
                    tex.height as u32,
                    &rgba,
                    Some(&format!("{room_code}_mat_{}", map_tex_bgs.len())),
                )
            } else {
                Arc::clone(&ctx.default_texture_bind_group)
            }
        } else {
            Arc::clone(&ctx.default_texture_bind_group)
        };
        map_tex_bgs.push(bg);
    }

    // Compute room center from actual retail `.map` geometry vertices.
    let (mut min_v, mut max_v) = (glam::Vec3::splat(f32::MAX), glam::Vec3::splat(f32::MIN));
    for batch in &map.batches {
        for &pos in &batch.positions {
            let p = glam::Vec3::from_array(pos);
            min_v = min_v.min(p);
            max_v = max_v.max(p);
        }
    }
    let center = (min_v + max_v) * 0.5;

    // Prefer the first authentic retail `.cam` slot's eye/target for indoor rooms; for outdoor
    // `cc07`, place a street-level camera looking across the Rosewater Park promenade & buildings.
    let (cam_eye, cam_target) = if room_code == "cc07" {
        (
            glam::Vec3::new(max_v.x - 3_200.0, -1_750.0, max_v.z - 3_200.0),
            glam::Vec3::new(center.x + 1_500.0, -1_250.0, center.z + 1_500.0),
        )
    } else {
        std::fs::read(root.join("data").join(cam_rel))
            .ok()
            .and_then(|bytes| parse_cam(&bytes).ok())
            .and_then(|cam| {
                cam.records.first().map(|e| {
                    let target = glam::Vec3::new(
                        (e.lim_sw.x0 + e.lim_sw.x1) * 0.5,
                        -1_200.0,
                        (e.lim_sw.z0 + e.lim_sw.z1) * 0.5,
                    );
                    let eye = glam::Vec3::new(
                        (e.lim_rd.x0 + e.lim_rd.x1) * 0.5,
                        ((e.lim_rd.min_hy + e.lim_rd.max_hy) * 0.5).clamp(-2_600.0, -900.0),
                        (e.lim_rd.z0 + e.lim_rd.z1) * 0.5,
                    );
                    let eye = if eye.distance(target) < 300.0 {
                        target + glam::Vec3::new(2_400.0, -400.0, 2_400.0)
                    } else {
                        eye
                    };
                    (eye, target)
                })
            })
            .unwrap_or_else(|| {
                (
                    glam::Vec3::new(center.x + 2_200.0, -1_500.0, center.z + 2_200.0),
                    glam::Vec3::new(center.x, -1_100.0, center.z),
                )
            })
    };

    ctx.set_room_clear_color(is_dark, None);
    let view = glam::Mat4::look_at_rh(cam_eye, cam_target, glam::Vec3::NEG_Y);
    let proj = sh2_renderer::perspective_rh_reverse_z(
        46.0_f32.to_radians(),
        640.0 / 360.0,
        25.0,
        120_000.0,
    );
    ctx.update_camera(proj * view, proj.inverse(), cam_eye);

    let env = sh2_core::lighting::lookup_draw_env(draw_env_area, draw_env_room);
    let mut pool = CharacterLightPool::new();
    let spot = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: env,
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 1.25,
            is_dark_room: false,
            cam_eye,
            actor_pos: cam_target,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );
    ctx.update_spotlight(&spot);
    ctx.render_scene(Some(&gpu_map), Some(&map_tex_bgs), &[]);
    readback_ldr_rgba8(ctx)
}

#[test]
fn sh2_249_act1b_rooms_render_offscreen_visual_proof() {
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
        return;
    };
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));
    let out_dir = std::env::var_os("SH2_249_PROOF_DIR").map(PathBuf::from);

    let rooms = [
        (
            "cc07_town_west.png",
            "bg/cc/cc07.map",
            "bg/cc/cc07.cam",
            "cc07",
            "CC",
            7u16,
            false,
        ),
        (
            "hp01_hospital_normal.png",
            "bg/hp/hp01.map",
            "bg/hp/hp01.cam",
            "hp01",
            "HP",
            1u16,
            false,
        ),
        (
            "hp101_hospital_otherworld.png",
            "bg/hp/hp101.map",
            "bg/hp/hp101.cam",
            "hp101",
            "HP",
            101u16,
            true,
        ),
    ];

    for (filename, map_rel, cam_rel, code, area, room_no, is_dark) in rooms {
        let rgba = render_act1b_room(
            &ctx, &loader, &root, map_rel, cam_rel, code, area, room_no, is_dark,
        );
        let luma = mean_luma(&rgba);
        assert!(
            luma > 5.0 && luma < 250.0,
            "{code} rendered luma out of bounds: {luma}"
        );
        if let Some(ref dir) = out_dir {
            save_png_rgba(&dir.join(filename), 640, 360, &rgba);
        }
    }
}
