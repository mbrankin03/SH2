//! Unit tests for [`super::indoor_tex_cache::IndoorMapTextureCache`] and
//! [`super::GpuOutdoorTilePool::seed_prepared_tile`] (`SH2-456`).

use std::collections::HashMap;
use std::sync::Arc;

use sh2_assets::formats::map::{MapFile, MapMaterial};
use sh2_core::config::WorldTextureQuality;
use sh2_core::world::OutdoorArea;

use crate::context::{prepare_mipmapped_texture_cpu, RenderContext, RendererConfig};
use crate::gpu_map::GpuMap;

use super::indoor_tex_cache::{
    extract_indoor_area_prefix, IndoorMapTextureCache, IndoorMapTextureKey,
};
use super::tex_cache::OutdoorTextureKey;
use super::{GpuOutdoorTilePool, SeedTileTexture};

fn solid_prepared(dim: u32, rgba: [u8; 4]) -> crate::context::PreparedGpuTexture {
    let pixels = rgba.repeat((dim * dim) as usize);
    prepare_mipmapped_texture_cpu(dim, dim, &pixels, false)
}

#[test]
fn extract_indoor_area_prefix_handles_paths_and_room_ids() {
    assert_eq!(extract_indoor_area_prefix("ap50"), "ap");
    assert_eq!(extract_indoor_area_prefix("HP01"), "hp");
    assert_eq!(extract_indoor_area_prefix("bg/ps/ps66.map"), "ps");
    assert_eq!(extract_indoor_area_prefix("data/bg2/ma/ma03.map"), "ma");
}

#[test]
fn indoor_map_texture_cache_deduplicates_isolates_keys_and_enforces_byte_budget() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig::default()) else {
        return;
    };

    let tex_64 = solid_prepared(64, [180, 120, 90, 255]);
    let one_bytes = tex_64.estimated_bytes();
    assert!(one_bytes > 0);

    // Budget fits exactly 2 entries of `tex_64`.
    let mut cache = IndoorMapTextureCache::new(one_bytes * 2);

    let key_ap_wrap =
        IndoorMapTextureKey::new("ap", 1001, WorldTextureQuality::OriginalPs2, false, false);
    let (t1, bg1) = cache.get_or_upload(
        &ctx,
        key_ap_wrap.clone(),
        &tex_64,
        None,
        true,
        true,
        Some("a"),
    );
    assert_eq!(cache.len(), 1);
    assert_eq!(cache.miss_count(), 1);
    assert_eq!(cache.hit_count(), 0);
    assert_eq!(cache.total_bytes(), one_bytes);

    // Identical key + wrap hits both TextureView and BindGroup.
    let (t2, bg2) = cache.get_or_upload(
        &ctx,
        key_ap_wrap.clone(),
        &tex_64,
        None,
        true,
        true,
        Some("b"),
    );
    assert!(Arc::ptr_eq(&t1, &t2));
    assert!(Arc::ptr_eq(&bg1, &bg2));
    assert_eq!(cache.miss_count(), 1);
    assert_eq!(cache.hit_count(), 1);

    // Differing wrap shares TextureView VRAM while creating a distinct BindGroup.
    let (t3, bg3) = cache.get_or_upload(
        &ctx,
        key_ap_wrap.clone(),
        &tex_64,
        None,
        false,
        true,
        Some("c"),
    );
    assert!(Arc::ptr_eq(&t1, &t3));
    assert!(!Arc::ptr_eq(&bg1, &bg3));
    assert_eq!(cache.len(), 1);
    assert_eq!(cache.total_bytes(), one_bytes);

    // Key isolation: packed atlas, area prefix, quality tier, and OriginalPs2 sh2ee fix toggle
    // must NOT alias each other.
    let key_packed =
        IndoorMapTextureKey::new("ap", 1001, WorldTextureQuality::OriginalPs2, false, true);
    let key_hp =
        IndoorMapTextureKey::new("hp", 1001, WorldTextureQuality::OriginalPs2, false, false);
    let key_fixes =
        IndoorMapTextureKey::new("ap", 1001, WorldTextureQuality::OriginalPs2, true, false);
    let key_4k =
        IndoorMapTextureKey::new("ap", 1001, WorldTextureQuality::Ai4kMaster, false, false);
    let key_4k_fixes =
        IndoorMapTextureKey::new("ap", 1001, WorldTextureQuality::Ai4kMaster, true, false);
    // Outside OriginalPs2, enable_sh2ee_world_fixes normalizes to false.
    assert_eq!(key_4k, key_4k_fixes);
    assert_ne!(key_ap_wrap, key_packed);
    assert_ne!(key_ap_wrap, key_hp);
    assert_ne!(key_ap_wrap, key_fixes);
    assert_ne!(key_ap_wrap, key_4k);

    // Inserting `key_packed` fills budget (2/2).
    let _ = cache.get_or_upload(&ctx, key_packed.clone(), &tex_64, None, false, false, None);
    assert_eq!(cache.len(), 2);
    assert_eq!(cache.total_bytes(), one_bytes * 2);

    // Refresh `key_ap_wrap` so `key_packed` becomes LRU, then insert `key_hp` -> evicts `key_packed`.
    assert!(cache
        .get_if_cached(&ctx, &key_ap_wrap, true, true, None)
        .is_some());
    let _ = cache.get_or_upload(&ctx, key_hp.clone(), &tex_64, None, true, true, None);
    assert_eq!(cache.len(), 2);
    assert!(cache.contains_key(&key_ap_wrap));
    assert!(cache.contains_key(&key_hp));
    assert!(!cache.contains_key(&key_packed));
    assert!(
        !cache
            .resident_keys_handle()
            .read()
            .unwrap()
            .contains(&key_packed),
        "evicted key must be removed from worker-visible resident_keys"
    );

    // Shrinking budget down to 1 entry evicts the LRU entry (`key_ap_wrap`).
    cache.set_budget_bytes(one_bytes);
    assert_eq!(cache.len(), 1);
    assert!(!cache.contains_key(&key_ap_wrap));
    assert!(cache.contains_key(&key_hp));

    // Clear removes all entries and resets total_bytes to 0.
    cache.clear();
    assert!(cache.is_empty());
    assert_eq!(cache.total_bytes(), 0);
}

#[test]
fn seed_prepared_tile_registers_in_outdoor_texture_cache_for_neighbor_reuse() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig::default()) else {
        return;
    };

    let mut pool = GpuOutdoorTilePool::with_roots(
        std::path::PathBuf::new(),
        None,
        WorldTextureQuality::Ai4kMaster,
        false,
    );
    let make_map = |name: &str, tex_id: u16| MapFile {
        name: name.to_string(),
        batches: Vec::new(),
        materials: vec![MapMaterial {
            mode: 0,
            texture_id: tex_id,
            color: 0xffff_ffff,
            overlay: 0,
            specularity: 0.0,
        }],
        textures: HashMap::new(),
    };
    let shared_tid = 7777u32;
    let map64 = make_map("cb64", shared_tid as u16);
    let gpu64 = Arc::new(GpuMap::from_map_with_room_id(&ctx.device, &map64, 64));
    let prep64 = vec![SeedTileTexture {
        tex_id: shared_tid,
        wrap_u: true,
        wrap_v: true,
        suppress_normal: false,
        diffuse: solid_prepared(16, [120, 120, 120, 255]),
        normal: None,
    }];

    pool.seed_prepared_tile(&ctx, OutdoorArea::Cb, 64, gpu64, map64, prep64, None);
    assert_eq!(pool.cached_texture_count(), 1);
    assert_eq!(pool.cached_bind_group_count(), 1);

    let expected_key = OutdoorTextureKey::new(
        OutdoorArea::Cb,
        shared_tid,
        WorldTextureQuality::Ai4kMaster,
        false,
        false,
    );
    assert!(
        pool.tex_cache
            .resident_keys_handle()
            .read()
            .unwrap()
            .contains(&expected_key),
        "seed_prepared_tile must populate worker-visible resident_keys so streamed neighbors hit ReuseCached"
    );

    // Seeding neighbor `cb62` sharing `shared_tid` must reuse the exact same BindGroup/TextureView.
    let map62 = make_map("cb62", shared_tid as u16);
    let gpu62 = Arc::new(GpuMap::from_map_with_room_id(&ctx.device, &map62, 62));
    let prep62 = vec![SeedTileTexture {
        tex_id: shared_tid,
        wrap_u: true,
        wrap_v: true,
        suppress_normal: false,
        diffuse: solid_prepared(16, [120, 120, 120, 255]),
        normal: None,
    }];
    pool.seed_prepared_tile(&ctx, OutdoorArea::Cb, 62, gpu62, map62, prep62, None);
    assert_eq!(
        pool.cached_texture_count(),
        1,
        "shared texture across cb64 and cb62 must remain deduplicated to 1 GPU texture"
    );
    assert!(Arc::ptr_eq(
        &pool.get_tile(64).unwrap().texture_bind_groups[0],
        &pool.get_tile(62).unwrap().texture_bind_groups[0],
    ));
}

#[test]
fn sh2_511_indoor_key_suppress_normal_isolation_and_non_pbr_normalization() {
    let ai_single =
        IndoorMapTextureKey::new("hp", 6224, WorldTextureQuality::Ai4kMaster, false, true)
            .with_suppress_normal(false);
    let ai_multi =
        IndoorMapTextureKey::new("hp", 6224, WorldTextureQuality::Ai4kMaster, false, true)
            .with_suppress_normal(true);
    assert_ne!(
        ai_single, ai_multi,
        "SingleRect (normal enabled) and MultiSubRectPacked (normal suppressed) must isolate in Ai4kMaster"
    );
    assert!(!ai_single.suppress_normal);
    assert!(ai_multi.suppress_normal);

    let neural_single =
        IndoorMapTextureKey::new("hp", 6224, WorldTextureQuality::Ai4kNeuralPbr, false, true)
            .with_suppress_normal(false);
    let neural_multi =
        IndoorMapTextureKey::new("hp", 6224, WorldTextureQuality::Ai4kNeuralPbr, false, true)
            .with_suppress_normal(true);
    assert_ne!(neural_single, neural_multi);

    // Non-PBR quality tiers must normalize `suppress_normal` to `false` so keys never split.
    for tier in [
        WorldTextureQuality::OriginalPs2,
        WorldTextureQuality::Sh2eeHd,
    ] {
        let a = IndoorMapTextureKey::new("hp", 6224, tier, false, true).with_suppress_normal(false);
        let b = IndoorMapTextureKey::new("hp", 6224, tier, false, true).with_suppress_normal(true);
        assert_eq!(a, b);
        assert!(!a.suppress_normal);
        assert!(!b.suppress_normal);
    }
}
