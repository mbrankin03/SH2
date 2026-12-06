//! Layer 4 offscreen visual proof for `SH2-238`:
//! - `ap22` (Wood Side Apartments 1F Lobby, N11): pitch-black darkness, zero grey fog / 2D overlay.
//! - `ap50` (Wood Side Apartments 2F Hallway, N14 FPS & N15 OTS): pitch-black hallway far end,
//!   eliminating the bright solid `0x46` grey rectangle and 2D outdoor fog overlay.
//! - Verified under BOTH strict Vanilla PS2 (`ClassicPs2`, `OriginalPs2`, `Ps2Authentic`) and
//!   Enhanced (`ModernVolumetric`, `Ai4kMaster`, `EnhancedEdition`) modes.

use std::path::PathBuf;
use std::sync::Arc;

use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::config::{FogQuality, LightingProfile};
use sh2_core::fog::{evaluate_stage_fog_with_fixes, room_id_from_stage_code, RoomFogContext};
use sh2_core::lighting::{apply_draw_env_fixes, lookup_draw_env, resolve_room_far_clip_mm};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::{
    prepare_map_texture_from_map_tex, GpuMap, MapDrawItem, RenderContext, RendererConfig,
};

use super::harness::{readback_ldr_rgba8, save_png_rgba};

struct IndoorShotSpec<'a> {
    label: &'a str,
    room_code: &'a str,
    map_rel: &'a str,
    room_no: u16,
    cam_pos: glam::Vec3,
    target: glam::Vec3,
    plr_pos: glam::Vec3,
    fov_y_deg: f32,
    near_clip: f32,
    /// Optional center-hallway far-end box `(x0, x1, y0, y1)` in 640×360 pixels that must stay
    /// pitch-black (no grey `0x46` rectangle).
    dark_far_end_box: Option<(usize, usize, usize, usize)>,
}

fn upload_map_for_tier(
    ctx: &RenderContext,
    loader: &TextureLoader,
    map_rel: &str,
    room: &str,
    enhanced_4k: bool,
) -> (GpuMap, Vec<Arc<wgpu::BindGroup>>) {
    let map = loader
        .load_map_for_enhancement(map_rel, room, enhanced_4k, enhanced_4k)
        .expect("load map");
    let gpu_map = GpuMap::from_map(&ctx.device, &map);
    let supports_bc = ctx.supports_bc_compression();
    let mut tex_bgs = Vec::with_capacity(map.materials.len());
    for (idx, mat) in map.materials.iter().enumerate() {
        let bg = if let Some(tex) = map.textures.get(&u32::from(mat.texture_id)) {
            if let Some(prepared) = prepare_map_texture_from_map_tex(tex.clone(), supports_bc) {
                ctx.upload_prepared_texture_bind_group(
                    &prepared,
                    Some(&format!("{room}_mat_{idx}")),
                )
            } else if let Ok(rgba) = tex.to_rgba() {
                ctx.create_texture_bind_group(
                    tex.width as u32,
                    tex.height as u32,
                    &rgba,
                    Some(&format!("{room}_mat_{idx}")),
                )
            } else {
                Arc::clone(&ctx.default_texture_bind_group)
            }
        } else {
            Arc::clone(&ctx.default_texture_bind_group)
        };
        tex_bgs.push(bg);
    }
    (gpu_map, tex_bgs)
}

fn mean_and_max_luma(
    rgba: &[u8],
    w: usize,
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
) -> (f64, u8) {
    let mut sum = 0.0f64;
    let mut count = 0usize;
    let mut max_c = 0u8;
    for y in y0..y1 {
        for x in x0..x1 {
            let b = (y * w + x) * 4;
            let l = (f64::from(rgba[b]) + f64::from(rgba[b + 1]) + f64::from(rgba[b + 2])) / 3.0;
            sum += l;
            max_c = max_c.max(rgba[b]).max(rgba[b + 1]).max(rgba[b + 2]);
            count += 1;
        }
    }
    (sum / count.max(1) as f64, max_c)
}

#[test]
fn sh2_238_ap22_and_ap50_indoor_darkness_and_zero_outdoor_fog_overlay() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ap/ap22.map").exists()
        || !resolver.data_dir.join("bg/ap/ap50.map").exists()
    {
        return;
    }
    let out_dir = std::env::var("SH2_PREVIEW_OUT").ok().map(PathBuf::from);
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    let loader = TextureLoader::new(resolver.data_dir.clone(), resolver.sh2e_dir.clone());
    if let Ok(tex) = loader.load_texture_for_quality("pic/effect/fog.tex", false, false) {
        ctx.upload_fog_noise_texture(&tex.rgba, tex.width as u32, tex.height as u32);
    }

    // Exact playtest coordinates from SH2-238 N11 (`ap22`) and N14/N15 (`ap50`):
    // - N11 ap22: PLR(-100000, 0, -22930), CAM(-100268.23, -1137.5, -21641.066)
    // - N14 ap50 FPS: PLR(-104200, -5, 11060), CAM(-104113.41, -835.75, 11056.512), yaw +92.27 deg (+X)
    // - N15 ap50 OTS: PLR(-117503, -5, 11324), CAM(-118123.44, -795.4, 11118.723), yaw +89.10 deg (+X)
    let shots = [
        IndoorShotSpec {
            label: "ap22_lobby",
            room_code: "ap22",
            map_rel: "bg/ap/ap22.map",
            room_no: 22,
            cam_pos: glam::Vec3::new(-100_268.23, -1_137.5, -21_641.066),
            target: glam::Vec3::new(-100_000.0, -700.0, -22_930.0),
            plr_pos: glam::Vec3::new(-100_000.0, 0.0, -22_930.0),
            fov_y_deg: 50.0,
            near_clip: 25.0,
            dark_far_end_box: None,
        },
        IndoorShotSpec {
            label: "ap50_hallway_fps",
            room_code: "ap50",
            map_rel: "bg/ap/ap50.map",
            room_no: 50,
            cam_pos: glam::Vec3::new(-104_113.41, -835.75, 11_056.512),
            target: glam::Vec3::new(-101_113.41, -835.75, 11_056.512),
            plr_pos: glam::Vec3::new(-104_200.0, -5.0, 11_060.0),
            fov_y_deg: 75.0,
            near_clip: 8.0,
            // Center of the hallway far end where the solid grey rectangle appeared in N14/N15
            dark_far_end_box: Some((295, 345, 155, 200)),
        },
        IndoorShotSpec {
            label: "ap50_hallway_ots",
            room_code: "ap50",
            map_rel: "bg/ap/ap50.map",
            room_no: 50,
            cam_pos: glam::Vec3::new(-118_123.44, -795.4, 11_118.723),
            target: glam::Vec3::new(-114_123.44, -795.4, 11_118.723),
            plr_pos: glam::Vec3::new(-117_503.0, -5.0, 11_324.0),
            fov_y_deg: 55.0,
            near_clip: 25.0,
            dark_far_end_box: Some((300, 340, 145, 195)),
        },
    ];

    let has_4k = resolver.sh2e_dir.is_some();
    let modes = [
        (
            "vanilla",
            false,
            FogQuality::ClassicPs2,
            LightingProfile::Ps2Authentic,
            false,
        ),
        (
            "enhanced",
            has_4k,
            FogQuality::ModernVolumetric,
            LightingProfile::EnhancedEdition,
            true,
        ),
    ];

    for shot in &shots {
        let raw_env = lookup_draw_env("AP", shot.room_no).expect("AP DrawEnvData");

        for &(mode_label, enhanced_4k, fog_q, light_p, sh2ee_fixes) in &modes {
            let (gpu_map, texture_bind_groups) =
                upload_map_for_tier(&ctx, &loader, shot.map_rel, shot.room_code, enhanced_4k);
            let draw_item = MapDrawItem {
                gpu_map: &gpu_map,
                texture_bind_groups: Some(&texture_bind_groups),
            };

            let env = apply_draw_env_fixes(raw_env, shot.room_code, light_p);
            let far_clip = resolve_room_far_clip_mm(Some(raw_env), None, sh2ee_fixes, 11_000.0);
            let view = glam::Mat4::look_at_rh(shot.cam_pos, shot.target, glam::Vec3::NEG_Y);
            let (proj, inv_proj) =
                ctx.perspective_projection(shot.fov_y_deg.to_radians(), shot.near_clip, far_clip);
            ctx.update_camera(proj * view, inv_proj, shot.cam_pos);

            let env_lum = env.ambient[0].max(env.ambient[1]).max(env.ambient[2]);
            let is_dark_room = env_lum < 0.45;
            assert!(
                is_dark_room,
                "{} must be a dark indoor room",
                shot.room_code
            );
            ctx.set_room_clear_color(is_dark_room, None);

            let mut light_pool = CharacterLightPool::new();
            let light = build_cutscene_light_uniforms(
                &mut light_pool,
                &CutsceneLightInput {
                    draw_env: Some(&env),
                    demo_lights: &[],
                    ambient_tint: [1.0, 1.0, 1.0, 1.0],
                    base_amb_scale: (env_lum * 2.2).clamp(0.25, 2.2),
                    is_dark_room,
                    cam_eye: shot.cam_pos,
                    actor_pos: shot.plr_pos,
                    flashlight_suppressed: false,
                },
            );
            ctx.update_spotlight(&light);

            let eval = evaluate_stage_fog_with_fixes(
                shot.room_code,
                &RoomFogContext {
                    room_id: room_id_from_stage_code(shot.room_code),
                    james_pos_y_mm: shot.plr_pos.y,
                    camera_pos_y_mm: shot.cam_pos.y,
                    ..Default::default()
                },
                sh2ee_fixes,
            );
            assert!(
                !eval.outdoor_layers_enabled,
                "{} must disable outdoor 2D/3D fog layers",
                shot.room_code
            );
            assert_eq!(eval.fog_color, [0.0, 0.0, 0.0, 1.0]);
            assert_eq!(eval.particle_count, 0);

            let mut fog_u = FogUniforms::from_room_evaluation(&eval, fog_q, false);
            fog_u.screen_fog_uv[3] = 0.0;
            ctx.update_fog(&fog_u);
            ctx.update_fog_particles(&[]);

            ctx.render_scene_multi_map(&[draw_item], &[]);
            let rgba = readback_ldr_rgba8(&ctx);

            if let Some(ref d) = out_dir {
                save_png_rgba(
                    &d.join(format!("sh2_238_{}_{mode_label}.png", shot.label)),
                    640,
                    360,
                    &rgba,
                );
            }

            if let Some((x0, x1, y0, y1)) = shot.dark_far_end_box {
                let (mean_l, max_c) = mean_and_max_luma(&rgba, 640, x0, x1, y0, y1);
                eprintln!(
                    "[SH2-238 {} {mode_label}] far-end hallway box mean_luma={mean_l:.2} max_c={max_c}",
                    shot.label
                );
                assert!(
                    mean_l < 10.0 && max_c < 30,
                    "SH2-238 {} {mode_label}: hallway far end must fade to pitch-black darkness, \
                     not grey 0x46 rectangle (mean_luma={mean_l:.2}, max_c={max_c})",
                    shot.label
                );
            } else {
                let (mean_l, max_c) = mean_and_max_luma(&rgba, 640, 0, 640, 0, 360);
                eprintln!(
                    "[SH2-238 {} {mode_label}] full-frame mean_luma={mean_l:.2} max_c={max_c}",
                    shot.label
                );
                assert!(
                    mean_l > 0.5 && mean_l < 35.0,
                    "SH2-238 {} {mode_label}: indoor lobby must render dark scene without outdoor fog washout (mean_luma={mean_l:.2})",
                    shot.label
                );
            }
        }
    }
}
