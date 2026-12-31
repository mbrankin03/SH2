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
    let key = OutdoorTextureKey::new(
        OutdoorArea::Cb,
        4242,
        WorldTextureQuality::Sh2eeHd,
        false,
        false,
    );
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

#[test]
fn in_place_tile_replacement_immediately_purges_old_tier_keys_from_cache() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig::default()) else {
        return;
    };

    let (result_tx, result_rx) = std::sync::mpsc::channel::<super::loader::LoadedTile>();
    let mut pool = GpuOutdoorTilePool {
        data_dir: std::path::PathBuf::new(),
        texture_loader: Arc::new(sh2_assets::formats::texture::TextureLoader::new(
            std::path::PathBuf::new(),
            None::<std::path::PathBuf>,
        )),
        tex_cache: OutdoorTextureCache::new(),
        texture_quality: WorldTextureQuality::OriginalPs2,
        enable_sh2ee_world_fixes: false,
        supports_bc: false,
        generation: Arc::new(std::sync::atomic::AtomicU64::new(1)),
        active_area: Some(OutdoorArea::Cb),
        resident: std::collections::BTreeMap::new(),
        in_flight: std::collections::HashSet::from([(OutdoorArea::Cb, 54)]),
        collision_dirty: false,
        job_tx: None,
        result_rx,
        workers: Vec::new(),
    };

    let make_tile = |generation: u64, quality: WorldTextureQuality| {
        let mut map = sh2_assets::formats::map::MapFile {
            name: "cb54".to_string(),
            batches: Vec::new(),
            materials: vec![sh2_assets::formats::map::MapMaterial {
                mode: 0,
                texture_id: 777,
                color: 0xFFFF_FFFF,
                overlay: 0,
                specularity: 0.0,
            }],
            textures: std::collections::HashMap::new(),
        };
        map.textures.insert(
            777,
            sh2_assets::formats::map::MapTexture {
                id: 777,
                width: 4,
                height: 4,
                kind: sh2_assets::formats::map::MapTexture::KIND_RGBA8,
                data: [128u8, 128, 128, 255].repeat(4 * 4),
            },
        );
        super::loader::LoadedTile {
            generation,
            area: OutdoorArea::Cb,
            block_no: 54,
            texture_quality: quality,
            enable_sh2ee_world_fixes: false,
            map: Some(map),
            prepared_textures: vec![super::loader::PreparedTileTexture {
                tex_id: 777,
                wrap_u: true,
                wrap_v: true,
                suppress_normal: false,
                payload: super::loader::TileTexturePayload::Prepared {
                    diffuse: solid_prepared([128, 128, 128, 255]),
                    normal: None,
                },
            }],
            collision: None,
        }
    };

    // Upload block 54 at OriginalPs2.
    result_tx
        .send(make_tile(1, WorldTextureQuality::OriginalPs2))
        .unwrap();
    assert_eq!(pool.poll_uploads(&ctx, 1), vec![54]);
    let old_key = OutdoorTextureKey::new(
        OutdoorArea::Cb,
        777,
        WorldTextureQuality::OriginalPs2,
        false,
        false,
    );
    let new_key = OutdoorTextureKey::new(
        OutdoorArea::Cb,
        777,
        WorldTextureQuality::Sh2eeHd,
        false,
        false,
    );
    assert_eq!(pool.cached_texture_count(), 1);
    assert!(pool
        .tex_cache
        .resident_keys_handle()
        .read()
        .unwrap()
        .contains(&old_key));

    // Hot-swap quality to Sh2eeHd and replace block 54 in place.
    assert!(pool.set_texture_quality(WorldTextureQuality::Sh2eeHd));
    let new_gen = pool.generation.load(std::sync::atomic::Ordering::Acquire);
    pool.in_flight.insert((OutdoorArea::Cb, 54));
    result_tx
        .send(make_tile(new_gen, WorldTextureQuality::Sh2eeHd))
        .unwrap();
    assert_eq!(pool.poll_uploads(&ctx, 1), vec![54]);

    // Old OriginalPs2 key must be purged immediately after in-place replacement.
    assert_eq!(
        pool.cached_texture_count(),
        1,
        "replaced tile's old-tier texture must be dropped before prune_dead()"
    );
    let keys = pool.tex_cache.resident_keys_handle();
    let guard = keys.read().unwrap();
    assert!(
        !guard.contains(&old_key),
        "old OriginalPs2 key must be purged from worker-visible resident_keys"
    );
    assert!(
        guard.contains(&new_key),
        "new Sh2eeHd key must be present in worker-visible resident_keys"
    );
}

#[test]
fn outdoor_texture_key_separates_packed_atlas_from_wrapping_surfaces() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig::default()) else {
        return;
    };

    let mut cache = OutdoorTextureCache::new();
    let key_wrap = OutdoorTextureKey::new(
        OutdoorArea::Cb,
        2497,
        WorldTextureQuality::Ai4kMaster,
        false,
        false,
    );
    let key_atlas = OutdoorTextureKey::new(
        OutdoorArea::Cb,
        2497,
        WorldTextureQuality::Ai4kMaster,
        false,
        true,
    );
    assert_ne!(
        key_wrap, key_atlas,
        "packed-atlas and wrapping keys for the same tid must not collide"
    );

    let prep_wrap = solid_prepared([160, 160, 150, 255]);
    let mut prep_atlas = solid_prepared([160, 160, 150, 255]);
    prep_atlas.use_bilinear_1x = true;
    prep_atlas.mip_levels.truncate(1);

    let (tex_wrap, bg_wrap) =
        cache.get_or_upload(&ctx, key_wrap, &prep_wrap, None, true, false, Some("wrap"));
    let (tex_atlas, bg_atlas) = cache.get_or_upload(
        &ctx,
        key_atlas,
        &prep_atlas,
        None,
        false,
        false,
        Some("atlas"),
    );

    assert!(
        !Arc::ptr_eq(&tex_wrap, &tex_atlas),
        "packed-atlas surface must not reuse wrapping GPU texture"
    );
    assert!(!Arc::ptr_eq(&bg_wrap, &bg_atlas));
    assert!(!tex_wrap.use_bilinear_1x);
    assert!(tex_atlas.use_bilinear_1x);
    assert_eq!(cache.live_texture_count(), 2);
}

#[test]
fn prepare_single_tile_texture_cpu_propagates_packed_atlas_mode_for_diffuse_and_normal() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let loader = sh2_assets::formats::texture::TextureLoader::new(
        &resolver.data_dir,
        resolver.sh2e_dir.as_deref(),
    );

    // 1. Opaque 1024x1024 BC1 map texture: packed atlas caps mips at 512 (1024, 512) and uses
    //    1x bilinear; wrapping mode keeps full mip chain and anisotropic filtering.
    let rgba_1024 = [140u8, 135, 130, 255].repeat(1024 * 1024);
    let bc1_1024 = sh2_assets::formats::dxt::encode_dxt_rgba(&rgba_1024, 1024, 1024, 1);
    let make_tex = || sh2_assets::formats::map::MapTexture {
        id: 999_999,
        width: 1024,
        height: 1024,
        kind: sh2_assets::formats::map::MapTexture::KIND_DXT1,
        data: bc1_1024.clone(),
    };

    let (diff_atlas, _) = super::loader::prepare_single_tile_texture_cpu(
        &loader,
        make_tex(),
        999_999,
        WorldTextureQuality::OriginalPs2,
        true,
        true,
    )
    .expect("packed atlas diffuse");
    assert!(diff_atlas.use_bilinear_1x);
    assert_eq!(
        diff_atlas
            .mip_levels
            .iter()
            .map(|m| (m.0, m.1))
            .collect::<Vec<_>>(),
        vec![(1024, 1024), (512, 512)]
    );

    let (diff_wrap, _) = super::loader::prepare_single_tile_texture_cpu(
        &loader,
        make_tex(),
        999_999,
        WorldTextureQuality::OriginalPs2,
        true,
        false,
    )
    .expect("wrapping diffuse");
    assert!(!diff_wrap.use_bilinear_1x);
    assert!(diff_wrap.mip_levels.len() > 2);

    // 2. Retail `cb52.map` `tid=2497` (cutout packed atlas): verify `!wrap_u && !wrap_v` keeps
    //    the 512 mip floor to prevent zero-gutter cross-tile bleed while enabling 16x aniso in
    //    `Ai4kMaster` (`SH2-486`), keeps whole-atlas 4K PBR normal map binding strictly suppressed
    //    (`SH2-361`), and keeps `OriginalPs2` capped at 512 + 1x bilinear.
    if resolver.data_dir.join("bg/cb/cb52.map").is_file()
        && loader.load_4k_normal_dds_for_mode(2497, false).is_some()
    {
        let cb52 = loader
            .load_map_for_enhancement("bg/cb/cb52.map", "cb52", true, true)
            .expect("load 4k cb52");
        let (wu, wv) = cb52.texture_uv_wrap_axes(2497);
        assert_eq!((wu, wv), (false, false), "cb52 tid=2497 is a packed atlas");
        let tex_2497 = cb52.textures.get(&2497).expect("cb52 tid=2497").clone();
        let (diff, norm) = super::loader::prepare_single_tile_texture_cpu(
            &loader,
            tex_2497.clone(),
            2497,
            WorldTextureQuality::Ai4kMaster,
            true,
            !wu && !wv,
        )
        .expect("prepare cb52 tid=2497");
        assert!(
            !diff.use_bilinear_1x,
            "cb52 Ai4kMaster cutout packed atlas enables 16x aniso (SH2-486)"
        );
        assert!(
            diff.mip_levels.iter().all(|m| m.0 >= 512 || m.1 >= 512),
            "cb52 Ai4kMaster cutout packed atlas preserves 512 mip floor against seam bleed (SH2-486)"
        );
        assert!(
            norm.is_none(),
            "cb52 packed atlas tid=2497 must suppress whole-atlas 4K PBR normal map (SH2-361)"
        );

        let (diff_ps2, norm_ps2) = super::loader::prepare_single_tile_texture_cpu(
            &loader,
            tex_2497,
            2497,
            WorldTextureQuality::OriginalPs2,
            true,
            !wu && !wv,
        )
        .expect("prepare cb52 tid=2497 OriginalPs2");
        assert!(diff_ps2.use_bilinear_1x);
        assert!(diff_ps2.mip_levels.iter().all(|m| m.0 >= 512 || m.1 >= 512));
        assert!(norm_ps2.is_none());
    }
}

#[test]
fn sh2_511_outdoor_key_suppress_normal_isolation_and_non_pbr_normalization() {
    let ai_single = OutdoorTextureKey::new(
        OutdoorArea::Cb,
        2497,
        WorldTextureQuality::Ai4kMaster,
        false,
        true,
    )
    .with_suppress_normal(false);
    let ai_multi = OutdoorTextureKey::new(
        OutdoorArea::Cb,
        2497,
        WorldTextureQuality::Ai4kMaster,
        false,
        true,
    )
    .with_suppress_normal(true);
    assert_ne!(
        ai_single, ai_multi,
        "SingleRect (normal enabled) and MultiSubRectPacked (normal suppressed) must isolate in Ai4kMaster"
    );
    assert!(!ai_single.suppress_normal);
    assert!(ai_multi.suppress_normal);

    for tier in [
        WorldTextureQuality::OriginalPs2,
        WorldTextureQuality::Sh2eeHd,
    ] {
        let a = OutdoorTextureKey::new(OutdoorArea::Cb, 2497, tier, false, true)
            .with_suppress_normal(false);
        let b = OutdoorTextureKey::new(OutdoorArea::Cb, 2497, tier, false, true)
            .with_suppress_normal(true);
        assert_eq!(a, b);
        assert!(!a.suppress_normal);
        assert!(!b.suppress_normal);
    }
}
