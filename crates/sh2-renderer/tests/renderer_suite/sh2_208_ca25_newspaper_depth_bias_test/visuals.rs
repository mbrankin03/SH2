//! Headless GPU render & visual parity test for `SH2-208` (`ca25.map` floor newspaper).

use std::path::PathBuf;

use sh2_assets::formats::map::{BatchGroup, MapFile};
use sh2_assets::AssetPathResolver;
use sh2_core::config::{FogQuality, LightingProfile, OutdoorStreamingMode, WorldTextureQuality};
use sh2_core::fog::{
    evaluate_room_fog_with_fixes, RoomFogContext, CA_FOG_ENV_ALPHA_U8, R_FOREST_CEMETERY_ID,
};
use sh2_core::lighting::{apply_draw_env_fixes, lookup_draw_env};
use sh2_core::world::OutdoorTileStreamer;
use sh2_renderer::fog::{
    FogUniforms, ScreenFogState, ScreenFogStepInput, PS2_DEFAULT_FOG_WIND_VEC,
    PS2_FOG_DEFAULT_COLOR_ALPHA_U8,
};
use sh2_renderer::light::{
    build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput, SpotlightUniforms,
};
use sh2_renderer::{GpuOutdoorTilePool, RenderContext, RendererConfig};

use super::helpers::{
    pixel_luma, project_map_texture_pixels, readback_ldr_rgba8, wait_until_resident, write_ppm_rgb,
};
use super::{CA25_NEWSPAPER_TARGET, CA25_TUNNEL_CAM_EYE};

#[test]
fn sh2_208_ca25_tunnel_newspaper_no_shimmer_or_two_tone_bleed() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ca/ca25.map").exists()
        || !resolver.data_dir.join("bg/ca/ca.map").exists()
    {
        return;
    }

    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_fog: true,
        enable_post: true,
        ..RendererConfig::default()
    }) else {
        return;
    };

    let ca25_bytes =
        std::fs::read(resolver.data_dir.join("bg/ca/ca25.map")).expect("read ca25.map");
    let ca25_map = MapFile::parse(&ca25_bytes).expect("parse ca25.map");

    let out_dir = std::env::var("SH2_PREVIEW_OUT").ok().map(PathBuf::from);
    if let Some(ref d) = out_dir {
        let _ = std::fs::create_dir_all(d);
    }

    let modes = [
        (
            "vanilla",
            WorldTextureQuality::OriginalPs2,
            FogQuality::ClassicPs2,
            LightingProfile::Ps2Authentic,
            false,
        ),
        (
            "enhanced_4k",
            WorldTextureQuality::Ai4kMaster,
            FogQuality::ModernVolumetric,
            LightingProfile::EnhancedEdition,
            true,
        ),
    ];

    let mut light_pool = CharacterLightPool::new();
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, 45_000.0);

    for (mode_name, tex_quality, fog_quality, lighting_profile, sh2ee_fog_fixes) in modes {
        let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
        let mut pool = GpuOutdoorTilePool::with_roots(
            resolver.data_dir.clone(),
            resolver.sh2e_dir.clone(),
            tex_quality,
            ctx.supports_bc_compression(),
        );

        let plan = streamer.plan(4, CA25_NEWSPAPER_TARGET.x, CA25_NEWSPAPER_TARGET.z);
        assert!(
            plan.desired_blocks.contains(&25),
            "Stage 4 tunnel newspaper position must stream ca25.map: {:?}",
            plan.desired_blocks
        );
        pool.apply_plan(&plan);
        wait_until_resident(&mut pool, &mut streamer, &ctx, &[25], 20);
        wait_until_resident(&mut pool, &mut streamer, &ctx, &plan.desired_blocks, 20);

        let mut draw_items = Vec::new();
        pool.collect_draw_items(&mut draw_items);
        assert!(!draw_items.is_empty(), "ca25 draw items must be non-empty");

        let raw_env = lookup_draw_env("CA", 25).expect("CA DrawEnvData for ca25");
        let env = apply_draw_env_fixes(raw_env, "ca25", lighting_profile);
        let env_lum = env.ambient[0].max(env.ambient[1]).max(env.ambient[2]);
        let is_dark_room = env_lum < 0.45;
        ctx.set_room_clear_color(is_dark_room, None);

        // Pass `draw_env: None` to isolate dark ambient-only `.fcl #1` fog (`SH2-259`).
        let light = build_cutscene_light_uniforms(
            &mut light_pool,
            &CutsceneLightInput {
                draw_env: None,
                demo_lights: &[],
                ambient_tint: [1.0, 1.0, 1.0, 1.0],
                base_amb_scale: (env_lum * 2.2).clamp(0.25, 2.2),
                is_dark_room,
                cam_eye: CA25_TUNNEL_CAM_EYE,
                actor_pos: CA25_NEWSPAPER_TARGET,
                flashlight_suppressed: true,
                dark_trim: 0.0,
            },
        );
        ctx.update_spotlight(&light);

        let base_view = glam::Mat4::look_at_rh(
            CA25_TUNNEL_CAM_EYE,
            CA25_NEWSPAPER_TARGET,
            glam::Vec3::NEG_Y,
        );
        let mut screen_state = ScreenFogState::default();
        let screen_eval = screen_state.step(&ScreenFogStepInput {
            cam_delta: glam::Vec3::ZERO,
            area_size: sh2_core::fog::PS2_DEFAULT_FOG_VOLUME_HALF_EXTENT_MM,
            wind_vec: PS2_DEFAULT_FOG_WIND_VEC,
            dt_scale: 1.0,
            world_view_rot: glam::Mat3::from_mat4(base_view),
            fog_color_a: PS2_FOG_DEFAULT_COLOR_ALPHA_U8,
            fog_alpha_param: CA_FOG_ENV_ALPHA_U8,
        });

        let fog_eval = evaluate_room_fog_with_fixes(
            &RoomFogContext {
                room_id: R_FOREST_CEMETERY_ID,
                ..Default::default()
            },
            sh2ee_fog_fixes,
        );
        assert!((fog_eval.fog_near_mm - 3000.0).abs() < 1e-3);
        assert!((fog_eval.fog_far_mm - 5500.0).abs() < 1e-3);

        let mut fog_u = FogUniforms::from_room_evaluation(&fog_eval, fog_quality, false);
        fog_u.screen_fog_uv = screen_state.to_gpu_vec4(&screen_eval);
        ctx.update_fog(&fog_u);
        ctx.config.enable_fog = true;

        let paper_pixels = project_map_texture_pixels(
            &ca25_map,
            2475,
            BatchGroup::Opaque,
            -25.0..=-12.0,
            proj * base_view,
            640,
            360,
        );
        assert!(
            !paper_pixels.is_empty(),
            "SH2-208 ({mode_name}): ca25.map tex=2475 newspaper must project onto 640x360"
        );

        let offsets = [
            glam::Vec3::ZERO,
            glam::Vec3::new(0.0, -5.0, 0.0),
            glam::Vec3::new(15.0, -2.5, 10.0),
        ];

        let mut frames: Vec<Vec<u8>> = Vec::with_capacity(offsets.len());
        for (idx, offset) in offsets.iter().enumerate() {
            let eye = CA25_TUNNEL_CAM_EYE + *offset;
            let view = glam::Mat4::look_at_rh(eye, CA25_NEWSPAPER_TARGET, glam::Vec3::NEG_Y);
            ctx.update_camera(proj * view, inv_proj, eye);
            ctx.render_scene_multi_map(&draw_items, &[]);
            let rgba = readback_ldr_rgba8(&ctx);
            if idx == 0 {
                if let Some(ref d) = out_dir {
                    write_ppm_rgb(
                        &d.join(format!("sh2_208_ca25_after_{mode_name}.ppm")),
                        640,
                        360,
                        &rgba,
                    );
                }
            }
            frames.push(rgba);
        }

        let base = &frames[0];
        let mut fog_roi_max_diff = 0u16;
        let mut fog_paper_max_diff = 0u16;
        for other in &frames[1..] {
            for y in 145usize..215usize {
                for x in 250usize..400usize {
                    let d = pixel_luma(base, 640, x, y).abs_diff(pixel_luma(other, 640, x, y));
                    fog_roi_max_diff = fog_roi_max_diff.max(d);
                }
            }
            for &(x, y) in &paper_pixels {
                let d = pixel_luma(base, 640, x, y).abs_diff(pixel_luma(other, 640, x, y));
                fog_paper_max_diff = fog_paper_max_diff.max(d);
            }
        }
        assert!(
            fog_roi_max_diff <= 3,
            "SH2-208 ({mode_name}): fogged tunnel-floor/newspaper ROI must remain stable across \
             small camera offsets (max per-pixel luma diff={fog_roi_max_diff}, limit=3)"
        );
        assert!(
            fog_paper_max_diff <= 3,
            "SH2-208 ({mode_name}): fogged tex=2475 newspaper pixels must remain stable across \
             small camera offsets (max per-pixel luma diff={fog_paper_max_diff}, limit=3)"
        );

        ctx.config.enable_fog = false;
        let bright_light = SpotlightUniforms {
            position: [
                CA25_TUNNEL_CAM_EYE.x,
                CA25_TUNNEL_CAM_EYE.y,
                CA25_TUNNEL_CAM_EYE.z,
                0.0,
            ],
            color_outer: [0.0, 0.0, 0.0, 0.0],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            map_ambient_c19: [1.0, 1.0, 1.0, 1.0],
            map_base_color_c20: [1.4, 1.4, 1.4, 0.0],
            map_base_ambient_c21: [1.0, 1.0, 1.0, 0.0],
            map_vertex_ambient_c22: [1.0, 1.0, 1.0, 0.0],
            ..Default::default()
        };
        ctx.update_spotlight(&bright_light);
        ctx.update_camera(proj * base_view, inv_proj, CA25_TUNNEL_CAM_EYE);
        ctx.render_scene_multi_map(&draw_items, &[]);
        let unfogged = readback_ldr_rgba8(&ctx);
        if let Some(ref d) = out_dir {
            write_ppm_rgb(
                &d.join(format!("sh2_208_ca25_unfogged_{mode_name}.ppm")),
                640,
                360,
                &unfogged,
            );
        }

        let mut unfogged_lumas: Vec<u16> = paper_pixels
            .iter()
            .map(|&(x, y)| pixel_luma(&unfogged, 640, x, y))
            .collect();
        unfogged_lumas.sort_unstable();
        let count = unfogged_lumas.len();
        let unfogged_mean =
            unfogged_lumas.iter().map(|&v| f64::from(v)).sum::<f64>() / count as f64;
        let unfogged_p50 = unfogged_lumas[count / 2];
        let unfogged_dark_lt40 = unfogged_lumas.iter().filter(|&&v| v < 40).count();
        let unfogged_bright_ge80 = unfogged_lumas.iter().filter(|&&v| v >= 80).count();
        let dark_pct = (unfogged_dark_lt40 * 100) / count;
        let bright_pct = (unfogged_bright_ge80 * 100) / count;

        assert!(
            unfogged_mean >= 62.0,
            "SH2-208 ({mode_name}): un-fogged tex=2475 newspaper mean luma must stay bright \
             without tex=2388 drop-shadow bleed (got {unfogged_mean:.2}, expected >= 62.0)"
        );
        assert!(
            unfogged_p50 >= 64,
            "SH2-208 ({mode_name}): un-fogged tex=2475 newspaper median luma must stay bright \
             without tex=2388 drop-shadow bleed (got {unfogged_p50}, expected >= 64)"
        );
        assert!(
            dark_pct < 8,
            "SH2-208 ({mode_name}): un-fogged tex=2475 newspaper must not be darkened by \
             recessed tex=2388 drop-shadow bleed (dark<40: {unfogged_dark_lt40}/{count} = {dark_pct}%, expected < 8%)"
        );
        assert!(
            bright_pct >= 18,
            "SH2-208 ({mode_name}): un-fogged tex=2475 newspaper must retain bright paper \
             highlights (bright>=80: {unfogged_bright_ge80}/{count} = {bright_pct}%, expected >= 18%)"
        );
    }
}
