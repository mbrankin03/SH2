//! Layer 4 offscreen visual verification tests for Stage 4 Forest & Toluca Graveyard
//! (`SH2-198` Angela NPC, `SH2-199` Forest Pond Water, `SH2-200` Log Pile & NG+ Chainsaw).

use sh2_assets::AssetPathResolver;
use sh2_core::config::WorldTextureQuality;
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig};

use super::super::npcs::CampaignNpcAssetCache;
use super::super::props::CampaignStagePropCache;
use super::harness::{
    count_diff_pixels_gt, readback_ldr, save_preview_png_in_env_dir, setup_classic_ps2_fog,
    setup_daytime_draw_env_lighting,
};

/// SH2-198 / SH2-207 Layer 4: Renders real retail Toluca Graveyard (`bg/ca/ca11.map`) with real
/// retail Angela (`data/chr/agl/agl.mdl` + Stage 4 `EvRoomInit` `0x008e77d4`
/// `data/demo/haka_agl/agl.anm`) spawned via `CampaignNpcAssetCache` at
/// `STG4_ANGELA_POS_AFTER_DEMO` (`anim_id = 0x0f3e`, frames `64..=155`), verifying Angela is
/// visibly rendered upright against the gravestone and optionally writing a PNG snapshot to
/// `SH2_PREVIEW_OUT`.
#[test]
fn test_sh2_198_layer4_angela_rendered_in_toluca_graveyard_offscreen_png() {
    use sh2_core::campaign::evaluate_stage_room_npcs;
    use sh2_core::events::{EventFlags, STG4_ANGELA_POS_AFTER_DEMO, STG4_FLAG_ANGELA_MET};

    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ca/ca11.map").exists()
        || !resolver.data_dir.join("chr/agl/agl.mdl").exists()
        || !resolver.data_dir.join("demo/haka_agl/agl.anm").exists()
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

    let graveyard_room = sh2_core::campaign::resolve_outdoor_room_id(4, STG4_ANGELA_POS_AFTER_DEMO)
        .unwrap_or_else(|| "ca11".to_string());
    let graveyard_map_path = format!("bg/ca/{graveyard_room}.map");
    let map = crate::assets::load_map_for_quality_from_roots(
        &graveyard_map_path,
        &graveyard_room,
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load retail Toluca Graveyard .map");
    let map_assets = crate::assets::MapTierAssets::from_map(&ctx, map);

    // Camera positioned ~2.4m in front of Angela looking directly at her torso/head (`y - 1050 mm`).
    let eye = glam::Vec3::new(
        STG4_ANGELA_POS_AFTER_DEMO[0] - 800.0,
        STG4_ANGELA_POS_AFTER_DEMO[1] - 1_450.0,
        STG4_ANGELA_POS_AFTER_DEMO[2] - 2_200.0,
    );
    let target = glam::Vec3::new(
        STG4_ANGELA_POS_AFTER_DEMO[0],
        STG4_ANGELA_POS_AFTER_DEMO[1] - 1_050.0,
        STG4_ANGELA_POS_AFTER_DEMO[2],
    );
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, 45_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    setup_daytime_draw_env_lighting(&ctx, "CA", 11, eye, target);
    setup_classic_ps2_fog(&ctx, sh2_core::fog::R_FOREST_CEMETERY_ID);

    let map_item = [MapDrawItem::new(
        map_assets.gpu_map.as_ref(),
        Some(&map_assets.texture_bind_groups),
    )];

    // 1. Baseline render WITHOUT Angela.
    ctx.render_scene_multi_map(&map_item, &[]);
    let without_angela = readback_ldr(&ctx, "SH2-198 Readback");

    // 2. Render WITH Angela spawned via `evaluate_stage_room_npcs(4, &flags)` + `CampaignNpcAssetCache`.
    let mut flags = EventFlags::new();
    flags.set(STG4_FLAG_ANGELA_MET, true);
    let npcs = evaluate_stage_room_npcs(4, &flags);
    assert_eq!(npcs.len(), 1);

    let mut npc_cache = CampaignNpcAssetCache::new();
    npc_cache.sync_active_npcs(&ctx, &npcs, WorldTextureQuality::OriginalPs2);
    npc_cache.evaluate_skinning(0.5, false);

    let mut draw_items = Vec::new();
    npc_cache.collect_draw_items(&mut draw_items);
    assert_eq!(
        draw_items.len(),
        1,
        "Angela must produce 1 skinned SkeletalDrawItem"
    );

    ctx.render_scene_multi_map(&map_item, &draw_items);
    let with_angela = readback_ldr(&ctx, "SH2-198 Readback");

    let changed_pixels = count_diff_pixels_gt(&without_angela, &with_angela, 4);
    assert!(
        changed_pixels > 1_000,
        "Angela must be visibly rendered in Toluca Graveyard (changed_pixels={changed_pixels})"
    );

    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_198_graveyard_angela.png",
        &with_angela,
        640,
        360,
    );
}

/// Layer 3 & Layer 4 retail-asset test (`SH2-199`): loads retail Stage 4 shoreline tiles
/// (`bg/ca/ca13.map` + `bg/ca/ca14.map`), renders the reeds overlooking the pond WITHOUT water vs.
/// WITH `ForestPondWaterPipeline` (`HH_Class_Water_90` `0x00297ce0`) in both strict 1:1 Vanilla PS2
/// mode and Native-Upgrade planar reflection mode, and writes PNG snapshots to `SH2_PREVIEW_OUT`.
#[test]
fn test_sh2_199_layer4_forest_shoreline_water_rendered_offscreen_png() {
    use sh2_core::effects::{
        ForestPondWaterSim, FOREST_WATER_DEFAULT_SPOTLIGHT_RGB, FOREST_WATER_LIGHT_ALPHA,
        FOREST_WATER_LIGHT_BASE_RGB,
    };
    use sh2_renderer::water::ForestWaterUniforms;

    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ca/ca13.map").exists()
        || !resolver.data_dir.join("bg/ca/ca14.map").exists()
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

    let ca13_map = crate::assets::load_map_for_quality_from_roots(
        "bg/ca/ca13.map",
        "ca13",
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load retail ca13.map");
    let ca14_map = crate::assets::load_map_for_quality_from_roots(
        "bg/ca/ca14.map",
        "ca14",
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load retail ca14.map");
    let ca13_assets = crate::assets::MapTierAssets::from_map(&ctx, ca13_map);
    let ca14_assets = crate::assets::MapTierAssets::from_map(&ctx, ca14_map);

    // Camera on the Stage 4 shoreline bank (`ca13.cld` floors `Y in [2511.7, 3201.8]`) overlooking
    // the reeds and the `52×34` pond (`X in [-16800, -1500]`, `Z in [2100, 12000]`, water surface
    // `Y = +3500.0 mm` PS2 Y-down).
    let eye = glam::Vec3::new(-6_500.0, 2_000.0, 2_200.0);
    let target = glam::Vec3::new(-9_000.0, 3_500.0, 6_500.0);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, 45_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    setup_daytime_draw_env_lighting(&ctx, "CA", 13, eye, target);
    let fog_u = setup_classic_ps2_fog(&ctx, sh2_core::fog::R_FOREST_CEMETERY_ID);

    let map_items = [
        MapDrawItem::new(
            ca13_assets.gpu_map.as_ref(),
            Some(&ca13_assets.texture_bind_groups),
        ),
        MapDrawItem::new(
            ca14_assets.gpu_map.as_ref(),
            Some(&ca14_assets.texture_bind_groups),
        ),
    ];

    // 1. Baseline WITHOUT water surface.
    ctx.disable_forest_water();
    ctx.render_scene_multi_map(&map_items, &[]);
    let without_water = readback_ldr(&ctx, "SH2-199 Readback");

    // 2. Step `ForestPondWaterSim` 18 seconds so concentric ripples span the pond.
    let mut water_sim = ForestPondWaterSim::new();
    for _ in 0..(18 * 60) {
        water_sim.step(1.0 / 60.0);
    }
    let spotlight_rgb = sh2_core::lighting::lookup_draw_env("CA", 13)
        .map_or(FOREST_WATER_DEFAULT_SPOTLIGHT_RGB, |e| e.flashlight_color);
    let water_uniforms = ForestWaterUniforms {
        light_rgba: [
            spotlight_rgb[0] * FOREST_WATER_LIGHT_BASE_RGB[0],
            spotlight_rgb[1] * FOREST_WATER_LIGHT_BASE_RGB[1],
            spotlight_rgb[2] * FOREST_WATER_LIGHT_BASE_RGB[2],
            FOREST_WATER_LIGHT_ALPHA,
        ],
        fog_color: [
            fog_u.fog_color[0],
            fog_u.fog_color[1],
            fog_u.fog_color[2],
            fog_u.fog_color[3],
        ],
        params: [fog_u.fog_near, fog_u.fog_far, 0.0, 0.75],
        ..ForestWaterUniforms::default()
    };

    // 2a. Strict 1:1 Vanilla PS2 mode (`enable_reflections = false`).
    ctx.update_forest_water(water_uniforms, water_sim.heights_mm(), false);
    ctx.render_scene_multi_map(&map_items, &[]);
    let vanilla_water = readback_ldr(&ctx, "SH2-199 Readback");

    // 2b. Native-Upgrade planar reflection mode (`enable_reflections = true`).
    ctx.update_forest_water(water_uniforms, water_sim.heights_mm(), true);
    ctx.render_scene_multi_map(&map_items, &[]);
    let enhanced_water = readback_ldr(&ctx, "SH2-199 Readback");

    for (name, buf) in [
        ("sh2_199_shoreline_before.png", &without_water),
        ("sh2_199_shoreline_vanilla_ps2.png", &vanilla_water),
        (
            "sh2_199_shoreline_enhanced_reflections.png",
            &enhanced_water,
        ),
    ] {
        save_preview_png_in_env_dir("SH2_PREVIEW_OUT", name, buf, 640, 360);
    }

    let changed_vanilla = count_diff_pixels_gt(&without_water, &vanilla_water, 4);
    assert!(
        changed_vanilla > 5_000,
        "Stage 4 Forest Pond water must visibly cover the shoreline pond (changed_vanilla={changed_vanilla})"
    );
}

/// SH2-200 Layer 4: Renders real retail Stage 4 Forest Trail (`bg/ca/ca19.map` + `bg/ca/ca20.map`
/// at the barbed-wire fence spot `[-60819.81, 0.0, 0.0]`) with `CampaignStagePropCache` under both
/// First Playthrough (`!flag(12)`) and NG+ (`flag(12)`), verifying the stacked log pile
/// (`0x055d` `data/chr/item/mal.mdl`) and NG+ chainsaw (`0x0746` `data/chr/item/x_wp_csaw.mdl`)
/// render cleanly above the ground shadow and optionally saving PNGs to `SH2_PREVIEW_OUT`.
#[test]
fn test_sh2_200_layer4_forest_log_pile_and_chainsaw_offscreen_png() {
    use sh2_core::campaign::evaluate_stage_model_props;
    use sh2_core::events::{EventFlags, STG4_FLAG_CHAINSAW_TAKEN, STG4_FLAG_NG_PLUS};

    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ca/ca19.map").exists()
        || !resolver.data_dir.join("bg/ca/ca20.map").exists()
        || !resolver.data_dir.join("chr/item/mal.mdl").exists()
        || !resolver.data_dir.join("chr/item/x_wp_csaw.mdl").exists()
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

    let ca19 = crate::assets::load_map_for_quality_from_roots(
        "bg/ca/ca19.map",
        "ca19",
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load retail ca19.map");
    let ca20 = crate::assets::load_map_for_quality_from_roots(
        "bg/ca/ca20.map",
        "ca20",
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load retail ca20.map");
    let ca19_assets = crate::assets::MapTierAssets::from_map(&ctx, ca19);
    let ca20_assets = crate::assets::MapTierAssets::from_map(&ctx, ca20);

    // Camera on the Forest Trail looking across the barbed-wire fence spot `(-60819.81, 0, 0)`
    // where `mal.mdl` (`0x055d`) and `x_wp_csaw.mdl` (`0x0746`) sit.
    let target = glam::Vec3::new(-61_100.0, -450.0, -200.0);
    let eye = glam::Vec3::new(-57_200.0, -1_750.0, -2_800.0);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, 45_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    setup_daytime_draw_env_lighting(&ctx, "CA", 20, eye, target);
    setup_classic_ps2_fog(&ctx, sh2_core::fog::R_FOREST_CEMETERY_ID);

    let map_items = [
        MapDrawItem::new(
            ca19_assets.gpu_map.as_ref(),
            Some(&ca19_assets.texture_bind_groups),
        ),
        MapDrawItem::new(
            ca20_assets.gpu_map.as_ref(),
            Some(&ca20_assets.texture_bind_groups),
        ),
    ];

    // 1. First Playthrough (`!flag(12)`): only cars (`0x0300`, `0x0303`) spawn; log pile & chainsaw absent.
    let mut flags = EventFlags::new();
    let first_props = evaluate_stage_model_props(4, &flags);
    assert_eq!(first_props.len(), 2);

    let mut prop_cache = CampaignStagePropCache::new();
    prop_cache.sync_active_props(&ctx, &first_props, WorldTextureQuality::OriginalPs2);
    prop_cache.evaluate_transforms();
    let mut draw_first = Vec::new();
    prop_cache.collect_draw_items(&mut draw_first);
    assert_eq!(draw_first.len(), 2);
    ctx.render_scene_multi_map(&map_items, &draw_first);
    let first_play_rgba = readback_ldr(&ctx, "SH2-200 Readback");

    // 2. NG+ (`flag(12)`): stacked log pile (`0x055d` `mal.mdl`) + chainsaw (`0x0746` `x_wp_csaw.mdl`) render.
    flags.set(STG4_FLAG_NG_PLUS, true);
    let ng_props = evaluate_stage_model_props(4, &flags);
    assert_eq!(ng_props.len(), 4);
    prop_cache.sync_active_props(&ctx, &ng_props, WorldTextureQuality::OriginalPs2);
    prop_cache.evaluate_transforms();
    let mut draw_ng = Vec::new();
    prop_cache.collect_draw_items(&mut draw_ng);
    assert_eq!(draw_ng.len(), 4);
    ctx.render_scene_multi_map(&map_items, &draw_ng);
    let ng_plus_rgba = readback_ldr(&ctx, "SH2-200 Readback");

    // 3. NG+ after picking up chainsaw (`flag(38)`): chainsaw evicted, log pile stays visible.
    flags.set(STG4_FLAG_CHAINSAW_TAKEN, true);
    let after_pickup_props = evaluate_stage_model_props(4, &flags);
    assert_eq!(after_pickup_props.len(), 3);
    prop_cache.sync_active_props(&ctx, &after_pickup_props, WorldTextureQuality::OriginalPs2);
    prop_cache.evaluate_transforms();
    let mut draw_after_pickup = Vec::new();
    prop_cache.collect_draw_items(&mut draw_after_pickup);
    assert_eq!(draw_after_pickup.len(), 3);

    let changed_pixels = count_diff_pixels_gt(&first_play_rgba, &ng_plus_rgba, 4);
    assert!(
        changed_pixels > 5_000,
        "Stacked log pile (mal.mdl) & chainsaw (x_wp_csaw.mdl) must render visibly in NG+ (changed_pixels={changed_pixels})"
    );

    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_200_forest_log_pile_first_play.png",
        &first_play_rgba,
        640,
        360,
    );
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_200_forest_log_pile_ng_plus.png",
        &ng_plus_rgba,
        640,
        360,
    );
}

/// SH2-207 retail-asset verification: confirms `data/demo/haka_agl/agl.anm` (`EvRoomInit`
/// `0x0059fb60`, file list `0x008e77d4`) contains Angela's exact Stage 4 graveyard idle clips
/// `0x0f3d` (`0..=63`) and `0x0f3e` (`64..=155`) with seamless looping root transforms, distinct
/// from `data/chr/agl/p_agl.anm` (where frame `64` is Blue Creek Mirror Room `0x0f3f`).
#[test]
fn test_sh2_207_stage4_angela_haka_agl_anm_clips_loop_cleanly_on_retail_assets() {
    use sh2_assets::formats::anm::parse_anm;
    use sh2_assets::formats::mdls::parse_mdl;
    use sh2_core::campaign::STG4_ANGELA_ANM_REL_PATH;

    let resolver = AssetPathResolver::resolve();
    let mdl_path = resolver.game_root.join("data/chr/agl/agl.mdl");
    let haka_anm_path = resolver.game_root.join(STG4_ANGELA_ANM_REL_PATH);
    let pagl_anm_path = resolver.game_root.join("data/chr/agl/p_agl.anm");
    if !mdl_path.exists() || !haka_anm_path.exists() || !pagl_anm_path.exists() {
        return;
    }

    let mdl = parse_mdl(&std::fs::read(&mdl_path).expect("read agl.mdl")).expect("parse agl.mdl");
    let haka_anm = parse_anm(
        &std::fs::read(&haka_anm_path).expect("read haka_agl/agl.anm"),
        mdl.bone_count,
        &mdl.parents,
    )
    .expect("parse data/demo/haka_agl/agl.anm");
    let pagl_anm = parse_anm(
        &std::fs::read(&pagl_anm_path).expect("read p_agl.anm"),
        mdl.bone_count,
        &mdl.parents,
    )
    .expect("parse data/chr/agl/p_agl.anm");

    // Stage 4 `haka_agl/agl.anm` holds 156 playing frames (`0..=63` for `0x0f3d`, `64..=155` for
    // `0x0f3e`) plus the `haka_agl` / `haka_agl_h` / `haka_agl_i` drama tracks.
    assert!(
        haka_anm.frames.len() >= 156,
        "haka_agl/agl.anm must contain at least 156 playing frames, got {}",
        haka_anm.frames.len()
    );

    let root_trans = |anm: &sh2_assets::formats::anm::AnimationFile, idx: usize| -> [f32; 3] {
        anm.frames[idx].bones[0]
            .as_ref()
            .and_then(|b| b.translation)
            .expect("bone 0 must carry root translation")
    };

    // `0x0f3d` (`0..=63`) and `0x0f3e` (`64..=155`) in `haka_agl/agl.anm` must loop seamlessly
    // (start frame == end frame root translation within 1 mm).
    let t0 = root_trans(&haka_anm, 0);
    let t63 = root_trans(&haka_anm, 63);
    for axis in 0..3 {
        assert!(
            (t0[axis] - t63[axis]).abs() < 1.0,
            "0x0f3d loop mismatch on axis {axis}: frame 0={t0:?}, frame 63={t63:?}"
        );
    }

    let t64 = root_trans(&haka_anm, 64);
    let t155 = root_trans(&haka_anm, 155);
    for axis in 0..3 {
        assert!(
            (t64[axis] - t155[axis]).abs() < 1.0,
            "0x0f3e loop mismatch on axis {axis}: frame 64={t64:?}, frame 155={t155:?}"
        );
    }

    // By contrast, `p_agl.anm` frame `64..=155` crosses from `0x0f3f` (Mirror Room curled pose)
    // into `0x0f40` (burning staircase), so frames `64` and `155` do NOT loop cleanly (`> 5 mm`),
    // and the evaluated 75-bone skeleton at frame `64` differs drastically from `haka_agl/agl.anm`.
    let p64 = root_trans(&pagl_anm, 64);
    let p155 = root_trans(&pagl_anm, 155);
    let p_jump = (p64[0] - p155[0])
        .abs()
        .max((p64[1] - p155[1]).abs())
        .max((p64[2] - p155[2]).abs());
    assert!(
        p_jump > 5.0,
        "p_agl.anm frame 64 vs 155 should show cross-clip discontinuity (jump={p_jump})"
    );

    let bind_locals =
        sh2_assets::formats::anm::compute_bind_locals(&mdl.parents, &mdl.initial_matrices);
    let mut haka_pose = Vec::new();
    let mut pagl_pose = Vec::new();
    sh2_assets::formats::anm::evaluate_pose_into(
        &mdl.parents,
        &bind_locals,
        &haka_anm.frames[64],
        &mut haka_pose,
    );
    sh2_assets::formats::anm::evaluate_pose_into(
        &mdl.parents,
        &bind_locals,
        &pagl_anm.frames[64],
        &mut pagl_pose,
    );
    let max_bone_delta = haka_pose
        .iter()
        .zip(pagl_pose.iter())
        .map(|(a, b)| {
            (a[0][3] - b[0][3])
                .abs()
                .max((a[1][3] - b[1][3]).abs())
                .max((a[2][3] - b[2][3]).abs())
        })
        .fold(0.0f32, f32::max);
    assert!(
        max_bone_delta > 200.0,
        "haka_agl/agl.anm frame 64 (0x0f3e upright) must differ substantially from p_agl.anm frame 64 (0x0f3f curled), max_bone_delta={max_bone_delta}"
    );
}
