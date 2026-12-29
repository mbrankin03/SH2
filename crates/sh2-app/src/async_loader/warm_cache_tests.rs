//! Deterministic unit tests for [`super::WarmAssetLru`], byte budgets, 7 universal
//! `ITEM_KIND_TABLE` consumables, policy invalidation, and Title purge (`SH2-456`).

use super::*;

#[test]
fn budgets_match_desktop_256mib_and_low_ram_64mib() {
    assert_eq!(WARM_CACHE_BUDGET_DESKTOP_BYTES, 256 * 1024 * 1024);
    assert_eq!(WARM_CACHE_BUDGET_LOW_RAM_BYTES, 64 * 1024 * 1024);
    assert_eq!(
        warm_cache_budget_bytes(false),
        WARM_CACHE_BUDGET_DESKTOP_BYTES
    );
    assert_eq!(
        warm_cache_budget_bytes(true),
        WARM_CACHE_BUDGET_LOW_RAM_BYTES
    );
}

#[test]
fn universal_consumables_match_all_seven_item_kind_table_entries() {
    let expected = [
        0x0703u16, // x_handbul
        0x0724,    // x_shotbul
        0x0723,    // x_riflebul
        0x0700,    // x_drink
        0x0701,    // x_firstaid
        0x0733,    // x_ample
        0x0749,    // x_bullt_revolver
    ];
    for id in expected {
        assert!(
            is_universal_consumable_chr_id(id),
            "expected universal consumable chr_id {id:#06x} to be pinned"
        );
    }
    // Non-consumable props / quest items must NOT be pinned.
    assert!(!is_universal_consumable_chr_id(0x0300));
    assert!(!is_universal_consumable_chr_id(0x0525));
    assert!(!is_universal_consumable_chr_id(0x0746));
    assert!(!is_universal_consumable_chr_id(0x0000));
}

#[test]
fn byte_budget_evicts_lru_and_preserves_pinned_consumables() {
    const MIB: usize = 1024 * 1024;
    let policy = WarmCachePolicy::new(WorldTextureQuality::Ai4kMaster, false);
    let mut cache: WarmAssetLru<u16, &'static str> = WarmAssetLru::new(policy, 64 * MIB);

    // Pin a universal consumable (outside byte budget eviction).
    cache.insert(0x0700, "x_drink", 16 * MIB, true);
    assert_eq!(cache.pinned_len(), 1);
    assert_eq!(cache.pinned_bytes(), 16 * MIB);
    assert_eq!(cache.lru_bytes(), 0);

    // Insert 2 unpinned 32 MiB props (fills 64 MiB low-RAM budget).
    cache.insert(0x0300, "c1b", 32 * MIB, false);
    cache.insert(0x0301, "c2b", 32 * MIB, false);
    assert_eq!(cache.lru_len(), 2);
    assert_eq!(cache.lru_bytes(), 64 * MIB);

    // Touch 0x0300 by taking & re-inserting so 0x0301 becomes LRU.
    assert_eq!(cache.take(&0x0300), Some("c1b"));
    cache.insert(0x0300, "c1b", 32 * MIB, false);

    // Insert a 3rd 32 MiB prop -> evicts 0x0301, preserves 0x0300, 0x0302, AND pinned 0x0700.
    cache.insert(0x0302, "c3b", 32 * MIB, false);
    assert_eq!(cache.lru_len(), 2);
    assert_eq!(cache.lru_bytes(), 64 * MIB);
    assert!(!cache.contains_key(&0x0301));
    assert!(cache.contains_key(&0x0300));
    assert!(cache.contains_key(&0x0302));
    assert!(cache.contains_key(&0x0700));

    // A single unpinned entry larger than the budget is dropped immediately without evicting valid entries.
    cache.insert(0x0303, "huge", 80 * MIB, false);
    assert!(!cache.contains_key(&0x0303));
    assert_eq!(cache.lru_len(), 2);
    assert!(cache.contains_key(&0x0700));

    // Shrinking budget down to 32 MiB evicts LRU (`0x0300`) while preserving `0x0302` and pinned `0x0700`.
    cache.set_policy_and_budget(policy, 32 * MIB);
    assert_eq!(cache.lru_len(), 1);
    assert!(!cache.contains_key(&0x0300));
    assert!(cache.contains_key(&0x0302));
    assert!(cache.contains_key(&0x0700));
}

#[test]
fn policy_change_and_clear_purge_both_pinned_and_unpinned_entries() {
    let policy_ps2_raw = WarmCachePolicy::new(WorldTextureQuality::OriginalPs2, false);
    let policy_ps2_fix = WarmCachePolicy::new(WorldTextureQuality::OriginalPs2, true);
    let policy_4k = WarmCachePolicy::new(WorldTextureQuality::Ai4kMaster, false);
    let policy_4k_fix = WarmCachePolicy::new(WorldTextureQuality::Ai4kMaster, true);

    assert_ne!(policy_ps2_raw, policy_ps2_fix);
    assert_eq!(policy_4k, policy_4k_fix);

    let mut cache: WarmAssetLru<u16, u32> =
        WarmAssetLru::new(policy_ps2_raw, WARM_CACHE_BUDGET_DESKTOP_BYTES);
    cache.insert(0x0700, 1, 1024, true);
    cache.insert(0x0300, 2, 2048, false);
    assert_eq!(cache.pinned_len(), 1);
    assert_eq!(cache.lru_len(), 1);

    // Toggling enable_sh2ee_world_fixes in OriginalPs2 purges everything.
    assert!(cache.set_policy_and_budget(policy_ps2_fix, WARM_CACHE_BUDGET_DESKTOP_BYTES));
    assert_eq!(cache.pinned_len(), 0);
    assert_eq!(cache.lru_len(), 0);
    assert_eq!(cache.pinned_bytes(), 0);
    assert_eq!(cache.lru_bytes(), 0);

    // Re-populate and test Title purge via clear().
    cache.insert(0x0701, 3, 4096, true);
    cache.insert(0x0301, 4, 8192, false);
    cache.clear();
    assert_eq!(cache.pinned_len(), 0);
    assert_eq!(cache.lru_len(), 0);
    assert_eq!(cache.pinned_bytes(), 0);
    assert_eq!(cache.lru_bytes(), 0);
}
