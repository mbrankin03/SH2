//! Bounded LRU cache for decoded cutaway textures (`SH2-175`, `SH2-510`).
//!
//! Prevents unbounded RAM accumulation across long Campaign / Story Progression sessions when
//! viewing many high-resolution (`2048x2048` / `4096x4096`) cutaway stills by enforcing both an
//! entry cap and a byte budget (`64 MiB` desktop / `16 MiB` `low_ram_profile`; `native-upgrade`).

use sh2_assets::CutawayTextureAsset;
use sh2_core::CutawayQuality;

/// Default maximum number of decoded cutaway textures retained in RAM simultaneously
/// (`native-upgrade`, `SH2-175`).
pub(crate) const DEFAULT_CUTAWAY_CACHE_CAPACITY: usize = 8;

/// Desktop RAM byte budget for decoded cutaway textures (`64 MiB`; `native-upgrade`, `SH2-510`).
pub(crate) const DESKTOP_CUTAWAY_CACHE_MAX_BYTES: usize = 64 * 1024 * 1024;

/// Handheld / Low-RAM profile byte budget for decoded cutaway textures (`16 MiB`;
/// `native-upgrade`, `SH2-510`).
pub(crate) const LOW_RAM_CUTAWAY_CACHE_MAX_BYTES: usize = 16 * 1024 * 1024;

/// Returns the decoded cutaway RAM byte budget for the active `low_ram_profile` setting
/// (`16 MiB` when `low_ram_profile == true`, `64 MiB` on desktop; `native-upgrade`, `SH2-510`).
#[must_use]
pub(crate) const fn cutaway_cache_budget_bytes(low_ram_profile: bool) -> usize {
    if low_ram_profile {
        LOW_RAM_CUTAWAY_CACHE_MAX_BYTES
    } else {
        DESKTOP_CUTAWAY_CACHE_MAX_BYTES
    }
}

#[inline]
fn asset_bytes(asset: &CutawayTextureAsset) -> usize {
    asset.texture.rgba.len()
}

/// Bounded least-recently-used cache keyed by `(pic_or_sheet_name, CutawayQuality)`.
///
/// Entries are ordered from least-recently-used (front) to most-recently-used (back). Because
/// capacity is small (`<= 8` entries), a contiguous `Vec` avoids hashing and temporary `String`
/// allocations on lookup while enforcing both an entry cap and a byte budget (`SH2-510`).
pub(crate) struct CutawayLruCache {
    max_entries: usize,
    max_bytes: usize,
    total_bytes: usize,
    entries: Vec<((String, CutawayQuality), CutawayTextureAsset)>,
}

impl Default for CutawayLruCache {
    fn default() -> Self {
        Self::with_budget(
            DEFAULT_CUTAWAY_CACHE_CAPACITY,
            DESKTOP_CUTAWAY_CACHE_MAX_BYTES,
        )
    }
}

impl CutawayLruCache {
    /// Creates a new bounded LRU cache retaining at most `max_entries` (clamped to `>= 1`)
    /// under the default desktop byte budget (`64 MiB`).
    #[cfg(test)]
    #[must_use]
    pub(crate) fn new(max_entries: usize) -> Self {
        Self::with_budget(max_entries, DESKTOP_CUTAWAY_CACHE_MAX_BYTES)
    }

    /// Creates a new bounded LRU cache configured for `low_ram_profile` (`16 MiB` when `true`,
    /// `64 MiB` when `false`; `native-upgrade`, `SH2-510`).
    #[must_use]
    pub(crate) fn for_low_ram_profile(low_ram_profile: bool) -> Self {
        Self::with_budget(
            DEFAULT_CUTAWAY_CACHE_CAPACITY,
            cutaway_cache_budget_bytes(low_ram_profile),
        )
    }

    /// Creates a new bounded LRU cache enforcing both `max_entries` (`>= 1`) and `max_bytes`
    /// (`>= 1`; `native-upgrade`, `SH2-510`).
    #[must_use]
    pub(crate) fn with_budget(max_entries: usize, max_bytes: usize) -> Self {
        let cap = max_entries.max(1);
        Self {
            max_entries: cap,
            max_bytes: max_bytes.max(1),
            total_bytes: 0,
            entries: Vec::with_capacity(cap),
        }
    }

    /// Updates the byte budget and immediately evicts least-recently-used entries until the
    /// cache fits within `max_bytes` (preserving at least the most recent active entry when a
    /// single decoded cutaway exceeds the budget; `native-upgrade`, `SH2-510`).
    pub(crate) fn set_max_bytes(&mut self, max_bytes: usize) {
        self.max_bytes = max_bytes.max(1);
        self.evict_to_budget();
    }

    /// Switches between desktop (`64 MiB`) and handheld/low-RAM (`16 MiB`) cutaway byte budgets,
    /// immediately evicting older entries if shrinking (`native-upgrade`, `SH2-510`).
    pub(crate) fn set_low_ram_profile(&mut self, low_ram_profile: bool) {
        self.set_max_bytes(cutaway_cache_budget_bytes(low_ram_profile));
    }

    /// Returns the number of cached entries currently stored.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when the cache contains no entries.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns the total decoded RGBA payload bytes currently retained in the cache.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    /// Returns the active byte budget ceiling.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    /// Returns `true` if `(pic_or_sheet, quality)` is present without modifying recency order.
    #[must_use]
    pub(crate) fn contains_key(&self, pic_or_sheet: &str, quality: CutawayQuality) -> bool {
        self.entries
            .iter()
            .any(|((k, q), _)| *q == quality && k == pic_or_sheet)
    }

    /// Looks up `(pic_or_sheet, quality)`, promoting it to most-recently-used on hit.
    pub(crate) fn get(
        &mut self,
        pic_or_sheet: &str,
        quality: CutawayQuality,
    ) -> Option<&CutawayTextureAsset> {
        let pos = self
            .entries
            .iter()
            .position(|((k, q), _)| *q == quality && k == pic_or_sheet)?;
        let last = self.entries.len() - 1;
        if pos != last {
            let entry = self.entries.remove(pos);
            self.entries.push(entry);
        }
        self.entries.last().map(|(_, asset)| asset)
    }

    /// Inserts or replaces `key` as most-recently-used, evicting least-recently-used entries
    /// until both `self.entries.len() <= self.max_entries` and `self.total_bytes <= self.max_bytes`
    /// (retaining at least the newly inserted entry if it alone exceeds `self.max_bytes`).
    pub(crate) fn insert(&mut self, key: (String, CutawayQuality), value: CutawayTextureAsset) {
        if let Some(pos) = self.entries.iter().position(|(k, _)| *k == key) {
            let (_, old) = self.entries.remove(pos);
            self.total_bytes = self.total_bytes.saturating_sub(asset_bytes(&old));
        }
        self.total_bytes = self.total_bytes.saturating_add(asset_bytes(&value));
        self.entries.push((key, value));
        self.evict_to_budget();
    }

    /// Drops all cached cutaway textures immediately (e.g. on room transitions or menu exit).
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.total_bytes = 0;
    }

    fn evict_to_budget(&mut self) {
        while self.entries.len() > self.max_entries
            || (self.entries.len() > 1 && self.total_bytes > self.max_bytes)
        {
            let (_, evicted) = self.entries.remove(0);
            self.total_bytes = self.total_bytes.saturating_sub(asset_bytes(&evicted));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_assets::DecodedTexture;

    fn dummy_asset(tag: u8) -> CutawayTextureAsset {
        CutawayTextureAsset {
            texture: DecodedTexture {
                width: 1,
                height: 1,
                rgba: vec![tag, tag, tag, 255],
            },
            original_width: 512,
            original_height: 512,
            is_sh2ee_hd: false,
        }
    }

    fn sized_asset(tag: u8, payload_bytes: usize) -> CutawayTextureAsset {
        CutawayTextureAsset {
            texture: DecodedTexture {
                width: (payload_bytes / 4).max(1),
                height: 1,
                rgba: vec![tag; payload_bytes],
            },
            original_width: 2048,
            original_height: 2048,
            is_sh2ee_hd: true,
        }
    }

    #[test]
    fn test_cutaway_lru_insert_hit_refresh_and_eviction() {
        let mut cache = CutawayLruCache::new(3);
        assert!(cache.is_empty());

        cache.insert(("a".into(), CutawayQuality::OriginalPs2), dummy_asset(1));
        cache.insert(("b".into(), CutawayQuality::OriginalPs2), dummy_asset(2));
        cache.insert(("c".into(), CutawayQuality::OriginalPs2), dummy_asset(3));
        assert_eq!(cache.len(), 3);

        // Accessing "a" refreshes it to MRU, making "b" the oldest (LRU).
        let a = cache
            .get("a", CutawayQuality::OriginalPs2)
            .expect("entry 'a' present");
        assert_eq!(a.texture.rgba[0], 1);

        // Inserting "d" evicts "b", preserving "c", "a", and "d".
        cache.insert(("d".into(), CutawayQuality::OriginalPs2), dummy_asset(4));
        assert_eq!(cache.len(), 3);
        assert!(!cache.contains_key("b", CutawayQuality::OriginalPs2));
        assert!(cache.contains_key("a", CutawayQuality::OriginalPs2));
        assert!(cache.contains_key("c", CutawayQuality::OriginalPs2));
        assert!(cache.contains_key("d", CutawayQuality::OriginalPs2));

        // Updating an existing key refreshes it without evicting another entry.
        cache.insert(("c".into(), CutawayQuality::OriginalPs2), dummy_asset(30));
        assert_eq!(cache.len(), 3);
        assert_eq!(
            cache
                .get("c", CutawayQuality::OriginalPs2)
                .expect("entry 'c' updated")
                .texture
                .rgba[0],
            30
        );

        // Next insert evicts "a" (now oldest after "c" was refreshed).
        cache.insert(("e".into(), CutawayQuality::OriginalPs2), dummy_asset(5));
        assert_eq!(cache.len(), 3);
        assert!(!cache.contains_key("a", CutawayQuality::OriginalPs2));
        assert!(cache.contains_key("d", CutawayQuality::OriginalPs2));
        assert!(cache.contains_key("c", CutawayQuality::OriginalPs2));
        assert!(cache.contains_key("e", CutawayQuality::OriginalPs2));

        // Clearing drops all entries and resets byte accounting.
        cache.clear();
        assert!(cache.is_empty());
        assert_eq!(cache.len(), 0);
        assert_eq!(cache.total_bytes(), 0);
    }

    #[test]
    fn test_cutaway_lru_distinguishes_quality_tiers() {
        let mut cache = CutawayLruCache::new(2);
        cache.insert(
            ("out_p_incar".into(), CutawayQuality::OriginalPs2),
            dummy_asset(10),
        );
        cache.insert(
            ("out_p_incar".into(), CutawayQuality::Sh2eeHd),
            dummy_asset(20),
        );
        assert_eq!(cache.len(), 2);
        assert_eq!(
            cache
                .get("out_p_incar", CutawayQuality::OriginalPs2)
                .unwrap()
                .texture
                .rgba[0],
            10
        );
        assert_eq!(
            cache
                .get("out_p_incar", CutawayQuality::Sh2eeHd)
                .unwrap()
                .texture
                .rgba[0],
            20
        );
    }

    #[test]
    fn test_cutaway_lru_byte_budget_desktop_vs_low_ram_profile() {
        const MIB: usize = 1024 * 1024;
        assert_eq!(cutaway_cache_budget_bytes(false), 64 * MIB);
        assert_eq!(cutaway_cache_budget_bytes(true), 16 * MIB);

        // Desktop (64 MiB): 5 x 16 MiB entries would total 80 MiB -> oldest evicted to stay <= 64 MiB.
        let mut desktop = CutawayLruCache::for_low_ram_profile(false);
        assert_eq!(desktop.max_bytes(), 64 * MIB);
        for i in 0..5u8 {
            desktop.insert(
                (format!("still_{i}"), CutawayQuality::Sh2eeHd),
                sized_asset(i, 16 * MIB),
            );
        }
        assert_eq!(desktop.len(), 4);
        assert_eq!(desktop.total_bytes(), 64 * MIB);
        assert!(!desktop.contains_key("still_0", CutawayQuality::Sh2eeHd));
        assert!(desktop.contains_key("still_4", CutawayQuality::Sh2eeHd));

        // Toggling `low_ram_profile = true` immediately trims from 64 MiB down to 16 MiB (keeps MRU only).
        desktop.set_low_ram_profile(true);
        assert_eq!(desktop.max_bytes(), 16 * MIB);
        assert_eq!(desktop.len(), 1);
        assert_eq!(desktop.total_bytes(), 16 * MIB);
        assert!(desktop.contains_key("still_4", CutawayQuality::Sh2eeHd));

        // Low-RAM profile (16 MiB): two 8 MiB entries fit; inserting a third evicts the oldest.
        let mut low_ram = CutawayLruCache::for_low_ram_profile(true);
        low_ram.insert(
            ("a".into(), CutawayQuality::Sh2eeHd),
            sized_asset(1, 8 * MIB),
        );
        low_ram.insert(
            ("b".into(), CutawayQuality::Sh2eeHd),
            sized_asset(2, 8 * MIB),
        );
        assert_eq!(low_ram.len(), 2);
        assert_eq!(low_ram.total_bytes(), 16 * MIB);

        low_ram.insert(
            ("c".into(), CutawayQuality::Sh2eeHd),
            sized_asset(3, 8 * MIB),
        );
        assert_eq!(low_ram.len(), 2);
        assert_eq!(low_ram.total_bytes(), 16 * MIB);
        assert!(!low_ram.contains_key("a", CutawayQuality::Sh2eeHd));
        assert!(low_ram.contains_key("b", CutawayQuality::Sh2eeHd));
        assert!(low_ram.contains_key("c", CutawayQuality::Sh2eeHd));

        // Oversized single entry (> 16 MiB budget, e.g. 24 MiB) must terminate eviction without
        // looping infinitely, evict all older entries, and retain the active oversized entry.
        low_ram.insert(
            ("oversized_4k".into(), CutawayQuality::Sh2eeHd),
            sized_asset(99, 24 * MIB),
        );
        assert_eq!(low_ram.len(), 1);
        assert_eq!(low_ram.total_bytes(), 24 * MIB);
        assert!(!low_ram.contains_key("b", CutawayQuality::Sh2eeHd));
        assert!(!low_ram.contains_key("c", CutawayQuality::Sh2eeHd));
        assert!(low_ram.contains_key("oversized_4k", CutawayQuality::Sh2eeHd));
    }
}
