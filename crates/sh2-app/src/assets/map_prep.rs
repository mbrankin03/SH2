//! CPU texture preparation and paired GPU upload types for `.map` assets split out of `assets.rs`.

use std::sync::Arc;

use sh2_assets::formats::map::MapFile;
use sh2_assets::formats::TextureLoader;
use sh2_core::config::WorldTextureQuality;
use sh2_renderer::RenderContext;

/// Paired GPU geometry and per-material diffuse texture bind groups compiled from the same
/// [`MapFile`] so `GpuMapBatch::material_index` can never index into a mismatched material table
/// when switching between `Original PS2 / PC`, `SH2:EE`, and `4K AI Master` (`SH2-121`).
#[derive(Clone)]
pub(crate) struct MapTierAssets {
    pub gpu_map: Arc<sh2_renderer::GpuMap>,
    pub texture_bind_groups: Vec<Arc<wgpu::BindGroup>>,
}

impl MapTierAssets {
    /// Compiles both the [`sh2_renderer::GpuMap`] vertex/index buffers and matching per-material
    /// diffuse texture bind groups from an owned `map_file` in lockstep (without PBR normal maps).
    #[cfg(test)]
    pub fn from_map(render_ctx: &RenderContext, map_file: MapFile) -> Self {
        Self::from_map_for_quality(render_ctx, map_file, WorldTextureQuality::OriginalPs2)
    }

    /// Compiles both the [`sh2_renderer::GpuMap`] vertex/index buffers and matching per-material
    /// diffuse + optional PBR normal/roughness bind groups for `quality` (`SH2-92`, `SH2-181`).
    pub fn from_map_for_quality(
        render_ctx: &RenderContext,
        map_file: MapFile,
        quality: WorldTextureQuality,
    ) -> Self {
        PreparedMapAssets::prepare_cpu(map_file, quality, render_ctx.supports_bc_compression())
            .upload_to_gpu(render_ctx)
    }
}

/// CPU-prepared `.map` geometry and diffuse/normal textures ready for fast main-thread GPU upload (`SH2-219`).
pub(crate) struct PreparedMapAssets {
    pub(crate) map_file: MapFile,
    pub(crate) prepared_textures: Vec<PreparedMapTexEntry>,
}

pub(crate) struct PreparedMapTexEntry {
    pub(crate) m_idx: usize,
    pub(crate) tex_id: u32,
    pub(crate) wrap_u: bool,
    pub(crate) wrap_v: bool,
    pub(crate) uv_layout: sh2_renderer::MapUvAtlasLayout,
    pub(crate) diffuse: sh2_renderer::PreparedGpuTexture,
    pub(crate) normal: Option<sh2_renderer::PreparedGpuTexture>,
}

impl PreparedMapAssets {
    /// Performs all `.map` texture decoding, 4K PBR normal loading, and parallel mipmap/BC prep
    /// on CPU threads without touching `wgpu` (`SH2-219`).
    pub fn prepare_cpu(map_file: MapFile, quality: WorldTextureQuality, supports_bc: bool) -> Self {
        Self::prepare_cpu_skipping(map_file, quality, supports_bc, |_, _, _| false)
    }

    /// Variant of [`Self::prepare_cpu`] skipping CPU mip/BC/normal prep for any
    /// `(tex_id, is_packed_atlas, suppress_normal)` already resident in an outdoor or indoor GPU
    /// texture cache (`SH2-456`, `SH2-511`), leaving the raw texture in `map_file.textures` for
    /// safe eviction fallback.
    pub fn prepare_cpu_skipping(
        mut map_file: MapFile,
        quality: WorldTextureQuality,
        supports_bc: bool,
        skip_pred: impl Fn(u32, bool, bool) -> bool,
    ) -> Self {
        let prepared_textures =
            prepare_map_textures_cpu(&mut map_file, quality, supports_bc, &skip_pred);
        Self {
            map_file,
            prepared_textures,
        }
    }

    /// Uploads the prepared `.map` buffers and textures to the GPU on the main thread.
    pub fn upload_to_gpu(self, render_ctx: &RenderContext) -> MapTierAssets {
        let gpu_map = Arc::new(sh2_renderer::GpuMap::from_map(
            &render_ctx.device,
            &self.map_file,
        ));
        let mut tex_bg_cache: std::collections::HashMap<u32, Arc<wgpu::BindGroup>> =
            std::collections::HashMap::with_capacity(self.prepared_textures.len());
        for entry in &self.prepared_textures {
            let bg = render_ctx.upload_prepared_texture_bind_group_with_normal(
                &entry.diffuse,
                entry.normal.as_ref(),
                entry.wrap_u,
                entry.wrap_v,
                Some(&format!(
                    "Map Material {} Texture {}",
                    entry.m_idx, entry.tex_id
                )),
            );
            tex_bg_cache.insert(entry.tex_id, bg);
        }

        let mut texture_bind_groups = Vec::with_capacity(self.map_file.materials.len());
        for mat in &self.map_file.materials {
            let tex_id = mat.texture_id as u32;
            if let Some(bg) = tex_bg_cache.get(&tex_id) {
                texture_bind_groups.push(Arc::clone(bg));
            } else {
                texture_bind_groups.push(Arc::clone(&render_ctx.default_texture_bind_group));
            }
        }

        debug_assert!(
            gpu_map.all_batches_within_material_table(texture_bind_groups.len()),
            "GpuMap '{}' has batch material_index >= texture_bind_groups.len() ({})",
            self.map_file.name,
            texture_bind_groups.len()
        );
        MapTierAssets {
            gpu_map,
            texture_bind_groups,
        }
    }
}

/// Runs parallel CPU mipmap/BC preparation for all unique textures referenced by `map_file` (`SH2-181`, `SH2-219`).
fn prepare_map_textures_cpu(
    map_file: &mut MapFile,
    quality: WorldTextureQuality,
    supports_bc: bool,
    skip_pred: &dyn Fn(u32, bool, bool) -> bool,
) -> Vec<PreparedMapTexEntry> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    // Drain unique textures referenced by materials so each texture is owned by a single worker
    // and dropped immediately after CPU mip/BC preparation. Compute `(wrap_u, wrap_v)` up front
    // so non-wrapping packed `.map` atlases (`!wrap_u && !wrap_v`, e.g. `ap50` carpet) cap mips
    // at 512 and use 1x bilinear filtering (`SH2-257`), while UV-island layout analysis unblocks
    // 4K PBR normals on contiguous single-rect `[0, 1]` surfaces (`SH2-511`).
    type MapTexWorkItem = (
        usize,
        u32,
        bool,
        bool,
        bool,
        sh2_renderer::MapUvAtlasLayout,
        sh2_assets::formats::map::MapTexture,
    );
    let mut work_items: Vec<MapTexWorkItem> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (m_idx, mat) in map_file.materials.iter().enumerate() {
        let tex_id = mat.texture_id as u32;
        if seen.insert(tex_id) {
            let uv_analysis = sh2_renderer::classify_map_texture_uv_layout(map_file, tex_id);
            let is_packed_atlas = !uv_analysis.wrap_u && !uv_analysis.wrap_v;
            let suppress_normal = uv_analysis.layout.suppresses_whole_atlas_normal();
            if skip_pred(tex_id, is_packed_atlas, suppress_normal) {
                continue;
            }
            if let Some(tex) = map_file.textures.remove(&tex_id) {
                work_items.push((
                    m_idx,
                    tex_id,
                    uv_analysis.wrap_u,
                    uv_analysis.wrap_v,
                    is_packed_atlas,
                    uv_analysis.layout,
                    tex,
                ));
            }
        }
    }

    let use_pbr = quality.uses_pbr_normals();
    let prefer_neural = quality.prefers_neural_pbr();
    let pbr_loader = if use_pbr {
        let resolver = sh2_assets::AssetPathResolver::resolve();
        Some(TextureLoader::new(resolver.data_dir, resolver.sh2e_dir))
    } else {
        None
    };

    // non-binary host thread-pool cap for parallel CPU mip/BC prep (moved verbatim from assets.rs).
    const MAX_MAP_TEX_PREP_WORKERS: usize = 4;
    let worker_count = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(MAX_MAP_TEX_PREP_WORKERS)
        .min(work_items.len().max(1));
    let work_slots: Vec<Mutex<Option<MapTexWorkItem>>> = work_items
        .into_iter()
        .map(|it| Mutex::new(Some(it)))
        .collect();

    let next_idx = AtomicUsize::new(0);
    let prepared_map: Mutex<Vec<PreparedMapTexEntry>> =
        Mutex::new(Vec::with_capacity(work_slots.len()));

    let pbr_loader_ref = pbr_loader.as_ref();
    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| loop {
                let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                if idx >= work_slots.len() {
                    break;
                }
                let item = work_slots[idx].lock().ok().and_then(|mut g| g.take());
                if let Some((m_idx, tex_id, wrap_u, wrap_v, is_packed_atlas, uv_layout, tex)) = item
                {
                    let cutout_policy =
                        sh2_renderer::MapCutoutMipPolicy::for_4k_albedo(quality.uses_4k_albedo());
                    if let Some(diffuse) =
                        sh2_renderer::prepare_map_texture_from_map_tex_with_policy(
                            tex,
                            supports_bc,
                            is_packed_atlas,
                            cutout_policy,
                        )
                    {
                        let normal = pbr_loader_ref.and_then(|tl| {
                            sh2_renderer::prepare_4k_map_normal_cpu_for_layout(
                                tl,
                                tex_id,
                                prefer_neural,
                                supports_bc,
                                uv_layout,
                            )
                        });
                        if let Ok(mut guard) = prepared_map.lock() {
                            guard.push(PreparedMapTexEntry {
                                m_idx,
                                tex_id,
                                wrap_u,
                                wrap_v,
                                uv_layout,
                                diffuse,
                                normal,
                            });
                        }
                    }
                }
            });
        }
    });

    prepared_map.into_inner().unwrap_or_default()
}
