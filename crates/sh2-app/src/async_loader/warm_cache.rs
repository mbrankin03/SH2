//! Byte-budgeted bounded warm-cache layer for shared pickups, `Model_List` props, animated
//! stage models (`stagemdl.c`), and enemy species (`SH2-456`).
//!
//! Replaces immediate `.retain()` GPU eviction across room/stage transitions with a byte-budgeted
//! LRU keyed by [`WarmCachePolicy`] (`(WorldTextureQuality, enable_sh2ee_world_fixes)`):
//! - Desktop budget: [`WARM_CACHE_BUDGET_DESKTOP_BYTES`] (`256 MiB`).
//! - Handheld / Low-RAM budget: [`WARM_CACHE_BUDGET_LOW_RAM_BYTES`] (`64 MiB`).
//! - Pinned session entries: the 7 universal `ITEM_KIND_TABLE` consumables (`SLUS_202.28`
//!   `0x002b97e0`, `sh2pc.exe` `0x0088a0b8`: `0x0703` `x_handbul`, `0x0724` `x_shotbul`, `0x0723`
//!   `x_riflebul`, `0x0700` `x_drink`, `0x0701` `x_firstaid`, `0x0733` `x_ample`, `0x0749`
//!   `x_bullt_revolver`). Note: `x_hyper` does not exist as a retail file; Hyper Spray is
//!   `0x0744` `chr/item/x_wp_sp.mdl` in `Model_List`, whereas the 7th `ITEM_KIND_TABLE` pickup is
//!   *Born from a Wish* revolver bullets (`0x0749`). Pinned consumables remain outside eviction
//!   for the campaign session and are still purged cleanly on Options apply or Title return.

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::atomic::{AtomicU64, Ordering};

use sh2_core::config::WorldTextureQuality;
use sh2_core::types::event::ITEM_KIND_TABLE;

/// Desktop warm-cache byte budget (`256 MiB`, shared across pickups, props, stage models, enemies;
/// `native-upgrade` streaming cache budget with no PS2 counterpart).
pub(crate) const WARM_CACHE_BUDGET_DESKTOP_BYTES: usize = 256 * 1024 * 1024;

/// Handheld / Low-RAM warm-cache byte budget (`64 MiB`, `native-upgrade` streaming cache budget
/// with no PS2 counterpart).
pub(crate) const WARM_CACHE_BUDGET_LOW_RAM_BYTES: usize = 64 * 1024 * 1024;

/// Global monotonic sequence counter so cross-cache LRU trimming evicts the globally oldest entry
/// across pickups, props, stage models, and enemies.
static WARM_CACHE_SEQ: AtomicU64 = AtomicU64::new(1);

#[inline]
fn next_warm_seq() -> u64 {
    WARM_CACHE_SEQ.fetch_add(1, Ordering::Relaxed)
}

/// Returns the active warm-cache byte budget for the current `handheld_low_ram_mode` setting.
#[inline]
#[must_use]
pub(crate) const fn warm_cache_budget_bytes(handheld_low_ram_mode: bool) -> usize {
    if handheld_low_ram_mode {
        WARM_CACHE_BUDGET_LOW_RAM_BYTES
    } else {
        WARM_CACHE_BUDGET_DESKTOP_BYTES
    }
}

/// Normalized policy key governing whether cached decoded/uploaded assets match active Options.
///
/// `enable_sh2ee_world_fixes` is normalized to `false` outside [`WorldTextureQuality::OriginalPs2`],
/// matching `OutdoorTextureKey` (`SH2-270`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct WarmCachePolicy {
    pub quality: WorldTextureQuality,
    pub enable_sh2ee_world_fixes: bool,
}

impl WarmCachePolicy {
    /// Builds a normalized policy key.
    #[inline]
    #[must_use]
    pub(crate) const fn new(quality: WorldTextureQuality, enable_sh2ee_world_fixes: bool) -> Self {
        Self {
            quality,
            enable_sh2ee_world_fixes: matches!(quality, WorldTextureQuality::OriginalPs2)
                && enable_sh2ee_world_fixes,
        }
    }
}

impl Default for WarmCachePolicy {
    fn default() -> Self {
        Self::new(WorldTextureQuality::OriginalPs2, false)
    }
}

/// Single source of truth identifying the 7 universal `ITEM_KIND_TABLE` pickup models
/// (`SLUS_202.28` `0x002b97e0`, `sh2pc.exe` `0x0088a0b8`) pinned for the campaign session.
#[inline]
#[must_use]
pub(crate) fn is_universal_consumable_chr_id(chr_id: u16) -> bool {
    ITEM_KIND_TABLE
        .iter()
        .any(|entry| entry.chr_id > 0 && entry.chr_id as u16 == chr_id)
}

struct WarmEntry<K, V> {
    key: K,
    value: V,
    bytes: usize,
    last_used_seq: u64,
}

/// Generic byte-budgeted LRU warm cache with optional session-pinned entries (`SH2-456`).
///
/// Unpinned entries are stored in `entries` ordered least-recently-used (front) to
/// most-recently-used (back). Pinned entries reside in `pinned`, excluded from byte-budget
/// eviction during the session, yet cleared on [`Self::clear`] or policy mismatch.
pub(crate) struct WarmAssetLru<K, V> {
    policy: WarmCachePolicy,
    budget_bytes: usize,
    pinned: HashMap<K, (V, usize)>,
    entries: Vec<WarmEntry<K, V>>,
    pinned_bytes: usize,
    lru_bytes: usize,
}

impl<K: Eq + Hash, V> WarmAssetLru<K, V> {
    /// Creates an empty warm cache with the given `policy` and unpinned `budget_bytes`.
    #[must_use]
    pub(crate) fn new(policy: WarmCachePolicy, budget_bytes: usize) -> Self {
        Self {
            policy,
            budget_bytes,
            pinned: HashMap::new(),
            entries: Vec::new(),
            pinned_bytes: 0,
            lru_bytes: 0,
        }
    }

    /// Creates an empty warm cache configured with the desktop default budget (`256 MiB`).
    #[must_use]
    pub(crate) fn default_desktop() -> Self {
        Self::new(WarmCachePolicy::default(), WARM_CACHE_BUDGET_DESKTOP_BYTES)
    }

    /// Active normalized cache policy.
    #[inline]
    #[must_use]
    pub(crate) const fn policy(&self) -> WarmCachePolicy {
        self.policy
    }

    /// Active byte budget for unpinned entries.
    #[inline]
    #[must_use]
    pub(crate) const fn budget_bytes(&self) -> usize {
        self.budget_bytes
    }

    /// Total estimated bytes held by unpinned LRU entries.
    #[inline]
    #[must_use]
    pub(crate) const fn lru_bytes(&self) -> usize {
        self.lru_bytes
    }

    /// Total estimated bytes held by session-pinned entries.
    #[cfg(test)]
    #[inline]
    #[must_use]
    pub(crate) const fn pinned_bytes(&self) -> usize {
        self.pinned_bytes
    }

    /// Number of unpinned entries currently retained.
    #[cfg(test)]
    #[inline]
    #[must_use]
    pub(crate) fn lru_len(&self) -> usize {
        self.entries.len()
    }

    /// Number of session-pinned entries currently retained.
    #[cfg(test)]
    #[inline]
    #[must_use]
    pub(crate) fn pinned_len(&self) -> usize {
        self.pinned.len()
    }

    /// Returns `true` if `key` is resident in either pinned or unpinned warm storage.
    #[must_use]
    pub(crate) fn contains_key(&self, key: &K) -> bool {
        self.pinned.contains_key(key) || self.entries.iter().any(|e| &e.key == key)
    }

    /// Sequence stamp of the oldest unpinned entry (for global cross-cache LRU trimming).
    #[must_use]
    pub(crate) fn oldest_unpinned_seq(&self) -> Option<u64> {
        self.entries.first().map(|e| e.last_used_seq)
    }

    /// Evicts the single oldest unpinned entry, returning `true` if one was removed.
    pub(crate) fn evict_oldest_unpinned(&mut self) -> bool {
        if self.entries.is_empty() {
            return false;
        }
        let evicted = self.entries.remove(0);
        self.lru_bytes = self.lru_bytes.saturating_sub(evicted.bytes);
        true
    }

    /// Updates `policy` and `budget_bytes`. Clears both pinned and unpinned entries if `policy`
    /// changed (returning `true`), or trims unpinned entries if `budget_bytes` shrank.
    pub(crate) fn set_policy_and_budget(
        &mut self,
        policy: WarmCachePolicy,
        budget_bytes: usize,
    ) -> bool {
        self.budget_bytes = budget_bytes;
        if self.policy != policy {
            self.policy = policy;
            self.clear();
            return true;
        }
        self.trim_to_budget();
        false
    }

    /// Inserts an asset into warm storage (`pinned = true` bypasses byte-budget eviction).
    pub(crate) fn insert(&mut self, key: K, value: V, bytes: usize, pinned: bool) {
        // Remove any prior copy of `key` first so totals stay exact.
        if let Some((_, old_bytes)) = self.pinned.remove(&key) {
            self.pinned_bytes = self.pinned_bytes.saturating_sub(old_bytes);
        }
        if let Some(pos) = self.entries.iter().position(|e| e.key == key) {
            let old = self.entries.remove(pos);
            self.lru_bytes = self.lru_bytes.saturating_sub(old.bytes);
        }

        if pinned {
            self.pinned_bytes = self.pinned_bytes.saturating_add(bytes);
            self.pinned.insert(key, (value, bytes));
            return;
        }

        if bytes > self.budget_bytes {
            // Single asset exceeds entire warm budget; do not keep it resident post-eviction.
            return;
        }
        while self.lru_bytes.saturating_add(bytes) > self.budget_bytes && !self.entries.is_empty() {
            self.evict_oldest_unpinned();
        }
        self.lru_bytes = self.lru_bytes.saturating_add(bytes);
        self.entries.push(WarmEntry {
            key,
            value,
            bytes,
            last_used_seq: next_warm_seq(),
        });
    }

    /// Moves `key` out of warm storage so the caller can promote it into active room rendering
    /// without duplicating GPU buffers.
    pub(crate) fn take(&mut self, key: &K) -> Option<V> {
        if let Some((val, bytes)) = self.pinned.remove(key) {
            self.pinned_bytes = self.pinned_bytes.saturating_sub(bytes);
            return Some(val);
        }
        let pos = self.entries.iter().position(|e| &e.key == key)?;
        let entry = self.entries.remove(pos);
        self.lru_bytes = self.lru_bytes.saturating_sub(entry.bytes);
        Some(entry.value)
    }

    /// Clears both pinned and unpinned entries (called on Title return or Options apply).
    pub(crate) fn clear(&mut self) {
        self.pinned.clear();
        self.entries.clear();
        self.pinned_bytes = 0;
        self.lru_bytes = 0;
    }

    fn trim_to_budget(&mut self) {
        while self.lru_bytes > self.budget_bytes && !self.entries.is_empty() {
            self.evict_oldest_unpinned();
        }
    }
}

/// Global cross-cache LRU trimmer ensuring combined unpinned bytes across pickups, props,
/// animated stage models, and enemies never exceed `budget_bytes` (`SH2-456`).
pub(crate) fn trim_combined_warm_caches(
    budget_bytes: usize,
    pickups: &mut crate::rooms::campaign_room::pickups::CampaignPickupCache,
    props: &mut crate::rooms::campaign_room::props::CampaignStagePropCache,
    stage_models: &mut crate::rooms::campaign_room::stage_models::CampaignStageModelCache,
    enemies: &mut crate::assets::EnemyAssetCache,
) {
    loop {
        let total = pickups
            .warm_lru_bytes()
            .saturating_add(props.warm_lru_bytes())
            .saturating_add(stage_models.warm_lru_bytes())
            .saturating_add(enemies.warm_lru_bytes());
        if total <= budget_bytes {
            break;
        }
        let candidates = [
            (0usize, pickups.oldest_warm_seq()),
            (1usize, props.oldest_warm_seq()),
            (2usize, stage_models.oldest_warm_seq()),
            (3usize, enemies.oldest_warm_seq()),
        ];
        let Some((victim, _)) = candidates
            .into_iter()
            .filter_map(|(idx, seq)| seq.map(|s| (idx, s)))
            .min_by_key(|&(_, seq)| seq)
        else {
            break;
        };
        let evicted = match victim {
            0 => pickups.evict_oldest_warm(),
            1 => props.evict_oldest_warm(),
            2 => stage_models.evict_oldest_warm(),
            _ => enemies.evict_oldest_warm(),
        };
        if !evicted {
            break;
        }
    }
}

/// Computes the combined unpinned warm-LRU byte total across pickups, props, stage models, and
/// enemies (`SH2-456`).
#[inline]
#[must_use]
pub(crate) fn combined_warm_lru_bytes(
    pickups: &crate::rooms::campaign_room::pickups::CampaignPickupCache,
    props: &crate::rooms::campaign_room::props::CampaignStagePropCache,
    stage_models: &crate::rooms::campaign_room::stage_models::CampaignStageModelCache,
    enemies: &crate::assets::EnemyAssetCache,
) -> usize {
    pickups
        .warm_lru_bytes()
        .saturating_add(props.warm_lru_bytes())
        .saturating_add(stage_models.warm_lru_bytes())
        .saturating_add(enemies.warm_lru_bytes())
}

/// Trims combined warm caches immediately when frame-1 `sync_active_*` demotes unused preloaded
/// assets into `warm_cache` (`SH2-456`), returning `true` if a trim pass ran.
pub(crate) fn trim_warm_caches_if_grew(
    prev_warm_bytes: usize,
    budget_bytes: usize,
    pickups: &mut crate::rooms::campaign_room::pickups::CampaignPickupCache,
    props: &mut crate::rooms::campaign_room::props::CampaignStagePropCache,
    stage_models: &mut crate::rooms::campaign_room::stage_models::CampaignStageModelCache,
    enemies: &mut crate::assets::EnemyAssetCache,
) -> bool {
    if combined_warm_lru_bytes(pickups, props, stage_models, enemies) > prev_warm_bytes {
        trim_combined_warm_caches(budget_bytes, pickups, props, stage_models, enemies);
        true
    } else {
        false
    }
}

#[cfg(test)]
#[path = "warm_cache_tests.rs"]
mod tests;
