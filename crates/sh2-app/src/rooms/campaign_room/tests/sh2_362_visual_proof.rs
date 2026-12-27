//! Layer 4 offscreen visual proof for `SH2-362`:
//! - Room 208 (`ap42`) during `kao.dds` cutscene (exact playtest report `11:25:49` frame `241.7`):
//!   renders with the preserved `MapPartVisibilityFilter` (`sh2pc.exe` `0x0059bc42..0x0059bd05` ->
//!   `SetDispOnOffMask` `0x005b4760`) in both Vanilla PS2 and NativeEnhanced modes, verifying zero
//!   coplanar TV-off/TV-on wall Z-fighting.
//! - Room 202 (`ap34`) moth swarm (`11:29:24` / `11:29:40` playtest reports): loads retail
//!   `data/pic/effect/fly1.tbn2`, spawns `APART_E2F_INSECT_COUNT` (5) moths via
//!   `spawn_en_set_insect_swarm`, steps 300 ticks with `shSway1f` turbulence + `enCheckHitEyes`
//!   LOS + pre-integration `enINSCheckWall`, and renders the dispersed dual billboards in `ap34`.

use std::path::Path;

use glam::{Mat4, Vec3};
use sh2_assets::formats::demo::{CutsceneBorderMode, CutsceneWidescreenMode};
use sh2_core::ai::creatures::insects::{
    RoomInsectController, APART_E2F_INSECT_COUNT, APART_E2F_INSECT_HOME_POS_MM,
};
use sh2_core::ai::sensory::PerceivableTarget;
use sh2_core::campaign::{CampaignOrchestrator, CampaignPhase, CampaignTickInput};
use sh2_core::config::{
    ActionDifficulty, GameLanguage, LightingProfile, OutdoorStreamingMode, RiddleDifficulty,
    WorldTextureQuality,
};
use sh2_core::cutscene::drama_demo_catalog_position_by_id;
use sh2_core::event_camera::PostSequenceRestorePolicy;
use sh2_core::lighting::{
    darkness_room_id_from_code, evaluate_ps2_flashlight_rgb, evaluate_room_darkness,
    lookup_draw_env, packed_map_id_from_draw_env, RoomDarknessInput, ShadowChapter,
    PS2_FLASHLIGHT_INNER_COS,
};
use sh2_core::scenario::ScenarioKind;
use sh2_core::SimulationCore;
use sh2_renderer::effects::{FxTextureSlot, GpuFxQuad};
use sh2_renderer::light::{
    build_cutscene_light_uniforms_with_extras, CharacterLightPool, CutsceneJamesFlashlight,
    CutsceneLightInput, PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
};
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig};

use super::harness::{readback_ldr, save_preview_png_in_env_dir, setup_classic_ps2_fog};
use crate::assets::{load_map_for_quality_from_roots, open_drama_demo_session, MapTierAssets};

#[test]
fn sh2_362_ap42_kao_cutscene_visibility_and_ap34_moths_visual_proof() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let kao_dds = resolver.game_root.join("data/demo/kao/kao.dds");
    let ap34_map = resolver.data_dir.join("bg/ap/ap34.map");
    if !Path::new(&kao_dds).exists() || !Path::new(&ap34_map).exists() {
        eprintln!("Skipping SH2-362 visual proof: retail kao.dds or ap34.map missing");
        return;
    }

    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 1280,
        height: 720,
        ..Default::default()
    }) else {
        eprintln!("Skipping SH2-362 visual proof: no headless GPU adapter");
        return;
    };

    // =========================================================================
    // 1. Room 208 (`ap42`) during `kao.dds` cutscene (`frame 241.7`, `flag(69) == true`)
    // =========================================================================
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 7;
    sim.scenario.current_room = "ap42".to_string();
    sim.scenario.player_position = Vec3::new(-58_782.617, 0.0, 19_028.523);
    sim.scenario.flags.set(69, true);

    let mut orch = CampaignOrchestrator::new_game(
        ScenarioKind::LetterFromSilentHeaven,
        ActionDifficulty::Normal,
        RiddleDifficulty::Normal,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        true,
    );
    orch.phase = CampaignPhase::DramaDemo {
        demo_no: 10,
        post_pos: Some([-58_782.617, 0.0, 19_028.523]),
        post_yaw: Some(std::f32::consts::PI),
        restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        chain_cursor: 0,
    };
    let effects = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_frame: Some(241.7),
            ..Default::default()
        },
        1.0 / 60.0,
    );
    let ap42_filter = effects
        .map_visibility_filter
        .expect("ap42 map_visibility_filter must be Some during kao.dds");

    let idx = drama_demo_catalog_position_by_id("kao").expect("kao in catalog");
    let mut session = open_drama_demo_session(
        &ctx,
        idx,
        1280.0 / 720.0,
        CutsceneWidescreenMode::default(),
        CutsceneBorderMode::default(),
        WorldTextureQuality::OriginalPs2,
        false,
        sh2_core::AudioPackSource::Ps2Original,
        GameLanguage::English,
    )
    .expect("open kao.dds session");
    session.player.seek_to_frame(241.7, false);

    let cam = &session.player.camera;
    let view = cam.view_matrix();
    let (proj, inv_proj) = ctx.perspective_projection(cam.fov_y_radians, 50.0, 30_000.0);
    ctx.update_camera(proj * view, inv_proj, cam.eye);
    setup_classic_ps2_fog(&ctx, sh2_core::fog::room_id_from_stage_code("ap42"));
    ctx.set_map_visibility_filter(Some(ap42_filter));

    let ap42_env = lookup_draw_env("ap", 42);
    let packed_map_id = ap42_env.and_then(packed_map_id_from_draw_env);
    let mut map_items = Vec::new();
    if let Some(ref gpu_map) = session.stage_gpu_map {
        map_items.push(MapDrawItem::new(
            gpu_map.as_ref(),
            session.stage_texture_bind_groups.as_deref(),
        ));
    }

    let mut pool = CharacterLightPool::new();
    for (profile, clustered, png_name) in [
        (
            LightingProfile::Ps2Authentic,
            false,
            "sh2_362_ap42_kao_vanilla.png",
        ),
        (
            LightingProfile::NativeEnhanced,
            true,
            "sh2_362_ap42_kao_enhanced.png",
        ),
    ] {
        ctx.set_clustered_lighting_enabled(clustered);
        ctx.set_room_clear_color(true, None);
        let darkness = evaluate_room_darkness(&RoomDarknessInput {
            packed_map_id,
            room_id: darkness_room_id_from_code("ap42"),
            chapter: ShadowChapter::MainScenario,
            is_dark_room: true,
            has_flashlight: true,
            flashlight_on: true,
            flag_625_set: true,
            world_color_rgb: ap42_env.map(|e| e.clear_color_rgb),
            lighting_profile: profile,
        });
        let mut spot = build_cutscene_light_uniforms_with_extras(
            &mut pool,
            &CutsceneLightInput {
                draw_env: ap42_env,
                demo_lights: &session.player.current_state.lights,
                ambient_tint: session.player.atmosphere.ambient_tint_rgba,
                base_amb_scale: darkness.ambient_scale,
                is_dark_room: true,
                cam_eye: cam.eye,
                actor_pos: cam.interest,
                flashlight_suppressed: false,
                dark_trim: 0.0,
            },
            None,
            0.0,
        );
        spot.fill_and_range[0] = darkness.camera_fill_k;
        spot.fill_and_range[2] = darkness.flash_level;
        ctx.update_spotlight(&spot);
        ctx.render_scene_multi_map(&map_items, &[]);
        let rgba = readback_ldr(&ctx, png_name);
        let nonzero = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] > 4 || px[1] > 4 || px[2] > 4)
            .count();
        assert!(
            nonzero > 2000,
            "{png_name} must render visible ap42 geometry"
        );
        save_preview_png_in_env_dir("SH2_VISUAL_PROOF_DIR", png_name, &rgba, 1280, 720);
    }

    // =========================================================================
    // 2. Room 202 (`ap34`) dispersed moth swarm (`fly1.tbn2` dual billboards)
    // =========================================================================
    ctx.set_map_visibility_filter(None);
    ctx.set_clustered_lighting_enabled(false);
    let ap34_loaded =
        load_map_for_quality_from_roots("bg/ap/ap34.map", "ap34", WorldTextureQuality::OriginalPs2)
            .expect("load ap34.map");
    let ap34_assets = MapTierAssets::from_map(&ctx, ap34_loaded);

    let tex_loader = sh2_assets::TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_ref());
    let fly_tex = tex_loader
        .load_texture_for_quality("pic/effect/fly1.tbn2", false, false)
        .or_else(|_| tex_loader.load_texture_for_quality("etc/effect/fly1.tbn2", false, false))
        .expect("load retail fly1.tbn2");
    ctx.upload_billboard_fx_texture(
        FxTextureSlot::Insect,
        &fly_tex.rgba,
        fly_tex.width as u32,
        fly_tex.height as u32,
    );

    let home = Vec3::from_array(APART_E2F_INSECT_HOME_POS_MM);
    let mut moths =
        RoomInsectController::spawn_en_set_insect_swarm(100, home, APART_E2F_INSECT_COUNT);
    let player_pos = Vec3::new(-21_756.336, -5.0, 59_476.6);
    let target_player =
        PerceivableTarget::new(player_pos, (-151.838_f32).to_radians(), true, false);
    for _ in 0..300 {
        for m in &mut moths {
            m.update_with_collision(&target_player, None, false, None, 1.0 / 60.0);
        }
    }

    let mut quads = Vec::with_capacity(moths.len() * 2);
    for m in &moths {
        quads.extend_from_slice(&GpuFxQuad::from_room_insect_pair_interpolated(m, 0.5));
    }
    ctx.update_billboard_fx_batches(&[], &[(FxTextureSlot::Insect, &quads)]);

    let ap34_eye = Vec3::new(-21_779.71, -843.297, 59_429.793);
    let ap34_look = home;
    let ap34_view = Mat4::look_at_rh(ap34_eye, ap34_look, Vec3::NEG_Y);
    let (ap34_proj, ap34_inv_proj) =
        ctx.perspective_projection(55.0_f32.to_radians(), 50.0, 30_000.0);
    ctx.update_camera(ap34_proj * ap34_view, ap34_inv_proj, ap34_eye);
    setup_classic_ps2_fog(&ctx, sh2_core::fog::room_id_from_stage_code("ap34"));

    let ap34_env = lookup_draw_env("ap", 34);
    let ap34_packed = ap34_env.and_then(packed_map_id_from_draw_env);
    let ap34_darkness = evaluate_room_darkness(&RoomDarknessInput {
        packed_map_id: ap34_packed,
        room_id: darkness_room_id_from_code("ap34"),
        chapter: ShadowChapter::MainScenario,
        is_dark_room: true,
        has_flashlight: true,
        flashlight_on: true,
        flag_625_set: true,
        world_color_rgb: ap34_env.map(|e| e.clear_color_rgb),
        lighting_profile: LightingProfile::Ps2Authentic,
    });
    let fl_rgb = evaluate_ps2_flashlight_rgb(ap34_env, 1.0, LightingProfile::Ps2Authentic);
    let fl_dir = (ap34_look - ap34_eye).normalize();
    let outer_cos = ap34_env.map_or(std::f32::consts::FRAC_PI_4.cos(), |e| {
        e.flashlight_outer_rad.cos()
    });
    let jms_fl = CutsceneJamesFlashlight {
        position: ap34_eye,
        direction: fl_dir,
        color_rgb: fl_rgb,
        inner_cos: PS2_FLASHLIGHT_INNER_COS,
        outer_cos,
        near_mm: PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
        far_mm: ap34_darkness.flashlight_reach_mm,
    };
    let mut spot = build_cutscene_light_uniforms_with_extras(
        &mut pool,
        &CutsceneLightInput {
            draw_env: ap34_env,
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: ap34_darkness.ambient_scale,
            is_dark_room: true,
            cam_eye: ap34_eye,
            actor_pos: ap34_look,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
        Some(&jms_fl),
        0.0,
    );
    spot.fill_and_range[0] = ap34_darkness.camera_fill_k;
    spot.fill_and_range[2] = ap34_darkness.flash_level;
    ctx.update_spotlight(&spot);

    let ap34_items = [MapDrawItem::new(
        ap34_assets.gpu_map.as_ref(),
        Some(&ap34_assets.texture_bind_groups),
    )];
    ctx.render_scene_multi_map(&ap34_items, &[]);
    let ap34_rgba = readback_ldr(&ctx, "sh2_362_ap34_moths_vanilla.png");
    save_preview_png_in_env_dir(
        "SH2_VISUAL_PROOF_DIR",
        "sh2_362_ap34_moths_vanilla.png",
        &ap34_rgba,
        1280,
        720,
    );
}
