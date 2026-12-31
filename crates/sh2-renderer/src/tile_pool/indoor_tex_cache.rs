//! Byte-budgeted wrap-mode-aware GPU texture deduplication cache for connected indoor `.map`
//! rooms (`ap*`, `hp*`, `ps*`, `rr*`, `ru*`, `ma*`, etc.) (`SH2-456`).
//!
//! Indoor multi-room stages share the majority of wall, door, floor, and trim 4K `tex_id`s across
//! adjacent rooms. Keying cached GPU texture surfaces by
//! `(area_prefix, tex_id, texture_quality, enable_sh2ee_world_fixes, is_packed_atlas)` mirrors
//! [`super::tex_cache::OutdoorTextureKey`] so:
//! - Non-wrapping packed cutout `.map` atlases (`!wrap_u && !wrap_v`, `MXL = 0` per `SLUS_202.28`
//!   `shGs_InitDefaultRegsEnv` `0x001909e0`, `SH2-257`/`SH2-315`) never share full-mip surfaces
//!   with wrapping walls/floors.
//! - Quality-tier and `enable_sh2ee_world_fixes` switches isolate strictly (with
//!   `enable_sh2ee_world_fixes` normalized to `false` outside `WorldTextureQuality::OriginalPs2`).
//! - Total cached VRAM is bounded by byte budget (`256 MiB` desktop / `64 MiB` handheld low-RAM)
//!   with strict LRU eviction, keeping `TextureView` VRAM shared even when two rooms sample the
//!   same `tex_id` with different UV wrap modes.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};

use sh2_core::config::WorldTextureQuality;

use crate::context::{PreparedGpuTexture, RenderContext};

/// Default desktop VRAM byte budget for [`IndoorMapTextureCache`] (`256 MiB`, `native-upgrade`
/// streaming cache budget; no PS2 counterpart).
pub const INDOOR_TEX_CACHE_DESKTOP_BYTES: usize = 256 * 1024 * 1024;

/// Handheld / Low-RAM VRAM byte budget for [`IndoorMapTextureCache`] (`64 MiB`, `native-upgrade`
/// streaming cache budget; no PS2 counterpart).
pub const INDOOR_TEX_CACHE_LOW_RAM_BYTES: usize = 64 * 1024 * 1024;

/// Cache key identifying a unique uploaded indoor `.map` texture surface (`SH2-456`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IndoorMapTextureKey {
    /// Lowercase 2-letter area prefix (e.g. `"ap"`, `"hp"`, `"ps"`, `"rr"`, `"ru"`, `"ma"`).
    pub area_prefix: String,
    /// Retail `.map` texture identifier.
    pub tex_id: u32,
    /// Active [`WorldTextureQuality`] tier.
    pub texture_quality: WorldTextureQuality,
    /// Normalized to `false` whenever `texture_quality != WorldTextureQuality::OriginalPs2`.
    pub enable_sh2ee_world_fixes: bool,
    /// `true` when `!wrap_u && !wrap_v` so single-level packed atlases stay isolated (`SH2-315`).
    pub is_packed_atlas: bool,
    /// `true` when whole-atlas 4K PBR normal maps are suppressed (`MultiSubRectPacked`, `SH2-511`);
    /// normalized to `false` whenever `!texture_quality.uses_pbr_normals()`.
    pub suppress_normal: bool,
}

impl IndoorMapTextureKey {
    /// Builds a normalized [`IndoorMapTextureKey`] from a room/area prefix and wrap state.
    #[must_use]
    pub fn new(
        area_prefix: &str,
        tex_id: u32,
        texture_quality: WorldTextureQuality,
        enable_sh2ee_world_fixes: bool,
        is_packed_atlas: bool,
    ) -> Self {
        Self {
            area_prefix: area_prefix.to_ascii_lowercase(),
            tex_id,
            texture_quality,
            enable_sh2ee_world_fixes: matches!(texture_quality, WorldTextureQuality::OriginalPs2)
                && enable_sh2ee_world_fixes,
            is_packed_atlas,
            suppress_normal: texture_quality.uses_pbr_normals() && is_packed_atlas,
        }
    }

    /// Sets the UV-island-classified whole-atlas normal suppression flag (`SH2-511`), normalized
    /// to `false` when `!self.texture_quality.uses_pbr_normals()`.
    #[must_use]
    pub const fn with_suppress_normal(mut self, suppress_normal: bool) -> Self {
        self.suppress_normal = self.texture_quality.uses_pbr_normals() && suppress_normal;
        self
    }
}

/// Extracts the lowercase alphabetic area prefix (e.g. `"ap"` from `"ap50"` or `"bg/ap/ap50.map"`).
#[must_use]
pub fn extract_indoor_area_prefix(room_or_path: &str) -> String {
    let stem = room_or_path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(room_or_path);
    stem.chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Owned GPU texture views for one deduplicated indoor `.map` texture surface (`SH2-456`).
pub struct IndoorCachedGpuTexture {
    pub diffuse_view: Arc<wgpu::TextureView>,
    pub normal_view: Option<Arc<wgpu::TextureView>>,
    pub use_bilinear_1x: bool,
    /// Estimated VRAM bytes across diffuse + optional PBR normal mip chains.
    pub estimated_bytes: usize,
}

struct IndoorCacheEntry {
    key: IndoorMapTextureKey,
    texture: Arc<IndoorCachedGpuTexture>,
    bind_groups: HashMap<(bool, bool), Arc<wgpu::BindGroup>>,
}

/// Byte-budgeted LRU GPU texture deduplication cache for connected indoor `.map` rooms (`SH2-456`).
pub struct IndoorMapTextureCache {
    budget_bytes: usize,
    total_bytes: usize,
    /// Ordered from least-recently-used (front) to most-recently-used (back).
    entries: Vec<IndoorCacheEntry>,
    index_by_key: HashMap<IndoorMapTextureKey, usize>,
    /// Shared mirror of currently cached keys read by background CPU workers so they can skip
    /// redundant mipmap/BC/normal preparation for already-uploaded `tex_id`s.
    resident_keys: Arc<RwLock<HashSet<IndoorMapTextureKey>>>,
    hits: usize,
    misses: usize,
}

impl Default for IndoorMapTextureCache {
    fn default() -> Self {
        Self::new(INDOOR_TEX_CACHE_DESKTOP_BYTES)
    }
}

impl IndoorMapTextureCache {
    /// Creates an empty indoor texture cache with the given VRAM `budget_bytes`.
    #[must_use]
    pub fn new(budget_bytes: usize) -> Self {
        Self {
            budget_bytes,
            total_bytes: 0,
            entries: Vec::new(),
            index_by_key: HashMap::new(),
            resident_keys: Arc::new(RwLock::new(HashSet::new())),
            hits: 0,
            misses: 0,
        }
    }

    /// Returns a shared handle to the set of currently cached keys for background CPU workers.
    #[must_use]
    pub fn resident_keys_handle(&self) -> Arc<RwLock<HashSet<IndoorMapTextureKey>>> {
        Arc::clone(&self.resident_keys)
    }

    /// Updates the VRAM byte budget (e.g. toggling `handheld_low_ram_mode`), immediately evicting
    /// least-recently-used entries if `total_bytes > budget_bytes`.
    pub fn set_budget_bytes(&mut self, budget_bytes: usize) {
        self.budget_bytes = budget_bytes;
        self.evict_over_budget();
    }

    /// Current configured VRAM byte budget.
    #[must_use]
    pub const fn budget_bytes(&self) -> usize {
        self.budget_bytes
    }

    /// Total estimated VRAM bytes currently retained in this cache.
    #[must_use]
    pub const fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    /// Number of unique texture surfaces currently cached.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when no textures are cached.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Cumulative cache hits recorded.
    #[must_use]
    pub const fn hit_count(&self) -> usize {
        self.hits
    }

    /// Cumulative cache misses (GPU uploads) recorded.
    #[must_use]
    pub const fn miss_count(&self) -> usize {
        self.misses
    }

    /// Drops all cached indoor GPU textures immediately (e.g. Title return or Options change).
    pub fn clear(&mut self) {
        self.entries.clear();
        self.index_by_key.clear();
        self.total_bytes = 0;
        if let Ok(mut keys) = self.resident_keys.write() {
            keys.clear();
        }
    }

    /// Returns a cached texture and wrap-mode bind group if `key` is present, promoting `key` to
    /// most-recently-used and creating a lightweight bind group if `(wrap_u, wrap_v)` is new.
    pub fn get_if_cached(
        &mut self,
        render_ctx: &RenderContext,
        key: &IndoorMapTextureKey,
        wrap_u: bool,
        wrap_v: bool,
        label: Option<&str>,
    ) -> Option<(Arc<IndoorCachedGpuTexture>, Arc<wgpu::BindGroup>)> {
        let pos = *self.index_by_key.get(key)?;
        self.promote_to_mru(pos);
        let entry = self.entries.last_mut()?;
        self.hits += 1;
        let bg = if let Some(existing) = entry.bind_groups.get(&(wrap_u, wrap_v)) {
            Arc::clone(existing)
        } else {
            let created = render_ctx.create_texture_bind_group_from_cached_views(
                &entry.texture.diffuse_view,
                entry.texture.normal_view.as_deref(),
                entry.texture.use_bilinear_1x,
                wrap_u,
                wrap_v,
                label,
            );
            entry
                .bind_groups
                .insert((wrap_u, wrap_v), Arc::clone(&created));
            created
        };
        Some((Arc::clone(&entry.texture), bg))
    }

    /// Reuses an existing cached GPU texture for `key`, or uploads `prepared` (plus optional
    /// `normal_prepared`) once into VRAM and inserts it under the byte-budgeted LRU cap.
    #[allow(clippy::too_many_arguments)]
    pub fn get_or_upload(
        &mut self,
        render_ctx: &RenderContext,
        key: IndoorMapTextureKey,
        prepared: &PreparedGpuTexture,
        normal_prepared: Option<&PreparedGpuTexture>,
        wrap_u: bool,
        wrap_v: bool,
        label: Option<&str>,
    ) -> (Arc<IndoorCachedGpuTexture>, Arc<wgpu::BindGroup>) {
        if let Some(hit) = self.get_if_cached(render_ctx, &key, wrap_u, wrap_v, label) {
            return hit;
        }
        self.misses += 1;

        let diffuse_view = Arc::new(render_ctx.upload_prepared_texture_view(prepared, label));
        let use_bilinear_1x = prepared.use_bilinear_1x
            || normal_prepared.is_some_and(|n| n.use_bilinear_1x)
            || prepared.mip_levels.len() <= 1;
        let normal_view = normal_prepared.map(|norm_prep| {
            let norm_label = label.map(|l| format!("{l} [Normal+Roughness]"));
            Arc::new(render_ctx.upload_prepared_texture_view(norm_prep, norm_label.as_deref()))
        });
        let estimated_bytes = prepared
            .estimated_bytes()
            .saturating_add(normal_prepared.map_or(0, PreparedGpuTexture::estimated_bytes));
        let cached_tex = Arc::new(IndoorCachedGpuTexture {
            diffuse_view,
            normal_view,
            use_bilinear_1x,
            estimated_bytes,
        });
        let bg = render_ctx.create_texture_bind_group_from_cached_views(
            &cached_tex.diffuse_view,
            cached_tex.normal_view.as_deref(),
            cached_tex.use_bilinear_1x,
            wrap_u,
            wrap_v,
            label,
        );

        // Cache only when the single entry fits within `budget_bytes`.
        if estimated_bytes <= self.budget_bytes {
            while self.total_bytes.saturating_add(estimated_bytes) > self.budget_bytes
                && !self.entries.is_empty()
            {
                self.evict_lru_front();
            }
            let mut bind_groups = HashMap::new();
            bind_groups.insert((wrap_u, wrap_v), Arc::clone(&bg));
            let new_idx = self.entries.len();
            self.total_bytes = self.total_bytes.saturating_add(estimated_bytes);
            if let Ok(mut keys) = self.resident_keys.write() {
                keys.insert(key.clone());
            }
            self.index_by_key.insert(key.clone(), new_idx);
            self.entries.push(IndoorCacheEntry {
                key,
                texture: Arc::clone(&cached_tex),
                bind_groups,
            });
        }
        (cached_tex, bg)
    }

    /// Returns `true` if `key` is currently resident without modifying LRU recency.
    #[must_use]
    pub fn contains_key(&self, key: &IndoorMapTextureKey) -> bool {
        self.index_by_key.contains_key(key)
    }

    fn promote_to_mru(&mut self, pos: usize) {
        let last = self.entries.len().saturating_sub(1);
        if pos >= last {
            return;
        }
        let entry = self.entries.remove(pos);
        self.entries.push(entry);
        self.rebuild_index_from(pos);
    }

    fn evict_lru_front(&mut self) {
        if self.entries.is_empty() {
            return;
        }
        let evicted = self.entries.remove(0);
        self.total_bytes = self
            .total_bytes
            .saturating_sub(evicted.texture.estimated_bytes);
        self.index_by_key.remove(&evicted.key);
        if let Ok(mut keys) = self.resident_keys.write() {
            keys.remove(&evicted.key);
        }
        self.rebuild_index_from(0);
    }

    fn evict_over_budget(&mut self) {
        while self.total_bytes > self.budget_bytes && !self.entries.is_empty() {
            self.evict_lru_front();
        }
    }

    fn rebuild_index_from(&mut self, start: usize) {
        for idx in start..self.entries.len() {
            self.index_by_key.insert(self.entries[idx].key.clone(), idx);
        }
    }
}
