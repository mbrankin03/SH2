//! Layer 4 headless GPU visual proof tests for `SH2-407`:
//! - `ru73` + `ru74` Final Boss Rooftop `c19..c22` `stage_end_recovery` `PreDraw` lighting
//!   (`sh2pc.exe` `0x00440660..0x00440905`), `FinalBossRoomFix` bottom-floor/far-clip void fix
//!   (`FinalBossRoomFix.cpp`), and `FUN_0050e530` / `FinalAreaBoss1ASM` stairwell black fog.
//! - `ap84` (`knife_agl`) `DrawEnvData +0x04` (`para_num = 1`) directional light suppression
//!   and active-cutscene `stage_name` fog resolution vs `ap92`.

use sh2_assets::AssetPathResolver;
use sh2_core::config::{FogQuality, LightingProfile, WorldTextureQuality};
use sh2_core::events::stageparts::{stageparts_tick, StagePartsContext, StagePartsState};
use sh2_core::events::EventFlags;
use sh2_core::fog::{
    evaluate_ru73_black_pit_quad_y_mm, evaluate_stage_fog_with_fixes,
    resolve_final_boss_clear_color_rgba, room_id_from_stage_code, RoomFogContext,
};
use sh2_core::lighting::stage_draw_hooks::{
    evaluate_stage_predraw_hooks, StageDrawHookState, StagePreDrawInput, MAP_ID_RU73,
};
use sh2_core::lighting::{lookup_draw_env, resolve_room_draw_env_and_night_mode};
use sh2_core::scenario::ScenarioKind;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{
    build_cutscene_light_uniforms_with_profile, CharacterLightPool, CutsceneLightInput,
    ParallelLightParams, SpotlightUniforms,
};
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig};

use super::harness::{readback_ldr, save_preview_png_in_env_dir};
use crate::assets::{
    load_indoor_companion_maps_for_quality_with_fixes, load_map_for_quality_from_roots_with_fixes,
    MapTierAssets,
};

fn mean_luma(rgba: &[u8]) -> f32 {
    let mut sum = 0.0f64;
    let pixels = rgba.len() / 4;
    for px in rgba.as_chunks::<4>().0 {
        sum += 0.299 * f64::from(px[0]) + 0.587 * f64::from(px[1]) + 0.114 * f64::from(px[2]);
    }
    (sum / pixels.max(1) as f64) as f32
}

#[allow(clippy::too_many_arguments)]
fn render_ru73_view(
    ctx: &mut RenderContext,
    ru73: &MapTierAssets,
    companions: &[MapTierAssets],
    eye: glam::Vec3,
    target: glam::Vec3,
    player_y_mm: f32,
    enable_sh2ee_fixes: bool,
    apply_predraw: bool,
    out_png: &str,
) -> Vec<u8> {
    let flags = EventFlags::default();
    let mut sp_state = StagePartsState::default();
    let sp_out = stageparts_tick(
        &mut sp_state,
        &StagePartsContext {
            stage_id: 48,
            room_id: 0x49,
            player_y_mm,
            player_pos_xz: [eye.x, eye.z],
            cutscene_id: 0,
            cutscene_frame: 0.0,
            dt_secs: 1.0 / 60.0,
            flags: &flags,
            has_blue_gem: false,
            enable_sh2ee_fixes,
        },
    );
    ctx.set_map_visibility_filter(Some(sp_out.visibility));

    let mut env = *lookup_draw_env("RU", 73).expect("RU_DrawEnvData[15]");
    if apply_predraw {
        let mut hook_state = StageDrawHookState::default();
        let predraw = evaluate_stage_predraw_hooks(
            &mut hook_state,
            &StagePreDrawInput {
                packed_map_id: MAP_ID_RU73,
                cam_pos_mm: eye.to_array(),
                player_pos_mm: [eye.x, player_y_mm, eye.z],
                ..Default::default()
            },
        );
        predraw.apply_to_draw_env(&mut env);
    }

    let base_clear = Some(env.effective_clear_color_rgba(false, false, true));
    let clear = resolve_final_boss_clear_color_rgba(
        base_clear,
        Some(MAP_ID_RU73),
        eye.y,
        enable_sh2ee_fixes,
    );
    ctx.set_room_clear_color(false, clear);

    let far_clip = env.effective_far_clip_mm(enable_sh2ee_fixes);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(55.0_f32.to_radians(), 25.0, far_clip);
    ctx.update_camera(proj * view, inv_proj, eye);

    let profile = if enable_sh2ee_fixes {
        LightingProfile::NativeEnhanced
    } else {
        LightingProfile::Ps2Authentic
    };
    let mut spot = SpotlightUniforms::default();
    let d0 =
        glam::Vec3::from_array(env.directional_lights[0].direction).normalize_or(glam::Vec3::Y);
    spot.position = [
        eye.x - d0.x * 50_000.0,
        eye.y - d0.y * 50_000.0,
        eye.z - d0.z * 50_000.0,
        0.0,
    ];
    spot.direction_inner = [d0.x, d0.y, d0.z, -1.0];
    let c0 = env.effective_directional_light_color(0);
    spot.color_outer = [c0[0], c0[1], c0[2], -1.0];
    let aux = [
        ParallelLightParams::default(),
        ParallelLightParams {
            direction: env.directional_lights[1].direction,
            color: env.effective_directional_light_color(1),
            enabled: true,
        },
        ParallelLightParams {
            direction: env.directional_lights[2].direction,
            color: env.effective_directional_light_color(2),
            enabled: true,
        },
    ];
    spot.set_parallel_lights(&aux);
    spot.set_draw_env_constants(&env, 0.0, 0.0, false, profile);
    ctx.update_spotlight(&spot);

    let fog_eval = evaluate_stage_fog_with_fixes(
        "ru73",
        &RoomFogContext {
            room_id: room_id_from_stage_code("ru73"),
            james_pos_y_mm: player_y_mm,
            camera_pos_y_mm: eye.y,
            ..Default::default()
        },
        enable_sh2ee_fixes,
    );
    let fog_q = if enable_sh2ee_fixes {
        FogQuality::ModernVolumetric
    } else {
        FogQuality::ClassicPs2
    };
    let mut fog_u = FogUniforms::from_room_evaluation(&fog_eval, fog_q, enable_sh2ee_fixes);
    fog_u.time = 0.0;
    ctx.update_fog(&fog_u);

    let pit_quad = evaluate_ru73_black_pit_quad_y_mm(
        room_id_from_stage_code("ru73"),
        player_y_mm,
        eye.y,
        false,
        enable_sh2ee_fixes,
    )
    .map(|y| [sh2_renderer::effects::GpuFxQuad::ru73_black_pit_cover(y)]);
    if let Some(ref q) = pit_quad {
        ctx.update_billboard_fx_batches_with_unfogged(
            &[],
            &[],
            &[(sh2_renderer::effects::FxTextureSlot::SolidWhite, q)],
        );
    } else {
        ctx.update_billboard_fx_batches(&[], &[]);
    }

    let mut draws = Vec::with_capacity(1 + companions.len());
    draws.push(MapDrawItem {
        gpu_map: &ru73.gpu_map,
        texture_bind_groups: Some(&ru73.texture_bind_groups),
    });
    for comp in companions {
        draws.push(MapDrawItem {
            gpu_map: &comp.gpu_map,
            texture_bind_groups: Some(&comp.texture_bind_groups),
        });
    }
    ctx.render_scene_multi_map(&draws, &[]);
    let rgba = readback_ldr(ctx, out_png);
    save_preview_png_in_env_dir("SH2_PREVIEW_OUT", out_png, &rgba, 640, 360);
    rgba
}

#[test]
fn test_sh2_407_ru73_and_ap84_lighting_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ru/ru73.map").exists()
        || !resolver.data_dir.join("bg/ap/ap84.map").exists()
    {
        eprintln!("[SH2-407] Skipping visual proof: retail maps not available");
        return;
    }

    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("[SH2-407] Skipping headless GPU test (no adapter)");
        return;
    };

    // 1. Load `ru73.map` + companion `ru74.map` (`FinalBossRoomFix` + `c19..c22`).
    let ru73_map = load_map_for_quality_from_roots_with_fixes(
        "bg/ru/ru73.map",
        "ru73",
        WorldTextureQuality::OriginalPs2,
        true,
    )
    .expect("load ru73.map");
    let ru_companions: Vec<MapTierAssets> = load_indoor_companion_maps_for_quality_with_fixes(
        &ru73_map,
        "ru73",
        "bg/ru/ru73.map",
        WorldTextureQuality::OriginalPs2,
        true,
    )
    .into_iter()
    .map(|m| MapTierAssets::from_map(&ctx, m))
    .collect();
    let ru73_assets = MapTierAssets::from_map(&ctx, ru73_map);

    // Exact `note_20261226_143504` grating downward view (`pos=(61318,-16005,56255)`):
    let grate_eye = glam::Vec3::new(61_274.96, -16_813.21, 56_321.73);
    let grate_tgt = glam::Vec3::new(60_500.0, -4_000.0, 58_500.0);
    let grate_enh = render_ru73_view(
        &mut ctx,
        &ru73_assets,
        &ru_companions,
        grate_eye,
        grate_tgt,
        -16_005.0,
        true,
        true,
        "sh2_407_ru73_grating_enhanced.png",
    );
    let grate_van = render_ru73_view(
        &mut ctx,
        &ru73_assets,
        &ru_companions,
        grate_eye,
        grate_tgt,
        -16_005.0,
        false,
        true,
        "sh2_407_ru73_grating_vanilla.png",
    );
    assert!(mean_luma(&grate_enh) > 1.0 && mean_luma(&grate_van) > 1.0);

    // Exact `note_20261226_143346` rooftop window & sky view (comparing with vs without `c19..c22`):
    let win_eye = glam::Vec3::new(58_039.0, -16_502.9, 57_025.5);
    let win_tgt = glam::Vec3::new(56_400.0, -16_500.0, 56_000.0);
    let roof_before = render_ru73_view(
        &mut ctx,
        &ru73_assets,
        &ru_companions,
        win_eye,
        win_tgt,
        -16_005.0,
        true,
        false,
        "sh2_407_ru73_rooftop_before_c20_c22.png",
    );
    let roof_after = render_ru73_view(
        &mut ctx,
        &ru73_assets,
        &ru_companions,
        win_eye,
        win_tgt,
        -16_005.0,
        true,
        true,
        "sh2_407_ru73_rooftop_after_c20_c22.png",
    );
    assert!(
        (mean_luma(&roof_before) - mean_luma(&roof_after)).abs() > 0.5,
        "ru73 PreDraw c19..c22 overrides must measurably change rooftop shading"
    );

    // Lower stairwell (`cam_y = -2515.6 > -16000`): stairwell `c19..c22` + black stairwell fog.
    let stair_rgba = render_ru73_view(
        &mut ctx,
        &ru73_assets,
        &ru_companions,
        glam::Vec3::new(62_267.0, -2_515.6, 59_731.0),
        glam::Vec3::new(60_500.0, -2_200.0, 59_200.0),
        -1_677.0,
        true,
        true,
        "sh2_407_ru73_stairwell_after.png",
    );
    assert!(mean_luma(&stair_rgba) > 1.0);
    ctx.set_map_visibility_filter(None);
    ctx.update_billboard_fx_batches(&[], &[]);

    // 2. `ap84` (`knife_agl` mirror room): `+0x04` `para_num = 1` + `AP[10]` `8000..12000` fog.
    let ap84_map = load_map_for_quality_from_roots_with_fixes(
        "bg/ap/ap84.map",
        "ap84",
        WorldTextureQuality::OriginalPs2,
        true,
    )
    .expect("load ap84.map");
    let ap84_assets = MapTierAssets::from_map(&ctx, ap84_map);
    let (ap84_env, is_dark) = resolve_room_draw_env_and_night_mode(
        "AP",
        84,
        "ap84",
        false,
        ScenarioKind::LetterFromSilentHeaven,
        LightingProfile::NativeEnhanced,
    );
    let ap84_env = ap84_env.expect("AP[10] ap84");
    ctx.set_room_clear_color(
        is_dark,
        Some(ap84_env.effective_clear_color_rgba(is_dark, false, false)),
    );
    let ap84_eye = glam::Vec3::new(60_750.6, -557.2, -98_771.3);
    let ap84_tgt = glam::Vec3::new(59_800.0, -450.0, -99_800.0);
    let view = glam::Mat4::look_at_rh(ap84_eye, ap84_tgt, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 25.0, 11_000.0);
    ctx.update_camera(proj * view, inv_proj, ap84_eye);
    let mut pool = CharacterLightPool::new();
    let ap84_spot = build_cutscene_light_uniforms_with_profile(
        &mut pool,
        &CutsceneLightInput {
            draw_env: Some(&ap84_env),
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 1.0,
            is_dark_room: is_dark,
            cam_eye: ap84_eye,
            actor_pos: glam::Vec3::new(60_448.7, -31.0, -99_636.0),
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
        None,
        0.0,
        LightingProfile::NativeEnhanced,
    );
    ctx.update_spotlight(&ap84_spot);
    let ap84_fog_eval = evaluate_stage_fog_with_fixes(
        "ap84",
        &RoomFogContext {
            room_id: room_id_from_stage_code("ap84"),
            camera_pos_y_mm: ap84_eye.y,
            ..Default::default()
        },
        true,
    );
    let mut ap84_fog =
        FogUniforms::from_room_evaluation(&ap84_fog_eval, FogQuality::ModernVolumetric, true);
    ap84_fog.time = 0.0;
    ctx.update_fog(&ap84_fog);
    ctx.render_scene_multi_map(
        &[MapDrawItem {
            gpu_map: &ap84_assets.gpu_map,
            texture_bind_groups: Some(&ap84_assets.texture_bind_groups),
        }],
        &[],
    );
    let ap84_rgba = readback_ldr(&ctx, "sh2_407_ap84_knife_agl_after.png");
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_407_ap84_knife_agl_after.png",
        &ap84_rgba,
        640,
        360,
    );
    assert!(mean_luma(&ap84_rgba) > 1.0);
}
