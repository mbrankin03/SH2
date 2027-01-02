//! Layer 4 offscreen visual proof & camera near-clip tests (`SH2-522`):
//! - `hp25` (Brookhaven Hospital Normal Elevator): before (`25.0 mm`) vs after (`100.0 mm`
//!   `DrawEnvData::effective_clip_near()`) at exact telemetry pose (`player_pos = [-100300, 0, -20250]`,
//!   `camera_eye = [-100138.12, -1628.5305, -19523.99]`).
//! - `hsp_p_h_elevator` 2D cutaway (`ElevatorKind::HospitalNormal` + `carsol.tex`).
//! - `ob01` (`500.0 mm` `effective_clip_near`) and `ps189` (`2.0 mm` `effective_clip_near`) sanity renders.

use sh2_assets::formats::texture::TextureLoader;
use sh2_assets::AssetPathResolver;
use sh2_core::config::{FogQuality, LightingProfile, WorldTextureQuality};
use sh2_core::events::{EventFlags, PuzzleState};
use sh2_core::fog::{
    evaluate_stage_fog_for_scenario, is_fog_room_stage_code, room_id_from_stage_code,
    RoomFogContext,
};
use sh2_core::lighting::{
    lookup_draw_env, resolve_room_draw_env_and_night_mode, PS2_DEFAULT_CLIP_NEAR_MM,
};
use sh2_core::modern_camera::{
    GameplayCameraMode, FIRST_PERSON_NEAR_CLIP_UNITS, STANDARD_NEAR_CLIP_UNITS,
};
use sh2_core::scenario::ScenarioKind;
use sh2_core::world::{ElevatorFloor, ElevatorKind, MultiFloorElevatorPanel};
use sh2_core::{CutawayAspectMode, CutawayOverlayEngine, CutawayQuality};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::{RenderContext, RendererConfig};
use sh2_ui::{draw_elevator_panel_hud, CutawayCursorRect, TextRasterizer};

use super::super::cutaway::{render_cutaway_frame_into_rasterizer, should_render_cutaway_cursor};
use crate::rooms::combat_arena::camera_wiring::resolve_camera_near_clip_mm;
use crate::rooms::cutaway_cache::CutawayLruCache;

use super::harness::{count_diff_pixels_gt, readback_ldr, save_preview_png_in_env_dir};

#[test]
fn test_sh2_522_resolve_camera_near_clip_modes_and_cutscene_locks() {
    // ClassicPs2Rail uses DrawEnvData::effective_clip_near():
    assert_eq!(
        resolve_camera_near_clip_mm(
            "hp25",
            GameplayCameraMode::ClassicPs2Rail,
            false,
            STANDARD_NEAR_CLIP_UNITS,
        ),
        PS2_DEFAULT_CLIP_NEAR_MM
    );
    assert_eq!(
        resolve_camera_near_clip_mm(
            "ob01",
            GameplayCameraMode::ClassicPs2Rail,
            false,
            STANDARD_NEAR_CLIP_UNITS,
        ),
        500.0
    );
    assert_eq!(
        resolve_camera_near_clip_mm(
            "ps189",
            GameplayCameraMode::ClassicPs2Rail,
            false,
            STANDARD_NEAR_CLIP_UNITS,
        ),
        2.0
    );
    // Locked DramaDemo / ScriptedEventLocked overrides FirstPerson and OverTheShoulder:
    assert_eq!(
        resolve_camera_near_clip_mm(
            "hp25",
            GameplayCameraMode::FirstPerson,
            true,
            FIRST_PERSON_NEAR_CLIP_UNITS,
        ),
        100.0
    );
    assert_eq!(
        resolve_camera_near_clip_mm(
            "ob01",
            GameplayCameraMode::OverTheShoulder,
            true,
            STANDARD_NEAR_CLIP_UNITS,
        ),
        500.0
    );
    // Unlocked modern cameras preserve FPS (8.0 mm) and OTS (25.0 mm):
    assert_eq!(
        resolve_camera_near_clip_mm(
            "hp25",
            GameplayCameraMode::FirstPerson,
            false,
            FIRST_PERSON_NEAR_CLIP_UNITS,
        ),
        FIRST_PERSON_NEAR_CLIP_UNITS
    );
    assert_eq!(
        resolve_camera_near_clip_mm(
            "hp25",
            GameplayCameraMode::OverTheShoulder,
            false,
            STANDARD_NEAR_CLIP_UNITS,
        ),
        STANDARD_NEAR_CLIP_UNITS
    );
}

#[allow(clippy::too_many_arguments)]
fn render_room_with_near_clip(
    ctx: &RenderContext,
    rel_map: &str,
    room_code: &str,
    stage_prefix: &str,
    room_no: u16,
    eye: glam::Vec3,
    target: glam::Vec3,
    fov_y_rad: f32,
    near_clip_mm: f32,
    out_png: &str,
) -> Vec<u8> {
    use crate::assets::{load_map_for_quality_from_roots, MapTierAssets};

    let (draw_env, is_night) = resolve_room_draw_env_and_night_mode(
        stage_prefix,
        room_no,
        room_code,
        false,
        ScenarioKind::LetterFromSilentHeaven,
        LightingProfile::Ps2Authentic,
    );
    let draw_env = draw_env.expect("retail DrawEnvData");
    let clear_rgba =
        draw_env.effective_clear_color_rgba(is_night, false, is_fog_room_stage_code(room_code));
    ctx.set_room_clear_color(is_night, Some(clear_rgba));

    let map = load_map_for_quality_from_roots(rel_map, room_code, WorldTextureQuality::OriginalPs2)
        .expect("load retail map");
    let assets = MapTierAssets::from_map(ctx, map);

    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let far_clip = draw_env.effective_far_clip_mm(false);
    let (proj, inv_proj) = ctx.perspective_projection(fov_y_rad, near_clip_mm, far_clip);
    ctx.update_camera(proj * view, inv_proj, eye);

    let mut spot = SpotlightUniforms::default();
    spot.set_draw_env_constants(&draw_env, 0.0, 0.0, is_night, LightingProfile::Ps2Authentic);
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
            extended_observation_deck_range: false,
            is_night_time_of_day: is_night,
        },
        ScenarioKind::LetterFromSilentHeaven,
        false,
    );
    let fog_u = FogUniforms::from_room_evaluation(&fog_eval, FogQuality::ClassicPs2, false);
    ctx.update_fog(&fog_u);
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
fn test_sh2_522_hp25_near_clip_and_cutaway_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/hp/hp25.map").exists()
        || !resolver.data_dir.join("bg/ob/ob01.map").exists()
        || !resolver.data_dir.join("bg/ps/ps189.map").exists()
    {
        eprintln!("[SH2-522] Skipping visual proof: retail maps not available");
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("[SH2-522] Skipping headless GPU test (no adapter)");
        return;
    };

    // 1. `hp25` exact telemetry pose: before (25.0 mm) vs after (100.0 mm `effective_clip_near`).
    let hp25_env = lookup_draw_env("HP", 25).expect("HP 25 DrawEnvData");
    assert_eq!(hp25_env.effective_clip_near(), 100.0);
    let hp25_eye = glam::Vec3::new(-100_138.12, -1_628.530_5, -19_523.99);
    // Target James's elevator standing position `[-100300, 0, -20250]` (matching live retail aim).
    let hp25_target = glam::Vec3::new(-100_300.0, -400.0, -20_250.0);
    let ps2_fov_y = 2.0 * (224.0_f32 / 448.0_f32).atan();

    let hp25_before = render_room_with_near_clip(
        &ctx,
        "bg/hp/hp25.map",
        "hp25",
        "HP",
        25,
        hp25_eye,
        hp25_target,
        ps2_fov_y,
        STANDARD_NEAR_CLIP_UNITS,
        "sh2_522_hp25_before_25mm.png",
    );
    let hp25_after = render_room_with_near_clip(
        &ctx,
        "bg/hp/hp25.map",
        "hp25",
        "HP",
        25,
        hp25_eye,
        hp25_target,
        ps2_fov_y,
        hp25_env.effective_clip_near(),
        "sh2_522_hp25_after_100mm.png",
    );
    let diff_px = count_diff_pixels_gt(&hp25_before, &hp25_after, 4);
    assert!(
        diff_px > 10_000,
        "100.0 mm near-clip must clear the hp25 elevator foreground wall (diff_px={diff_px})"
    );
    assert!(hp25_after.iter().any(|&b| b > 20));

    // 2. `ob01` (`500.0 mm` `effective_clip_near`) sanity render.
    let ob01_env = lookup_draw_env("OB", 0).expect("OB 0 DrawEnvData");
    assert_eq!(ob01_env.effective_clip_near(), 500.0);
    let ob01_rgba = render_room_with_near_clip(
        &ctx,
        "bg/ob/ob01.map",
        "ob01",
        "OB",
        1,
        glam::Vec3::new(22_500.0, -1_700.0, -13_500.0),
        glam::Vec3::new(20_766.0, -900.0, -15_325.0),
        45.0_f32.to_radians(),
        ob01_env.effective_clip_near(),
        "sh2_522_ob01_500mm_sanity.png",
    );
    assert!(ob01_rgba.iter().any(|&b| b > 20));

    // 3. `ps189` (`2.0 mm` `effective_clip_near`) sanity render (Eddie Meat Locker room center
    //    around `(100_000, -1_450, -100_000)`).
    let ps189_env = lookup_draw_env("PS", 189).expect("PS 189 DrawEnvData");
    assert_eq!(ps189_env.effective_clip_near(), 2.0);
    let ps189_rgba = render_room_with_near_clip(
        &ctx,
        "bg/ps/ps189.map",
        "ps189",
        "PS",
        189,
        glam::Vec3::new(100_000.0, -1_500.0, -103_800.0),
        glam::Vec3::new(100_000.0, -1_100.0, -99_500.0),
        45.0_f32.to_radians(),
        ps189_env.effective_clip_near(),
        "sh2_522_ps189_2mm_sanity.png",
    );
    assert!(ps189_rgba.iter().any(|&b| b > 20));

    // 4. `hsp_p_h_elevator` Hospital Normal Elevator cutaway + `carsol.tex` cursor render.
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let mut cache = CutawayLruCache::default();
    let flags = EventFlags::new();
    let puzzle = PuzzleState::default();
    let mut overlay = CutawayOverlayEngine::new();
    overlay.set_picture(Some("hsp_p_h_elevator"), &flags);
    let quads = overlay.evaluate_frame(&flags, &puzzle, 1, 1).to_vec();
    let mut rast = TextRasterizer::new(1280, 720);
    let xf = render_cutaway_frame_into_rasterizer(
        &mut rast,
        &mut cache,
        "hsp_p_h_elevator",
        CutawayQuality::OriginalPs2,
        CutawayAspectMode::Fit4x3Pillarbox,
        &quads,
    );
    let rect = CutawayCursorRect {
        offset_x: xf.offset_x,
        offset_y: xf.offset_y,
        draw_width: xf.draw_width,
        draw_height: xf.draw_height,
    };
    let carsol = loader.load_texture(sh2_ui::CARSOL_TEX_PATH).ok();
    let carsol_ref = carsol
        .as_ref()
        .map(|t| (t.rgba.as_slice(), t.width, t.height));
    let panel =
        MultiFloorElevatorPanel::new(ElevatorKind::HospitalNormal, ElevatorFloor::Floor1, true);
    if should_render_cutaway_cursor(true, true, true, 0.0) {
        draw_elevator_panel_hud(&panel, carsol_ref, Some(rect), &mut rast);
    }
    assert!(rast.pixels.iter().any(|&b| b > 30));
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_522_hsp_p_h_elevator_cutaway.png",
        &rast.pixels,
        1280,
        720,
    );
}
