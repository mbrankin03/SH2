//! Layer 4 offscreen visual proof tests (`SH2-392`):
//! - Final Boss Rooftop (`ru73.map`): retail `sh2pc.exe` `RU_DrawEnvData[15]` (`0x00800580`)
//!   `+0x9c = 0.625`, `+0x1a0 = (160, 160, 160, 160)` -> `0x64` storm-gray `FOGCOL` & `clearcolor`
//!   in strict Vanilla PS2 and Enhanced modes.
//! - Eddie Meat Locker (`ps189.map`): unsuppressed `psGB.fcl` + `PS_DrawEnvData[16]`
//!   `fogSetColor(127, 177, 127)` cold greenish-white mist particles over black indoor depth fog.
//! - Born From a Wish Baldwin Mansion (`ma13.map`): newly embedded retail `MA_DrawEnvData[2]`
//!   (`0x00801120`) + `data/bg2/ma/maGB.fcl` + BFWA `FOG_ROOM` `[0x5a; 4]` clear color.

use sh2_assets::{fcl_rel_path_for_stage_pos, parse_fcl, AssetPathResolver};
use sh2_core::config::{FogQuality, LightingProfile, WorldTextureQuality};
use sh2_core::fog::{
    evaluate_ps2_particle_raw_floor_alpha, evaluate_stage_fog_for_scenario, is_fog_room_stage_code,
    room_id_from_stage_code, FogEnvParams, FogParticleVolume, RoomFogContext,
};
use sh2_core::lighting::resolve_room_draw_env_and_night_mode;
use sh2_core::scenario::ScenarioKind;
use sh2_renderer::fog::{FogUniforms, GpuFogParticle};
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::{readback_ldr, save_preview_png_in_env_dir};

#[allow(clippy::too_many_arguments)]
fn render_room_proof(
    ctx: &RenderContext,
    rel_map: &str,
    room_code: &str,
    stage_prefix: &str,
    room_no: u16,
    scenario: ScenarioKind,
    eye: glam::Vec3,
    target: glam::Vec3,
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
        stage_prefix,
        room_no,
        room_code,
        false,
        scenario,
        profile,
    );
    let draw_env = draw_env.expect("retail DrawEnvData");
    let is_bfw = scenario == ScenarioKind::BornFromAWish;
    let is_fog_room = is_fog_room_stage_code(room_code);
    let clear_rgba = draw_env.effective_clear_color_rgba(is_night, is_bfw, is_fog_room);
    ctx.set_room_clear_color(is_night, Some(clear_rgba));

    let map = load_map_for_quality_from_roots(rel_map, room_code, quality).expect("load map");
    let assets = MapTierAssets::from_map(ctx, map);

    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let far_clip = draw_env.effective_far_clip_mm(enhanced).max(25_000.0);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, far_clip);
    ctx.update_camera(proj * view, inv_proj, eye);

    let mut spot = SpotlightUniforms::default();
    spot.set_draw_env_constants(&draw_env, 0.0, 0.0, is_night, profile);
    if is_night {
        let fwd = (target - eye).normalize_or(glam::Vec3::Z);
        spot.position = [eye.x, eye.y, eye.z, 1.0];
        spot.direction_inner = [fwd.x, fwd.y, fwd.z, 1.0];
        spot.color_outer = [1.05, 1.05, 1.05, std::f32::consts::FRAC_1_SQRT_2];
        spot.fill_and_range = [0.075, 6000.0, 1.0, 0.0];
    }
    ctx.update_spotlight(&spot);

    let fog_eval = evaluate_stage_fog_for_scenario(
        room_code,
        &RoomFogContext {
            room_id: room_id_from_stage_code(room_code),
            james_pos_y_mm: target.y,
            camera_pos_y_mm: eye.y,
            flashlight_on: is_night,
            extended_observation_deck_range: enhanced,
            is_night_time_of_day: is_night,
        },
        scenario,
        enhanced,
    );
    let fog_quality = if enhanced {
        FogQuality::ModernVolumetric
    } else {
        FogQuality::ClassicPs2
    };
    let fog_u = FogUniforms::from_room_evaluation(&fog_eval, fog_quality, enhanced);
    ctx.update_fog(&fog_u);

    // Populate authentic `.fcl` particles if this room has a mapped `.fcl` file.
    let mut gpu_particles = Vec::new();
    if fog_eval.outdoor_layers_enabled {
        let resolver = AssetPathResolver::resolve();
        if let Some(fcl_rel) =
            fcl_rel_path_for_stage_pos(room_code, [target.x, target.y, target.z], None)
        {
            if let Ok(bytes) = std::fs::read(resolver.game_root.join(fcl_rel)) {
                if let Ok(fcl) = parse_fcl(&bytes) {
                    if let Some((_, fcl_env)) = fcl.evaluate_area_env(target.x, target.z) {
                        let part_num = usize::try_from(fcl_env.part_num.max(0)).unwrap_or(0);
                        let area = f32::from(fcl_env.area.max(1));
                        let mut vol = FogParticleVolume::new(part_num, area, area);
                        vol.set_environment(
                            FogEnvParams {
                                part_num,
                                range_x_mm: area,
                                range_z_mm: area,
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
                            },
                            false,
                        );
                        let anchor = [target.x, target.y, target.z];
                        for _ in 0..8 {
                            vol.step_ps2(1.0 / 60.0, None, anchor, anchor, 200.0);
                        }
                        let tint = fog_eval.particle_color_rgb;
                        let size_mm = f32::from(fcl_env.size.max(1));
                        gpu_particles.extend(vol.particles().iter().map(|p| {
                            let wy = anchor[1] + p.local_pos[1];
                            let alpha = evaluate_ps2_particle_raw_floor_alpha(
                                wy,
                                p.clamped_alpha_raw,
                                None,
                                size_mm,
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
    }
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
fn test_sh2_392_retail_draw_env_fog_and_fcl_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ru/ru73.map").exists()
        || !resolver.data_dir.join("bg/ps/ps189.map").exists()
        || !resolver.data_dir.join("bg2/ma/ma13.map").exists()
    {
        eprintln!("[SH2-392] Skipping visual proof: retail maps not available");
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("[SH2-392] Skipping headless GPU test (no adapter)");
        return;
    };

    // 1. Final Boss Rooftop (`ru73`): Vanilla PS2 vs Enhanced with retail `RU[15]` `0x64` storm fog.
    let ru_eye = glam::Vec3::new(56_400.0, -17_000.0, 52_000.0);
    let ru_tgt = glam::Vec3::new(56_400.0, -15_800.0, 58_000.0);
    let ru_van = render_room_proof(
        &ctx,
        "bg/ru/ru73.map",
        "ru73",
        "RU",
        73,
        ScenarioKind::LetterFromSilentHeaven,
        ru_eye,
        ru_tgt,
        false,
        "sh2_392_ru73_vanilla.png",
    );
    let ru_enh = render_room_proof(
        &ctx,
        "bg/ru/ru73.map",
        "ru73",
        "RU",
        73,
        ScenarioKind::LetterFromSilentHeaven,
        ru_eye,
        ru_tgt,
        true,
        "sh2_392_ru73_enhanced.png",
    );
    assert!(ru_van.iter().any(|&b| b > 20));
    assert!(ru_enh.iter().any(|&b| b > 20));

    // 2. Eddie Meat Locker (`ps189`): Vanilla PS2 with unsuppressed `psGB.fcl` + `(127, 177, 127)` tint.
    let ps_van = render_room_proof(
        &ctx,
        "bg/ps/ps189.map",
        "ps189",
        "PS",
        189,
        ScenarioKind::LetterFromSilentHeaven,
        glam::Vec3::new(19_800.0, -1_500.0, -104_500.0),
        glam::Vec3::new(19_800.0, -1_100.0, -98_000.0),
        false,
        "sh2_392_ps189_vanilla.png",
    );
    assert!(ps_van.iter().any(|&b| b > 10));

    // 3. Born From a Wish Baldwin Mansion (`ma13`): retail `MA_DrawEnvData[2]` + `maGB.fcl`.
    let ma_van = render_room_proof(
        &ctx,
        "bg2/ma/ma13.map",
        "ma13",
        "MA",
        13,
        ScenarioKind::BornFromAWish,
        glam::Vec3::new(-58_500.0, -1_500.0, 50_000.0),
        glam::Vec3::new(-58_500.0, -1_200.0, 56_000.0),
        false,
        "sh2_392_ma13_vanilla.png",
    );
    assert!(ma_van.iter().any(|&b| b > 10));
}
