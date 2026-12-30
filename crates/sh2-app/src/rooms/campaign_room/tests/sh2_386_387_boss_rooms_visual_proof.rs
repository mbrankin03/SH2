//! Layer 4 headless GPU visual proof tests for `SH2-386` (`ap88` Pyramid Head Stairwell
//! flooded water plane + drain animation) and `SH2-387` (`ru73` Final Boss Rooftop storm
//! lighting, `ru74` bed hide at `-16005` mm, `lsi.mdl` stairwell, and moth swarm billboards).

use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::ai::creatures::insects::RoomInsectController;
use sh2_core::config::{WaterQualityMode, WorldTextureQuality};
use sh2_core::effects::{
    indoor_water_spec_for_room, StairwellWaterDrainState, FOREST_WATER_DEFAULT_SPOTLIGHT_RGB,
    ROOM_APT_W_STAIRCASE_N,
};
use sh2_core::events::stagemdl::{
    StageModelManager, StageModelTickInput, ROOFTOP_BED_FRAME_POS_MM,
};
use sh2_core::events::stageparts::{stageparts_tick, StagePartsContext, StagePartsState};
use sh2_core::events::EventFlags;
use sh2_core::lighting::lookup_draw_env;
use sh2_core::lighting::stage_draw_hooks::{
    evaluate_stage_predraw_hooks, StageDrawHookState, StagePreDrawInput, MAP_ID_RU73,
};
use sh2_renderer::effects::{FxTextureSlot, GpuFxQuad};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::water::IndoorWaterUniforms;
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig};

use super::super::stage_models::CampaignStageModelCache;
use super::harness::{readback_ldr, save_preview_png_in_env_dir};
use crate::assets::{load_map_for_quality_from_roots, MapTierAssets};

fn pixel_diff_count(a: &[u8], b: &[u8]) -> usize {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0.iter())
        .filter(|(p, q)| {
            p[0].abs_diff(q[0]) > 2 || p[1].abs_diff(q[1]) > 2 || p[2].abs_diff(q[2]) > 2
        })
        .count()
}

#[allow(clippy::too_many_arguments)]
fn render_ap88_water_state(
    ctx: &mut RenderContext,
    tex_loader: &TextureLoader,
    assets: &MapTierAssets,
    eye: glam::Vec3,
    target: glam::Vec3,
    y_offset_mm: Option<f32>,
    out_png: &str,
) -> Vec<u8> {
    ctx.set_room_clear_color(true, Some([5, 5, 8, 255]));
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, 20_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);

    let fwd = (target - eye).normalize_or(glam::Vec3::Z);
    let spot = SpotlightUniforms {
        position: [eye.x, eye.y, eye.z, 1.0],
        direction_inner: [fwd.x, fwd.y, fwd.z, 0.90],
        color_outer: [1.05, 1.05, 1.05, 0.707],
        fill_and_range: [0.08, 8_000.0, 1.0, 0.0],
        ..Default::default()
    };
    ctx.update_spotlight(&spot);
    ctx.update_fog(&FogUniforms::default());

    if let Some(y_off) = y_offset_mm {
        let spec = indoor_water_spec_for_room(ROOM_APT_W_STAIRCASE_N)
            .expect("WATER_30_APART_STAIRWELL spec");
        ctx.set_indoor_water_room_mesh(spec, 1.0);
        let decoded = tex_loader
            .load_texture_for_quality(spec.texture_rel_path, false, false)
            .expect("decode pic/effect/apstair00.tbn2");
        ctx.upload_indoor_water_base_texture(
            decoded.width as u32,
            decoded.height as u32,
            &decoded.rgba,
        );
        let mut uniforms = IndoorWaterUniforms::for_room(
            spec,
            WaterQualityMode::ClassicPs2,
            1_500,
            true,
            FOREST_WATER_DEFAULT_SPOTLIGHT_RGB,
            [0.35, 0.35, 0.35],
        );
        uniforms.spot_pos_and_cos = [eye.x, eye.y, eye.z, 0.707];
        uniforms.spot_dir_and_range = [fwd.x, fwd.y, fwd.z, 8_000.0];
        uniforms.surface_offset_mm[1] = y_off;
        ctx.update_indoor_water(uniforms);
    } else {
        ctx.disable_indoor_water();
    }

    let draw_item = MapDrawItem {
        gpu_map: &assets.gpu_map,
        texture_bind_groups: Some(&assets.texture_bind_groups),
    };
    ctx.render_scene_multi_map(&[draw_item], &[]);
    let rgba = readback_ldr(ctx, out_png);
    save_preview_png_in_env_dir("SH2_PREVIEW_OUT", out_png, &rgba, 640, 360);
    rgba
}

#[test]
fn test_sh2_386_and_sh2_387_boss_rooms_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ap/ap88.map").exists()
        || !resolver.data_dir.join("bg/ru/ru73.map").exists()
    {
        eprintln!("[SH2-386/387] Skipping visual proof: retail maps not available");
        return;
    }

    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("[SH2-386/387] Skipping headless GPU test (no adapter)");
        return;
    };
    let tex_loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());

    // 1. SH2-386: `ap88` Pyramid Head Stairwell — flooded (`0 mm`), mid-drain (`850 mm`), drained.
    let ap88_map =
        load_map_for_quality_from_roots("bg/ap/ap88.map", "ap88", WorldTextureQuality::OriginalPs2)
            .expect("load ap88.map");
    let ap88_assets = MapTierAssets::from_map(&ctx, ap88_map);
    let ap_eye = glam::Vec3::new(99_300.0, -2_300.0, -101_400.0);
    let ap_tgt = glam::Vec3::new(100_250.0, -1_200.0, -99_650.0);

    let mut drain = StairwellWaterDrainState::default();
    let (y_mid, done_mid) = drain.step(850.0 / 150.0, true, false);
    assert!(!done_mid && (y_mid - 850.0).abs() < 1e-2);

    let ap_flooded = render_ap88_water_state(
        &mut ctx,
        &tex_loader,
        &ap88_assets,
        ap_eye,
        ap_tgt,
        Some(0.0),
        "sh2_386_ap88_flooded_vanilla.png",
    );
    let ap_mid = render_ap88_water_state(
        &mut ctx,
        &tex_loader,
        &ap88_assets,
        ap_eye,
        ap_tgt,
        Some(y_mid),
        "sh2_386_ap88_draining_mid.png",
    );
    let ap_drained = render_ap88_water_state(
        &mut ctx,
        &tex_loader,
        &ap88_assets,
        ap_eye,
        ap_tgt,
        None,
        "sh2_386_ap88_drained.png",
    );
    assert!(
        pixel_diff_count(&ap_flooded, &ap_drained) > 500,
        "SH2-386: flooded ap88 water plane must visibly contribute over drained stairwell"
    );
    assert!(
        pixel_diff_count(&ap_flooded, &ap_mid) > 200,
        "SH2-386: mid-drain ap88 water plane must visibly descend"
    );
    ctx.disable_indoor_water();

    // 2. SH2-387: `ru73` Rooftop storm lighting + `ru74` bed hidden at `y = -16005` + moths.
    let ru73_map =
        load_map_for_quality_from_roots("bg/ru/ru73.map", "ru73", WorldTextureQuality::OriginalPs2)
            .expect("load ru73.map");
    let ru73_assets = MapTierAssets::from_map(&ctx, ru73_map);

    let mut flags = EventFlags::default();
    let mut sp_state = StagePartsState::default();
    let sp_ctx = StagePartsContext {
        stage_id: 48,
        room_id: 0x49,
        player_y_mm: -16_005.0,
        player_pos_xz: [56_400.0, 56_000.0],
        cutscene_id: 0,
        cutscene_frame: 0.0,
        dt_secs: 1.0 / 60.0,
        flags: &flags,
        has_blue_gem: false,
        enable_sh2ee_fixes: false,
    };
    let sp_out = stageparts_tick(&mut sp_state, &sp_ctx);
    assert!(
        !sp_out.visibility.is_batch_visible(0x4c, 0, 1),
        "SH2-387: ru74 pre-fight bed overlay must be hidden at retail rooftop floor y=-16005"
    );

    let mut env = *lookup_draw_env("RU", 73).expect("RU_DrawEnvData[15]");
    let mut hook_state = StageDrawHookState::default();
    let hook_in = StagePreDrawInput {
        packed_map_id: MAP_ID_RU73,
        cam_pos_mm: [58_173.0, -16_737.5, 56_254.0],
        ..Default::default()
    };
    let hook_out = evaluate_stage_predraw_hooks(&mut hook_state, &hook_in);
    hook_out.apply_to_draw_env(&mut env);
    assert_eq!(env.ambient, [0.55, 0.55, 0.55]);

    let roof_eye = glam::Vec3::new(58_173.0, -16_737.5, 56_254.0);
    let roof_tgt = glam::Vec3::new(57_098.6, -16_300.0, 57_825.5);
    ctx.set_room_clear_color(
        false,
        Some(env.effective_clear_color_rgba(false, false, true)),
    );
    let view = glam::Mat4::look_at_rh(roof_eye, roof_tgt, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, 35_000.0);
    ctx.update_camera(proj * view, inv_proj, roof_eye);
    ctx.update_spotlight(&SpotlightUniforms {
        fill_and_range: [env.ambient[0], 8_000.0, 1.0, 0.0],
        ..Default::default()
    });
    let fog_rgb = env.effective_fog_color_rgb(false);
    let fog = FogUniforms {
        fog_color: [
            f32::from(fog_rgb[0]) / 255.0,
            f32::from(fog_rgb[1]) / 255.0,
            f32::from(fog_rgb[2]) / 255.0,
            1.0,
        ],
        fog_near: 13_000.0,
        fog_far: 18_000.0,
        ..Default::default()
    };
    ctx.update_fog(&fog);

    // Upload `fly1.tbn2` and render Mary's moth swarm dual billboards (`enEfctDrawInsect`).
    if let Ok(fly_tex) = tex_loader.load_texture_for_quality("pic/effect/fly1.tbn2", false, false) {
        ctx.upload_billboard_fx_texture(
            FxTextureSlot::Insect,
            &fly_tex.rgba,
            fly_tex.width as u32,
            fly_tex.height as u32,
        );
    }
    let moths = RoomInsectController::spawn_en_set_insect_swarm(
        200,
        glam::Vec3::new(57_400.0, -16_450.0, 57_400.0),
        10,
    );
    let mut moth_quads = Vec::with_capacity(moths.len() * 2);
    for m in &moths {
        moth_quads.extend_from_slice(&GpuFxQuad::from_room_insect_pair_interpolated(m, 1.0));
    }
    ctx.update_billboard_fx_batches(&[], &[(FxTextureSlot::Insect, &moth_quads)]);

    let ru73_draw = MapDrawItem {
        gpu_map: &ru73_assets.gpu_map,
        texture_bind_groups: Some(&ru73_assets.texture_bind_groups),
    };
    ctx.render_scene_multi_map(&[ru73_draw], &[]);
    let ru_roof_rgba = readback_ldr(&ctx, "sh2_387_ru73_rooftop_storm.png");
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_387_ru73_rooftop_storm.png",
        &ru_roof_rgba,
        640,
        360,
    );
    assert!(ru_roof_rgba.iter().any(|&b| b > 20));
    ctx.update_billboard_fx_batches(&[], &[]);

    // 3. SH2-387: `ru73` lower stairwell (`y = -1677`) with `0x0517` `lsi.mdl` staircase rendered.
    let mut mdl_mgr = StageModelManager::new();
    flags.set(503, false);
    let mdl_out = mdl_mgr.tick(&StageModelTickInput {
        stage_id: 48,
        flags: &flags,
        dt_secs: 1.0 / 60.0,
        enable_sh2ee_fixes: false,
        sixty_fps_mode: true,
        room_id: None,
        camera_pos_mm: None,
        player_pos_mm: None,
        retract_doorway_piston: false,
    });
    assert_eq!(mdl_out.instances[0].position_mm, ROOFTOP_BED_FRAME_POS_MM);
    let mut mdl_cache = CampaignStageModelCache::new();
    let _ =
        mdl_cache.sync_active_models(&ctx, &mdl_out.instances, WorldTextureQuality::OriginalPs2);
    mdl_cache.evaluate_transforms(1.0 / 60.0, false);
    let stair_eye = glam::Vec3::new(62_267.0, -2_515.6, 59_731.0);
    let stair_tgt = glam::Vec3::new(60_500.0, -2_200.0, 59_200.0);
    let s_view = glam::Mat4::look_at_rh(stair_eye, stair_tgt, glam::Vec3::NEG_Y);
    let (s_proj, s_inv) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, 25_000.0);
    ctx.update_camera(s_proj * s_view, s_inv, stair_eye);
    ctx.update_spotlight(&SpotlightUniforms {
        fill_and_range: [0.725, 8_000.0, 1.0, 0.0],
        ..Default::default()
    });
    let mut draws = Vec::new();
    mdl_cache.collect_draw_items(&mut draws);
    assert!(
        !draws.is_empty(),
        "SH2-387: lsi.mdl 0x0517 stairwell must produce GPU draw items"
    );
    ctx.render_scene_multi_map(&[ru73_draw], &draws);
    let ru_stair_rgba = readback_ldr(&ctx, "sh2_387_ru73_stairwell_lsi.png");
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_387_ru73_stairwell_lsi.png",
        &ru_stair_rgba,
        640,
        360,
    );
    assert!(ru_stair_rgba.iter().any(|&b| b > 20));
}
