//! Defense-in-depth `GpuOutdoorTilePool::apply_plan` tests (`SH2-314`).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::{mpsc, Arc};

use sh2_assets::formats::map::MapFile;
use sh2_assets::formats::texture::TextureLoader;
use sh2_core::config::WorldTextureQuality;
use sh2_core::world::{OutdoorArea, OutdoorTileId, TileLoadRequest, TileStreamingPlan};

use crate::tile_pool::loader::{LoadJob, LoadedTile};
use crate::tile_pool::tex_cache::OutdoorTextureCache;
use crate::tile_pool::GpuOutdoorTilePool;
use crate::{GpuMap, RenderContext, RendererConfig};

#[test]
fn apply_plan_requeues_missing_desired_blocks_even_when_load_queue_is_empty() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig::default()) else {
        return;
    };

    let (job_tx, job_rx) = mpsc::channel::<LoadJob>();
    let (_result_tx, result_rx) = mpsc::channel::<LoadedTile>();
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

    let empty_map = MapFile {
        name: "cb47".to_string(),
        batches: Vec::new(),
        materials: Vec::new(),
        textures: HashMap::new(),
    };
    let gpu_map_47 = Arc::new(GpuMap::from_map_with_room_id(&ctx.device, &empty_map, 47));
    pool.seed_tile(OutdoorArea::Cb, 47, gpu_map_47, Vec::new(), None);

    // Simulate a stale delta plan where `desired_blocks` includes `cb47` and `cb44`,
    // `load_queue` is empty, and only `cb47` is actually resident in the pool.
    let stale_plan = TileStreamingPlan {
        area: Some(OutdoorArea::Cb),
        priority_gb_cam: Some("bg/cb/cbGB.cam"),
        desired_blocks: vec![47, 44],
        load_queue: Vec::new(),
        evict_blocks: Vec::new(),
    };

    let queued = pool.apply_plan(&stale_plan);
    assert_eq!(queued, 1, "missing desired block cb44 must be re-queued");
    assert_eq!(pool.in_flight_count(), 1);

    let job = job_rx.try_recv().expect("expected queued LoadJob for cb44");
    assert_eq!(job.area, OutdoorArea::Cb);
    assert_eq!(job.block_no, 44);
    assert_eq!(job.map_rel_path, "bg/cb/cb44.map");
    assert_eq!(job.cld_rel_path, "bg/cb/cb44.cld");
    assert_eq!(job.map_name, "cb44");
    assert!(job_rx.try_recv().is_err(), "cb47 must not be re-queued");

    // Re-applying the same plan while cb44 is already in_flight must not duplicate-queue it.
    let queued_again = pool.apply_plan(&stale_plan);
    assert_eq!(queued_again, 0);
    assert!(job_rx.try_recv().is_err());

    // `load_queue` entries that are evicted or outside `desired_blocks` must be skipped.
    let contradictory_plan = TileStreamingPlan {
        area: Some(OutdoorArea::Cb),
        priority_gb_cam: Some("bg/cb/cbGB.cam"),
        desired_blocks: vec![47, 44],
        load_queue: vec![
            TileLoadRequest {
                tile: OutdoorTileId {
                    area: OutdoorArea::Cb,
                    block_no: 44,
                    gx: -5,
                    gz: -3,
                },
                map_rel_path: "bg/cb/cb44.map".to_string(),
                distance_mm: 168.35,
                priority_band: 0,
            },
            TileLoadRequest {
                tile: OutdoorTileId {
                    area: OutdoorArea::Cb,
                    block_no: 29,
                    gx: -3,
                    gz: -2,
                },
                map_rel_path: "bg/cb/cb29.map".to_string(),
                distance_mm: 20_000.0,
                priority_band: 7,
            },
        ],
        evict_blocks: vec![44],
    };
    let queued_contradictory = pool.apply_plan(&contradictory_plan);
    assert_eq!(queued_contradictory, 0);
    assert!(job_rx.try_recv().is_err());
}
