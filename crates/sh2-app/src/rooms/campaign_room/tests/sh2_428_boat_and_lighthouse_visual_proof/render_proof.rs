//! Headless `wgpu` Layer 4 visual proof renders for `SH2-428` (Notes 20–24).

use glam::{Mat4, Vec3};
use sh2_assets::formats::demo::{CutsceneBorderMode, CutsceneWidescreenMode};
use sh2_assets::formats::TextureLoader;
use sh2_core::boat::{
    sync_james_to_boat_pose, RowboatController, RowboatInput, BOAT_WATER_BASE_OFFSET_PC,
};
use sh2_core::campaign::{
    apply_boat_water_height, apply_post_cutscene_handoff, boat_anim_frame_range, BOAT_ANM_REL_PATH,
    BOAT_MDL_REL_PATH, FLAG_LAKE_BOARDED_BOAT, JAMES_BOAT_ANM_REL_PATH,
    LAKE_BOAT_PIER_PARKED_POS_MM, LAKE_BOAT_PIER_PARKED_YAW_RAD, LAKE_BOAT_ROW_START_POS_MM,
    LAKE_BOAT_ROW_START_YAW_RAD, STAGE_LAKE_ID,
};
use sh2_core::config::{GameLanguage, WorldTextureQuality};
use sh2_core::cutscene::drama_demo_catalog_position_by_id;
use sh2_core::effects::{
    evaluate_lighthouse_beacon, project_lighthouse_beacon_quad_ndc, TolucaLakeWaterSim,
    LIGHTHOUSE_BEACON_P1_MM, LIGHTHOUSE_BEACON_TEXTURE_PATH,
};
use sh2_core::event_camera::{EventCameraSystem, PostSequenceRestorePolicy};
use sh2_core::scenario::ScenarioKind;
use sh2_core::SimulationCore;
use sh2_renderer::{MapDrawItem, RenderContext};

use super::super::harness::{
    count_diff_pixels_gt, readback_ldr, save_preview_png_in_env_dir,
    setup_daytime_draw_env_lighting,
};
use super::helpers::{
    configure_cd01_fog, render_boat1_frame, skin_asset_at_frame, update_boatmask_from_asset,
    upload_lake_water, world_row_major_from_yxz,
};
use crate::assets::{
    load_character_asset, load_map_for_quality_from_roots_with_fixes, open_drama_demo_session,
    MapTierAssets,
};

#[test]
fn sh2_428_render_visual_proof() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/cd/cd01.map").exists() {
        return;
    }
    let Some(mut ctx) = RenderContext::new_headless(sh2_renderer::RendererConfig {
        width: 1280,
        height: 720,
        ..Default::default()
    }) else {
        return;
    };

    let tex_loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let flare = tex_loader
        .load_texture_for_quality(LIGHTHOUSE_BEACON_TEXTURE_PATH, false, false)
        .expect("flear.tbn2");
    ctx.upload_lighthouse_beacon_texture(&flare.rgba, flare.width as u32, flare.height as u32);
    if let Ok(bm) = tex_loader.load_texture_for_quality("pic/effect/boatmask.tbn2", false, false) {
        ctx.upload_boatmask_texture(&bm.rgba, bm.width as u32, bm.height as u32);
    }

    let cd01_map = load_map_for_quality_from_roots_with_fixes(
        "bg/cd/cd01.map",
        "cd01",
        WorldTextureQuality::OriginalPs2,
        false,
    )
    .expect("cd01.map");
    let cd01_assets =
        MapTierAssets::from_map_for_quality(&ctx, cd01_map, WorldTextureQuality::OriginalPs2);
    let mut boat_asset = load_character_asset(
        &ctx,
        "Rowboat",
        &[BOAT_MDL_REL_PATH],
        &[BOAT_ANM_REL_PATH],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("boat asset");
    let mut james_asset = load_character_asset(
        &ctx,
        "James",
        &["data/chr/jms/hhh_jms.mdl"],
        &[JAMES_BOAT_ANM_REL_PATH],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("james asset");
    let mut lake_sim = TolucaLakeWaterSim::new();
    for _ in 0..60 {
        lake_sim.step(
            1.0 / 60.0,
            [
                LAKE_BOAT_PIER_PARKED_POS_MM[0],
                LAKE_BOAT_PIER_PARKED_POS_MM[2],
            ],
            false,
        );
    }

    // 1. Note 20: Pier pre-cutscene view (live retail `pier2_trace.jsonl` camera).
    let pier_eye = Vec3::new(-5_442.584, 2_425.0, -101_132.86);
    let pier_tgt_fixed = Vec3::from_array(apply_boat_water_height(
        LAKE_BOAT_PIER_PARKED_POS_MM,
        BOAT_WATER_BASE_OFFSET_PC,
    ));
    let pier_tgt_raw = Vec3::from_array(LAKE_BOAT_PIER_PARKED_POS_MM);
    let view = Mat4::look_at_rh(pier_eye, pier_tgt_fixed, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(59.49_f32.to_radians(), 50.0, 20_000.0);
    ctx.update_camera(proj * view, inv_proj, pier_eye);
    setup_daytime_draw_env_lighting(&ctx, "CD", 0, pier_eye, pier_tgt_fixed);
    configure_cd01_fog(&ctx, 3_000.0, 5_500.0);
    upload_lake_water(&ctx, &mut lake_sim, false, 3_000.0, 5_500.0);
    let map_item = MapDrawItem::new(
        cd01_assets.gpu_map.as_ref(),
        Some(&cd01_assets.texture_bind_groups),
    );

    let (park_start, _) = boat_anim_frame_range(None);
    let boat_anm_clone = boat_asset.anm.clone();
    skin_asset_at_frame(
        &mut boat_asset,
        &boat_anm_clone,
        park_start as f32,
        world_row_major_from_yxz(pier_tgt_raw, LAKE_BOAT_PIER_PARKED_YAW_RAD, 0.0, 0.0),
    );
    ctx.disable_boatmask();
    ctx.disable_lighthouse_beacon();
    ctx.render_scene_multi_map(
        &[map_item],
        &[(
            &boat_asset.gpu_mesh,
            &boat_asset.skin_scratch,
            Some(&boat_asset.texture_bind_groups),
        )],
    );
    let before_pier = readback_ldr(&ctx, "sh2_428_pier_before");
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_428_note20_pier_before_y174.png",
        &before_pier,
        1280,
        720,
    );

    let pier_fixed_mat =
        world_row_major_from_yxz(pier_tgt_fixed, LAKE_BOAT_PIER_PARKED_YAW_RAD, 0.0, 0.0);
    skin_asset_at_frame(
        &mut boat_asset,
        &boat_anm_clone,
        park_start as f32,
        pier_fixed_mat,
    );
    update_boatmask_from_asset(&ctx, &boat_asset, pier_fixed_mat);
    ctx.render_scene_multi_map(
        &[map_item],
        &[(
            &boat_asset.gpu_mesh,
            &boat_asset.skin_scratch,
            Some(&boat_asset.texture_bind_groups),
        )],
    );
    let after_pier = readback_ldr(&ctx, "sh2_428_pier_after");
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_428_note20_pier_parked.png",
        &after_pier,
        1280,
        720,
    );
    assert!(
        count_diff_pixels_gt(&before_pier, &after_pier, 8) > 1_000,
        "BoatSetHeight must visibly raise parked boat into dock view"
    );

    // 2. Notes 21–23: `boat1` (`DramaDemo #76`) cutscene frames using `0x819c` offset end-to-end.
    if let Some(cat_idx) = drama_demo_catalog_position_by_id("boat1") {
        let mut session = open_drama_demo_session(
            &ctx,
            cat_idx,
            16.0 / 9.0,
            CutsceneWidescreenMode::Pillarbox4x3,
            CutsceneBorderMode::Disabled,
            WorldTextureQuality::OriginalPs2,
            false,
            sh2_core::AudioPackSource::Ps2Original,
            GameLanguage::English,
        )
        .expect("open boat1 session");
        let b_idx = session
            .player
            .actors
            .iter()
            .position(|a| a.actor_name.eq_ignore_ascii_case("boat_pos"))
            .unwrap();
        assert_eq!(
            session.actor_assets[b_idx]
                .as_ref()
                .unwrap()
                .anm
                .frames
                .len(),
            2_974
        );

        for f in [0.0_f32, 135.0, 232.0, 688.0, 1_050.0] {
            render_boat1_frame(
                &ctx,
                &mut session,
                &mut lake_sim,
                b_idx,
                f,
                &format!("sh2_428_boat1_frame_{}.png", f as u32),
            );
        }
        if std::env::var("SH2_428_DUMP_GIF_FRAMES").as_deref() == Ok("1") {
            let mut idx = 0u32;
            let mut f = 0.0f32;
            while f <= 1_068.0 {
                render_boat1_frame(
                    &ctx,
                    &mut session,
                    &mut lake_sim,
                    b_idx,
                    f,
                    &format!("boat1_frames/f_{idx:03}.png"),
                );
                idx += 1;
                f += 6.0;
            }
        }
    }

    // 3. Note 24: Tracked rowing camera + Toluca Lake lighthouse beacon (`Class 56`, `flear.tbn2`).
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = STAGE_LAKE_ID;
    sim.scenario.current_room = "cd01".to_string();
    sim.scenario.flags.set(FLAG_LAKE_BOARDED_BOAT, true);
    sim.camera.load_room_cam("cd01", false);
    sim.rowboat = RowboatController::new(
        Vec3::from_array(LAKE_BOAT_ROW_START_POS_MM),
        LAKE_BOAT_ROW_START_YAW_RAD,
    );
    let mut ev_cam = EventCameraSystem::new();
    apply_post_cutscene_handoff(
        &mut sim,
        &mut ev_cam,
        Some(LAKE_BOAT_ROW_START_POS_MM),
        Some(LAKE_BOAT_ROW_START_YAW_RAD),
        PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
    );
    let mut row_in = RowboatInput {
        left_trigger: 1.0,
        right_trigger: 1.0,
        enable_analog_trigger_rowing: true,
        full_power_mode: true,
        current_boat_anim_id: 0x20,
        ..Default::default()
    };
    for _ in 0..360 {
        row_in.current_boat_anim_id = sim.rowboat.oar_anim_frame.floor() as i16;
        let out = sim
            .rowboat
            .tick_full(&row_in, Some(&mut sim.scenario.playing_info), true);
        sim.tick_boat_camera_and_clock(out.james_sync.position, out.james_sync.yaw);
        lake_sim.step(
            1.0 / 60.0,
            [out.james_sync.position.x, out.james_sync.position.z],
            false,
        );
    }
    let j_sync = sync_james_to_boat_pose(
        sim.rowboat.position,
        sim.rowboat.yaw,
        sim.rowboat.pitch,
        sim.rowboat.roll,
        sim.rowboat.oar_anim_frame,
        sim.rowboat.anim_speed_q12,
    );
    let j_anm_clone = james_asset.anm.clone();
    let row_boat_mat = world_row_major_from_yxz(
        sim.rowboat.position,
        sim.rowboat.yaw,
        sim.rowboat.pitch,
        sim.rowboat.roll,
    );
    skin_asset_at_frame(
        &mut boat_asset,
        &boat_anm_clone,
        sim.rowboat.oar_anim_frame,
        row_boat_mat,
    );
    update_boatmask_from_asset(&ctx, &boat_asset, row_boat_mat);
    skin_asset_at_frame(
        &mut james_asset,
        &j_anm_clone,
        j_sync.anim_frame,
        world_row_major_from_yxz(j_sync.position, j_sync.yaw, j_sync.pitch, j_sync.roll),
    );

    let row_snap = sim.camera.curr_snapshot;
    let rv = Mat4::look_at_rh(row_snap.eye, row_snap.target, Vec3::NEG_Y);
    let (rp, rip) = ctx.perspective_projection(row_snap.fov_y, 50.0, 7_500.0);
    ctx.update_camera(rp * rv, rip, row_snap.eye);
    setup_daytime_draw_env_lighting(&ctx, "CD", 0, row_snap.eye, row_snap.target);
    configure_cd01_fog(&ctx, 3_000.0, 5_500.0);
    upload_lake_water(&ctx, &mut lake_sim, false, 3_000.0, 5_500.0);
    ctx.disable_lighthouse_beacon();
    ctx.render_scene_multi_map(
        &[map_item],
        &[
            (
                &boat_asset.gpu_mesh,
                &boat_asset.skin_scratch,
                Some(&boat_asset.texture_bind_groups),
            ),
            (
                &james_asset.gpu_mesh,
                &james_asset.skin_scratch,
                Some(&james_asset.texture_bind_groups),
            ),
        ],
    );
    let row_img = readback_ldr(&ctx, "sh2_428_row");
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_428_note24_rowing_tracked.png",
        &row_img,
        1280,
        720,
    );

    // Lighthouse beacon directly north through retail `fog_far = 5500` wall.
    let north_eye =
        Vec3::from_array(LAKE_BOAT_ROW_START_POS_MM) + Vec3::new(0.0, -1_200.0, -2_500.0);
    let beacon_tgt = Vec3::from_array(LIGHTHOUSE_BEACON_P1_MM);
    let nv = Mat4::look_at_rh(north_eye, beacon_tgt, Vec3::NEG_Y);
    let (np, nip) = ctx.perspective_projection(59.49_f32.to_radians(), 50.0, 7_500.0);
    let nvp = np * nv;
    ctx.update_camera(nvp, nip, north_eye);
    configure_cd01_fog(&ctx, 3_000.0, 5_500.0);
    upload_lake_water(&ctx, &mut lake_sim, false, 3_000.0, 5_500.0);
    ctx.disable_lighthouse_beacon();
    ctx.render_scene_multi_map(
        &[],
        &[(
            &boat_asset.gpu_mesh,
            &boat_asset.skin_scratch,
            Some(&boat_asset.texture_bind_groups),
        )],
    );
    let beacon_off = readback_ldr(&ctx, "sh2_428_beacon_off");
    let st = evaluate_lighthouse_beacon(LAKE_BOAT_ROW_START_POS_MM).expect("beacon active");
    let (top, bot, rgba) = project_lighthouse_beacon_quad_ndc(&st, nvp, 0.0).expect("projected");
    ctx.update_lighthouse_beacon(top, bot, rgba);
    ctx.render_scene_multi_map(
        &[],
        &[(
            &boat_asset.gpu_mesh,
            &boat_asset.skin_scratch,
            Some(&boat_asset.texture_bind_groups),
        )],
    );
    let beacon_on = readback_ldr(&ctx, "sh2_428_beacon_on");
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_428_note24_lighthouse_north.png",
        &beacon_on,
        1280,
        720,
    );
    assert!(
        count_diff_pixels_gt(&beacon_off, &beacon_on, 4) > 200,
        "Lighthouse beacon Class 56 (flear.tbn2) must visibly render through fog_far=5500"
    );
}
