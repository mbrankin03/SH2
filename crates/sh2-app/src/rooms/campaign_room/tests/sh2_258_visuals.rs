//! Layer 4 offscreen visual & integration tests for **SH2-258**:
//! - Room 208 (`ap42`) `b_clo.mdl` (`0x0422`) alpha-cutout hands (`OPAQUE[4]` `1432.dds`) +
//!   animated `bone[2]`/`bone[3]` Z-rotations from `PZ_CLOCK` (`sh2pc.exe` `0x0059bd25..0x0059be2b`).
//! - Wood Side 2F (`ap50`) live `room_id` resolution & Paper Map red player arrow projection.

use super::harness::{readback_ldr, save_preview_png_in_env_dir};
use crate::assets::load_character_asset;
use crate::ingame_menus::resolve_live_map_room_id;
use crate::rooms::campaign_room::props::CampaignStagePropCache;
use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::campaign::evaluate_stage_model_props;
use sh2_core::config::WorldTextureQuality;
use sh2_core::events::stages_act1::act1_clock_bone_z_angles_rad;
use sh2_core::events::{EventFlags, PuzzleState, PZ_CLOCK};
use sh2_renderer::{RenderContext, RendererConfig};
use sh2_ui::map::{
    chizu_current_position_check, chizu_select, draw_paper_map, map_spec, PaperMapPlayerState,
    PaperMapTextures, PaperMapViewer, CHIZU_CURSOR_TEX_PATH,
};
use sh2_ui::TextRasterizer;

#[test]
fn sh2_258_ap42_b_clo_cutout_hands_and_bone_animation_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("chr/item/b_clo.mdl").exists() {
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 480,
        ..Default::default()
    }) else {
        return;
    };

    // 1. Verify `load_character_asset` retains `model.textures` through `compile_skeletal_mesh`
    //    so `b_clo.mdl` `OPAQUE[4]` (`1432.dds` clock hands) enters the alpha-cutout pass.
    let asset = load_character_asset(
        &ctx,
        "data/chr/item/b_clo.mdl",
        &["data/chr/item/b_clo.mdl"],
        &[],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load retail data/chr/item/b_clo.mdl");
    let cutout_count = asset
        .gpu_mesh
        .primitives
        .iter()
        .filter(|p| p.is_transparent)
        .count();
    assert!(
        cutout_count >= 1,
        "b_clo.mdl must classify alpha-cutout clock hands (OPAQUE[4] / 1432.dds) as transparent/cutout"
    );

    // 2. Spawn Room 208 (`0x18`) props via `CampaignStagePropCache`, animate `b_clo.mdl` hands
    //    at 9:10 (`0x8980`) vs 3:00 (`0x2d00`), and render a close-up visual proof PNG of the dial.
    let flags = EventFlags::new();
    let spawns = evaluate_stage_model_props(7, &flags);
    let clock_spawn = spawns
        .iter()
        .find(|s| s.kind == 0x0422)
        .expect("Stage 7 Room 208 must spawn b_clo.mdl (0x0422)");

    let mut prop_cache = CampaignStagePropCache::new();
    prop_cache.sync_active_props(&ctx, &[*clock_spawn], WorldTextureQuality::OriginalPs2);

    let mut puzzle = PuzzleState::new();
    puzzle.write_u16(PZ_CLOCK, 0x8980); // 9:10
    let angles_910 = act1_clock_bone_z_angles_rad(&puzzle);
    prop_cache.evaluate_transforms_with_clock(Some(angles_910));

    let pos = glam::Vec3::from_array(clock_spawn.position_mm);
    // Dial center is at Y = -842.5 mm (`b_clo.mdl` bone[2]/[3]); camera views front face.
    let target = pos + glam::Vec3::new(0.0, -842.5, 0.0);
    let eye = target + glam::Vec3::new(0.0, -40.0, -750.0);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(40.0_f32.to_radians(), 20.0, 10_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    ctx.set_room_clear_color(false, None);

    let dir = (target - eye).normalize();
    let light = sh2_renderer::light::SpotlightUniforms {
        position: [eye.x, eye.y, eye.z, 1.0],
        direction_inner: [dir.x, dir.y, dir.z, 0.85],
        color_outer: [1.0, 0.96, 0.90, 0.65],
        ambient_tint: [0.35, 0.33, 0.30, 1.0],
        ..Default::default()
    };
    ctx.update_spotlight(&light);

    let skin_910 = {
        let mut items = Vec::new();
        prop_cache.collect_draw_items(&mut items);
        assert_eq!(items.len(), 1);
        let skin = items[0].1.to_vec();
        ctx.render_scene_multi_map(&[], &items);
        skin
    };
    // Verify `T(pos) * Rz(angle) * R_bind` (`sh2pc.exe` `0x0054fd50`) keeps `bone[2]` (minute hand)
    // purely in the clock-face XY plane with zero out-of-plane Z-tilt (`|m[2][0]|, |m[2][1]| < 1e-4`).
    assert!(
        skin_910[2][2][0].abs() < 1e-4 && skin_910[2][2][1].abs() < 1e-4,
        "b_clo.mdl bone[2] (minute hand) must have zero out-of-plane Z-tilt, got row2={:?}",
        skin_910[2][2]
    );
    let rgba_910 = readback_ldr(&ctx, "SH2-258 b_clo 9:10");
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_258_ap42_clock_hands.png",
        &rgba_910,
        640,
        480,
    );

    // Re-evaluate at 3:00 (`0x2d00`) and verify bone[2] & bone[3] skin matrices change.
    puzzle.write_u16(PZ_CLOCK, 0x2d00);
    let angles_300 = act1_clock_bone_z_angles_rad(&puzzle);
    prop_cache.evaluate_transforms_with_clock(Some(angles_300));
    let mut items = Vec::new();
    prop_cache.collect_draw_items(&mut items);
    let skin_300 = items[0].1.to_vec();
    assert_ne!(
        skin_910[2], skin_300[2],
        "b_clo.mdl bone[2] (minute hand) skin matrix must rotate with PZ_CLOCK"
    );
    assert_ne!(
        skin_910[3], skin_300[3],
        "b_clo.mdl bone[3] (hour hand) skin matrix must rotate with PZ_CLOCK"
    );
}

#[test]
fn sh2_258_ap50_woodside_2f_map_resolves_live_room_id_and_renders_arrow() {
    // Playtest 2026-12-06 `ap50` door coordinate: XYZ(-119575, -5, 11265) in Stage 7.
    let pos = [-119_575.0_f32, -5.0, 11_265.0];
    let room_id = resolve_live_map_room_id(7, pos, false);
    assert_ne!(
        room_id, 0,
        "Stage 7 ap50 must resolve a live non-zero room_id"
    );

    let mut flags = EventFlags::new();
    flags.set(25, true); // Own Apartments map
    let map_id = chizu_select(room_id, pos, &flags);
    assert_eq!(
        map_id, 5,
        "Stage 7 ap50 must select Wood Side 2F map (ID 5)"
    );
    let pos_ps2 = chizu_current_position_check(room_id, map_id, pos, &flags);
    assert!(
        pos_ps2.0.is_finite() && pos_ps2.1.is_finite() && (pos_ps2.0 != 0.0 || pos_ps2.1 != 0.0),
        "Wood Side 2F (map {map_id}, room_id={room_id:#x}) must project James's live player arrow, got {pos_ps2:?}"
    );

    // Render Wood Side 2F map overlay with retail map sheet + player arrow cursor.
    let resolver = AssetPathResolver::resolve();
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let spec = map_spec(map_id).expect("Wood Side 2F map spec 5");
    let sheet = loader
        .load_texture_for_quality(spec.base_tex_path, false, false)
        .ok();
    let marks = loader
        .load_texture_for_quality(spec.mark_tex_path, false, false)
        .ok();
    let cursor = loader
        .load_texture_for_quality(CHIZU_CURSOR_TEX_PATH, false, false)
        .ok();
    let textures = PaperMapTextures {
        sheet_rgba: sheet
            .as_ref()
            .map(|t| (t.rgba.as_slice(), t.width, t.height)),
        mark_atlas_rgba: marks
            .as_ref()
            .map(|t| (t.rgba.as_slice(), t.width, t.height)),
        cursor_rgba: cursor
            .as_ref()
            .map(|t| (t.rgba.as_slice(), t.width, t.height)),
    };

    let mut viewer = PaperMapViewer::default();
    viewer.open(map_id, false);
    let mut raster = TextRasterizer::new(640, 480);
    let player_state = PaperMapPlayerState {
        room_id,
        pos_ps2,
        yaw_rad: 0.0,
    };
    draw_paper_map(&viewer, &flags, player_state, textures, &mut raster);
    let non_zero = raster
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] > 0)
        .count();
    assert!(
        non_zero > 0,
        "2F paper map with player arrow must render non-empty pixels"
    );
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_258_ap50_2f_map_arrow.png",
        &raster.pixels,
        640,
        480,
    );
}
