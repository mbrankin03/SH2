//! Layer 4 offscreen visual proof tests for `SH2-395`:
//! 1. Stage 20 Maria Resting Room S3 (`0x0106`, `data/chr/mar/hhh_mar.mdl` +
//!    `data/demo/mar_hagureru/hhh_mar.anm`, `anim_id = 0x0d49`, `p_hhh_mar_anim[1]` `0x006e754c`):
//!    verifies `CampaignStageModelCache::evaluate_transforms` evaluates the resting skeletal pose
//!    rather than rendering a T-pose.
//! 2. Stage 34 Labyrinth Rotating Cube (`0x0522`, `cub.mdl`), Elevator Gate (`0x0530`, `b_ell.mdl`),
//!    and Spinning Fan (`0x0523`, `fan.mdl`): verifies retail `.mdl` loading, Stage 34 routing,
//!    and per-bone / root rotation transforms in `CampaignStageModelCache`.

use sh2_assets::AssetPathResolver;
use sh2_core::config::WorldTextureQuality;
use sh2_core::events::stagemdl::{
    StageModelManager, StageModelTickInput, FLAG_MARIA_RESTING_ROOM_S3, LABYRINTH_CUBE_POS_MM,
    MARIA_ROOM_S3_POS_MM,
};
use sh2_core::events::EventFlags;
use sh2_renderer::{RenderContext, RendererConfig};

use super::super::stage_models::CampaignStageModelCache;
use super::harness::{
    count_diff_pixels_gt, readback_ldr, save_preview_png_in_env_dir,
    setup_daytime_draw_env_lighting,
};

#[test]
fn sh2_395_layer4_maria_room_s3_evaluates_0x0d49_pose_not_tpose() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("chr/mar/hhh_mar.mdl").exists()
        || !resolver
            .data_dir
            .join("demo/mar_hagureru/hhh_mar.anm")
            .exists()
    {
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };

    let target = glam::Vec3::new(
        MARIA_ROOM_S3_POS_MM[0],
        MARIA_ROOM_S3_POS_MM[1] - 900.0,
        MARIA_ROOM_S3_POS_MM[2],
    );
    let eye = target + glam::Vec3::new(-1_200.0, -700.0, -1_800.0);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, 25_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    setup_daytime_draw_env_lighting(&ctx, "HP", 89, eye, target);
    ctx.set_room_clear_color(false, Some([30, 36, 46, 255]));

    let mut flags = EventFlags::new();
    flags.set(FLAG_MARIA_RESTING_ROOM_S3, true);
    let mut mgr = StageModelManager::new();
    let out = mgr.tick(&StageModelTickInput {
        stage_id: 20,
        dt_secs: 1.0 / 60.0,
        flags: &flags,
        enable_sh2ee_fixes: true,
        sixty_fps_mode: true,
        room_id: None,
        camera_pos_mm: None,
        player_pos_mm: None,
        retract_doorway_piston: false,
    });
    assert_eq!(out.instances.len(), 1);

    // Verify Stage 20 Maria (`0x0106`) is owned by `evaluate_stage_room_npcs` so the
    // `effects.rs` NPC-ownership dedup filter drops `0x0106` from `campaign_stage_models`
    // and never double-renders Maria in live gameplay.
    let active_npcs = sh2_core::campaign::evaluate_stage_room_npcs(20, &flags);
    assert!(active_npcs.iter().any(|n| n.chara_kind == 0x0106));
    let deduped: Vec<_> = out
        .instances
        .iter()
        .filter(|m| !active_npcs.iter().any(|n| n.chara_kind == m.model_kind_id))
        .collect();
    assert!(
        deduped.is_empty(),
        "Stage 20 Maria 0x0106 must not be rendered by both campaign_npcs and campaign_stage_models"
    );

    // 1. T-pose reference (same model with `anim_id = None`).
    let mut tpose_models = out.instances.clone();
    tpose_models[0].anim_id = None;
    let mut cache_tpose = CampaignStageModelCache::new();
    cache_tpose.sync_active_models(&ctx, &tpose_models, WorldTextureQuality::OriginalPs2);
    cache_tpose.evaluate_transforms(0.5, false);
    let mut tpose_items = Vec::new();
    cache_tpose.collect_draw_items(&mut tpose_items);
    assert_eq!(tpose_items.len(), 1);
    ctx.render_scene_multi_map(&[], &tpose_items);
    let tpose_rgba = readback_ldr(&ctx, "SH2-395 Maria T-Pose");

    // 2. Animated `0x0d49` resting pose via `CampaignStageModelCache`.
    let mut cache_anim = CampaignStageModelCache::new();
    cache_anim.sync_active_models(&ctx, &out.instances, WorldTextureQuality::OriginalPs2);
    cache_anim.evaluate_transforms(0.5, false);
    let mut anim_items = Vec::new();
    cache_anim.collect_draw_items(&mut anim_items);
    assert_eq!(anim_items.len(), 1);
    ctx.render_scene_multi_map(&[], &anim_items);
    let anim_rgba = readback_ldr(&ctx, "SH2-395 Maria 0x0d49");

    let diff = count_diff_pixels_gt(&tpose_rgba, &anim_rgba, 8);
    assert!(
        diff > 2_000,
        "Maria Room S3 0x0d49 pose must visibly differ from T-pose (diff={diff})"
    );
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_395_maria_s3_0x0d49.png",
        &anim_rgba,
        640,
        360,
    );
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_395_maria_s3_tpose.png",
        &tpose_rgba,
        640,
        360,
    );
}

#[test]
fn sh2_395_layer4_stage34_labyrinth_cube_cub_mdl_loads_and_rotates() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("chr/item/cub.mdl").exists()
        || !resolver.data_dir.join("chr/item/b_ell.mdl").exists()
        || !resolver.data_dir.join("chr/item/fan.mdl").exists()
    {
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };

    let target = glam::Vec3::from_array(LABYRINTH_CUBE_POS_MM);
    let eye = target + glam::Vec3::new(0.0, -900.0, 1_900.0);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, 25_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    setup_daytime_draw_env_lighting(&ctx, "PS", 97, eye, target);
    ctx.set_room_clear_color(false, Some([20, 23, 28, 255]));

    let flags = EventFlags::new();
    let mut mgr = StageModelManager::new();
    let _ = mgr.set_labyrinth_gate_open(true, true);

    // Render orientation (0, 0) vs (1, 1) on Stage 34 (`cub.mdl` + `b_ell.mdl` + `fan.mdl`).
    mgr.set_labyrinth_cube_orientation(0, 0);
    let out0 = mgr.tick(&StageModelTickInput {
        stage_id: 34,
        dt_secs: 0.5,
        flags: &flags,
        enable_sh2ee_fixes: true,
        sixty_fps_mode: true,
        room_id: None,
        camera_pos_mm: None,
        player_pos_mm: None,
        retract_doorway_piston: false,
    });
    assert_eq!(out0.instances.len(), 3);

    let mut cache = CampaignStageModelCache::new();
    cache.sync_active_models(&ctx, &out0.instances, WorldTextureQuality::OriginalPs2);
    cache.evaluate_transforms(0.5, false);
    let mut items0 = Vec::new();
    cache.collect_draw_items(&mut items0);
    assert_eq!(
        items0.len(),
        3,
        "Stage 34 must render cub.mdl, b_ell.mdl, and fan.mdl"
    );
    ctx.render_scene_multi_map(&[], &items0);
    let rgba0 = readback_ldr(&ctx, "SH2-395 Cube 0,0");

    mgr.set_labyrinth_cube_orientation(1, 1);
    let out1 = mgr.tick(&StageModelTickInput {
        stage_id: 34,
        dt_secs: 0.5,
        flags: &flags,
        enable_sh2ee_fixes: true,
        sixty_fps_mode: true,
        room_id: None,
        camera_pos_mm: None,
        player_pos_mm: None,
        retract_doorway_piston: false,
    });
    cache.sync_active_models(&ctx, &out1.instances, WorldTextureQuality::OriginalPs2);
    cache.evaluate_transforms(0.5, false);
    let mut items1 = Vec::new();
    cache.collect_draw_items(&mut items1);
    ctx.render_scene_multi_map(&[], &items1);
    let rgba1 = readback_ldr(&ctx, "SH2-395 Cube 1,1");

    let diff = count_diff_pixels_gt(&rgba0, &rgba1, 6);
    assert!(
        diff > 1_000,
        "Rotating Stage 34 Labyrinth Cube (`cub.mdl`) must visibly change rendered frame (diff={diff})"
    );
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_395_labyrinth_cube_0_0.png",
        &rgba0,
        640,
        360,
    );
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_395_labyrinth_cube_1_1.png",
        &rgba1,
        640,
        360,
    );
}
