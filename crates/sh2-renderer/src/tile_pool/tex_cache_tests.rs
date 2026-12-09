//! Unit & retail-asset tests for [`super::tex_cache::OutdoorTextureCache`] (`SH2-295`).

use std::sync::Arc;
use std::time::{Duration, Instant};

use sh2_core::config::WorldTextureQuality;
use sh2_core::world::{OutdoorArea, OutdoorTileId, TileLoadRequest, TileStreamingPlan};

use crate::context::{prepare_mipmapped_texture_cpu, RenderContext, RendererConfig};

use super::tex_cache::{OutdoorTextureCache, OutdoorTextureKey};
use super::GpuOutdoorTilePool;

fn solid_prepared(rgba: [u8; 4]) -> crate::context::PreparedGpuTexture {
    let pixels = rgba.repeat(4 * 4);
    prepare_mipmapped_texture_cpu(4, 4, &pixels, false)
}

#[test]
fn outdoor_texture_cache_shares_bind_group_on_matching_wrap_and_views_on_differing_wrap() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig::default()) else {
        return;
    };

    let mut cache = OutdoorTextureCache::new();
    let key = OutdoorTextureKey::new(OutdoorArea::Cb, 4242, WorldTextureQuality::Sh2eeHd, false);
    let prepared = solid_prepared([200, 150, 100, 255]);

    // First tile uploads with (true, true).
    let (tex_a, bg_a) = cache.get_or_upload(&ctx, key, &prepared, None, true, true, Some("t1"));
    assert_eq!(cache.live_texture_count(), 1);
    assert_eq!(cache.live_bind_group_count(), 1);

    // Second tile with identical key + identical wrap axes reuses both texture AND bind group.
    let (tex_b, bg_b) = cache.get_or_upload(&ctx, key, &prepared, None, true, true, Some("t2"));
    assert!(
        Arc::ptr_eq(&tex_a, &tex_b),
        "matching key must share CachedGpuTexture Arc"
    );
    assert!(
        Arc::ptr_eq(&bg_a, &bg_b),
        "matching key + wrap must share wgpu::BindGroup Arc"
    );
    assert_eq!(cache.live_texture_count(), 1);
    assert_eq!(cache.live_bind_group_count(), 1);

    // Third tile with identical key + DIFFERING wrap axes (true, false) shares GPU TextureView
    // VRAM while allocating a lightweight new BindGroup for the different sampler.
    let (tex_c, bg_c) = cache.get_or_upload(&ctx, key, &prepared, None, true, false, Some("t3"));
    assert!(
        Arc::ptr_eq(&tex_a, &tex_c),
        "differing wrap axes must still share CachedGpuTexture VRAM"
    );
    assert!(
        Arc::ptr_eq(&tex_a.diffuse_view, &tex_c.diffuse_view),
        "diffuse TextureView must be shared across differing wrap axes"
    );
    assert!(
        !Arc::ptr_eq(&bg_a, &bg_c),
        "differing wrap axes must have distinct sampler BindGroups"
    );
    assert_eq!(cache.live_texture_count(), 1);
    assert_eq!(cache.live_bind_group_count(), 2);

    // Quality-tier isolation: OriginalPs2 key must not collide with Sh2eeHd key.
    let key_ps2 = OutdoorTextureKey::new(
        OutdoorArea::Cb,
        4242,
        WorldTextureQuality::OriginalPs2,
        false,
    );
    let (tex_ps2, bg_ps2) =
        cache.get_or_upload(&ctx, key_ps2, &prepared, None, true, true, Some("t_ps2"));
    assert!(!Arc::ptr_eq(&tex_a, &tex_ps2));
    assert!(!Arc::ptr_eq(&bg_a, &bg_ps2));
    assert_eq!(cache.live_texture_count(), 2);

    // Dropping all references to Sh2eeHd tiles + pruning evicts Weak entries and resident keys.
    drop(bg_a);
    drop(bg_b);
    drop(bg_c);
    drop(tex_a);
    drop(tex_b);
    drop(tex_c);
    cache.prune_dead();
    assert_eq!(cache.live_texture_count(), 1);
    assert!(
        !cache.resident_keys_handle().read().unwrap().contains(&key),
        "pruned Sh2eeHd key must be removed from worker-visible resident_keys"
    );
    assert!(cache
        .resident_keys_handle()
        .read()
        .unwrap()
        .contains(&key_ps2));

    drop(bg_ps2);
    drop(tex_ps2);
    cache.prune_dead();
    assert_eq!(cache.live_texture_count(), 0);
    assert_eq!(cache.live_bind_group_count(), 0);
    assert!(cache.resident_keys_handle().read().unwrap().is_empty());
}

#[test]
fn retail_adjacent_cb_tiles_share_cached_texture_bind_groups() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let data_dir = resolver.data_dir;
    if !data_dir.join("bg/cb/cb54.map").is_file() || !data_dir.join("bg/cb/cb55.map").is_file() {
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig::default()) else {
        return;
    };

    let mut pool = GpuOutdoorTilePool::with_roots(
        data_dir,
        None,
        WorldTextureQuality::OriginalPs2,
        ctx.supports_bc_compression(),
    );

    let plan = TileStreamingPlan {
        area: Some(OutdoorArea::Cb),
        priority_gb_cam: None,
        desired_blocks: vec![54, 55],
        evict_blocks: Vec::new(),
        load_queue: vec![
            TileLoadRequest {
                tile: OutdoorTileId {
                    area: OutdoorArea::Cb,
                    block_no: 54,
                    gx: 0,
                    gz: 0,
                },
                map_rel_path: "bg/cb/cb54.map".to_string(),
                distance_mm: 0.0,
                priority_band: 0,
            },
            TileLoadRequest {
                tile: OutdoorTileId {
                    area: OutdoorArea::Cb,
                    block_no: 55,
                    gx: 0,
                    gz: 0,
                },
                map_rel_path: "bg/cb/cb55.map".to_string(),
                distance_mm: 1.0,
                priority_band: 1,
            },
        ],
    };
    assert_eq!(pool.apply_plan(&plan), 2);

    let deadline = Instant::now() + Duration::from_secs(10);
    while pool.resident_count() < 2 && Instant::now() < deadline {
        pool.poll_uploads(&ctx, 2);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(pool.resident_count(), 2, "cb54 and cb55 must both upload");

    let t54 = pool.get_tile(54).expect("cb54 resident");
    let t55 = pool.get_tile(55).expect("cb55 resident");
    let shared_bgs = t54
        .texture_bind_groups
        .iter()
        .filter(|bg54| {
            !Arc::ptr_eq(bg54, &ctx.default_texture_bind_group)
                && t55
                    .texture_bind_groups
                    .iter()
                    .any(|bg55| Arc::ptr_eq(bg54, bg55))
        })
        .count();
    assert!(
        shared_bgs > 0,
        "adjacent retail Town East tiles cb54 & cb55 must share deduplicated texture BindGroups"
    );

    // Clearing the pool must drop all Weak entries cleanly.
    pool.clear();
    assert_eq!(pool.cached_texture_count(), 0);
    assert_eq!(pool.cached_bind_group_count(), 0);
}
