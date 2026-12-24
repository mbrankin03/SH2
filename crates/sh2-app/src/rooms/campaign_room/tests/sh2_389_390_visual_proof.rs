//! Layer 4 offscreen visual proof tests for `SH2-389` (Eddie Meat Locker `ps189`/`ps193`
//! cold-storage fog/mist parity) and `SH2-390` (Abstract Daddy `ps97` 16:9 & 21:9 widescreen framing).

use sh2_assets::{fcl_rel_path_for_stage_pos, parse_fcl, AssetPathResolver};
use sh2_core::config::{FogQuality, LightingProfile, WorldTextureQuality};
use sh2_core::fog::{
    evaluate_ps2_particle_raw_floor_alpha, evaluate_stage_fog_for_scenario, is_fog_room_stage_code,
    room_id_from_stage_code, FogEnvParams, FogParticleVolume, RoomFogContext,
};
use sh2_core::lighting::resolve_room_draw_env_and_night_mode;
use sh2_core::scenario::ScenarioKind;
use sh2_renderer::fog::{
    FogBlowSystem, FogUniforms, GpuFogParticle, ScreenFogState, ScreenFogStepInput,
    PS2_FOG_DEFAULT_COLOR_ALPHA_U8, PS2_FOG_DEFAULT_PROJECTION, ROOM_BLOW_PS189, ROOM_BLOW_PS193,
};
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::{readback_ldr, save_preview_png_in_env_dir};

#[allow(clippy::too_many_arguments)]
fn render_meat_locker_proof(
    ctx: &RenderContext,
    rel_map: &str,
    room_code: &str,
    room_no: u16,
    eye: glam::Vec3,
    target: glam::Vec3,
    player_pos: glam::Vec3,
    enhanced: bool,
    out_png: &str,
) -> Vec<u8> {
    use crate::assets::{load_map_for_quality_from_roots, MapTierAssets};

    let quality = if enhanced {
        WorldTextureQuality::Ai4kMaster
    } else {
        WorldTextureQuality::OriginalPs2
    };
    let profile = if enhanced {
        LightingProfile::NativeEnhanced
    } else {
        LightingProfile::Ps2Authentic
    };
    let (draw_env, is_night) = resolve_room_draw_env_and_night_mode(
        "PS",
        room_no,
        room_code,
        false,
        ScenarioKind::LetterFromSilentHeaven,
        profile,
    );
    let draw_env = draw_env.expect("retail PS DrawEnvData");
    let is_fog_room = is_fog_room_stage_code(room_code);
    let clear_rgba = draw_env.effective_clear_color_rgba(is_night, false, is_fog_room);
    ctx.set_room_clear_color(is_night, Some(clear_rgba));

    let map = load_map_for_quality_from_roots(rel_map, room_code, quality).expect("load map");
    let assets = MapTierAssets::from_map(ctx, map);

    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let far_clip = draw_env.effective_far_clip_mm(enhanced).max(25_000.0);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, far_clip);
    ctx.update_camera(proj * view, inv_proj, eye);

    let mut spot = SpotlightUniforms::default();
    spot.set_draw_env_constants(&draw_env, 0.0, 0.0, is_night, profile);
    let fwd = (target - eye).normalize_or(glam::Vec3::Z);
    spot.position = [eye.x, eye.y, eye.z, 1.0];
    spot.direction_inner = [fwd.x, fwd.y, fwd.z, 1.0];
    spot.color_outer = [1.05, 1.05, 1.05, std::f32::consts::FRAC_1_SQRT_2];
    spot.fill_and_range = [0.075, 6000.0, 1.0, 0.0];
    ctx.update_spotlight(&spot);

    let ps2_room_id = room_id_from_stage_code(room_code);
    let fog_eval = evaluate_stage_fog_for_scenario(
        room_code,
        &RoomFogContext {
            room_id: ps2_room_id,
            james_pos_y_mm: player_pos.y,
            camera_pos_y_mm: eye.y,
            flashlight_on: true,
            extended_observation_deck_range: enhanced,
            is_night_time_of_day: is_night,
        },
        ScenarioKind::LetterFromSilentHeaven,
        enhanced,
    );
    let fog_quality = if enhanced {
        FogQuality::ModernVolumetric
    } else {
        FogQuality::ClassicPs2
    };
    let mut fog_u = FogUniforms::from_room_evaluation(&fog_eval, fog_quality, enhanced);

    let mut gpu_particles = Vec::new();
    let resolver = AssetPathResolver::resolve();
    let mut active_alpha_u8 = fog_eval.particle_alpha_u8;
    let mut active_size_mm = fog_eval.particle_size_mm;
    let anchor = if ps2_room_id == ROOM_BLOW_PS189 {
        [100_000.0, 0.0, -100_000.0]
    } else {
        [player_pos.x, 0.0, player_pos.z]
    };

    if let Some(fcl_rel) =
        fcl_rel_path_for_stage_pos(room_code, [player_pos.x, player_pos.y, player_pos.z], None)
    {
        if let Ok(bytes) = std::fs::read(resolver.game_root.join(fcl_rel)) {
            if let Ok(fcl) = parse_fcl(&bytes) {
                if let Some((_, fcl_env)) = fcl.evaluate_area_env(player_pos.x, player_pos.z) {
                    active_alpha_u8 = fcl_env.alpha;
                    active_size_mm = f32::from(fcl_env.size.max(1));
                    let part_num = usize::try_from(fcl_env.part_num.max(0)).unwrap_or(0);
                    let area = f32::from(fcl_env.area.max(1));
                    let mut vol = FogParticleVolume::new(part_num, area, area);
                    vol.set_environment(
                        FogEnvParams {
                            part_num,
                            range_x_mm: area,
                            range_z_mm: area,
                            size_mm: active_size_mm,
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
                        },
                        false,
                    );
                    for _ in 0..30 {
                        vol.step_ps2(
                            1.0 / 60.0,
                            fog_eval.grid_repulsion_override,
                            anchor,
                            [player_pos.x, player_pos.y, player_pos.z],
                            fog_eval.james_fog_influence_mm,
                        );
                    }
                    let tint = fog_eval.particle_color_rgb;
                    gpu_particles.extend(vol.particles().iter().map(|p| {
                        let wy = anchor[1] + p.local_pos[1];
                        let alpha = evaluate_ps2_particle_raw_floor_alpha(
                            wy,
                            p.clamped_alpha_raw,
                            Some(f32::from(fcl_env.y_fix)),
                            active_size_mm,
                        );
                        GpuFogParticle {
                            world_pos_radius: [
                                anchor[0] + p.local_pos[0],
                                wy,
                                anchor[2] + p.local_pos[2],
                                p.radius_mm,
                            ],
                            color_alpha: [tint[0], tint[1], tint[2], alpha],
                        }
                    }));
                }
            }
        }
    }

    // Step `fog_blow` with synced `psGB.fcl` environment parameters (`SH2-389`).
    let mut blow = FogBlowSystem::new();
    blow.set_room(ps2_room_id);
    blow.set_environment_params(active_size_mm, f32::from(active_alpha_u8));
    for _ in 0..90 {
        blow.tick(1.0 / 60.0, 1, glam::Vec3::from_array(anchor));
    }
    blow.write_gpu_instances(fog_eval.particle_color_rgb, &mut gpu_particles);

    // Step 2D `fog_view_screen_fog` (`0x0016c1c0`) using `fogSetColor` `particle_color`.
    let mut screen_fog = ScreenFogState::default();
    let screen_eval = screen_fog.step_with_options(
        &ScreenFogStepInput {
            cam_delta: glam::Vec3::ZERO,
            area_size: PS2_FOG_DEFAULT_PROJECTION,
            wind_vec: glam::Vec3::new(0.4, 0.0, 0.0),
            dt_scale: 1.0,
            world_view_rot: glam::Mat3::from_mat4(view),
            fog_color_a: PS2_FOG_DEFAULT_COLOR_ALPHA_U8,
            fog_alpha_param: active_alpha_u8,
        },
        false,
    );
    fog_u.screen_fog_uv = screen_fog.to_gpu_vec4(&screen_eval);

    ctx.update_fog(&fog_u);
    ctx.update_fog_particles(&gpu_particles);

    ctx.render_scene(
        Some(&assets.gpu_map),
        Some(&assets.texture_bind_groups),
        &[],
    );
    let rgba = readback_ldr(ctx, out_png);
    save_preview_png_in_env_dir("SH2_PREVIEW_OUT", out_png, &rgba, 640, 360);
    rgba
}

#[test]
fn test_sh2_389_meat_locker_fog_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ps/ps189.map").exists()
        || !resolver.data_dir.join("bg/ps/ps193.map").exists()
    {
        eprintln!("[SH2-389] Skipping visual proof: retail ps189/ps193 maps not available");
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("[SH2-389] Skipping headless GPU test (no adapter)");
        return;
    };

    // Exact live retail / playtest coordinates for `ps189` (`note_20261218_162217`)
    let ps189_eye = glam::Vec3::new(99_280.375, -1_125.0, -99_652.875);
    let ps189_tgt = glam::Vec3::new(100_380.805, -300.0, -101_180.85);
    let ps189_plr = glam::Vec3::new(100_032.55, 0.0, -101_094.85);

    let ps189_van = render_meat_locker_proof(
        &ctx,
        "bg/ps/ps189.map",
        "ps189",
        189,
        ps189_eye,
        ps189_tgt,
        ps189_plr,
        false,
        "sh2_389_ps189_vanilla.png",
    );
    let ps189_enh = render_meat_locker_proof(
        &ctx,
        "bg/ps/ps189.map",
        "ps189",
        189,
        ps189_eye,
        ps189_tgt,
        ps189_plr,
        true,
        "sh2_389_ps189_enhanced.png",
    );

    // Exact live retail / playtest coordinates for `ps193` (`note_20261218_144626`),
    // angled down into the meat locker floor mist (`y = -400 mm`).
    let ps193_eye = glam::Vec3::new(140_490.42, -1_045.0, -102_946.85);
    let ps193_tgt = glam::Vec3::new(139_273.17, -400.0, -98_500.0);
    let ps193_plr = glam::Vec3::new(140_197.44, 0.0, -102_365.98);

    let ps193_van = render_meat_locker_proof(
        &ctx,
        "bg/ps/ps193.map",
        "ps193",
        193,
        ps193_eye,
        ps193_tgt,
        ps193_plr,
        false,
        "sh2_389_ps193_vanilla.png",
    );
    let ps193_enh = render_meat_locker_proof(
        &ctx,
        "bg/ps/ps193.map",
        "ps193",
        193,
        ps193_eye,
        ps193_tgt,
        ps193_plr,
        true,
        "sh2_389_ps193_enhanced.png",
    );

    // Verify visible greenish-white cold mist in both modes & both rooms.
    for (name, rgba) in [
        ("ps189_van", &ps189_van),
        ("ps189_enh", &ps189_enh),
        ("ps193_van", &ps193_van),
        ("ps193_enh", &ps193_enh),
    ] {
        let mean_g: f32 = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| f32::from(p[1]))
            .sum::<f32>()
            / (rgba.len() / 4) as f32;
        assert!(
            mean_g > 15.0,
            "{name}: expected visible cold-storage mist, got mean_g={mean_g:.2}"
        );
    }
    let _ = ROOM_BLOW_PS193;
}

#[test]
fn test_sh2_390_ps97_widescreen_framing_proof() {
    use crate::assets::{load_map_for_quality_from_roots, MapTierAssets};
    use sh2_core::camera::fixed_angle::{
        vc_make_fix_ang_watch_tgt_pos, vc_make_ideal_cam_pos_for_fix_ang_cam,
    };
    use sh2_core::types::camera::FixCamManager;
    use sh2_core::widescreen_rail::{AspectRailConfig, ASPECT_16X9, ASPECT_21X9_ULTRAWIDE};

    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ps/ps97.map").exists() {
        eprintln!("[SH2-390] Skipping visual proof: retail ps97.map not available");
        return;
    }

    let cam_asset = resolver
        .load_cam_for_room("ps97", false)
        .expect("load vanilla ps97.cam")
        .expect("ps97.cam present");
    let rec = &cam_asset.cam_file.records[0];

    let map =
        load_map_for_quality_from_roots("bg/ps/ps97.map", "ps97", WorldTextureQuality::OriginalPs2)
            .expect("load ps97.map");

    let (draw_env, is_night) = resolve_room_draw_env_and_night_mode(
        "PS",
        97,
        "ps97",
        false,
        ScenarioKind::LetterFromSilentHeaven,
        LightingProfile::Ps2Authentic,
    );
    let draw_env = draw_env.expect("PS DrawEnvData for ps97");
    let clear_rgba = draw_env.effective_clear_color_rgba(is_night, false, false);

    let player_pos = glam::Vec3::new(20_775.043, -5.0, 59_532.285);
    let player_yaw = 169.180_76_f32.to_radians();
    let fov_y = 2.0 * (224.0_f32 / rec.projection).atan();

    // Evaluate REAL `vc_make_ideal_cam_pos_for_fix_ang_cam` across 4:3, 16:9, and 21:9.
    let eval_cam = |cfg: &AspectRailConfig| -> (glam::Vec3, glam::Vec3) {
        let mut fix_mng = FixCamManager::default();
        let mut chara_top_y = player_pos.y - 1600.0;
        let mut eye = vc_make_ideal_cam_pos_for_fix_ang_cam(
            rec,
            player_pos,
            player_yaw,
            glam::Vec3::new(20_921.5, -1_584.0, 61_545.5),
            &mut chara_top_y,
            &mut fix_mng,
            true,
            false,
            cfg,
        );
        let (y0, y1) = rec.lim_rd.y_bounds();
        eye.y = eye.y.clamp(y0, y1);
        let tgt = vc_make_fix_ang_watch_tgt_pos(rec, eye, &fix_mng);
        (eye, tgt)
    };

    let (eye_4x3, tgt_4x3) = eval_cam(&AspectRailConfig::authentic_ps2_4x3());
    assert!(
        (eye_4x3.x - 20_921.5).abs() < 1e-2 && (eye_4x3.z - 61_545.5).abs() < 1e-2,
        "4:3 Vanilla PS2 must remain bit-identical at (20921.5, -1584.0, 61545.5), got {eye_4x3:?}"
    );
    let (eye_16x9, tgt_16x9) = eval_cam(&AspectRailConfig::dynamic_widescreen(ASPECT_16X9));
    let (eye_21x9, tgt_21x9) =
        eval_cam(&AspectRailConfig::dynamic_widescreen(ASPECT_21X9_ULTRAWIDE));
    assert!(
        eye_16x9.x < eye_4x3.x && eye_16x9.z < eye_4x3.z,
        "16:9 DynamicAspectScaled must step inward from ps97 corner: {eye_16x9:?}"
    );
    assert!(
        eye_21x9.x < eye_16x9.x && eye_21x9.z < eye_16x9.z,
        "21:9 DynamicAspectScaled must step further inward from ps97 corner: {eye_21x9:?}"
    );
    eprintln!("[SH2-390] ps97 eyes: 4:3={eye_4x3:?} | 16:9={eye_16x9:?} | 21:9={eye_21x9:?}");

    let cases: &[(&str, u32, u32, glam::Vec3, glam::Vec3)] = &[
        ("sh2_390_ps97_4x3_vanilla.png", 640, 480, eye_4x3, tgt_4x3),
        ("sh2_390_ps97_16x9_fixed.png", 640, 360, eye_16x9, tgt_16x9),
        ("sh2_390_ps97_21x9_fixed.png", 840, 360, eye_21x9, tgt_21x9),
    ];

    for &(out_png, w, h, eye, target) in cases {
        let Some(ctx) = RenderContext::new_headless(RendererConfig {
            width: w,
            height: h,
            enable_hdr: true,
            enable_fog: true,
            enable_post: true,
        }) else {
            return;
        };
        ctx.set_room_clear_color(is_night, Some(clear_rgba));
        let assets = MapTierAssets::from_map(&ctx, map.clone());
        let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
        let (proj, inv_proj) = ctx.perspective_projection(fov_y, 25.0, 25_000.0);
        ctx.update_camera(proj * view, inv_proj, eye);

        let dir = (target - eye).normalize();
        let mut spot = SpotlightUniforms::default();
        spot.set_draw_env_constants(&draw_env, 0.0, 0.0, is_night, LightingProfile::Ps2Authentic);
        spot.position = [eye.x, eye.y, eye.z, 1.0];
        spot.direction_inner = [dir.x, dir.y, dir.z, 1.0];
        spot.color_outer = [1.05, 1.05, 1.05, std::f32::consts::FRAC_1_SQRT_2];
        spot.fill_and_range = [0.075, 6000.0, 1.0, 0.0];
        ctx.update_spotlight(&spot);

        ctx.render_scene(
            Some(&assets.gpu_map),
            Some(&assets.texture_bind_groups),
            &[],
        );
        let rgba = readback_ldr(&ctx, out_png);
        save_preview_png_in_env_dir("SH2_PREVIEW_OUT", out_png, &rgba, w, h);
    }
}
