use super::*;
use crate::RendererConfig;
use sh2_assets::formats::map::MapFile;
use std::collections::HashMap;

mod streaming_plan;

#[test]
fn stale_generation_result_preserves_live_in_flight_and_upload_budget() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig::default()) else {
        return;
    };

    let (result_tx, result_rx) = mpsc::channel::<LoadedTile>();
    let mut pool = GpuOutdoorTilePool {
        data_dir: PathBuf::new(),
        texture_loader: Arc::new(TextureLoader::new(PathBuf::new(), None::<PathBuf>)),
        tex_cache: OutdoorTextureCache::new(),
        texture_quality: WorldTextureQuality::OriginalPs2,
        enable_sh2ee_world_fixes: false,
        supports_bc: false,
        generation: Arc::new(AtomicU64::new(2)),
        active_area: Some(OutdoorArea::Ca),
        resident: BTreeMap::new(),
        in_flight: HashSet::from([(OutdoorArea::Ca, 11), (OutdoorArea::Ca, 12)]),
        collision_dirty: false,
        job_tx: None,
        result_rx,
        workers: Vec::new(),
    };

    // Enqueue 3 stale generation-1 completions for (Ca, 11) followed by 1 live generation-2
    // completion for (Ca, 12) with an empty MapFile.
    for _ in 0..3 {
        result_tx
            .send(LoadedTile {
                generation: 1,
                area: OutdoorArea::Ca,
                block_no: 11,
                texture_quality: WorldTextureQuality::OriginalPs2,
                enable_sh2ee_world_fixes: false,
                map: None,
                prepared_textures: Vec::new(),
                collision: None,
            })
            .unwrap();
    }
    result_tx
        .send(LoadedTile {
            generation: 2,
            area: OutdoorArea::Ca,
            block_no: 12,
            texture_quality: WorldTextureQuality::OriginalPs2,
            enable_sh2ee_world_fixes: false,
            map: Some(MapFile {
                name: "ca12".to_string(),
                batches: Vec::new(),
                materials: Vec::new(),
                textures: HashMap::new(),
            }),
            prepared_textures: Vec::new(),
            collision: None,
        })
        .unwrap();

    // With max_uploads_per_frame = 1, all 3 stale results must be drained without consuming
    // upload budget, live (Ca, 11) must remain in_flight, and live (Ca, 12) must upload.
    let uploaded = pool.poll_uploads(&ctx, 1);
    assert_eq!(uploaded, vec![12]);
    assert!(
        pool.in_flight.contains(&(OutdoorArea::Ca, 11)),
        "stale generation-1 completion must not remove live generation-2 in_flight entry"
    );
    assert!(!pool.in_flight.contains(&(OutdoorArea::Ca, 12)));
    assert!(pool.get(12).is_some());
}

#[test]
fn texture_quality_hot_swap_keeps_resident_tiles_visible_and_requeues_while_stationary() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig::default()) else {
        return;
    };

    let (job_tx, job_rx) = mpsc::channel::<LoadJob>();
    let (result_tx, result_rx) = mpsc::channel::<LoadedTile>();
    let mut pool = GpuOutdoorTilePool {
        data_dir: PathBuf::new(),
        texture_loader: Arc::new(TextureLoader::new(PathBuf::new(), None::<PathBuf>)),
        tex_cache: OutdoorTextureCache::new(),
        texture_quality: WorldTextureQuality::OriginalPs2,
        enable_sh2ee_world_fixes: false,
        supports_bc: false,
        generation: Arc::new(AtomicU64::new(0)),
        active_area: None,
        resident: BTreeMap::new(),
        in_flight: HashSet::new(),
        collision_dirty: false,
        job_tx: Some(job_tx),
        result_rx,
        workers: Vec::new(),
    };

    let empty_map = |name: &str| MapFile {
        name: name.to_string(),
        batches: Vec::new(),
        materials: Vec::new(),
        textures: HashMap::new(),
    };

    // Seed `ca11` at OriginalPs2 (simulating stationary player in Stage 4 Forest Trail).
    let gpu_map_11 = Arc::new(GpuMap::from_map_with_room_id(
        &ctx.device,
        &empty_map("ca11"),
        11,
    ));
    pool.seed_tile(OutdoorArea::Ca, 11, gpu_map_11, Vec::new(), None);
    assert_eq!(pool.resident_count(), 1);
    assert_eq!(
        pool.get_tile(11).unwrap().texture_quality,
        WorldTextureQuality::OriginalPs2
    );

    let mut streamer = sh2_core::world::OutdoorTileStreamer::new(
        sh2_core::config::OutdoorStreamingMode::ClassicPs2LoadBg2x2,
    );
    streamer.mark_resident_for_area(OutdoorArea::Ca, 11);
    let initial_plan = streamer.plan(4, 5_000.0, -15_000.0);
    assert_eq!(pool.apply_plan(&initial_plan), 2); // ca12, ca14 queued
    while job_rx.try_recv().is_ok() {}

    // Hot-swap OriginalPs2 -> Ai4kMaster while stationary.
    assert!(pool.set_texture_quality(WorldTextureQuality::Ai4kMaster));
    assert_eq!(pool.texture_quality(), WorldTextureQuality::Ai4kMaster);
    // Zero void frames: previously resident `ca11` MUST remain visible until 4K tile uploads.
    assert_eq!(pool.resident_count(), 1);
    let mut draw_items = Vec::new();
    pool.collect_draw_items(&mut draw_items);
    assert_eq!(draw_items.len(), 1);

    // Immediately re-plan at the exact same stationary coordinates and apply.
    let replan = streamer
        .force_replan_at(4, 5_000.0, -15_000.0)
        .expect("outdoor replan must emit while stationary");
    let queued = pool.apply_plan(&replan);
    assert_eq!(
        queued,
        replan.desired_blocks.len(),
        "all desired tiles including stale-tier resident ca11 must be re-queued at Ai4kMaster"
    );

    // Verify worker jobs received the new generation and Ai4kMaster quality tier.
    let mut jobs = Vec::new();
    while let Ok(job) = job_rx.try_recv() {
        assert_eq!(job.texture_quality, WorldTextureQuality::Ai4kMaster);
        assert_eq!(job.generation, pool.generation.load(Ordering::Acquire));
        jobs.push(job);
    }
    assert_eq!(jobs.len(), replan.desired_blocks.len());

    // Deliver completed 4K tiles and verify atomic in-place upgrade.
    for job in jobs {
        result_tx
            .send(LoadedTile {
                generation: job.generation,
                area: job.area,
                block_no: job.block_no,
                texture_quality: job.texture_quality,
                enable_sh2ee_world_fixes: job.enable_sh2ee_world_fixes,
                map: Some(empty_map(&job.map_name)),
                prepared_textures: Vec::new(),
                collision: None,
            })
            .unwrap();
    }
    let uploaded = pool.poll_uploads(&ctx, 8);
    assert_eq!(uploaded.len(), replan.desired_blocks.len());
    assert_eq!(pool.resident_count(), replan.desired_blocks.len());
    for &b in &replan.desired_blocks {
        assert_eq!(
            pool.get_tile(b).unwrap().texture_quality,
            WorldTextureQuality::Ai4kMaster
        );
    }

    // Hot-swap back Ai4kMaster -> OriginalPs2 while still stationary.
    assert!(pool.set_texture_quality(WorldTextureQuality::OriginalPs2));
    assert_eq!(
        pool.resident_count(),
        replan.desired_blocks.len(),
        "all tiles must remain visible during 4K -> OriginalPs2 downgrade"
    );
    let replan_ps2 = streamer
        .force_replan_at(4, 5_000.0, -15_000.0)
        .expect("outdoor replan must emit on downgrade");
    assert_eq!(
        pool.apply_plan(&replan_ps2),
        replan_ps2.desired_blocks.len()
    );
}

#[test]
fn rapid_toggle_and_mid_upgrade_walk_away_evicts_stale_and_late_completions() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig::default()) else {
        return;
    };

    let (job_tx, job_rx) = mpsc::channel::<LoadJob>();
    let (result_tx, result_rx) = mpsc::channel::<LoadedTile>();
    let mut pool = GpuOutdoorTilePool {
        data_dir: PathBuf::new(),
        texture_loader: Arc::new(TextureLoader::new(PathBuf::new(), None::<PathBuf>)),
        tex_cache: OutdoorTextureCache::new(),
        texture_quality: WorldTextureQuality::OriginalPs2,
        enable_sh2ee_world_fixes: false,
        supports_bc: false,
        generation: Arc::new(AtomicU64::new(0)),
        active_area: None,
        resident: BTreeMap::new(),
        in_flight: HashSet::new(),
        collision_dirty: false,
        job_tx: Some(job_tx),
        result_rx,
        workers: Vec::new(),
    };

    let empty_map = |name: &str| MapFile {
        name: name.to_string(),
        batches: Vec::new(),
        materials: Vec::new(),
        textures: HashMap::new(),
    };

    // Seed `ca11` at OriginalPs2 with a collision sector so we can verify `collision_dirty`.
    let gpu_map_11 = Arc::new(GpuMap::from_map_with_room_id(
        &ctx.device,
        &empty_map("ca11"),
        11,
    ));
    pool.seed_tile(
        OutdoorArea::Ca,
        11,
        gpu_map_11,
        Vec::new(),
        Some(CollisionWorld::default()),
    );
    let _ = pool.take_merged_collision_if_dirty();

    let mut streamer = sh2_core::world::OutdoorTileStreamer::new(
        sh2_core::config::OutdoorStreamingMode::ClassicPs2LoadBg2x2,
    );
    streamer.mark_resident_for_area(OutdoorArea::Ca, 11);

    // --- Failure Path A: Rapid toggle OriginalPs2 -> Ai4kMaster -> OriginalPs2 before upload ---
    assert!(pool.set_texture_quality(WorldTextureQuality::Ai4kMaster));
    let replan_4k = streamer
        .force_replan_at(4, 5_000.0, -15_000.0)
        .expect("replan at 4K");
    assert_eq!(pool.apply_plan(&replan_4k), replan_4k.desired_blocks.len());
    while job_rx.try_recv().is_ok() {}

    // Immediately toggle back to OriginalPs2 before any 4K upload finishes.
    assert!(pool.set_texture_quality(WorldTextureQuality::OriginalPs2));
    let replan_back = streamer
        .force_replan_at(4, 5_000.0, -15_000.0)
        .expect("replan back to OriginalPs2");
    let queued_back = pool.apply_plan(&replan_back);
    // `ca11` is already resident at OriginalPs2 so it is skipped by `apply_plan`.
    assert_eq!(queued_back, replan_back.desired_blocks.len() - 1);
    // Re-sync already-resident target-quality tiles onto `streamer` (matching `AppState::sync_outdoor_texture_quality`).
    for &b in &replan_back.desired_blocks {
        if pool
            .get_tile(b)
            .is_some_and(|t| t.texture_quality == WorldTextureQuality::OriginalPs2)
        {
            streamer.mark_resident(b);
        }
    }
    while job_rx.try_recv().is_ok() {}

    // Walk away to Graveyard (`ca20`): `ca11` must be emitted in `evict_blocks` and evicted.
    let plan_graveyard = streamer.plan(4, -75_000.0, -15_000.0);
    assert!(
        plan_graveyard.evict_blocks.contains(&11),
        "re-synced OriginalPs2 tile ca11 must be in evict_blocks when walking away"
    );
    let _ = pool.apply_plan(&plan_graveyard);
    assert!(pool.get(11).is_none(), "ca11 must be evicted from pool");
    assert!(
        pool.collision_dirty,
        "evicting resident tile with .cld must mark collision_dirty"
    );
    let _ = pool.take_merged_collision_if_dirty();
    while job_rx.try_recv().is_ok() {}

    // --- Failure Path B: Mid-upgrade quadrant movement & late completion guard ---
    // Re-seed `ca11` at OriginalPs2 and start an upgrade to Ai4kMaster.
    let gpu_map_11_b = Arc::new(GpuMap::from_map_with_room_id(
        &ctx.device,
        &empty_map("ca11"),
        11,
    ));
    pool.seed_tile(
        OutdoorArea::Ca,
        11,
        gpu_map_11_b,
        Vec::new(),
        Some(CollisionWorld::default()),
    );
    let _ = pool.take_merged_collision_if_dirty();
    assert!(pool.set_texture_quality(WorldTextureQuality::Ai4kMaster));
    let upgrade_gen = pool.generation.load(Ordering::Acquire);
    let replan_upgrade = streamer
        .force_replan_at(4, 5_000.0, -15_000.0)
        .expect("upgrade replan");
    assert_eq!(
        pool.apply_plan(&replan_upgrade),
        replan_upgrade.desired_blocks.len()
    );
    assert!(pool.in_flight.contains(&(OutdoorArea::Ca, 11)));
    while job_rx.try_recv().is_ok() {}

    // Walk away to Graveyard (`ca20`) BEFORE `ca11`'s 4K upgrade completes.
    // Note: `streamer.resident_blocks` is empty, so `plan_move.evict_blocks` is empty!
    let plan_move = streamer.plan(4, -75_000.0, -15_000.0);
    assert!(plan_move.evict_blocks.is_empty());
    assert!(!plan_move.desired_blocks.contains(&11));
    let _ = pool.apply_plan(&plan_move);
    // `apply_plan` must still evict stale-tier `ca11` from both `resident` and `in_flight`.
    assert!(
        pool.get(11).is_none(),
        "stale-tier resident ca11 outside desired_blocks must be evicted"
    );
    assert!(
        !pool.in_flight.contains(&(OutdoorArea::Ca, 11)),
        "in-flight ca11 outside desired_blocks must be dropped"
    );
    assert!(
        pool.collision_dirty,
        "evicting stale-tier resident ca11 with .cld must mark collision_dirty"
    );

    // Late completion for evicted `(Ca, 11)` at the SAME generation followed by live `(Ca, 20)`.
    result_tx
        .send(LoadedTile {
            generation: upgrade_gen,
            area: OutdoorArea::Ca,
            block_no: 11,
            texture_quality: WorldTextureQuality::Ai4kMaster,
            enable_sh2ee_world_fixes: false,
            map: Some(empty_map("ca11")),
            prepared_textures: Vec::new(),
            collision: None,
        })
        .unwrap();
    result_tx
        .send(LoadedTile {
            generation: upgrade_gen,
            area: OutdoorArea::Ca,
            block_no: 20,
            texture_quality: WorldTextureQuality::Ai4kMaster,
            enable_sh2ee_world_fixes: false,
            map: Some(empty_map("ca20")),
            prepared_textures: Vec::new(),
            collision: None,
        })
        .unwrap();

    // With budget = 1, late `(Ca, 11)` must be discarded without consuming budget, and live `(Ca, 20)` must upload.
    let uploaded = pool.poll_uploads(&ctx, 1);
    assert_eq!(uploaded, vec![20]);
    assert!(
        pool.get(11).is_none(),
        "evicted in-flight ca11 must not re-insert itself on late completion"
    );
    assert!(pool.get(20).is_some());
}

#[test]
fn sh2ee_world_fixes_toggle_requeues_only_in_original_ps2_tier() {
    let mut pool = GpuOutdoorTilePool::with_roots(
        PathBuf::new(),
        None,
        WorldTextureQuality::OriginalPs2,
        false,
    );
    assert!(!pool.enable_sh2ee_world_fixes());
    // Toggling enable_sh2ee_world_fixes in OriginalPs2 must bump generation & return true.
    assert!(pool.set_texture_quality_with_fixes(WorldTextureQuality::OriginalPs2, true));
    assert!(pool.enable_sh2ee_world_fixes());
    // Re-applying the same state is a no-op.
    assert!(!pool.set_texture_quality_with_fixes(WorldTextureQuality::OriginalPs2, true));
    // Switching to Ai4kMaster bumps generation; toggling world fixes while in Ai4kMaster is a no-op.
    assert!(pool.set_texture_quality_with_fixes(WorldTextureQuality::Ai4kMaster, true));
    assert!(!pool.set_texture_quality_with_fixes(WorldTextureQuality::Ai4kMaster, false));
}

#[test]
fn sh2_296_btreemap_resident_tiles_iterate_in_deterministic_block_order() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig::default()) else {
        return;
    };
    let mut pool = GpuOutdoorTilePool::with_roots(
        PathBuf::new(),
        None,
        WorldTextureQuality::OriginalPs2,
        false,
    );
    let empty_map = |name: &str| MapFile {
        name: name.to_string(),
        batches: Vec::new(),
        materials: Vec::new(),
        textures: HashMap::new(),
    };
    // Seed out of order: 54, 11, 20, 12.
    for block_no in [54u16, 11, 20, 12] {
        let gpu_map = Arc::new(GpuMap::from_map_with_room_id(
            &ctx.device,
            &empty_map(&format!("ca{block_no:02}")),
            block_no,
        ));
        pool.seed_tile(OutdoorArea::Ca, block_no, gpu_map, Vec::new(), None);
    }

    let expected = [11u16, 12, 20, 54];
    let resident_ids: Vec<u16> = pool.resident_tiles().map(|(id, _)| id).collect();
    assert_eq!(resident_ids, expected);

    let iter_items: Vec<_> = pool.draw_items_iter().collect();
    assert_eq!(iter_items.len(), expected.len());
    for (item, &block_no) in iter_items.iter().zip(&expected) {
        assert!(std::ptr::eq(item.gpu_map, pool.get(block_no).unwrap()));
    }

    let mut collected = Vec::new();
    pool.collect_draw_items(&mut collected);
    assert_eq!(collected.len(), expected.len());
    for (item, &block_no) in collected.iter().zip(&expected) {
        assert!(std::ptr::eq(item.gpu_map, pool.get(block_no).unwrap()));
    }
}

#[test]
fn clear_drains_result_rx_and_stale_load_job_is_skipped() {
    let (result_tx, result_rx) = mpsc::channel::<LoadedTile>();
    let current_gen = Arc::new(AtomicU64::new(5));
    let texture_loader = Arc::new(sh2_assets::formats::texture::TextureLoader::new(
        PathBuf::new(),
        None::<PathBuf>,
    ));
    let mut pool = GpuOutdoorTilePool {
        data_dir: PathBuf::new(),
        texture_loader: Arc::clone(&texture_loader),
        tex_cache: OutdoorTextureCache::new(),
        texture_quality: WorldTextureQuality::OriginalPs2,
        enable_sh2ee_world_fixes: false,
        supports_bc: false,
        generation: Arc::clone(&current_gen),
        active_area: Some(OutdoorArea::Ca),
        resident: BTreeMap::new(),
        in_flight: HashSet::from([(OutdoorArea::Ca, 11)]),
        collision_dirty: false,
        job_tx: None,
        result_rx,
        workers: Vec::new(),
    };

    result_tx
        .send(LoadedTile {
            generation: 5,
            area: OutdoorArea::Ca,
            block_no: 11,
            texture_quality: WorldTextureQuality::OriginalPs2,
            enable_sh2ee_world_fixes: false,
            map: None,
            prepared_textures: Vec::new(),
            collision: None,
        })
        .unwrap();

    // `clear()` must bump atomic generation AND immediately drain `result_rx`.
    pool.clear();
    assert_eq!(current_gen.load(Ordering::Acquire), 6);
    assert!(
        pool.result_rx.try_recv().is_err(),
        "clear() must drain queued completions from result_rx immediately"
    );

    // A stale LoadJob (generation 5 != current 6) must be skipped before disk I/O.
    let stale_job = LoadJob {
        generation: 5,
        area: OutdoorArea::Ca,
        block_no: 11,
        map_rel_path: "bg/ca/ca11.map".to_string(),
        cld_rel_path: "bg/ca/ca11.cld".to_string(),
        map_name: "ca11".to_string(),
        data_dir: PathBuf::new(),
        texture_loader,
        resident_tex_keys: pool.tex_cache.resident_keys_handle(),
        texture_quality: WorldTextureQuality::OriginalPs2,
        enable_sh2ee_world_fixes: false,
        supports_bc: false,
    };
    assert!(loader::process_load_job(stale_job, &current_gen).is_none());
}
