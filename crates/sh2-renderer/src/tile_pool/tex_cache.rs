//! Pool-wide wrap-mode-aware GPU texture and bind-group deduplication cache for
//! [`super::GpuOutdoorTilePool`] (`SH2-295`).
//!
//! Outdoor town tiles (`ca*`, `cb*`, `cc*`, `cd*`) share the majority of their diffuse/normal
//! textures (asphalt, sidewalks, brick facades, foliage, fences) across adjacent blocks. Storing
//! `Weak<CachedGpuTexture>` keyed by `(area, tex_id, texture_quality, enable_sh2ee_world_fixes, is_packed_atlas)`
//! and `Weak<wgpu::BindGroup>` keyed by `(tex_key, wrap_u, wrap_v)` lets tiles share heavy GPU
//! texture VRAM even when two tiles sample the same `tex_id` with different UV wrap modes, while
//! automatically reclaiming VRAM as soon as the last referencing tile is evicted.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock, Weak};

use sh2_core::config::WorldTextureQuality;
use sh2_core::world::OutdoorArea;

use crate::context::{PreparedGpuTexture, RenderContext};

/// Cache key identifying a unique decoded/uploaded outdoor texture surface (`SH2-295`, `SH2-315`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct OutdoorTextureKey {
    pub area: OutdoorArea,
    pub tex_id: u32,
    pub texture_quality: WorldTextureQuality,
    /// Normalized to `false` whenever `texture_quality != WorldTextureQuality::OriginalPs2`
    /// (matching [`super::GpuOutdoorTilePool::tile_matches_policy`]).
    pub enable_sh2ee_world_fixes: bool,
    /// `true` when `!wrap_u && !wrap_v` so non-wrapping packed `.map` atlases (mip-capped at `512`
    /// with 1x bilinear filtering, matching `SLUS_202.28` `shGs_InitDefaultRegsEnv` `0x001909e0`
    /// `MXL = 0` and `sh2pc.exe` `FUN_00457200`/`004590c0`/`0045aaa0` `Levels = 1`) never share a
    /// full-mip anisotropic GPU texture surface with a wrapping tile (`SH2-257`, `SH2-315`).
    pub is_packed_atlas: bool,
    /// `true` when whole-atlas 4K PBR normal maps are suppressed (`MultiSubRectPacked`, `SH2-511`);
    /// normalized to `false` whenever `!texture_quality.uses_pbr_normals()`.
    pub suppress_normal: bool,
}

impl OutdoorTextureKey {
    #[inline]
    #[must_use]
    pub(crate) const fn new(
        area: OutdoorArea,
        tex_id: u32,
        texture_quality: WorldTextureQuality,
        enable_sh2ee_world_fixes: bool,
        is_packed_atlas: bool,
    ) -> Self {
        Self {
            area,
            tex_id,
            texture_quality,
            enable_sh2ee_world_fixes: matches!(texture_quality, WorldTextureQuality::OriginalPs2)
                && enable_sh2ee_world_fixes,
            is_packed_atlas,
            suppress_normal: texture_quality.uses_pbr_normals() && is_packed_atlas,
        }
    }

    #[inline]
    #[must_use]
    pub(crate) const fn with_suppress_normal(mut self, suppress_normal: bool) -> Self {
        self.suppress_normal = self.texture_quality.uses_pbr_normals() && suppress_normal;
        self
    }
}

/// Owned GPU texture views for a single deduplicated outdoor texture (`SH2-295`).
///
/// Held via `Arc` on each [`super::ResidentOutdoorTile`] that references this texture so the
/// pool's `Weak` entries stay alive while at least one resident tile uses them and drop
/// automatically once the last referencing tile is evicted.
pub(crate) struct CachedGpuTexture {
    pub diffuse_view: Arc<wgpu::TextureView>,
    pub normal_view: Option<Arc<wgpu::TextureView>>,
    pub use_bilinear_1x: bool,
}

/// Pool-wide weak cache of uploaded GPU textures and per-wrap-mode bind groups (`SH2-295`).
pub(crate) struct OutdoorTextureCache {
    textures: HashMap<OutdoorTextureKey, Weak<CachedGpuTexture>>,
    bind_groups: HashMap<(OutdoorTextureKey, bool, bool), Weak<wgpu::BindGroup>>,
    /// Shared mirror of currently resident [`OutdoorTextureKey`]s read by background worker threads
    /// so `process_load_job` can skip redundant CPU decode/mipgen/BC/normal preparation.
    resident_keys: Arc<RwLock<HashSet<OutdoorTextureKey>>>,
}

impl OutdoorTextureCache {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self {
            textures: HashMap::new(),
            bind_groups: HashMap::new(),
            resident_keys: Arc::new(RwLock::new(HashSet::new())),
        }
    }

    /// Returns a shared handle to the set of currently resident texture keys for worker threads.
    #[must_use]
    pub(crate) fn resident_keys_handle(&self) -> Arc<RwLock<HashSet<OutdoorTextureKey>>> {
        Arc::clone(&self.resident_keys)
    }

    /// Attempts to reuse an already-resident GPU texture for `key`, reusing an existing
    /// `wgpu::BindGroup` when `(wrap_u, wrap_v)` also matches or creating a lightweight new
    /// bind group over the **same** GPU `TextureView`s when wrap axes differ.
    pub(crate) fn get_if_resident(
        &mut self,
        render_ctx: &RenderContext,
        key: OutdoorTextureKey,
        wrap_u: bool,
        wrap_v: bool,
        label: Option<&str>,
    ) -> Option<(Arc<CachedGpuTexture>, Arc<wgpu::BindGroup>)> {
        let cached_tex = self.textures.get(&key).and_then(Weak::upgrade)?;
        let bg_key = (key, wrap_u, wrap_v);
        if let Some(bg) = self.bind_groups.get(&bg_key).and_then(Weak::upgrade) {
            return Some((cached_tex, bg));
        }
        let bg = render_ctx.create_texture_bind_group_from_cached_views(
            &cached_tex.diffuse_view,
            cached_tex.normal_view.as_deref(),
            cached_tex.use_bilinear_1x,
            wrap_u,
            wrap_v,
            label,
        );
        self.bind_groups.insert(bg_key, Arc::downgrade(&bg));
        Some((cached_tex, bg))
    }

    /// Reuses an existing resident GPU texture for `key` if still alive, or uploads `prepared`
    /// (and optional `normal_prepared`) once into VRAM and caches both the texture views and the
    /// wrap-mode bind group.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn get_or_upload(
        &mut self,
        render_ctx: &RenderContext,
        key: OutdoorTextureKey,
        prepared: &PreparedGpuTexture,
        normal_prepared: Option<&PreparedGpuTexture>,
        wrap_u: bool,
        wrap_v: bool,
        label: Option<&str>,
    ) -> (Arc<CachedGpuTexture>, Arc<wgpu::BindGroup>) {
        if let Some(hit) = self.get_if_resident(render_ctx, key, wrap_u, wrap_v, label) {
            return hit;
        }

        let diffuse_view = Arc::new(render_ctx.upload_prepared_texture_view(prepared, label));
        let use_bilinear_1x = prepared.use_bilinear_1x
            || normal_prepared.is_some_and(|n| n.use_bilinear_1x)
            || prepared.mip_levels.len() <= 1;
        let normal_view = normal_prepared.map(|norm_prep| {
            let norm_label = label.map(|l| format!("{l} [Normal+Roughness]"));
            Arc::new(render_ctx.upload_prepared_texture_view(norm_prep, norm_label.as_deref()))
        });
        let cached_tex = Arc::new(CachedGpuTexture {
            diffuse_view,
            normal_view,
            use_bilinear_1x,
        });
        let bg = render_ctx.create_texture_bind_group_from_cached_views(
            &cached_tex.diffuse_view,
            cached_tex.normal_view.as_deref(),
            cached_tex.use_bilinear_1x,
            wrap_u,
            wrap_v,
            label,
        );

        self.textures.insert(key, Arc::downgrade(&cached_tex));
        self.bind_groups
            .insert((key, wrap_u, wrap_v), Arc::downgrade(&bg));
        if let Ok(mut keys) = self.resident_keys.write() {
            keys.insert(key);
        }
        (cached_tex, bg)
    }

    /// Removes dead `Weak` entries whose last referencing tile has been evicted and synchronizes
    /// the worker-visible `resident_keys` set.
    pub(crate) fn prune_dead(&mut self) {
        self.textures.retain(|_, weak| weak.strong_count() > 0);
        self.bind_groups.retain(|_, weak| weak.strong_count() > 0);
        if let Ok(mut keys) = self.resident_keys.write() {
            keys.clear();
            keys.extend(self.textures.keys().copied());
        }
    }

    /// Number of live deduplicated GPU texture surfaces currently resident in this cache.
    #[must_use]
    pub(crate) fn live_texture_count(&self) -> usize {
        self.textures
            .values()
            .filter(|w| w.strong_count() > 0)
            .count()
    }

    /// Number of live wrap-mode bind groups currently resident in this cache.
    #[must_use]
    pub(crate) fn live_bind_group_count(&self) -> usize {
        self.bind_groups
            .values()
            .filter(|w| w.strong_count() > 0)
            .count()
    }

    /// Resolves all unique textures for a completed outdoor tile through the pool-wide cache,
    /// falling back to synchronous CPU prep if a concurrent eviction race dropped a `Weak` entry
    /// between worker snapshot and render-thread upload (`SH2-295`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn resolve_tile_materials(
        &mut self,
        render_ctx: &RenderContext,
        texture_loader: &sh2_assets::formats::texture::TextureLoader,
        supports_bc: bool,
        area: OutdoorArea,
        texture_quality: WorldTextureQuality,
        enable_sh2ee_world_fixes: bool,
        map: &mut sh2_assets::formats::map::MapFile,
        prepared_textures: &[super::loader::PreparedTileTexture],
    ) -> (Vec<Arc<wgpu::BindGroup>>, Vec<Arc<CachedGpuTexture>>) {
        let mut tex_bg_cache: HashMap<u32, Arc<wgpu::BindGroup>> =
            HashMap::with_capacity(prepared_textures.len());
        let mut cached_textures: Vec<Arc<CachedGpuTexture>> =
            Vec::with_capacity(prepared_textures.len());
        for pt in prepared_textures {
            let is_packed_atlas = !pt.wrap_u && !pt.wrap_v;
            let key = OutdoorTextureKey::new(
                area,
                pt.tex_id,
                texture_quality,
                enable_sh2ee_world_fixes,
                is_packed_atlas,
            )
            .with_suppress_normal(pt.suppress_normal);
            let label = format!("Outdoor Tile {} Texture {}", map.name, pt.tex_id);
            let resolved = match &pt.payload {
                super::loader::TileTexturePayload::Prepared { diffuse, normal } => {
                    Some(self.get_or_upload(
                        render_ctx,
                        key,
                        diffuse,
                        normal.as_ref(),
                        pt.wrap_u,
                        pt.wrap_v,
                        Some(&label),
                    ))
                }
                super::loader::TileTexturePayload::ReuseCached => self
                    .get_if_resident(render_ctx, key, pt.wrap_u, pt.wrap_v, Some(&label))
                    .or_else(|| {
                        let raw_tex = map.textures.remove(&pt.tex_id)?;
                        let (diffuse, normal) =
                            super::loader::prepare_single_tile_texture_cpu_with_normal_flag(
                                texture_loader,
                                raw_tex,
                                pt.tex_id,
                                texture_quality,
                                supports_bc,
                                is_packed_atlas,
                                pt.suppress_normal,
                            )?;
                        Some(self.get_or_upload(
                            render_ctx,
                            key,
                            &diffuse,
                            normal.as_ref(),
                            pt.wrap_u,
                            pt.wrap_v,
                            Some(&label),
                        ))
                    }),
            };
            if let Some((cached_tex, bg)) = resolved {
                cached_textures.push(cached_tex);
                tex_bg_cache.insert(pt.tex_id, bg);
            }
        }
        let mut texture_bind_groups = Vec::with_capacity(map.materials.len());
        for mat in &map.materials {
            let tex_id = u32::from(mat.texture_id);
            if let Some(bg) = tex_bg_cache.get(&tex_id) {
                texture_bind_groups.push(Arc::clone(bg));
            } else {
                texture_bind_groups.push(Arc::clone(&render_ctx.default_texture_bind_group));
            }
        }
        (texture_bind_groups, cached_textures)
    }
}

impl Default for OutdoorTextureCache {
    fn default() -> Self {
        Self::new()
    }
}
