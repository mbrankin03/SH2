//! Cutscene visual proofs & `.dds` light diagnostics for `SH2-424`:
//! - `ru25` (`red_taiketsu`, demo 84) at frames `538.0` (Note 15) and `675.1` (Note 16)
//! - `ru21` (`fire_agl`, demo 83) at frame `187.3` (Note 48)
//! - `bw01` (`bp_edi_1`, demo 25) at frame `253.5` (Note 36)

use sh2_assets::formats::demo::{CutsceneBorderMode, CutsceneWidescreenMode};
use sh2_assets::AssetPathResolver;
use sh2_core::config::GameLanguage;
use sh2_core::cutscene::drama_demo_catalog_position_by_id;
use sh2_core::lighting::stage_draw_hooks::{
    evaluate_stage_predraw_hooks, StageDrawHookState, StagePreDrawInput, MAP_ID_RU21,
};
use sh2_renderer::effects::{FxTextureSlot, GpuFxQuad};
use sh2_renderer::light::{
    build_cutscene_light_uniforms_with_profile, CharacterLightPool, CutsceneLightInput,
};
use sh2_renderer::{RenderContext, RendererConfig, SkeletalDrawItem};

use super::super::harness::{readback_ldr, save_preview_png_in_env_dir};
use super::{
    configure_proof_mode, dark_env_and_profile, mean_luma, skin_demo_actors, upload_room_fog,
    PROOF_H, PROOF_W,
};
use crate::assets::{
    load_map_for_quality_from_roots_with_fixes, open_drama_demo_session, MapTierAssets,
};

#[allow(clippy::too_many_arguments)]
fn render_cutscene_case(
    ctx: &mut RenderContext,
    demo_id: &str,
    rel_map: &str,
    room_code: &str,
    area_prefix: &str,
    room_no: u16,
    target_frame: f32,
    out_prefix: &str,
) {
    for enhanced in [false, true] {
        let (env_ref, darkness, profile, quality) =
            dark_env_and_profile(room_code, area_prefix, room_no, false, enhanced);
        let mut env = *env_ref;
        let map = load_map_for_quality_from_roots_with_fixes(rel_map, room_code, quality, enhanced)
            .expect("load cutscene map");
        let map_assets = MapTierAssets::from_map(ctx, map);
        let idx = drama_demo_catalog_position_by_id(demo_id).expect("catalog demo");
        let mut session = open_drama_demo_session(
            ctx,
            idx,
            ctx.config.width as f32 / ctx.config.height as f32,
            CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
            CutsceneBorderMode::default(),
            quality,
            enhanced,
            sh2_core::AudioPackSource::Ps2Original,
            GameLanguage::English,
        )
        .expect("open drama demo");
        session.player.seek_to_frame(target_frame, false);
        skin_demo_actors(&mut session);

        let cam = &session.player.camera;
        if room_code == "ru21" {
            let mut hook_state = StageDrawHookState::default();
            let predraw = evaluate_stage_predraw_hooks(
                &mut hook_state,
                &StagePreDrawInput {
                    packed_map_id: MAP_ID_RU21,
                    demo_id: 83,
                    demo_frame: target_frame,
                    cam_pos_mm: cam.eye.to_array(),
                    ticks_30hz: 1,
                    ..Default::default()
                },
            );
            predraw.apply_to_draw_env(&mut env);
        }

        let view = cam.view_matrix();
        let (proj, inv_proj) = ctx.perspective_projection(cam.fov_y_radians, 25.0, 20_000.0);
        ctx.update_camera(proj * view, inv_proj, cam.eye);

        let env_lum = env.ambient[0].max(env.ambient[1]).max(env.ambient[2]);
        let base_amb = (env_lum * 2.2).clamp(0.25, 2.2) * darkness.ambient_scale;
        let demo_lights = session.player.dds_lights().to_vec();
        if !enhanced {
            eprintln!(
                "[SH2-424] {out_prefix} demo={demo_id} f={target_frame} lights={:?}",
                demo_lights
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| l.visible)
                    .map(|(i, l)| format!(
                        "#{i}({:?} pos={:?} col={:?} decay={:?} cone={:?})",
                        l.kind, l.position, l.color, l.decay, l.cone
                    ))
                    .collect::<Vec<_>>()
            );
        }

        let actor_pos = session
            .player
            .player_handoff_transform()
            .map(|(p, _)| p)
            .unwrap_or(cam.interest);
        let mut pool = CharacterLightPool::new();
        let mut spot = build_cutscene_light_uniforms_with_profile(
            &mut pool,
            &CutsceneLightInput {
                draw_env: Some(&env),
                demo_lights: &demo_lights,
                ambient_tint: session.player.atmosphere.ambient_tint_rgba,
                base_amb_scale: base_amb,
                is_dark_room: true,
                cam_eye: cam.eye,
                actor_pos,
                flashlight_suppressed: false,
                dark_trim: darkness.flash_level,
            },
            None,
            0.0,
            profile,
        );
        spot.fill_and_range[0] = darkness.camera_fill_k;
        spot.fill_and_range[2] = darkness.flash_level;
        ctx.update_gameplay_character_light_pool(Some((pool, true, true)));
        ctx.update_jms_gun_light(sh2_renderer::light::GUN_LIGHT_JMS_BASE_OFFSET);
        ctx.update_spotlight(&spot);
        ctx.update_clustered_lights(&[]);
        ctx.update_shadow_volumes(&[], &[], 0.5);
        ctx.set_room_clear_color(
            true,
            Some(env.effective_clear_color_rgba(true, false, false)),
        );
        configure_proof_mode(ctx, enhanced);
        upload_room_fog(ctx, room_code, cam.eye.y, actor_pos.y, enhanced);

        let skel_items: Vec<SkeletalDrawItem<'_>> = session
            .player
            .actors
            .iter()
            .zip(session.actor_assets.iter())
            .filter_map(|(actor, asset_opt)| match (actor.visible, asset_opt) {
                (true, Some(asset)) => Some((
                    &asset.gpu_mesh,
                    asset.skin_scratch.as_slice(),
                    Some(asset.texture_bind_groups.as_slice()),
                )),
                _ => None,
            })
            .collect();
        ctx.render_scene(
            Some(&map_assets.gpu_map),
            Some(&map_assets.texture_bind_groups),
            &skel_items,
        );
        let rgba = readback_ldr(ctx, out_prefix);
        let tag = if enhanced { "enhanced" } else { "vanilla" };
        let luma = mean_luma(&rgba);
        eprintln!(
            "[SH2-424] {out_prefix}_{tag}: mean_luma={luma:.2} spot_pos={:?} spot_col={:?} dark_trim={:.3} cam_fill={:.5}",
            [spot.position[0], spot.position[1], spot.position[2]],
            [spot.color_outer[0], spot.color_outer[1], spot.color_outer[2]],
            darkness.flash_level,
            darkness.camera_fill_k,
        );
        assert!(
            luma > 0.5,
            "{out_prefix}_{tag} rendered unexpectedly dark (mean_luma={luma:.2})"
        );
        save_preview_png_in_env_dir(
            "SH2_PREVIEW_OUT",
            &format!("{out_prefix}_{tag}.png"),
            &rgba,
            PROOF_W,
            PROOF_H,
        );

        // Verify `ru21` `fire_agl` additive fire quads draw AFTER Pass 2b transparent hair cards
        // (`Draw_Character_And_Shadow` `0x001a0500` precedes `EFCTKickPacket`, `SH2-424`).
        if out_prefix == "sh2_424_ru21_fire_agl" {
            let Some(agl_pos) = session
                .player
                .actors
                .iter()
                .find(|a| a.visible && a.actor_name.contains("agl"))
                .map(|a| a.position)
            else {
                panic!("Angela actor missing in fire_agl f={target_frame}");
            };
            ctx.upload_billboard_fx_texture(FxTextureSlot::Fire, &[255, 140, 20, 255], 1, 1);
            let towards_cam = (cam.eye - agl_pos).normalize_or_zero();
            let fire_pos = agl_pos + glam::Vec3::new(0.0, -450.0, 0.0) + towards_cam * 300.0;
            let fire_quad = GpuFxQuad {
                pos_mode: [fire_pos.x, fire_pos.y, fire_pos.z, 0.0],
                basis_x: [450.0, 450.0, 0.0, 0.0],
                basis_y: [0.0; 4],
                uv_rect: [0.0, 0.0, 1.0, 1.0],
                color_alpha: [0.85, 0.55, 0.15, 0.75],
            };
            ctx.update_billboard_fx_batches(&[(FxTextureSlot::Fire, &[fire_quad])], &[]);
            ctx.render_scene(
                Some(&map_assets.gpu_map),
                Some(&map_assets.texture_bind_groups),
                &skel_items,
            );
            let fire_rgba = readback_ldr(ctx, "ru21_fire_agl_additive");
            ctx.update_billboard_fx_batches(&[], &[]);
            let fire_luma = mean_luma(&fire_rgba);
            eprintln!(
                "[SH2-424] {out_prefix}_additive_fire_{tag}: base_luma={luma:.2} fire_luma={fire_luma:.2}"
            );
            assert!(
                fire_luma > luma + 1.0,
                "Additive fire overlay must brighten {out_prefix}_{tag} (base={luma:.2}, fire={fire_luma:.2})"
            );
            save_preview_png_in_env_dir(
                "SH2_PREVIEW_OUT",
                &format!("{out_prefix}_additive_fire_{tag}.png"),
                &fire_rgba,
                PROOF_W,
                PROOF_H,
            );
        }
    }
}

#[test]
fn sh2_424_cutscene_lighting_proofs() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ru/ru25.map").exists() {
        eprintln!("[SH2-424] Skipping cutscene proofs: retail assets missing");
        return;
    }
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: PROOF_W,
        height: PROOF_H,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };
    render_cutscene_case(
        &mut ctx,
        "red_taiketsu",
        "bg/ru/ru25.map",
        "ru25",
        "RU",
        25,
        538.0,
        "sh2_424_ru25_f538",
    );
    render_cutscene_case(
        &mut ctx,
        "red_taiketsu",
        "bg/ru/ru25.map",
        "ru25",
        "RU",
        25,
        675.1,
        "sh2_424_ru25_f675",
    );
    render_cutscene_case(
        &mut ctx,
        "fire_agl",
        "bg/ru/ru21.map",
        "ru21",
        "RU",
        21,
        187.3,
        "sh2_424_ru21_fire_agl",
    );
    render_cutscene_case(
        &mut ctx,
        "bp_edi_1",
        "bg/bw/bw01.map",
        "bw01",
        "BW",
        1,
        253.5,
        "sh2_424_bw01_bp_edi_1",
    );
}
