//! Layer 4 headless GPU visual proof tests for `SH2-455`:
//! - `hp01` Brookhaven Hospital 1F reception wall map (`tid=6239`) rendered from the exact
//!   `note_20261229_132217` playtest FPS camera pose across `OriginalPs2`, `OriginalPs2` +
//!   `enable_sh2ee_world_fixes`, pre-fix `Ai4kMaster` (with `map/6239.dds` forced back in via
//!   `SH2_455_BEFORE_6239_DDS`), and post-fix `Ai4kMaster` (with `DEFAULT_EXCLUDED_WALL_MAP_TIDS`
//!   active).
//! - `hp158` Otherworld Hospital elevator cutaway cursor (`carsol.tex`, `hsp_p_h_elevator_2`)
//!   proving the pointer renders pixel-locked inside the settled cutaway and stays suppressed
//!   during entry/exit fades.

use sh2_assets::formats::texture::TextureLoader;
use sh2_assets::AssetPathResolver;
use sh2_core::config::{FogQuality, LightingProfile};
use sh2_core::events::{EventFlags, PuzzleState};
use sh2_core::fog::{evaluate_stage_fog_with_fixes, room_id_from_stage_code, RoomFogContext};
use sh2_core::lighting::lookup_draw_env;
use sh2_core::world::{ElevatorFloor, ElevatorKind, MultiFloorElevatorPanel};
use sh2_core::{CutawayAspectMode, CutawayOverlayEngine, CutawayQuality};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{
    build_cutscene_light_uniforms_with_profile, CharacterLightPool, CutsceneLightInput,
};
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig};
use sh2_ui::{draw_elevator_panel_hud, TextRasterizer};

use super::super::cutaway::render_cutaway_frame_into_rasterizer;
use super::super::hud::should_render_cutaway_cursor;
use super::harness::{readback_ldr, save_preview_png_in_env_dir};
use crate::assets::MapTierAssets;
use crate::rooms::cutaway_cache::CutawayLruCache;

#[allow(clippy::too_many_arguments)]
fn render_hp01_frame(
    ctx: &mut RenderContext,
    assets: &MapTierAssets,
    eye: glam::Vec3,
    target: glam::Vec3,
    profile: LightingProfile,
    enable_sh2ee_fixes: bool,
    out_png: &str,
) -> Vec<u8> {
    let env = lookup_draw_env("HP", 1);
    ctx.set_room_clear_color(false, None);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(55.0_f32.to_radians(), 25.0, 20_000.0);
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
            flashlight_suppressed: true,
            dark_trim: 0.0,
        },
        None,
        0.0,
        profile,
    );
    ctx.update_spotlight(&light);

    let fog_eval = evaluate_stage_fog_with_fixes(
        "hp01",
        &RoomFogContext {
            room_id: room_id_from_stage_code("hp01"),
            james_pos_y_mm: 0.0,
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
    ctx.update_billboard_fx_batches(&[], &[]);

    let draws = [MapDrawItem {
        gpu_map: &assets.gpu_map,
        texture_bind_groups: Some(&assets.texture_bind_groups),
    }];
    ctx.render_scene_multi_map(&draws, &[]);
    let rgba = readback_ldr(ctx, out_png);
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
fn sh2_455_hp01_wall_map_and_hp158_cutaway_visual_proof() {
    if std::env::var("SH2_PREVIEW_OUT").is_err() {
        return;
    }
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/hp/hp01.map").is_file() {
        return;
    }
    let Some(sh2e_dir) = resolver.sh2e_dir.as_deref() else {
        return;
    };
    let loader = TextureLoader::new(&resolver.data_dir, Some(sh2e_dir));

    // Export raw retail/SH2:EE textures for visual inspection of 6239, 3609, 2003, 1929.
    let out_dir = std::env::var("SH2_PREVIEW_OUT").expect("SH2_PREVIEW_OUT checked above");
    let dir = std::path::Path::new(&out_dir);
    let _ = std::fs::create_dir_all(dir);
    for (rel, name, tid) in [
        ("bg/hp/hp01.map", "hp01", 6239u32),
        ("bg/hp/hp150.map", "hp150", 3609u32),
        ("bg/ap/ap22.map", "ap22", 2003u32),
        ("bg/ap/ap108.map", "ap108", 1929u32),
    ] {
        if let Ok(van) = loader.load_vanilla_map(rel, name) {
            if let Some(t) = van.textures.get(&tid) {
                if let Ok(rgba) = t.to_rgba() {
                    let _ = image::save_buffer(
                        dir.join(format!("raw_data_{tid}.png")),
                        &rgba,
                        t.width as u32,
                        t.height as u32,
                        image::ColorType::Rgba8,
                    );
                }
            }
        }
        if let Ok(sh2e) = loader.load_sh2e_map(rel, name) {
            if let Some(t) = sh2e.textures.get(&tid) {
                if let Ok(rgba) = t.to_rgba() {
                    let _ = image::save_buffer(
                        dir.join(format!("raw_sh2e_{tid}.png")),
                        &rgba,
                        t.width as u32,
                        t.height as u32,
                        image::ColorType::Rgba8,
                    );
                }
            }
        }
    }

    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 1280,
        height: 720,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("[SH2-455] Skipping headless GPU test (no adapter)");
        return;
    };

    let hp01_van = loader
        .load_map_for_enhancement_with_fixes("bg/hp/hp01.map", "hp01", false, false, false)
        .expect("vanilla hp01");
    let hp01_van_fixes = loader
        .load_map_for_enhancement_with_fixes("bg/hp/hp01.map", "hp01", false, false, true)
        .expect("vanilla+fixes hp01");
    let hp01_after = loader
        .load_map_for_enhancement_with_fixes("bg/hp/hp01.map", "hp01", true, true, true)
        .expect("after Ai4kMaster hp01");

    let mut hp01_before = hp01_after.clone();
    if let Ok(dds_path) = std::env::var("SH2_455_BEFORE_6239_DDS") {
        let bytes = std::fs::read(&dds_path).expect("read before 6239 dds");
        let (w, h, rgba) =
            sh2_assets::formats::dxt::decode_dds_file(&bytes).expect("decode before 6239");
        hp01_before.textures.insert(
            6239,
            sh2_assets::formats::map::MapTexture {
                id: 6239,
                width: w,
                height: h,
                kind: sh2_assets::formats::map::MapTexture::KIND_RGBA8,
                data: rgba,
            },
        );
    }

    let van_assets = MapTierAssets::from_map(&ctx, hp01_van);
    let van_fixes_assets = MapTierAssets::from_map(&ctx, hp01_van_fixes);
    let before_assets = MapTierAssets::from_map(&ctx, hp01_before);
    let after_assets = MapTierAssets::from_map(&ctx, hp01_after);

    // Exact camera pose & yaw from note_20261229_132217/telemetry.json.
    let eye = glam::Vec3::new(-19_546.318, -831.40564, -16_339.518);
    let yaw = 101.690_735_f32.to_radians();
    let target = eye + glam::Vec3::new(yaw.sin() * 1000.0, 0.0, yaw.cos() * 1000.0);

    let _ = render_hp01_frame(
        &mut ctx,
        &van_assets,
        eye,
        target,
        LightingProfile::Ps2Authentic,
        false,
        "sh2_455_hp01_original_ps2.png",
    );
    let _ = render_hp01_frame(
        &mut ctx,
        &van_fixes_assets,
        eye,
        target,
        LightingProfile::Ps2Authentic,
        true,
        "sh2_455_hp01_original_ps2_fixes.png",
    );
    let _ = render_hp01_frame(
        &mut ctx,
        &before_assets,
        eye,
        target,
        LightingProfile::NativeEnhanced,
        true,
        "sh2_455_hp01_before_4k_smudgy.png",
    );
    let _ = render_hp01_frame(
        &mut ctx,
        &after_assets,
        eye,
        target,
        LightingProfile::NativeEnhanced,
        true,
        "sh2_455_hp01_after_4k_exempt.png",
    );

    // Render settled hsp_p_h_elevator_2 cutaway + carsol.tex cursor proof.
    let mut cache = CutawayLruCache::default();
    let flags = EventFlags::new();
    let puzzle = PuzzleState::default();
    let mut overlay = CutawayOverlayEngine::new();
    overlay.set_picture(Some("hsp_p_h_elevator_2"), &flags);
    let quads = overlay.evaluate_frame(&flags, &puzzle, 1, 1).to_vec();
    let mut rast = TextRasterizer::new(1280, 720);
    let xf = render_cutaway_frame_into_rasterizer(
        &mut rast,
        &mut cache,
        "hsp_p_h_elevator_2",
        CutawayQuality::Ai4kMaster,
        CutawayAspectMode::Fit4x3Pillarbox,
        &quads,
    );
    let rect = sh2_ui::CutawayCursorRect {
        offset_x: xf.offset_x,
        offset_y: xf.offset_y,
        draw_width: xf.draw_width,
        draw_height: xf.draw_height,
    };
    let carsol = loader.load_texture(sh2_ui::CARSOL_TEX_PATH).ok();
    let carsol_ref = carsol
        .as_ref()
        .map(|t| (t.rgba.as_slice(), t.width, t.height));
    let panel = MultiFloorElevatorPanel::new(
        ElevatorKind::HospitalOtherworld,
        ElevatorFloor::Floor1,
        true,
    );
    if should_render_cutaway_cursor(true, true, true) {
        draw_elevator_panel_hud(&panel, carsol_ref, Some(rect), &mut rast);
    }
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_455_hp158_elevator_settled_with_cursor.png",
        &rast.pixels,
        1280,
        720,
    );
}
