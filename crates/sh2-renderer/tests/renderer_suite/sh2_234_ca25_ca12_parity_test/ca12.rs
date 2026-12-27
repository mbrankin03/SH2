use std::path::PathBuf;

use sh2_assets::formats::fcl::parse_fcl;
use sh2_assets::AssetPathResolver;
use sh2_core::config::{FogQuality, LightingProfile, OutdoorStreamingMode, WorldTextureQuality};
use sh2_core::fog::{
    evaluate_ps2_particle_floor_alpha, evaluate_room_fog_with_fixes, FogEnvParams,
    FogParticleVolume, RoomFogContext, R_FOREST_CEMETERY_ID,
};
use sh2_core::lighting::{apply_draw_env_fixes, lookup_draw_env, resolve_room_far_clip_mm};
use sh2_core::world::OutdoorTileStreamer;
use sh2_renderer::fog::{
    FogUniforms, GpuFogParticle, ScreenFogState, ScreenFogStepInput, PS2_DEFAULT_FOG_WIND_VEC,
    PS2_FOG_DEFAULT_COLOR_ALPHA_U8, PS2_FOG_DEFAULT_PROJECTION,
};
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::{GpuOutdoorTilePool, RenderContext, RendererConfig};

use super::super::harness::{readback_ldr_rgba8, save_png_rgba};
use super::wait_until_resident;

#[test]
fn sh2_234_ca12_report1_background_fog_parity() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ca/ca12.map").exists()
        || !resolver.data_dir.join("bg/ca/caGB.fcl").exists()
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
    let loader =
        sh2_assets::TextureLoader::new(resolver.data_dir.clone(), resolver.sh2e_dir.clone());
    if let Ok(tex) = loader.load_texture_for_quality("pic/effect/fog.tex", false, false) {
        let mut min_rgb = [255u8; 3];
        let mut max_rgb = [0u8; 3];
        let mut sum = [0u64; 4];
        let count = (tex.rgba.len() / 4) as u64;
        for px in tex.rgba.as_chunks::<4>().0 {
            for c in 0..3 {
                min_rgb[c] = min_rgb[c].min(px[c]);
                max_rgb[c] = max_rgb[c].max(px[c]);
            }
            for c in 0..4 {
                sum[c] += u64::from(px[c]);
            }
        }
        eprintln!(
            "[SH2-234 fog.tex] {}x{} min_rgb={:?} max_rgb={:?} mean_rgba=[{:.1}, {:.1}, {:.1}, {:.1}]",
            tex.width,
            tex.height,
            min_rgb,
            max_rgb,
            sum[0] as f64 / count as f64,
            sum[1] as f64 / count as f64,
            sum[2] as f64 / count as f64,
            sum[3] as f64 / count as f64,
        );
        ctx.upload_fog_noise_texture(&tex.rgba, tex.width as u32, tex.height as u32);
    }

    // Report #1 (`note_20261203_174953_fog_in_the_background_is_still_clipping`):
    // PLR: (15472.551, 1316.04, -25805.07), CAM: (17500.0, 245.44775, -26000.0) (PS2 Rail #4, .fcl #7)
    // Exact `ca12.cam` Slot #4 `FixAngCamParam`: `ang_x = -0.3141593` (`0xbea0d97c`),
    // `ang_y = -1.2566371` (`0xbfa0d97c`), `cam2wth_dist = 2000.0`, `projection = 640.0` (`fov_y = 43.60 deg`).
    let plr = glam::Vec3::new(15_472.551, 1_316.04, -25_805.07);
    let cam = glam::Vec3::new(17_500.0, 245.44775, -26_000.0);
    let target = cam
        + sh2_core::camera::kinematics::vw_angle_to_vector(
            2_000.0,
            glam::Vec3::new(-0.314_159_3, -1.256_637_1, 0.0),
        );
    let fov_y = sh2_core::camera::kinematics::fov_y_from_ps2_projection_unclamped(640.0);
    let view = glam::Mat4::look_at_rh(cam, target, glam::Vec3::NEG_Y);

    let fcl =
        parse_fcl(&std::fs::read(resolver.data_dir.join("bg/ca/caGB.fcl")).expect("read caGB.fcl"))
            .expect("parse caGB.fcl");
    let (zone_idx, fcl_env) = fcl.evaluate_area_env(plr.x, plr.z).expect("ca12 fcl zone");
    eprintln!(
        "[SH2-234 ca12] fcl_zone={zone_idx:?} part={} area={} size={} subdiv={} flags={:#x} alpha={:#x}",
        fcl_env.part_num, fcl_env.area, fcl_env.size, fcl_env.subdiv, fcl_env.flags, fcl_env.alpha
    );

    let raw_env = lookup_draw_env("CA", 12).expect("CA DrawEnvData[12]");
    let env_params = FogEnvParams {
        part_num: usize::try_from(fcl_env.part_num.max(0)).unwrap_or(0),
        range_x_mm: f32::from(fcl_env.area.max(1)),
        range_z_mm: f32::from(fcl_env.area.max(1)),
        size_mm: f32::from(fcl_env.size.max(1)),
        soft_thickness_mm: f32::from(fcl_env.p3.max(1)),
        y_fix_mm: f32::from(fcl_env.y_fix),
        alt_fade_y_mm: f32::from(fcl_env.p5),
        alt_fade_span_mm: f32::from(fcl_env.p6),
        alpha_boost_y_mm: f32::from(fcl_env.p7),
        wind_type: fcl_env.wind_type,
        flags: fcl_env.flags,
        subdiv: fcl_env.subdiv,
        alpha_u8: fcl_env.alpha,
        grid_repulsion: fcl_env.grid_repulsion_f14,
    };

    let render_ca12 = |ctx: &mut RenderContext,
                       tex_q: WorldTextureQuality,
                       fog_q: FogQuality,
                       light_p: LightingProfile,
                       sh2ee_fixes: bool,
                       with_particles: bool|
     -> Vec<u8> {
        let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
        let mut pool = GpuOutdoorTilePool::with_roots(
            resolver.data_dir.clone(),
            resolver.sh2e_dir.clone(),
            tex_q,
            ctx.supports_bc_compression(),
        );
        let plan = streamer.plan(4, plr.x, plr.z);
        pool.apply_plan(&plan);
        wait_until_resident(&mut pool, &mut streamer, ctx, &plan.desired_blocks, 20);
        let mut draw_items = Vec::new();
        pool.collect_draw_items(&mut draw_items);

        let env = apply_draw_env_fixes(raw_env, "ca12", light_p);
        let far_clip = resolve_room_far_clip_mm(Some(raw_env), None, sh2ee_fixes, 45_000.0);
        let (proj, inv_proj) = ctx.perspective_projection(fov_y, 25.0, far_clip);
        ctx.update_camera(proj * view, inv_proj, cam);
        let env_lum = env.ambient[0].max(env.ambient[1]).max(env.ambient[2]);
        let is_dark_room = env_lum < 0.45;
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
                cam_eye: cam,
                actor_pos: plr,
                flashlight_suppressed: false,
                dark_trim: 0.0,
            },
        );
        ctx.update_spotlight(&light);

        let fog_eval = evaluate_room_fog_with_fixes(
            &RoomFogContext {
                room_id: R_FOREST_CEMETERY_ID,
                james_pos_y_mm: plr.y,
                camera_pos_y_mm: cam.y,
                ..Default::default()
            },
            sh2ee_fixes,
        );

        let mut vol = FogParticleVolume::from_env(env_params);
        let cam_to_player = plr - cam;
        let cam_dist = cam_to_player.length();
        let anchor_vec = cam + (cam_to_player / cam_dist) * 2_000.0;
        let anchor = [anchor_vec.x, anchor_vec.y, anchor_vec.z];
        for _ in 0..120 {
            vol.step_ps2(
                1.0 / 60.0,
                fog_eval.grid_repulsion_override,
                anchor,
                [plr.x, plr.y, plr.z],
                fog_eval.james_fog_influence_mm,
            );
        }
        let particles: Vec<GpuFogParticle> = if with_particles {
            vol.particles()
                .iter()
                .map(|p| {
                    let wy = anchor[1] + p.local_pos[1];
                    let alpha = evaluate_ps2_particle_floor_alpha(
                        wy,
                        p.alpha,
                        env_params.alpha_u8,
                        Some(plr.y),
                        env_params.size_mm,
                    );
                    GpuFogParticle {
                        world_pos_radius: [
                            anchor[0] + p.local_pos[0],
                            wy,
                            anchor[2] + p.local_pos[2],
                            p.radius_mm,
                        ],
                        color_alpha: [
                            fog_eval.particle_color_rgb[0],
                            fog_eval.particle_color_rgb[1],
                            fog_eval.particle_color_rgb[2],
                            alpha,
                        ],
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        ctx.update_fog_particles(&particles);

        let mut screen_state = ScreenFogState::default();
        let screen_eval = screen_state.step(&ScreenFogStepInput {
            cam_delta: glam::Vec3::ZERO,
            area_size: PS2_FOG_DEFAULT_PROJECTION,
            wind_vec: PS2_DEFAULT_FOG_WIND_VEC,
            dt_scale: 1.0,
            world_view_rot: glam::Mat3::from_mat4(view),
            fog_color_a: PS2_FOG_DEFAULT_COLOR_ALPHA_U8,
            fog_alpha_param: env_params.alpha_u8,
        });
        let mut fog_u = FogUniforms::from_room_evaluation(&fog_eval, fog_q, false);
        fog_u.screen_fog_uv = screen_state.to_gpu_vec4(&screen_eval);
        ctx.update_fog(&fog_u);
        ctx.render_scene_multi_map(&draw_items, &[]);
        readback_ldr_rgba8(ctx)
    };

    let enh_tex = if resolver.sh2e_dir.is_some() {
        WorldTextureQuality::Ai4kMaster
    } else {
        WorldTextureQuality::OriginalPs2
    };
    let modes = [
        (
            "vanilla_classic_7500",
            WorldTextureQuality::OriginalPs2,
            FogQuality::ClassicPs2,
            LightingProfile::Ps2Authentic,
            false,
        ),
        (
            "report1_classic_11000",
            enh_tex,
            FogQuality::ClassicPs2,
            LightingProfile::EnhancedEdition,
            true,
        ),
        (
            "enhanced_volumetric_11000",
            enh_tex,
            FogQuality::ModernVolumetric,
            LightingProfile::EnhancedEdition,
            true,
        ),
    ];

    let region_mean_luma = |rgba: &[u8], x0: usize, x1: usize, y0: usize, y1: usize| -> f64 {
        let mut sum = 0.0f64;
        let mut count = 0usize;
        for y in y0..y1 {
            for x in x0..x1 {
                let b = (y * 640 + x) * 4;
                sum += (f64::from(rgba[b]) + f64::from(rgba[b + 1]) + f64::from(rgba[b + 2])) / 3.0;
                count += 1;
            }
        }
        sum / count.max(1) as f64
    };

    for (label, tex_q, fog_q, light_p, sh2ee_fixes) in modes {
        let rgba_part = render_ca12(&mut ctx, tex_q, fog_q, light_p, sh2ee_fixes, true);
        let rgba_nopart = render_ca12(&mut ctx, tex_q, fog_q, light_p, sh2ee_fixes, false);

        if let Some(ref d) = out_dir {
            save_png_rgba(
                &d.join(format!("sh2_234_ca12_{label}.png")),
                640,
                360,
                &rgba_part,
            );
            if label == "report1_classic_11000" {
                save_png_rgba(
                    &d.join("sh2_234_ca12_report1_noparticles_11000.png"),
                    640,
                    360,
                    &rgba_nopart,
                );
            }
        }

        let mut max_diff = 0u8;
        let mut over10 = 0usize;
        let mut sum_diff = 0u64;
        for i in 0..(640 * 360) {
            let b = i * 4;
            let d = rgba_part[b]
                .abs_diff(rgba_nopart[b])
                .max(rgba_part[b + 1].abs_diff(rgba_nopart[b + 1]))
                .max(rgba_part[b + 2].abs_diff(rgba_nopart[b + 2]));
            max_diff = max_diff.max(d);
            if d > 10 {
                over10 += 1;
            }
            sum_diff += u64::from(d);
        }
        let mean_diff = sum_diff as f64 / (640.0 * 360.0);
        let over10_pct = over10 as f64 * 100.0 / (640.0 * 360.0);
        let fence_bg_part = region_mean_luma(&rgba_part, 305, 365, 80, 145);
        let fence_bg_nopart = region_mean_luma(&rgba_nopart, 305, 365, 80, 145);
        let left_bg_part = region_mean_luma(&rgba_part, 0, 80, 50, 180);
        let left_bg_nopart = region_mean_luma(&rgba_nopart, 0, 80, 50, 180);
        let fence_step = (fence_bg_part - fence_bg_nopart).abs();
        let left_step = (left_bg_part - left_bg_nopart).abs();
        let region_max_diff =
            |a: &[u8], b_buf: &[u8], x0: usize, x1: usize, y0: usize, y1: usize| {
                let mut m = 0u8;
                for y in y0..y1 {
                    for x in x0..x1 {
                        let b = (y * 640 + x) * 4;
                        let d = a[b]
                            .abs_diff(b_buf[b])
                            .max(a[b + 1].abs_diff(b_buf[b + 1]))
                            .max(a[b + 2].abs_diff(b_buf[b + 2]));
                        m = m.max(d);
                    }
                }
                m
            };
        let fence_bg_max = region_max_diff(&rgba_part, &rgba_nopart, 305, 365, 80, 145);
        let left_bg_max = region_max_diff(&rgba_part, &rgba_nopart, 0, 80, 50, 180);

        eprintln!(
            "[SH2-234 ca12 {label}] max_diff={max_diff} over10={over10} ({over10_pct:.2}%) mean_diff={mean_diff:.2} \
             fence_step={fence_step:.2} (max={fence_bg_max}) left_step={left_step:.2} (max={left_bg_max})"
        );

        assert!(
            mean_diff > 1.0,
            "SH2-234 ca12 {label} must preserve visible foreground mist around gazebo/well (mean_diff={mean_diff:.2})"
        );
        if fog_q == FogQuality::ModernVolumetric {
            assert!(
                fence_step < 4.5 && left_step < 4.5 && fence_bg_max <= 15 && left_bg_max <= 15,
                "SH2-234 ca12 {label} ModernVolumetric horizon blend must suppress bright slab \
                 (fence_step={fence_step:.2} max={fence_bg_max}, left_step={left_step:.2} max={left_bg_max})"
            );
            assert!(
                max_diff <= 35 && over10_pct < 20.0,
                "SH2-234 ca12 {label} ModernVolumetric particle transition must remain bounded without clipping cutouts \
                 (max_diff={max_diff}, over10_pct={over10_pct:.2}%)"
            );
        } else {
            // `ClassicPs2` matches PS2 `fog_set_defpacket` (`0x00168880` `PRIM=0x5d`, `FGE=0`) &
            // `sh2pc.exe` `FUN_00486fc0` (`D3DRS_FOGENABLE=0`) without Modern horizon blend (`SH2-349`).
            assert!(
                fence_bg_max <= 25 && left_bg_max <= 25 && max_diff <= 32 && over10_pct < 25.0,
                "SH2-234 ca12 {label} ClassicPs2 mist must remain bounded behind fence/gazebo \
                 (fence_step={fence_step:.2} max={fence_bg_max}, left_step={left_step:.2} max={left_bg_max}, \
                  max_diff={max_diff}, over10_pct={over10_pct:.2}%)"
            );
        }
    }
}
