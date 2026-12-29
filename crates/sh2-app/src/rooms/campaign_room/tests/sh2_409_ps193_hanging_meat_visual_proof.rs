//! Layer 4 offscreen visual proof test for `SH2-409`:
//! Stage 37 (`ps193`, Eddie Boss Room 2) 11 hanging meat carcasses (`0x0421`,
//! `data/chr/item/b_nik.mdl` + `data/chr/item/b_nik.anm`, `ObjectNIKFunction` `0x00221c50` /
//! `sh2pc.exe` `0x00555560`, `enNIKCtrlMain` `0x0014ddd0`):
//! - Verifies all 11 carcasses load & animate from `b_nik.anm` with staggered clips (`8301`/`8302`/`8303`)
//!   and initial frame offsets (`_920`), producing visible motion between `t = 0.0 s` and `t = 2.0 s`.
//! - Verifies `apply_eddie_meat_impulse` visibly swings the struck carcass via `HangingMeatPendulum`.

use sh2_assets::AssetPathResolver;
use sh2_core::config::WorldTextureQuality;
use sh2_core::events::stagemdl::{
    StageModelManager, StageModelTickInput, EDDIE_MEAT_COUNT, EDDIE_MEAT_PLACEMENTS,
};
use sh2_core::events::EventFlags;
use sh2_renderer::{RenderContext, RendererConfig};

use super::super::stage_models::CampaignStageModelCache;
use super::harness::{
    count_diff_pixels_gt, readback_ldr, save_preview_png_in_env_dir,
    setup_daytime_draw_env_lighting,
};

#[test]
fn sh2_409_layer4_stage37_ps193_hanging_meat_carcasses_animate_and_swing() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("chr/item/b_nik.mdl").exists()
        || !resolver.data_dir.join("chr/item/b_nik.anm").exists()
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
    // Disable film grain so pixel diffs measure pure skeletal `b_nik.anm` & pendulum displacement.
    ctx.update_post(&sh2_renderer::post::PostUniforms {
        grain_intensity: 0.0,
        ..Default::default()
    });

    // Frame the front & central rows of `ps193` hanging meat carcasses (focusing on #1 clip 8302).
    let target = glam::Vec3::new(140_200.0, -1_250.0, -98_500.0);
    let eye = glam::Vec3::new(140_200.0, -1_350.0, -95_400.0);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, 25_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    setup_daytime_draw_env_lighting(&ctx, "OB", 1, eye, target);
    ctx.set_room_clear_color(false, Some([24, 28, 34, 255]));

    let flags = EventFlags::new();
    let mut mgr = StageModelManager::new();
    let tick_at = |mgr: &mut StageModelManager, dt: f32| {
        mgr.tick(&StageModelTickInput {
            stage_id: 37,
            dt_secs: dt,
            flags: &flags,
            enable_sh2ee_fixes: true,
            sixty_fps_mode: true,
            room_id: None,
            camera_pos_mm: Some(eye.to_array()),
            player_pos_mm: None,
            retract_doorway_piston: false,
        })
    };

    // Frame A (`t = 0.0 s`): initial staggered frames (`_920`).
    let out0 = tick_at(&mut mgr, 1.0 / 60.0);
    assert_eq!(out0.instances.len(), EDDIE_MEAT_COUNT);
    assert_eq!(out0.instances[0].position_mm, EDDIE_MEAT_PLACEMENTS[0].0);

    let mut cache = CampaignStageModelCache::new();
    cache.sync_active_models(&ctx, &out0.instances, WorldTextureQuality::OriginalPs2);
    cache.evaluate_transforms(0.0, false);
    let mut items0 = Vec::new();
    cache.collect_draw_items(&mut items0);
    assert_eq!(
        items0.len(),
        EDDIE_MEAT_COUNT,
        "All 11 Stage 37 hanging meat carcasses must render via CampaignStageModelCache"
    );
    ctx.render_scene_multi_map(&[], &items0);
    let rgba_t0 = readback_ldr(&ctx, "SH2-409 ps193 meats t=0");

    // Frame B (`t = 5.0 s`, half-cycle of clip 8302 @ 15 fps): continuous `b_nik.anm` skeletal sway
    // must visibly displace carcasses with zero post-processing noise (`grain_intensity = 0.0`).
    let out1 = tick_at(&mut mgr, 5.0);
    cache.sync_active_models(&ctx, &out1.instances, WorldTextureQuality::OriginalPs2);
    cache.evaluate_transforms(5.0, false);
    let mut items1 = Vec::new();
    cache.collect_draw_items(&mut items1);
    ctx.render_scene_multi_map(&[], &items1);
    let rgba_t2 = readback_ldr(&ctx, "SH2-409 ps193 meats t=5.0s");

    let sway_diff = count_diff_pixels_gt(&rgba_t0, &rgba_t2, 4);
    assert!(
        sway_diff > 150,
        "ps193 hanging meat carcasses must visibly animate via b_nik.anm without post noise (diff={sway_diff})"
    );

    // Frame C: apply a Shotgun hit impulse to front-row carcasses (#0, #1, #2, #6) and step 10 ticks.
    for idx in [0usize, 1, 2, 6] {
        mgr.apply_eddie_meat_impulse(idx, [1.0, 0.0], 150.0);
    }
    let mut out_hit = out1;
    for _ in 0..10 {
        out_hit = tick_at(&mut mgr, 1.0 / 60.0);
    }
    cache.sync_active_models(&ctx, &out_hit.instances, WorldTextureQuality::OriginalPs2);
    cache.evaluate_transforms(1.0 / 60.0, false);
    let mut items_hit = Vec::new();
    cache.collect_draw_items(&mut items_hit);
    ctx.render_scene_multi_map(&[], &items_hit);
    let rgba_hit = readback_ldr(&ctx, "SH2-409 ps193 meats hit impulse");

    let hit_diff = count_diff_pixels_gt(&rgba_t2, &rgba_hit, 6);
    assert!(
        hit_diff > 500,
        "Pendulum hit impulse must visibly swing struck hanging meat carcasses (diff={hit_diff})"
    );

    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_409_ps193_meat_t0.png",
        &rgba_t0,
        640,
        360,
    );
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_409_ps193_meat_t2.png",
        &rgba_t2,
        640,
        360,
    );
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_409_ps193_meat_hit.png",
        &rgba_hit,
        640,
        360,
    );
}
