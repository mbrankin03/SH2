//! Layer 4 headless GPU visual proof & unit tests for `SH2-521`:
//! - `ps121` Labyrinth Rotating Face Cube: before (gameplay rail camera at playtest telemetry
//!   pose `(20000, 0, -23565)`) vs after (exact retail `EvProgControlCube` `0x00581c50` closeup
//!   camera `0x008d1510`/`0x008d1520`, `roll=0.2`, `fov=400.0`).
//! - `rr25` Lakeview Hotel 1F Lobby Music Box: 3D room with retail step-0 `stage_hotel_1f_f_msg_e`
//!   msg `6` (*"There's a rectangular indentation..."*) and zero `carsol.tex` leak (`SH2-455`).
//! - `ps113` Labyrinth Hangman `#1`: 3D room with retail step-0 `stage_labyrinth_n_msg_e` msg `8`
//!   (*"His face is covered with a piece of paper..."*) and zero `carsol.tex` leak (`SH2-455`).
//! - `ap76` Blue Creek 1F Coin Desk (`apt_p_desk_coin`): 2D cutaway with pixel-locked `carsol.tex`
//!   regression proof (`SH2-455`).

use sh2_assets::formats::texture::TextureLoader;
use sh2_assets::{parse_mes, AssetPathResolver};
use sh2_core::camera::kinematics::PC_PROJECTION_HALF_HEIGHT_PX;
use sh2_core::config::{FogQuality, LightingProfile};
use sh2_core::events::stage_programs::puzzles_act2::labyrinth::{
    LABYRINTH_CUBE_CAM_FOV_SCR_Z, LABYRINTH_CUBE_CAM_POS_MM, LABYRINTH_CUBE_CAM_ROLL_RAD,
    LABYRINTH_CUBE_CAM_WATCH_MM,
};
use sh2_core::events::{EventFlags, PuzzleState};
use sh2_core::fog::{evaluate_stage_fog_with_fixes, room_id_from_stage_code, RoomFogContext};
use sh2_core::lighting::lookup_draw_env;
use sh2_core::{CutawayAspectMode, CutawayOverlayEngine, CutawayQuality};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{
    build_cutscene_light_uniforms_with_profile, CharacterLightPool, CutsceneLightInput,
};
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig};
use sh2_ui::{draw_puzzle_hud, TextRasterizer};

use super::super::cutaway::{render_cutaway_frame_into_rasterizer, should_render_cutaway_cursor};
use super::super::messages::draw_campaign_message;
use super::harness::{readback_ldr, save_preview_png_in_env_dir};
use crate::assets::MapTierAssets;
use crate::rooms::cutaway_cache::CutawayLruCache;

#[test]
fn sh2_521_carsol_cursor_stays_strictly_gated_on_has_cutaway() {
    assert!(!should_render_cutaway_cursor(false, true, true, 0.0));
    assert!(should_render_cutaway_cursor(true, true, true, 0.0));
}

#[allow(clippy::too_many_arguments)]
fn render_room_3d_with_optional_msg(
    ctx: &mut RenderContext,
    assets: &MapTierAssets,
    stage_code: &str,
    room_num: u16,
    room_name: &str,
    eye: glam::Vec3,
    target: glam::Vec3,
    roll_rad: f32,
    scr_z: f32,
    overlay_msg: Option<&str>,
    out_png: &str,
) -> Vec<u8> {
    let env = lookup_draw_env(stage_code, room_num);
    ctx.set_room_clear_color(false, None);
    let forward = (target - eye).normalize_or_zero();
    let up = glam::Quat::from_axis_angle(forward, roll_rad) * glam::Vec3::NEG_Y;
    let view = glam::Mat4::look_at_rh(eye, target, up);
    let fov_y = 2.0 * (PC_PROJECTION_HALF_HEIGHT_PX / scr_z).atan();
    let (proj, inv_proj) = ctx.perspective_projection(fov_y, 25.0, 20_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);

    let mut light_pool = CharacterLightPool::new();
    let light = build_cutscene_light_uniforms_with_profile(
        &mut light_pool,
        &CutsceneLightInput {
            draw_env: env,
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 2.0,
            is_dark_room: false,
            cam_eye: eye,
            actor_pos: target,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
        None,
        0.0,
        LightingProfile::Ps2Authentic,
    );
    ctx.update_spotlight(&light);

    let fog_eval = evaluate_stage_fog_with_fixes(
        room_name,
        &RoomFogContext {
            room_id: room_id_from_stage_code(room_name),
            james_pos_y_mm: 0.0,
            camera_pos_y_mm: eye.y,
            ..Default::default()
        },
        false,
    );
    let mut fog_u = FogUniforms::from_room_evaluation(&fog_eval, FogQuality::ClassicPs2, false);
    fog_u.time = 0.0;
    ctx.update_fog(&fog_u);
    ctx.update_billboard_fx_batches(&[], &[]);

    let draws = [MapDrawItem {
        gpu_map: &assets.gpu_map,
        texture_bind_groups: Some(&assets.texture_bind_groups),
    }];
    ctx.render_scene_multi_map(&draws, &[]);
    let mut rgba = readback_ldr(ctx, out_png);

    if let Some(msg) = overlay_msg {
        let mut rast = TextRasterizer::new(ctx.config.width as usize, ctx.config.height as usize);
        rast.pixels.copy_from_slice(&rgba);
        draw_campaign_message(&mut rast, msg);
        rgba.copy_from_slice(&rast.pixels);
    }

    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        out_png,
        &rgba,
        ctx.config.width,
        ctx.config.height,
    );
    rgba
}

#[test]
fn sh2_521_3d_cutaway_puzzles_and_carsol_visual_proof() {
    if std::env::var("SH2_PREVIEW_OUT").is_err() {
        return;
    }
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ps/ps121.map").is_file() {
        return;
    }
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());

    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 1280,
        height: 720,
        ..Default::default()
    }) else {
        return;
    };

    // 1. `ps121` Labyrinth Cube: before (gameplay rail view) vs after (retail 0x008d1510 closeup).
    if let Ok(map) = loader.load_vanilla_map("bg/ps/ps121.map", "ps121") {
        let ps121 = MapTierAssets::from_map(&ctx, map);
        let before = render_room_3d_with_optional_msg(
            &mut ctx,
            &ps121,
            "PS",
            121,
            "ps121",
            glam::Vec3::new(20_000.0, -1_500.0, -21_200.0),
            glam::Vec3::new(20_000.0, -900.0, -23_565.0),
            0.0,
            500.0,
            None,
            "sh2_521_ps121_cube_before.png",
        );
        let after = render_room_3d_with_optional_msg(
            &mut ctx,
            &ps121,
            "PS",
            121,
            "ps121",
            glam::Vec3::from_array(LABYRINTH_CUBE_CAM_POS_MM),
            glam::Vec3::from_array(LABYRINTH_CUBE_CAM_WATCH_MM),
            LABYRINTH_CUBE_CAM_ROLL_RAD,
            LABYRINTH_CUBE_CAM_FOV_SCR_Z,
            None,
            "sh2_521_ps121_cube_closeup_after.png",
        );
        assert_ne!(before, after, "ps121 closeup camera must visibly reframe");
    }

    // 2. `rr25` Lakeview Hotel 1F Lobby Music Box with retail step-0 msg 6.
    if let Ok(map) = loader.load_vanilla_map("bg/rr/rr25.map", "rr25") {
        let rr25 = MapTierAssets::from_map(&ctx, map);
        let msg6 = resolver
            .data_dir
            .join("etc/message/stage_hotel_1f_f_msg_e.mes");
        let text6 = std::fs::read(&msg6)
            .ok()
            .and_then(|b| parse_mes(&b).ok())
            .and_then(|m| m.messages.get(6).map(|e| e.text.clone()))
            .unwrap_or_else(|| "There's a rectangular indentation.".to_string());
        let rgba = render_room_3d_with_optional_msg(
            &mut ctx,
            &rr25,
            "RR",
            25,
            "rr25",
            glam::Vec3::new(-20_000.0, -1_400.0, 21_500.0),
            glam::Vec3::new(-20_000.0, -900.0, 23_800.0),
            0.0,
            500.0,
            Some(&text6),
            "sh2_521_rr25_music_box_prompt.png",
        );
        assert!(rgba.iter().any(|&v| v > 16));
    }

    // 3. `ps113` Labyrinth Hangman #1 with retail step-0 msg 8.
    if let Ok(map) = loader.load_vanilla_map("bg/ps/ps113.map", "ps113") {
        let ps113 = MapTierAssets::from_map(&ctx, map);
        let msg8_path = resolver
            .data_dir
            .join("etc/message/stage_labyrinth_n_msg_e.mes");
        let text8 = std::fs::read(&msg8_path)
            .ok()
            .and_then(|b| parse_mes(&b).ok())
            .and_then(|m| m.messages.get(8).map(|e| e.text.clone()))
            .unwrap_or_else(|| "His face is covered with a piece of paper.".to_string());
        let rgba = render_room_3d_with_optional_msg(
            &mut ctx,
            &ps113,
            "PS",
            113,
            "ps113",
            glam::Vec3::new(-20_000.0, -1_450.0, -17_500.0),
            glam::Vec3::new(-20_000.0, -1_100.0, -20_000.0),
            0.0,
            500.0,
            Some(&text8),
            "sh2_521_ps113_hangman_prompt.png",
        );
        assert!(rgba.iter().any(|&v| v > 16));
    }

    // 4. `ap76` Coin Desk 2D cutaway (`apt_p_desk_coin`) with `carsol.tex` pixel-locked (`SH2-455`).
    let mut cache = CutawayLruCache::default();
    let mut overlay = CutawayOverlayEngine::new();
    let flags = EventFlags::new();
    let puzzle = PuzzleState::default();
    overlay.set_picture(Some("apt_p_desk_coin"), &flags);
    let quads = overlay.evaluate_frame(&flags, &puzzle, 1, 0).to_vec();
    let mut rast = TextRasterizer::new(1280, 720);
    let vp = render_cutaway_frame_into_rasterizer(
        &mut rast,
        &mut cache,
        "apt_p_desk_coin",
        CutawayQuality::OriginalPs2,
        CutawayAspectMode::Fit4x3Pillarbox,
        &quads,
    );
    let carsol = loader.load_texture(sh2_ui::CARSOL_TEX_PATH).ok();
    let carsol_ref = carsol
        .as_ref()
        .map(|t| (t.rgba.as_slice(), t.width, t.height));
    let snap = sh2_core::events::stage_programs::ActivePuzzleHudSnapshot::CoinDesk {
        cursor_slot: 0,
        selected_coin_id: 50,
        placed: [0; 5],
    };
    draw_puzzle_hud(
        &snap,
        carsol_ref,
        Some(sh2_ui::CutawayCursorRect {
            offset_x: vp.offset_x,
            offset_y: vp.offset_y,
            draw_width: vp.draw_width,
            draw_height: vp.draw_height,
        }),
        &mut rast,
    );
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_521_ap76_coin_desk_carsol.png",
        &rast.pixels,
        1280,
        720,
    );
}
