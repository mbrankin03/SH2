//! Thread-safe 2-slot shared `<area>.map` texture bank cache for [`super::TextureLoader`]
//! (`SH2-295`).
//!
//! During outdoor streaming (`ca*`, `cb*`, `cc*`, `cd*`) and indoor room transitions, every room
//! `.map` merges shared textures from `<area>.map` (both `sh2e/<area>.map` and `data/<area>.map`).
//! Caching the two most recently used `<area>.map` texture banks in a 2-slot MRU cache avoids
//! re-reading and re-parsing the same multi-MB `<area>.map` file on every tile while preventing
//! `sh2e/` and `data/` from thrashing each other and automatically evicting on area change.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

use crate::formats::map::{parse_map_textures_only, MapFile, MapTexture};

/// Number of active `<area>.map` slots retained simultaneously (holds both `sh2e/<area>.map`
/// and `data/<area>.map` for the current area without thrashing).
const MAX_SHARED_AREA_SLOTS: usize = 2;

#[derive(Debug)]
struct SharedAreaEntry {
    path: PathBuf,
    textures: Arc<HashMap<u32, MapTexture>>,
}

/// Thread-safe, clone-shared 2-slot cache of parsed `<area>.map` texture banks (`SH2-295`).
#[derive(Debug, Clone)]
pub struct SharedAreaMapCache {
    entries: Arc<RwLock<Vec<SharedAreaEntry>>>,
    hits: Arc<AtomicUsize>,
    misses: Arc<AtomicUsize>,
}

impl Default for SharedAreaMapCache {
    fn default() -> Self {
        Self::new()
    }
}

impl SharedAreaMapCache {
    /// Creates an empty 2-slot shared `<area>.map` texture cache.
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: Arc::new(RwLock::new(Vec::with_capacity(MAX_SHARED_AREA_SLOTS))),
            hits: Arc::new(AtomicUsize::new(0)),
            misses: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Returns the cached texture bank for `path`, reading and parsing `path` once on miss
    /// (outside the write lock so concurrent readers are never blocked on disk I/O).
    #[must_use]
    pub fn get_or_load(&self, path: &Path) -> Option<Arc<HashMap<u32, MapTexture>>> {
        // Fast path: read lock hit check.
        if let Ok(guard) = self.entries.read() {
            if let Some(entry) = guard.iter().find(|e| e.path == path) {
                self.hits.fetch_add(1, Ordering::Relaxed);
                return Some(Arc::clone(&entry.textures));
            }
        }

        // Slow path: perform disk read and `.map` texture parsing outside the lock.
        let bytes = fs::read(path).ok()?;
        let parsed = parse_map_textures_only(&bytes, None).ok()?;
        let textures = Arc::new(parsed);

        if let Ok(mut guard) = self.entries.write() {
            if let Some(pos) = guard.iter().position(|e| e.path == path) {
                let entry = guard.remove(pos);
                let existing = Arc::clone(&entry.textures);
                guard.insert(0, entry);
                self.hits.fetch_add(1, Ordering::Relaxed);
                return Some(existing);
            }
            self.misses.fetch_add(1, Ordering::Relaxed);
            guard.insert(
                0,
                SharedAreaEntry {
                    path: path.to_path_buf(),
                    textures: Arc::clone(&textures),
                },
            );
            if guard.len() > MAX_SHARED_AREA_SLOTS {
                guard.truncate(MAX_SHARED_AREA_SLOTS);
            }
        } else {
            self.misses.fetch_add(1, Ordering::Relaxed);
        }

        Some(textures)
    }

    /// Number of `<area>.map` files currently resident in the cache (`<= 2`).
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.read().map_or(0, |g| g.len())
    }

    /// Returns `true` if no `<area>.map` files are currently cached.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Returns `true` if `path` is currently resident in one of the 2 cache slots.
    #[must_use]
    pub fn contains_path(&self, path: &Path) -> bool {
        self.entries
            .read()
            .is_ok_and(|g| g.iter().any(|e| e.path == path))
    }

    /// Cumulative cache hits recorded by this shared cache instance.
    #[must_use]
    pub fn hit_count(&self) -> usize {
        self.hits.load(Ordering::Relaxed)
    }

    /// Cumulative cache misses (disk parses) recorded by this shared cache instance.
    #[must_use]
    pub fn miss_count(&self) -> usize {
        self.misses.load(Ordering::Relaxed)
    }
}

/// Merges `needed_tids` from a cached `<area>.map` bank into `target_map`, preserving the exact
/// resolution-comparison, DXT4-stripping, and opaque-alpha sanitization semantics of
/// `TextureLoader::merge_map_textures_from_path` (`SH2-103`, `SH2-243`, `SH2-295`).
pub(super) fn merge_cached_shared_area_textures(
    bank: &HashMap<u32, MapTexture>,
    needed_tids: &HashSet<u32>,
    target_map: &mut MapFile,
    sanitize_opaque_overrides: bool,
    donor_is_sh2e: bool,
) {
    for &tid in needed_tids {
        let Some(donor_ref) = bank.get(&tid) else {
            continue;
        };
        match target_map.textures.get_mut(&tid) {
            Some(existing)
                if existing.width.saturating_mul(existing.height)
                    >= donor_ref.width.saturating_mul(donor_ref.height) =>
            {
                if sanitize_opaque_overrides && donor_ref.is_fully_opaque() {
                    existing.force_opaque_alpha();
                }
            }
            _ => {
                let mut donor_tex = donor_ref.clone();
                if !donor_is_sh2e && donor_tex.is_dxt4() {
                    donor_tex.kind = MapTexture::KIND_DXT5;
                }
                target_map.textures.insert(tid, donor_tex);
            }
        }
    }
}

/// Selectively merges same-resolution (`width` and `height` equal) texture fixes from a cached
/// `sh2e/<area>.map` bank into `target_map` (`SH2-270`, `SH2-295`).
pub(super) fn merge_cached_native_res_sh2e_textures(
    bank: &HashMap<u32, MapTexture>,
    filter_tids: Option<&HashSet<u32>>,
    target_map: &mut MapFile,
) {
    for (&tid, donor_ref) in bank {
        if let Some(filter) = filter_tids {
            if !filter.contains(&tid) {
                continue;
            }
        }
        let Some(orig_tex) = target_map.textures.get(&tid) else {
            continue;
        };
        if donor_ref.width != orig_tex.width || donor_ref.height != orig_tex.height {
            continue;
        }
        let mut sh2e_tex = donor_ref.clone();
        if sh2e_tex.is_dxt4() {
            sh2e_tex.kind = MapTexture::KIND_DXT5;
        }
        if orig_tex.is_fully_opaque() {
            sh2e_tex.force_opaque_alpha();
        }
        target_map.textures.insert(tid, sh2e_tex);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::texture::TextureLoader;

    #[test]
    fn shared_area_map_cache_holds_two_slots_without_thrashing_and_evicts_on_area_change() {
        let resolver = crate::resolver::AssetPathResolver::resolve();
        let data_dir = resolver.data_dir;
        let sh2e_dir = resolver.sh2e_dir;
        let data_cb = data_dir.join("bg/cb/cb.map");
        let data_ca = data_dir.join("bg/ca/ca.map");
        let data_ob = data_dir.join("bg/ob/ob.map");
        if !data_cb.is_file() || !data_ca.is_file() || !data_ob.is_file() {
            return;
        }

        let cache = SharedAreaMapCache::new();
        assert!(cache.is_empty());

        // Populate 2 slots (simulating sh2e/<area>.map + data/<area>.map coexisting).
        let bank_cb_1 = cache.get_or_load(&data_cb).expect("load cb.map");
        let bank_ca_1 = cache.get_or_load(&data_ca).expect("load ca.map");
        assert_eq!(cache.len(), 2);
        assert_eq!(cache.miss_count(), 2);
        assert_eq!(cache.hit_count(), 0);

        // Alternating reads across both resident slots must hit without thrashing.
        let bank_cb_2 = cache.get_or_load(&data_cb).expect("hit cb.map");
        let bank_ca_2 = cache.get_or_load(&data_ca).expect("hit ca.map");
        assert!(Arc::ptr_eq(&bank_cb_1, &bank_cb_2));
        assert!(Arc::ptr_eq(&bank_ca_1, &bank_ca_2));
        assert_eq!(cache.miss_count(), 2);
        assert_eq!(cache.hit_count(), 2);

        // Loading a 3rd area map must evict the oldest slot and keep cache size capped at 2.
        let _bank_ob = cache.get_or_load(&data_ob).expect("load ob.map");
        assert_eq!(cache.len(), 2);
        assert_eq!(cache.miss_count(), 3);
        assert!(cache.contains_path(&data_ob));

        // Verify TextureLoader integration hits cache across adjacent retail `cb` tiles
        // (including both `sh2e/bg/cb/cb.map` and `data/bg/cb/cb.map` when sh2e is present).
        let loader = TextureLoader::new(&data_dir, sh2e_dir.as_deref());
        let _m54 = loader
            .load_sh2e_map("bg/cb/cb54.map", "cb54")
            .expect("load cb54");
        let misses_after_first = loader.shared_area_cache().miss_count();
        assert!((1..=2).contains(&misses_after_first));
        let _m55 = loader
            .load_sh2e_map("bg/cb/cb55.map", "cb55")
            .expect("load cb55");
        assert_eq!(
            loader.shared_area_cache().miss_count(),
            misses_after_first,
            "second cb tile must hit cached sh2e/data cb.map without thrashing"
        );
        assert!(
            loader.shared_area_cache().hit_count() >= 1,
            "second cb tile must record a shared_area_cache hit"
        );
    }
}
