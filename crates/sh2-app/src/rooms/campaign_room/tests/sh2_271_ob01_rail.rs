//! Layer 4 offscreen visual verification for `SH2-271`: Observation Deck (`ob01`) PS2 rail camera
//! (`ob01.cam` record `[1]`, `Stage_Data::glb_crd == 5`) framing James at the parking lot wall
//! `(20766.102, -24.062, -15325.021)` (yaw `-179.225°`).

use sh2_assets::AssetPathResolver;
use sh2_core::config::WorldTextureQuality;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig, SkeletalDrawItem};

use super::harness::{
    count_diff_pixels_gt, readback_ldr, save_preview_png_in_env_dir, setup_classic_ps2_fog,
    setup_daytime_draw_env_lighting,
};

#[test]
fn test_sh2_271_layer4_ob01_rail_camera_frames_james_offscreen_png() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ob/ob01.map").exists()
        || !resolver.data_dir.join("bg/ob/ob01.cam").exists()
        || !resolver.data_dir.join("chr/jms/lll_jms.mdl").exists()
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

    let map = crate::assets::load_map_for_quality_from_roots(
        "bg/ob/ob01.map",
        "ob01",
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load retail bg/ob/ob01.map");
    let map_assets = crate::assets::MapTierAssets::from_map(&ctx, map);

    let james = crate::assets::load_character_asset(
        &ctx,
        "James",
        &["data/chr/jms/lll_jms.mdl"],
        &["data/chr/jms/lll_jms.anm"],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load lll_jms.mdl");

    // Step authentic PS2 camera controller in Stage 3 (`ob01`, `glb_crd = 5`) at playtest pose.
    let james_pos = glam::Vec3::new(20_766.102, -24.062, -15_325.021);
    let james_yaw = -179.225_f32.to_radians();
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    assert!(sim.transition_stage_with_camera(
        3,
        "Observation Deck",
        Some("ob01"),
        james_pos,
        james_yaw,
        false,
    ));
    assert_eq!(sim.camera.stage_glb_crd(), 5);
    for _ in 0..120 {
        sim.camera.tick(james_pos, james_yaw, 0.0, 0.0);
    }
    assert_eq!(sim.camera.active_road_index, Some(1));

    let eye = sim.camera.curr_snapshot.eye;
    let target = sim.camera.curr_snapshot.target;
    let view = sim.camera.interpolated_view_matrix(1.0);
    let fov_y = sim.camera.interpolated_fov(1.0);
    let (proj, inv_proj) = ctx.perspective_projection(fov_y, 100.0, 45_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    setup_daytime_draw_env_lighting(&ctx, "OB", 1, eye, target);
    setup_classic_ps2_fog(&ctx, sh2_core::fog::R_OBSV_DECK_ID);

    let map_item = [MapDrawItem::new(
        map_assets.gpu_map.as_ref(),
        Some(&map_assets.texture_bind_groups),
    )];

    // 1. Render WITHOUT James.
    ctx.render_scene_multi_map(&map_item, &[]);
    let without_james = readback_ldr(&ctx, "SH2-271 Readback (no James)");

    // 2. Render WITH James at `(20766.102, -24.062, -15325.021)` yaw `-179.225°`.
    let world = glam::Mat4::from_translation(james_pos) * glam::Mat4::from_rotation_y(james_yaw);
    let row_major = world.transpose().to_cols_array_2d();
    let bone_count = james.model.bone_count.max(1);
    let bone_mats = vec![row_major; bone_count];
    let draw_items: [SkeletalDrawItem<'_>; 1] = [(
        &james.gpu_mesh,
        bone_mats.as_slice(),
        Some(james.texture_bind_groups.as_slice()),
    )];
    ctx.render_scene_multi_map(&map_item, &draw_items);
    let with_james = readback_ldr(&ctx, "SH2-271 Readback (with James)");

    let changed_pixels = count_diff_pixels_gt(&without_james, &with_james, 4);
    assert!(
        changed_pixels > 2_000,
        "ob01.cam [1] (cam_y={:.1} mm) must visibly frame James in the shot (changed_pixels={changed_pixels})",
        eye.y
    );

    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_271_ob01_rail.png",
        &with_james,
        640,
        360,
    );
}
