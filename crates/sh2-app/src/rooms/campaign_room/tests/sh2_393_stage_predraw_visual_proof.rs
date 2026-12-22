//! Layer 4 offscreen visual proof tests (`SH2-393`):
//! - Town West (`cc54.map`) real-time 300s sunset transition (`0x00594fa0` / `0x005952e0`):
//!   `t = 0s` neutral gray daytime fog (`0x46`) vs `t = 300s` warm amber sunset fog (`[89, 76, 64]`)
//!   and sunset directional light (`[0.80, 0.40, 0.35]`).
//! - Angela's burning staircase (`ru21.map`): dual Verlet flickering fire directional lights
//!   (`0x00575670`) + `demo_id = 0x53` `PostDraw` 2D glow filter (`0x005755c0`).
//! - Born From a Wish Baldwin Mansion (`ma29.map`): `ma*` BG spotlight + `0x00572cf0` dynamic light.

use sh2_assets::AssetPathResolver;
use sh2_core::config::{FogQuality, LightingProfile, WorldTextureQuality};
use sh2_core::fog::{
    evaluate_stage_fog_for_scenario, is_fog_room_stage_code, room_id_from_stage_code,
    RoomFogContext,
};
use sh2_core::lighting::resolve_room_draw_env_and_night_mode;
use sh2_core::lighting::stage_draw_hooks::{
    evaluate_stage_predraw_hooks, StageDrawHookState, StagePostDrawFilter, StagePreDrawInput,
    DEMO_ID_RU21_ANGELA_FIRE, MAP_ID_MA29, MAP_ID_RU21,
};
use sh2_core::scenario::ScenarioKind;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{ParallelLightParams, SpotlightUniforms};
use sh2_renderer::post::PostUniforms;
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::{readback_ldr, save_preview_png_in_env_dir};

#[allow(clippy::too_many_arguments)]
fn render_predraw_proof(
    ctx: &RenderContext,
    rel_map: &str,
    room_code: &str,
    stage_prefix: &str,
    room_no: u16,
    scenario: ScenarioKind,
    predraw_input: &StagePreDrawInput,
    hook_state: &mut StageDrawHookState,
    out_png: &str,
) -> Vec<u8> {
    use crate::assets::{load_map_for_quality_from_roots, MapTierAssets};

    let (draw_env, is_night) = resolve_room_draw_env_and_night_mode(
        stage_prefix,
        room_no,
        room_code,
        false,
        scenario,
        LightingProfile::Ps2Authentic,
    );
    let mut draw_env = draw_env.expect("retail DrawEnvData");
    let predraw = evaluate_stage_predraw_hooks(hook_state, predraw_input);
    predraw.apply_to_draw_env(&mut draw_env);

    let is_bfw = scenario == ScenarioKind::BornFromAWish;
    let is_fog_room = is_fog_room_stage_code(room_code);
    let mut clear_rgba = draw_env.effective_clear_color_rgba(is_night, is_bfw, is_fog_room);
    if let Some([r, g, b]) = predraw.clear_color_rgb_override {
        clear_rgba[0] = r;
        clear_rgba[1] = g;
        clear_rgba[2] = b;
    }
    ctx.set_room_clear_color(is_night, Some(clear_rgba));

    let map = load_map_for_quality_from_roots(rel_map, room_code, WorldTextureQuality::OriginalPs2)
        .expect("load map");
    let (mut bmin, mut bmax) = ([f32::MAX; 3], [f32::MIN; 3]);
    for b in &map.batches {
        for k in 0..3 {
            bmin[k] = bmin[k].min(b.bounds_min[k]);
            bmax[k] = bmax[k].max(b.bounds_max[k]);
        }
    }
    let center = if bmin[0] < bmax[0] {
        glam::Vec3::new(
            (bmin[0] + bmax[0]) * 0.5,
            (bmin[1] + bmax[1]) * 0.5,
            (bmin[2] + bmax[2]) * 0.5,
        )
    } else {
        glam::Vec3::ZERO
    };
    let eye = center + glam::Vec3::new(0.0, -1400.0, 2600.0);
    let target = center + glam::Vec3::new(0.0, -800.0, 0.0);
    let assets = MapTierAssets::from_map(ctx, map);

    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let far_clip = predraw
        .fog_override
        .and_then(|ov| ov.clip_far_mm)
        .unwrap_or_else(|| draw_env.effective_far_clip_mm(false))
        .max(15_000.0);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, far_clip);
    ctx.update_camera(proj * view, inv_proj, eye);

    let mut spot = SpotlightUniforms::default();
    let parallels: [ParallelLightParams; 3] = std::array::from_fn(|i| {
        let dl = draw_env.directional_lights[i];
        ParallelLightParams {
            direction: dl.direction,
            color: dl.color,
            enabled: dl.color[0] > 1e-4 || dl.color[1] > 1e-4 || dl.color[2] > 1e-4,
        }
    });
    spot.set_parallel_lights(&parallels);
    spot.set_draw_env_constants(&draw_env, 0.0, 0.0, is_night, LightingProfile::Ps2Authentic);
    if !is_night && parallels[0].enabled {
        let d = glam::Vec3::from_array(parallels[0].direction).normalize_or(glam::Vec3::Y);
        let far_pos = eye - d * 50_000.0;
        spot.position = [far_pos.x, far_pos.y, far_pos.z, 0.0];
        spot.direction_inner = [d.x, d.y, d.z, -1.0];
        spot.color_outer = [
            parallels[0].color[0],
            parallels[0].color[1],
            parallels[0].color[2],
            -1.0,
        ];
    }
    ctx.update_spotlight(&spot);

    let fog_eval = evaluate_stage_fog_for_scenario(
        room_code,
        &RoomFogContext {
            room_id: room_id_from_stage_code(room_code),
            james_pos_y_mm: target.y,
            camera_pos_y_mm: eye.y,
            flashlight_on: is_night,
            extended_observation_deck_range: false,
            is_night_time_of_day: is_night,
        },
        scenario,
        false,
    );
    let mut fog_u = FogUniforms::from_room_evaluation(&fog_eval, FogQuality::ClassicPs2, false);
    if let Some(ref ov) = predraw.fog_override {
        let near = ov.fog_near_mm.unwrap_or(fog_u.fog_near);
        let far = ov.fog_far_mm.unwrap_or(fog_u.fog_far);
        let fmin = ov.fog_min_gs.map_or(fog_eval.fog_min, |gs| {
            ((255.0 - gs) / 255.0).clamp(0.0, 1.0)
        });
        let fmax = ov.fog_max_gs.map_or(fog_eval.fog_max, |gs| {
            ((255.0 - gs) / 255.0).clamp(0.0, 1.0)
        });
        fog_u.set_depth_fog_bounds(near, far, fmin, fmax);
        if let Some([r, g, b]) = ov.fog_color_rgb {
            fog_u.fog_color[0] = f32::from(r) / 255.0;
            fog_u.fog_color[1] = f32::from(g) / 255.0;
            fog_u.fog_color[2] = f32::from(b) / 255.0;
        }
    }
    ctx.update_fog(&fog_u);

    let mut post = PostUniforms::default();
    if let StagePostDrawFilter::Ru21FireGlow { aref, blend_alpha } = predraw.post_filter {
        post.glow_threshold = f32::from(aref) / 255.0;
        post.glow_strength = f32::from(blend_alpha) / 128.0;
        post.glow_step_px = 1.0;
    }
    ctx.update_post(&post);

    ctx.update_fog_particles(&[]);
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
fn sh2_393_stage_predraw_sunset_ru21_and_ma29_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/cc/cc54.map").exists()
        || !resolver.data_dir.join("bg/ru/ru21.map").exists()
        || !resolver.data_dir.join("bg2/ma/ma29.map").exists()
    {
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    // 1. Town West `cc54` sunset at `t = 0s` vs `t = 300s` (`0x00594fa0`)
    let mut state = StageDrawHookState::default();
    let cc_t0 = render_predraw_proof(
        &ctx,
        "bg/cc/cc54.map",
        "cc54",
        "CC",
        54,
        ScenarioKind::LetterFromSilentHeaven,
        &StagePreDrawInput {
            packed_map_id: 0x0003_0036,
            flag_town_west_sunset_started: false,
            ..Default::default()
        },
        &mut state,
        "sh2_393_cc54_sunset_t0.png",
    );
    state.town_west_sunset_start_secs = 1.0;
    let cc_t300 = render_predraw_proof(
        &ctx,
        "bg/cc/cc54.map",
        "cc54",
        "CC",
        54,
        ScenarioKind::LetterFromSilentHeaven,
        &StagePreDrawInput {
            packed_map_id: 0x0003_0036,
            play_time_secs: 301.0,
            flag_town_west_sunset_started: true,
            flag_town_west_sunset_complete: true,
            ..Default::default()
        },
        &mut state,
        "sh2_393_cc54_sunset_t300.png",
    );
    let mean_r0: f32 = cc_t0
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| f32::from(p[0]))
        .sum::<f32>()
        / (640.0 * 360.0);
    let mean_b0: f32 = cc_t0
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| f32::from(p[2]))
        .sum::<f32>()
        / (640.0 * 360.0);
    let mean_r1: f32 = cc_t300
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| f32::from(p[0]))
        .sum::<f32>()
        / (640.0 * 360.0);
    let mean_b1: f32 = cc_t300
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| f32::from(p[2]))
        .sum::<f32>()
        / (640.0 * 360.0);
    assert!(
        (mean_r1 - mean_b1) > (mean_r0 - mean_b0) + 5.0,
        "Town West sunset t=300s must shift scene visibly warmer (R-B: {0:.2} -> {1:.2})",
        mean_r0 - mean_b0,
        mean_r1 - mean_b1
    );

    // 2. Angela's burning staircase `ru21` dual Verlet fire lights + `demo_id=0x53` 2D glow
    let ru21 = render_predraw_proof(
        &ctx,
        "bg/ru/ru21.map",
        "ru21",
        "RU",
        21,
        ScenarioKind::LetterFromSilentHeaven,
        &StagePreDrawInput {
            packed_map_id: MAP_ID_RU21,
            demo_id: DEMO_ID_RU21_ANGELA_FIRE,
            ticks_30hz: 10,
            ..Default::default()
        },
        &mut state,
        "sh2_393_ru21_fire_glow.png",
    );
    let ru21_non_black = ru21
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 4 || p[1] > 4 || p[2] > 4)
        .count();
    assert!(
        ru21_non_black > 1000,
        "ru21 must render visible fire-lit geometry"
    );

    // 3. Born From a Wish `ma29` dynamic light (`0x00572cf0`)
    let ma29 = render_predraw_proof(
        &ctx,
        "bg2/ma/ma29.map",
        "ma29",
        "MA",
        29,
        ScenarioKind::BornFromAWish,
        &StagePreDrawInput {
            packed_map_id: MAP_ID_MA29,
            scenario: ScenarioKind::BornFromAWish,
            player_pos_mm: [0.0, 0.0, 0.0],
            ..Default::default()
        },
        &mut state,
        "sh2_393_ma29_bfwa.png",
    );
    let ma29_non_black = ma29
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 4 || p[1] > 4 || p[2] > 4)
        .count();
    assert!(
        ma29_non_black > 1000,
        "ma29 must render visible BFWA mansion geometry"
    );
}
