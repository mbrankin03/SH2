//! Retail-asset integration tests for `SH2-78`:
//! - Dynamic map part switches (`stageparts` + `GpuMap` sub-mesh visibility filtering)
//! - Animated stage-placed models (`stagemdl` + `data/chr/item/org.mdl`)
//! - Multi-tile outdoor `.map` background streaming (`OutdoorTileStreamer` + `GpuOutdoorTilePool`).

use std::time::{Duration, Instant};

use sh2_assets::formats::map::parse_map;
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::AssetPathResolver;
use sh2_core::config::OutdoorStreamingMode;
use sh2_core::events::stagemdl::{
    StageModelKind, StageModelManager, StageModelTickInput, MODEL_KIND_HOTEL_MUSIC_BOX,
};
use sh2_core::events::stageparts::{
    stageparts_tick, StagePartsContext, StagePartsState, FLAG_WOODSIDE_GATE_UNLOCKED,
};
use sh2_core::events::EventFlags;
use sh2_core::world::OutdoorTileStreamer;
use sh2_renderer::{GpuMap, GpuOutdoorTilePool, RenderContext, RendererConfig};

#[test]
fn test_retail_cb46_and_cb29_gpu_map_stageparts_visibility_filtering() {
    let resolver = AssetPathResolver::resolve();
    let cb29_path = resolver.data_dir.join("bg/cb/cb29.map");
    let cb46_path = resolver.data_dir.join("bg/cb/cb46.map");
    if !cb29_path.exists() || !cb46_path.exists() {
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig::default()) else {
        return;
    };

    // 1. Town East traffic light tile cb29.map (room 0x1d = 29)
    let cb29_bytes = std::fs::read(&cb29_path).expect("read cb29.map");
    let cb29_map = parse_map(&cb29_bytes, "cb29").expect("parse cb29.map");
    let mut cb29_gpu = GpuMap::from_map_with_room_id(&ctx.device, &cb29_map, 0x1d);
    let total_cb29_batches = cb29_gpu.batches.len();
    assert!(total_cb29_batches > 0);
    assert!(
        cb29_gpu.batches.iter().any(|b| b.variant_index > 0),
        "cb29.map must contain switchable traffic light variant batches"
    );

    let mut sp_state = StagePartsState::default();
    let mut flags = EventFlags::new();
    let out = stageparts_tick(
        &mut sp_state,
        &StagePartsContext {
            stage_id: 5,
            room_id: 0x1d,
            cutscene_id: 0,
            cutscene_frame: 0.0,
            player_y_mm: 0.0,
            player_pos_xz: [0.0, 0.0],
            dt_secs: 0.0,
            flags: &flags,
            has_blue_gem: false,
            enable_sh2ee_fixes: true,
        },
    );
    cb29_gpu.set_visibility_filter(Some(out.visibility.clone()));
    let visible_cb29 = cb29_gpu.visible_batch_count();
    assert!(
        visible_cb29 > 0 && visible_cb29 < total_cb29_batches,
        "Expected traffic light filter to hide inactive signal bulbs ({visible_cb29}/{total_cb29_batches})"
    );

    // 2. Wood Side gate tile cb46.map (room 0x2e = 46) — SH2:EE FixTownGateEvents
    let cb46_bytes = std::fs::read(&cb46_path).expect("read cb46.map");
    let cb46_map = parse_map(&cb46_bytes, "cb46").expect("parse cb46.map");
    let mut cb46_gpu = GpuMap::from_map_with_room_id(&ctx.device, &cb46_map, 0x2e);

    flags.set(FLAG_WOODSIDE_GATE_UNLOCKED, true);
    let out_open = stageparts_tick(
        &mut sp_state,
        &StagePartsContext {
            stage_id: 5,
            room_id: 0x2e,
            cutscene_id: 0,
            cutscene_frame: 0.0,
            player_y_mm: 0.0,
            player_pos_xz: [0.0, 0.0],
            dt_secs: 0.0,
            flags: &flags,
            has_blue_gem: false,
            enable_sh2ee_fixes: true,
        },
    );
    cb46_gpu.set_visibility_filter(Some(out_open.visibility));

    // Broken lock variant (variant_index == 2 -> bit 1) must be hidden after Flag 251 with SH2:EE fix.
    for batch in &cb46_gpu.batches {
        if batch.variant_index == 2 {
            assert!(!cb46_gpu.is_batch_visible(batch));
        }
    }
}

#[test]
fn test_retail_music_box_org_mdl_matches_stagemdl_figurine_bones() {
    let resolver = AssetPathResolver::resolve();
    let org_path = resolver.data_dir.join("chr/item/org.mdl");
    if !org_path.exists() {
        return;
    }

    // Verify all 16 stage-placed `.mdl` prop paths (and optional `.anm` paths) exist in retail `data/`.
    for kind in [
        StageModelKind::HotelMusicBox,
        StageModelKind::HotelKey3F,
        StageModelKind::LabyrinthRotatingCube,
        StageModelKind::LabyrinthFan,
        StageModelKind::LabyrinthElevatorGate,
        StageModelKind::LabyrinthRope,
        StageModelKind::LabyrinthCage,
        StageModelKind::HotelEmployeeElevator,
        StageModelKind::HotelOtherworldElevator,
        StageModelKind::RooftopBedFrame,
        StageModelKind::BfwMansionDoor,
        StageModelKind::BfwStatueIntact,
        StageModelKind::BfwStatueMoved,
        StageModelKind::OldManCoin,
        StageModelKind::MariaRestingRoomS3,
        StageModelKind::AbstractDaddyPistons,
    ] {
        let abs = resolver.data_dir.join(kind.asset_rel_path());
        assert!(
            abs.exists(),
            "Retail stage model asset missing on disk: {}",
            abs.display()
        );
        if let Some(anm_rel) = kind.anm_rel_path() {
            let anm_abs = resolver.data_dir.join(anm_rel);
            assert!(
                anm_abs.exists(),
                "Retail stage model .anm missing on disk: {}",
                anm_abs.display()
            );
        }
    }

    let bytes = std::fs::read(&org_path).expect("read org.mdl");
    let model = parse_mdl(&bytes).expect("parse org.mdl");
    // org.mdl skeleton must include figurine bones 6, 7, 8 cited from sh2pc.exe 0x0057b646..0x0057b713.
    assert!(
        model.bone_count > 8,
        "org.mdl skeleton expected > 8 bones, found {}",
        model.bone_count
    );

    let mut mgr = StageModelManager::new();
    let flags = EventFlags::new();
    mgr.start_music_box(8.0);
    let out = mgr.tick(&StageModelTickInput {
        stage_id: 40,
        dt_secs: 0.5,
        flags: &flags,
        enable_sh2ee_fixes: true,
        sixty_fps_mode: true,
        room_id: None,
        camera_pos_mm: None,
        player_pos_mm: None,
        retract_doorway_piston: false,
    });
    assert_eq!(out.instances[0].model_kind_id, MODEL_KIND_HOTEL_MUSIC_BOX);
    for ov in &out.instances[0].bone_overrides {
        assert!((ov.bone_index as usize) < model.bone_count);
    }
}

#[test]
fn test_retail_outdoor_tile_pool_streams_ps2_2x2_tiles_on_background_thread() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/cb/cb28.map").exists() {
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig::default()) else {
        return;
    };
    let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
    let mut pool = GpuOutdoorTilePool::new(resolver.data_dir.clone());

    let plan = streamer.plan(5, -48_000.0, -8_000.0);
    assert_eq!(plan.priority_gb_cam, Some("bg/cb/cbGB.cam"));
    assert!(resolver.data_dir.join("bg/cb/cbGB.cam").exists());

    let queued = pool.apply_plan(&plan);
    assert!(queued > 0);

    let deadline = Instant::now() + Duration::from_secs(5);
    while pool.resident_count() < queued && Instant::now() < deadline {
        for block_no in pool.poll_uploads(&ctx, 4) {
            streamer.mark_resident(block_no);
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    assert_eq!(pool.resident_count(), queued);
    assert!(pool.get(28).is_some(), "cb28 must be resident in GPU pool");
    assert!(pool.total_gpu_bytes() > 0);
}

#[test]
fn test_sh2_314_retail_cb29_and_cb47_indoor_roundtrips_stream_and_render_full_neighborhood() {
    use super::harness::{readback_ldr_rgba8, save_png_rgba, upload_map_for_tier};
    use sh2_assets::TextureLoader;
    use sh2_core::config::FogQuality;
    use sh2_core::world::OutdoorArea;
    use sh2_renderer::fog::FogUniforms;
    use std::path::PathBuf;
    use std::sync::Arc;

    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/cb/cb29.map").exists()
        || !resolver.data_dir.join("bg/cb/cb37.map").exists()
        || !resolver.data_dir.join("bg/cb/cb47.map").exists()
        || !resolver.data_dir.join("bg/cb/cb44.map").exists()
    {
        return;
    }

    let cfg = RendererConfig {
        width: 960,
        height: 540,
        ..RendererConfig::default()
    };
    let Some(mut ctx) = RenderContext::new_headless(cfg) else {
        return;
    };

    let wait_resident = |pool: &mut GpuOutdoorTilePool,
                         streamer: &mut OutdoorTileStreamer,
                         ctx: &RenderContext,
                         expected: &[u16]| {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            for b in pool.poll_uploads(ctx, 8) {
                streamer.mark_resident(b);
            }
            if expected.iter().all(|&b| pool.get(b).is_some()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("Timed out waiting for cb tiles {expected:?}");
    };

    let render_case = |ctx: &mut RenderContext,
                       pool: &GpuOutdoorTilePool,
                       cam_eye: glam::Vec3,
                       target: glam::Vec3,
                       png_name: &str| {
        let view = glam::Mat4::look_at_rh(cam_eye, target, glam::Vec3::new(0.0, -1.0, 0.0));
        let (proj, inv_proj) = ctx.perspective_projection(45.0f32.to_radians(), 25.0, 45_000.0);
        ctx.update_camera(proj * view, inv_proj, cam_eye);
        ctx.set_room_clear_color(false, None);
        let light = sh2_renderer::light::SpotlightUniforms {
            position: [cam_eye.x, cam_eye.y, cam_eye.z, 1.0],
            direction_inner: [0.0, 1.0, 0.0, -1.0],
            color_outer: [1.35, 1.35, 1.35, -1.0],
            ambient_tint: [1.0, 1.0, 1.0, 2.0],
            ..Default::default()
        };
        ctx.update_spotlight(&light);
        let fog = FogUniforms::from_room_evaluation(
            &sh2_core::fog::evaluate_room_fog(&sh2_core::fog::RoomFogContext {
                room_id: sh2_core::fog::R_TOWN_EAST_ID,
                ..Default::default()
            }),
            FogQuality::ClassicPs2,
            false,
        );
        ctx.update_fog(&fog);
        let mut draw_items = Vec::new();
        pool.collect_draw_items(&mut draw_items);
        ctx.render_scene_multi_map(&draw_items, &[]);
        let rgba = readback_ldr_rgba8(ctx);
        if !png_name.is_empty() {
            if let Ok(dir) = std::env::var("SH2_314_PROOF_DIR") {
                let path = PathBuf::from(dir).join(png_name);
                save_png_rgba(&path, ctx.config.width, ctx.config.height, &rgba);
            }
        }
        rgba
    };
    let changed_pixel_ratio = |a: &[u8], b: &[u8]| -> f32 {
        let total = a.len() / 4;
        let diff = a
            .as_chunks::<4>()
            .0
            .iter()
            .zip(b.as_chunks::<4>().0.iter())
            .filter(|(p, q)| {
                p[0].abs_diff(q[0]) >= 8 || p[1].abs_diff(q[1]) >= 8 || p[2].abs_diff(q[2]) >= 8
            })
            .count();
        diff as f32 / total as f32
    };

    let tex_loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
    let mut pool = GpuOutdoorTilePool::new(resolver.data_dir.clone());

    // Case 1 (`note_20261209_125042`): `cb29` -> indoor `er09` (Stage 2) -> `cb29`.
    let cb29_pos = glam::Vec3::new(-59_755.35, 0.0, -30_444.125);
    let p1 = streamer.plan(5, cb29_pos.x, cb29_pos.z);
    assert_eq!(p1.desired_blocks, vec![29, 37, 30, 38]);
    pool.apply_plan(&p1);
    wait_resident(&mut pool, &mut streamer, &ctx, &[29, 37, 30, 38]);

    // Enter indoor `er09` (Stage 2) -> clears GPU pool & resets streamer residency.
    pool.clear();
    assert!(streamer.plan_if_changed(2, 0.0, 0.0).is_none());

    // Exit back to `cb29` -> synchronously seed only `cb29`, then stream missing `[37, 30, 38]`.
    let (cb29_gpu, cb29_bgs) =
        upload_map_for_tier(&ctx, &tex_loader, "bg/cb/cb29.map", "cb29", false);
    pool.seed_tile(OutdoorArea::Cb, 29, Arc::new(cb29_gpu), cb29_bgs, None);
    streamer.mark_resident_for_area(OutdoorArea::Cb, 29);
    let cb29_cam = glam::Vec3::new(-59_163.36, -1_387.5, -31_521.785);
    let cb29_target = glam::Vec3::new(-59_755.35, -700.0, -30_444.125);
    let rgba_cb29_single = render_case(&mut ctx, &pool, cb29_cam, cb29_target, "");

    let p1_return = streamer
        .plan_if_changed(5, cb29_pos.x, cb29_pos.z)
        .expect("cb29 return plan must emit");
    assert_eq!(pool.apply_plan(&p1_return), 3);
    wait_resident(&mut pool, &mut streamer, &ctx, &[29, 37, 30, 38]);
    assert_eq!(pool.resident_count(), 4);
    let rgba_cb29 = render_case(
        &mut ctx,
        &pool,
        cb29_cam,
        cb29_target,
        "cb29_after_er09.png",
    );
    assert!(rgba_cb29.iter().any(|&b| b > 0));
    let cb29_delta = changed_pixel_ratio(&rgba_cb29_single, &rgba_cb29);
    assert!(
        cb29_delta > 0.05,
        "streaming cb37/cb30/cb38 must fill the missing half-street (delta={cb29_delta:.3})"
    );

    // Case 2 (`note_20261209_125300`): `cb47` -> indoor `er05` (Stage 2 Motor Home) -> `cb47`.
    let cb47_pos = glam::Vec3::new(-94_186.56, 0.0, -60_168.35);
    let p2 = streamer.plan(5, cb47_pos.x, cb47_pos.z);
    assert_eq!(p2.desired_blocks, vec![47, 44]);
    pool.apply_plan(&p2);
    wait_resident(&mut pool, &mut streamer, &ctx, &[47, 44]);

    pool.clear();
    assert!(streamer.plan_if_changed(2, 0.0, 0.0).is_none());

    let (cb47_gpu, cb47_bgs) =
        upload_map_for_tier(&ctx, &tex_loader, "bg/cb/cb47.map", "cb47", false);
    pool.seed_tile(OutdoorArea::Cb, 47, Arc::new(cb47_gpu), cb47_bgs, None);
    streamer.mark_resident_for_area(OutdoorArea::Cb, 47);
    let cb47_cam = glam::Vec3::new(-94_911.625, -1_353.89, -60_470.53);
    let cb47_target = glam::Vec3::new(-94_186.56, -700.0, -60_168.35);
    let rgba_cb47_single = render_case(&mut ctx, &pool, cb47_cam, cb47_target, "");

    let p2_return = streamer
        .plan_if_changed(5, cb47_pos.x, cb47_pos.z)
        .expect("cb47 return plan must emit");
    assert_eq!(pool.apply_plan(&p2_return), 1);
    wait_resident(&mut pool, &mut streamer, &ctx, &[47, 44]);
    assert_eq!(pool.resident_count(), 2);
    let rgba_cb47 = render_case(
        &mut ctx,
        &pool,
        cb47_cam,
        cb47_target,
        "cb47_after_er05.png",
    );
    assert!(rgba_cb47.iter().any(|&b| b > 0));
    let cb47_delta = changed_pixel_ratio(&rgba_cb47_single, &rgba_cb47);
    assert!(
        cb47_delta > 0.05,
        "streaming cb44 must fill the missing half-street after er05 exit (delta={cb47_delta:.3})"
    );
}
