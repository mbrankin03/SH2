//! Layer 3 & Layer 4 visual parity tests for `SH2-339`:
//! Modern camera (OTS / First-Person) depth-fog bound compensation + radial distance fog on `ca12`.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use sh2_assets::AssetPathResolver;
use sh2_core::config::{FogQuality, LightingProfile, OutdoorStreamingMode, WorldTextureQuality};
use sh2_core::fog::{
    evaluate_room_fog_with_fixes, modern_camera_min_near_mm, ModernCameraFogCompensation,
    RoomFogContext, MODERN_CAMERA_HEAD_ANCHOR_Y_MM, R_FOREST_CEMETERY_ID,
};
use sh2_core::lighting::{apply_draw_env_fixes, lookup_draw_env, resolve_room_far_clip_mm};
use sh2_core::world::OutdoorTileStreamer;
use sh2_renderer::fog::{FogUniforms, FOG_CURVE_FLAG_RADIAL_DISTANCE, FOG_CURVE_KIND_MASK};
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::{GpuOutdoorTilePool, RenderContext, RendererConfig};

use super::harness::{readback_ldr_rgba8, save_png_rgba};

fn wait_until_resident(
    pool: &mut GpuOutdoorTilePool,
    streamer: &mut OutdoorTileStreamer,
    ctx: &RenderContext,
    expected_blocks: &[u16],
    timeout_secs: u64,
) {
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    while Instant::now() < deadline {
        pool.poll_uploads(ctx, 16);
        for &b in expected_blocks {
            if pool.get(b).is_some() {
                streamer.mark_resident(b);
            }
        }
        if expected_blocks.iter().all(|&b| pool.get(b).is_some()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("Timed out waiting for ca tiles {expected_blocks:?}");
}

#[test]
fn sh2_339_fog_uniforms_compensation_and_radial_flag() {
    let base = FogUniforms::default();
    let mut untouched = base;
    untouched.apply_modern_camera_compensation(&ModernCameraFogCompensation::NONE);
    assert_eq!(untouched.fog_near.to_bits(), base.fog_near.to_bits());
    assert_eq!(untouched.fog_far.to_bits(), base.fog_far.to_bits());
    assert_eq!(untouched.curve_type, base.curve_type);
    assert_eq!(untouched.curve_type & FOG_CURVE_FLAG_RADIAL_DISTANCE, 0);

    let mut comp_u = FogUniforms::default();
    comp_u.set_depth_fog_bounds(3000.0, 5500.0, 0.0, 1.0);
    comp_u.apply_modern_camera_compensation(&ModernCameraFogCompensation {
        delta_d_mm: 1600.0,
        min_near_mm: 955.0,
        use_radial_distance: true,
    });
    assert!((comp_u.fog_near - 3000.0).abs() < 1e-3);
    assert!((comp_u.fog_far - 5500.0).abs() < 1e-3);
    assert!((comp_u.modern_fog_params[0] - 1600.0).abs() < 1e-3);
    assert_eq!(comp_u.curve_type & FOG_CURVE_KIND_MASK, 0);
    assert_ne!(comp_u.curve_type & FOG_CURVE_FLAG_RADIAL_DISTANCE, 0);
}

fn mean_luma(rgba: &[u8]) -> f32 {
    let mut sum = 0.0f64;
    let n = (rgba.len() / 4).max(1) as f64;
    for px in rgba.as_chunks::<4>().0 {
        sum += 0.299 * f64::from(px[0]) + 0.587 * f64::from(px[1]) + 0.114 * f64::from(px[2]);
    }
    (sum / n) as f32
}

#[test]
fn sh2_339_ca12_rail_ots_fps_fog_parity() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ca/ca12.map").exists() {
        return;
    }
    let out_dir = std::env::var("SH2_PREVIEW_OUT").ok().map(PathBuf::from);
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 960,
        height: 540,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };
    let loader =
        sh2_assets::TextureLoader::new(resolver.data_dir.clone(), resolver.sh2e_dir.clone());
    if let Ok(tex) = loader.load_texture_for_quality("pic/effect/fog.tex", false, false) {
        ctx.upload_fog_noise_texture(&tex.rgba, tex.width as u32, tex.height as u32);
    }

    // Exact 2026-12-15 playtest coordinates on `ca12` (zone 7, near 3000 mm, far 5500 mm).
    let rail_plr = glam::Vec3::new(15_472.347, 1_316.039_9, -25_806.848);
    let rail_eye = glam::Vec3::new(17_500.0, 245.45952, -26_000.0);
    let rail_target = rail_eye
        + sh2_core::camera::kinematics::vw_angle_to_vector(
            2_000.0,
            glam::Vec3::new(-0.314_159_3, -1.256_637_1, 0.0),
        );
    let rail_fov = sh2_core::camera::kinematics::fov_y_from_ps2_projection_unclamped(640.0);
    let d_rail = (rail_eye
        - (rail_plr + glam::Vec3::new(0.0, MODERN_CAMERA_HEAD_ANCHOR_Y_MM, 0.0)))
    .length();

    // OTS & FPS cameras looking down the same trail/fence direction (`yaw = -59 deg` / `-55 deg`).
    let ots_plr = glam::Vec3::new(15_179.709, 1_316.04, -25_796.23);
    let ots_eye = glam::Vec3::new(15_593.492, 483.3534, -25_829.049);
    let ots_dir = glam::Vec3::new(-0.88, 0.05, 0.47).normalize();
    let ots_target = ots_eye + ots_dir * 2_000.0;
    let ots_fov = 56.0_f32.to_radians();
    let d_ots =
        (ots_eye - (ots_plr + glam::Vec3::new(0.0, MODERN_CAMERA_HEAD_ANCHOR_Y_MM, 0.0))).length();

    let fps_plr = glam::Vec3::new(15_241.203, 1_316.04, -25_628.037);
    let fps_eye = glam::Vec3::new(15_191.793, 481.30057, -25_593.049);
    let fps_yaw = (-54.75364_f32).to_radians();
    let fps_dir = glam::Vec3::new(fps_yaw.sin(), 0.04, fps_yaw.cos()).normalize();
    let fps_target = fps_eye + fps_dir * 2_000.0;
    let fps_fov = 100.0_f32.to_radians();
    let d_fps =
        (fps_eye - (fps_plr + glam::Vec3::new(0.0, MODERN_CAMERA_HEAD_ANCHOR_Y_MM, 0.0))).length();

    let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
    let mut pool = GpuOutdoorTilePool::with_roots(
        resolver.data_dir.clone(),
        resolver.sh2e_dir.clone(),
        WorldTextureQuality::OriginalPs2,
        ctx.supports_bc_compression(),
    );
    let plan = streamer.plan(4, rail_plr.x, rail_plr.z);
    pool.apply_plan(&plan);
    wait_until_resident(&mut pool, &mut streamer, &ctx, &plan.desired_blocks, 20);
    let mut draw_items = Vec::new();
    pool.collect_draw_items(&mut draw_items);

    let raw_env = lookup_draw_env("CA", 12).expect("CA DrawEnvData[12]");
    let env = apply_draw_env_fixes(raw_env, "ca12", LightingProfile::Ps2Authentic);
    let far_clip = resolve_room_far_clip_mm(Some(raw_env), None, true, 45_000.0);
    let env_lum = env.ambient[0].max(env.ambient[1]).max(env.ambient[2]);
    let is_dark_room = env_lum < 0.45;
    ctx.set_room_clear_color(is_dark_room, None);

    let render_shot = |ctx: &mut RenderContext,
                       eye: glam::Vec3,
                       target: glam::Vec3,
                       plr: glam::Vec3,
                       fov_y: f32,
                       near_clip: f32,
                       fog_q: FogQuality,
                       comp: ModernCameraFogCompensation|
     -> Vec<u8> {
        let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
        let (proj, inv_proj) = ctx.perspective_projection(fov_y, near_clip, far_clip);
        ctx.update_camera(proj * view, inv_proj, eye);

        let mut light_pool = CharacterLightPool::new();
        let light = build_cutscene_light_uniforms(
            &mut light_pool,
            &CutsceneLightInput {
                draw_env: Some(&env),
                demo_lights: &[],
                ambient_tint: [1.0, 1.0, 1.0, 1.0],
                base_amb_scale: (env_lum * 2.2).clamp(0.25, 2.2),
                is_dark_room,
                cam_eye: eye,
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
                camera_pos_y_mm: eye.y,
                ..Default::default()
            },
            true,
        );
        let mut fog_u = FogUniforms::from_room_evaluation(&fog_eval, fog_q, false);
        fog_u.apply_modern_camera_compensation(&comp);
        ctx.update_fog(&fog_u);
        ctx.render_scene_multi_map(&draw_items, &[]);
        readback_ldr_rgba8(ctx)
    };

    let ots_comp = ModernCameraFogCompensation {
        delta_d_mm: (d_rail - d_ots).max(0.0),
        min_near_mm: modern_camera_min_near_mm(d_ots),
        use_radial_distance: true,
    };
    let fps_comp = ModernCameraFogCompensation {
        delta_d_mm: (d_rail - d_fps).max(0.0),
        min_near_mm: modern_camera_min_near_mm(d_fps),
        use_radial_distance: true,
    };

    for (tag, fog_q) in [
        ("classic", FogQuality::ClassicPs2),
        ("volumetric", FogQuality::ModernVolumetric),
    ] {
        let rail_img = render_shot(
            &mut ctx,
            rail_eye,
            rail_target,
            rail_plr,
            rail_fov,
            25.0,
            fog_q,
            ModernCameraFogCompensation::NONE,
        );
        let ots_uncomp_img = render_shot(
            &mut ctx,
            ots_eye,
            ots_target,
            ots_plr,
            ots_fov,
            25.0,
            fog_q,
            ModernCameraFogCompensation::NONE,
        );
        let ots_comp_img = render_shot(
            &mut ctx, ots_eye, ots_target, ots_plr, ots_fov, 25.0, fog_q, ots_comp,
        );
        let fps_uncomp_img = render_shot(
            &mut ctx,
            fps_eye,
            fps_target,
            fps_plr,
            fps_fov,
            8.0,
            fog_q,
            ModernCameraFogCompensation::NONE,
        );
        let fps_comp_img = render_shot(
            &mut ctx, fps_eye, fps_target, fps_plr, fps_fov, 8.0, fog_q, fps_comp,
        );

        let l_rail = mean_luma(&rail_img);
        let l_ots_uncomp = mean_luma(&ots_uncomp_img);
        let l_ots_comp = mean_luma(&ots_comp_img);
        let l_fps_uncomp = mean_luma(&fps_uncomp_img);
        let l_fps_comp = mean_luma(&fps_comp_img);
        eprintln!(
            "[SH2-339 ca12 {tag}] mean_luma: rail={l_rail:.1} | ots_uncomp={l_ots_uncomp:.1} -> ots_comp={l_ots_comp:.1} | fps_uncomp={l_fps_uncomp:.1} -> fps_comp={l_fps_comp:.1}"
        );

        // Gray fog (`FOGCOL`) lifts dark forest foliage luminance; compensated OTS & FPS
        // must noticeably increase mist veiling compared to uncompensated OTS & FPS.
        assert!(
            l_ots_comp > l_ots_uncomp + 1.0,
            "expected compensated OTS ({l_ots_comp:.1}) to be foggier than uncompensated ({l_ots_uncomp:.1}) in {tag}"
        );
        assert!(
            l_fps_comp > l_fps_uncomp + 1.0,
            "expected compensated FPS ({l_fps_comp:.1}) to be foggier than uncompensated ({l_fps_uncomp:.1}) in {tag}"
        );

        if let Some(dir) = out_dir.as_ref() {
            let _ = std::fs::create_dir_all(dir);
            for (name, img) in [
                ("rail", &rail_img),
                ("ots_uncomp", &ots_uncomp_img),
                ("ots_comp", &ots_comp_img),
                ("fps_uncomp", &fps_uncomp_img),
                ("fps_comp", &fps_comp_img),
            ] {
                save_png_rgba(
                    &dir.join(format!("sh2_339_ca12_{tag}_{name}.png")),
                    960,
                    540,
                    img,
                );
            }
        }
    }
}
