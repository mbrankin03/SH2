//! `SH2-429` Notes 1–3 (`cb03` Town East): cam #22, cam #23, and FPS camera fog parity proof.

use glam::{Mat3, Vec3};
use sh2_assets::AssetPathResolver;
use sh2_core::config::{FogQuality, LightingProfile, WorldTextureQuality};
use sh2_core::fog::{
    evaluate_ps2_particle_raw_floor_alpha, horizontal_camera_distance_mm,
    modern_camera_min_near_mm, FogEnvParams, FogParticleVolume, ModernCameraFogCompensation,
};
use sh2_renderer::fog::{
    GpuFogParticle, ScreenFogState, ScreenFogStepInput, PS2_FOG_DEFAULT_COLOR_ALPHA_U8,
    PS2_FOG_DEFAULT_PROJECTION,
};
use sh2_renderer::{RenderContext, RendererConfig};

use super::{
    configure_stage_scene, load_map_for_proof, proof_out_dir, readback_ldr_rgba, save_png,
    upload_retail_fog_noise,
};

fn mean_luma(rgba: &[u8]) -> f32 {
    let mut sum = 0.0f64;
    let count = rgba.len() / 4;
    for px in rgba.as_chunks::<4>().0 {
        sum += 0.299 * f64::from(px[0]) + 0.587 * f64::from(px[1]) + 0.114 * f64::from(px[2]);
    }
    (sum / count.max(1) as f64) as f32
}

#[test]
fn sh2_429_cb03_cam22_cam23_fps_fog_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/cb/cb03.map").exists() {
        return;
    }
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 960,
        height: 540,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };
    upload_retail_fog_noise(&mut ctx, &resolver.data_dir);

    let tiles_ps2: Vec<_> = ["cb02", "cb03", "cb49", "cb50"]
        .into_iter()
        .filter(|s| resolver.data_dir.join(format!("bg/cb/{s}.map")).exists())
        .map(|s| {
            load_map_for_proof(
                &ctx,
                &resolver,
                &format!("bg/cb/{s}.map"),
                s,
                WorldTextureQuality::OriginalPs2,
            )
            .1
        })
        .collect();
    let tiles_4k: Vec<_> = ["cb02", "cb03", "cb49", "cb50"]
        .into_iter()
        .filter(|s| resolver.data_dir.join(format!("bg/cb/{s}.map")).exists())
        .map(|s| {
            load_map_for_proof(
                &ctx,
                &resolver,
                &format!("bg/cb/{s}.map"),
                s,
                WorldTextureQuality::Ai4kMaster,
            )
            .1
        })
        .collect();

    // Live retail `sh2pc.exe` / `cbGB.fcl` zone 0 params: `n=300, sz=520, a=16, near=3000, far=5500`.
    let env = FogEnvParams {
        part_num: 300,
        range_x_mm: 2000.0,
        range_z_mm: 2000.0,
        size_mm: 520.0,
        alpha_u8: 16,
        subdiv: 1,
        ..Default::default()
    };
    let mut vol = FogParticleVolume::new(300, 2000.0, 2000.0);
    vol.set_environment(env, false);
    let cam22_plr = Vec3::new(17_369.9, 0.0, 17_297.3);
    let cam22_eye = Vec3::new(18_300.0, -700.0, 18_150.0);
    let cam23_plr = Vec3::new(17_716.5, 0.0, 17_082.5);
    let cam23_eye = Vec3::new(17_477.96, -1387.5, 19_827.35);
    let fps_eye = Vec3::new(17_728.78, -833.33, 17_030.8);
    let fps_yaw = 164.066_f32.to_radians();
    let fps_tgt = fps_eye + Vec3::new(fps_yaw.sin(), 0.0, fps_yaw.cos()) * 2000.0;

    let out_dir = proof_out_dir();
    let shots = [
        (
            "cam22",
            cam22_eye,
            cam22_plr + Vec3::new(0.0, -700.0, 0.0),
            cam22_plr,
            false,
        ),
        (
            "cam23",
            cam23_eye,
            cam23_plr + Vec3::new(0.0, -700.0, 0.0),
            cam23_plr,
            false,
        ),
        ("fps", fps_eye, fps_tgt, cam23_plr, true),
    ];

    for (tag, eye, target, plr, is_fps) in shots {
        vol.step_ps2(
            1.0 / 60.0,
            None,
            [plr.x, 0.0, plr.z],
            [plr.x, 0.0, plr.z],
            0.0,
        );
        let particles: Vec<GpuFogParticle> = vol
            .particles()
            .iter()
            .map(|p| {
                let wy = p.local_pos[1];
                let a = evaluate_ps2_particle_raw_floor_alpha(
                    wy,
                    p.clamped_alpha_raw,
                    Some(0.0),
                    env.size_mm,
                );
                GpuFogParticle {
                    world_pos_radius: [
                        plr.x + p.local_pos[0],
                        wy,
                        plr.z + p.local_pos[2],
                        p.radius_mm,
                    ],
                    color_alpha: [1.0, 1.0, 1.0, a],
                }
            })
            .collect();
        ctx.update_fog_particles(&particles);

        for (mode_tag, profile, fog_q, tiles) in [
            (
                "vanilla",
                LightingProfile::Ps2Authentic,
                FogQuality::ClassicPs2,
                &tiles_ps2,
            ),
            (
                "enhanced",
                LightingProfile::NativeEnhanced,
                FogQuality::ModernVolumetric,
                &tiles_4k,
            ),
        ] {
            let (mut fog_u, _eval) = configure_stage_scene(
                &ctx, "cb03", "CB", 3, eye, target, 55.0, profile, fog_q, false,
            );
            if is_fps && matches!(fog_q, FogQuality::ModernVolumetric) {
                let d_rail = horizontal_camera_distance_mm(cam23_eye, plr);
                let d_active_xz = horizontal_camera_distance_mm(eye, plr);
                let head = plr + Vec3::new(0.0, -745.0, 0.0);
                let comp = ModernCameraFogCompensation {
                    delta_d_mm: (d_rail - d_active_xz).max(0.0),
                    min_near_mm: modern_camera_min_near_mm((eye - head).length()),
                    use_radial_distance: true,
                };
                fog_u.apply_modern_camera_compensation(&comp);
            }
            let mut sf = ScreenFogState::default();
            let s_eval = sf.step(&ScreenFogStepInput {
                cam_delta: Vec3::ZERO,
                area_size: PS2_FOG_DEFAULT_PROJECTION,
                wind_vec: Vec3::new(0.4, 0.0, 0.0),
                dt_scale: 1.0,
                world_view_rot: Mat3::IDENTITY,
                fog_color_a: PS2_FOG_DEFAULT_COLOR_ALPHA_U8,
                fog_alpha_param: env.alpha_u8,
            });
            fog_u.screen_fog_uv = sf.to_gpu_vec4(&s_eval);
            ctx.update_fog(&fog_u);
            let items: Vec<_> = tiles.iter().map(|t| t.as_draw_item()).collect();
            ctx.render_scene_multi_map(&items, &[]);
            let rgba = readback_ldr_rgba(&ctx);
            println!(
                "[SH2-429 cb03 {tag} {mode_tag}] near={:.1} far={:.1} screen_w={:.4} particles={} luma={:.1}",
                fog_u.fog_near,
                fog_u.fog_far,
                fog_u.screen_fog_uv[3],
                particles.len(),
                mean_luma(&rgba),
            );
            if let Some(ref d) = out_dir {
                save_png(
                    d,
                    &format!("sh2_429_cb03_{tag}_{mode_tag}.png"),
                    ctx.config.width,
                    ctx.config.height,
                    &rgba,
                );
            }
        }
    }
}
