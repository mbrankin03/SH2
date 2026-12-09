//! Background-streamed multi-tile outdoor `.map` + `.cld` GPU residency pool (`SH2-78`, `SH2-183`).
//!
//! Executes [`sh2_core::world::TileStreamingPlan`] (`loadbg_2x2` parity, `5x5` grid, or
//! Whole-Town GPU residency) by loading `.map` tiles via [`sh2_assets::TextureLoader`] (merging shared
//! `<area>.map` textures, `sh2e/` HD maps, and 4K AI overrides), preparing CPU mipmaps/BC
//! textures, and parsing `.cld` collision tiles on background worker threads, then uploading
//! completed [`GpuMap`] buffers and per-tile texture bind groups on the render thread without
//! frame hitches.
//!
//! Resident `.cld` collision tiles are merged deterministically via [`CollisionWorld::merge`]
//! matching PS2 `loadBgCLD_GetLoadedDataAddrList` (`SLUS_202.28` `0x00272330`) and
//! `clGetHitSectListMOVEOutDoor` (`0x00138bc0`).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use sh2_assets::formats::texture::TextureLoader;
use sh2_core::collision::CollisionWorld;
use sh2_core::config::WorldTextureQuality;
use sh2_core::world::{OutdoorArea, TileStreamingPlan};

use crate::context::RenderContext;
use crate::gpu_map::GpuMap;
use crate::scene::MapDrawItem;

use loader::{process_load_job, LoadJob, LoadedTile};
use tex_cache::{CachedGpuTexture, OutdoorTextureCache};

/// Number of background I/O + texture-prep worker threads serving outdoor tile streaming.
const OUTDOOR_WORKER_THREADS: usize = 2;

/// A single GPU-resident outdoor tile holding its compiled [`GpuMap`], per-material diffuse
/// texture bind groups, and parsed `.cld` [`CollisionWorld`] (`SH2-183`).
pub struct ResidentOutdoorTile {
    /// Numeric block index (e.g. `11` for `ca11.map`, `54` for `cb54.map`).
    pub block_no: u16,
    /// Active [`WorldTextureQuality`] tier this resident tile was built with (`SH2-202`).
    pub texture_quality: WorldTextureQuality,
    /// Whether native-resolution `sh2e/` parity texture fixes were active when this tile was built (`SH2-270`).
    pub enable_sh2ee_world_fixes: bool,
    /// Consolidated GPU vertex/index buffers and sorted batches.
    pub gpu_map: Arc<GpuMap>,
    /// Per-material diffuse texture bind groups indexed by [`crate::GpuMapBatch::material_index`].
    pub texture_bind_groups: Vec<Arc<wgpu::BindGroup>>,
    /// Strong handles keeping deduplicated GPU texture views alive in [`OutdoorTextureCache`]
    /// while this tile remains resident (`SH2-295`).
    pub(crate) _cached_textures: Vec<Arc<CachedGpuTexture>>,
    /// Parsed `.cld` collision sector for this tile, if present on disk.
    pub collision: Option<CollisionWorld>,
}

/// Manages GPU-resident outdoor `.map` + `.cld` tiles and asynchronous background worker I/O.
pub struct GpuOutdoorTilePool {
    data_dir: PathBuf,
    texture_loader: Arc<TextureLoader>,
    tex_cache: OutdoorTextureCache,
    texture_quality: WorldTextureQuality,
    enable_sh2ee_world_fixes: bool,
    supports_bc: bool,
    generation: u64,
    active_area: Option<OutdoorArea>,
    resident: HashMap<u16, ResidentOutdoorTile>,
    in_flight: HashSet<(OutdoorArea, u16)>,
    collision_dirty: bool,
    job_tx: Option<Sender<LoadJob>>,
    result_rx: Receiver<LoadedTile>,
    workers: Vec<JoinHandle<()>>,
}

impl GpuOutdoorTilePool {
    /// Creates a new outdoor tile pool backed by background `.map`/`.cld` worker threads using
    /// `data_dir` only (`OriginalPs2` tier, uncompressed textures).
    #[must_use]
    pub fn new(data_dir: PathBuf) -> Self {
        Self::with_roots(data_dir, None, WorldTextureQuality::OriginalPs2, false)
    }

    /// Creates a new outdoor tile pool backed by background worker threads using `TextureLoader`
    /// across `data_dir` and optional `sh2e_dir` at the requested `texture_quality` tier (`SH2-183`).
    #[must_use]
    pub fn with_roots(
        data_dir: PathBuf,
        sh2e_dir: Option<PathBuf>,
        texture_quality: WorldTextureQuality,
        supports_bc: bool,
    ) -> Self {
        let (job_tx, job_rx) = mpsc::channel::<LoadJob>();
        let shared_rx = Arc::new(Mutex::new(job_rx));
        let (result_tx, result_rx) = mpsc::channel::<LoadedTile>();

        let mut workers = Vec::with_capacity(OUTDOOR_WORKER_THREADS);
        for idx in 0..OUTDOOR_WORKER_THREADS {
            let rx = Arc::clone(&shared_rx);
            let tx = result_tx.clone();
            if let Ok(handle) = thread::Builder::new()
                .name(format!("sh2-outdoor-tile-loader-{idx}"))
                .spawn(move || loop {
                    let job = {
                        let Ok(guard) = rx.lock() else {
                            break;
                        };
                        match guard.recv() {
                            Ok(job) => job,
                            Err(_) => break,
                        }
                    };
                    let loaded = process_load_job(job);
                    if tx.send(loaded).is_err() {
                        break;
                    }
                })
            {
                workers.push(handle);
            }
        }

        let texture_loader = Arc::new(TextureLoader::new(&data_dir, sh2e_dir.as_deref()));

        Self {
            data_dir,
            texture_loader,
            tex_cache: OutdoorTextureCache::new(),
            texture_quality,
            enable_sh2ee_world_fixes: false,
            supports_bc,
            generation: 0,
            active_area: None,
            resident: HashMap::new(),
            in_flight: HashSet::new(),
            collision_dirty: false,
            job_tx: Some(job_tx),
            result_rx,
            workers,
        }
    }

    /// Returns the active [`OutdoorArea`] currently resident in the pool, if any.
    #[inline]
    #[must_use]
    pub const fn active_area(&self) -> Option<OutdoorArea> {
        self.active_area
    }

    /// Returns the currently configured [`WorldTextureQuality`] tier for newly streamed tiles.
    #[inline]
    #[must_use]
    pub const fn texture_quality(&self) -> WorldTextureQuality {
        self.texture_quality
    }

    /// Builder helper to configure native-resolution `sh2e/` parity texture fixes for
    /// [`WorldTextureQuality::OriginalPs2`] tiles (`SH2-270`).
    #[must_use]
    pub const fn with_sh2ee_world_fixes(mut self, enabled: bool) -> Self {
        self.enable_sh2ee_world_fixes = enabled;
        self
    }

    /// Returns whether native-resolution `sh2e/` parity texture fixes are enabled for
    /// [`WorldTextureQuality::OriginalPs2`] tiles (`SH2-270`).
    #[inline]
    #[must_use]
    pub const fn enable_sh2ee_world_fixes(&self) -> bool {
        self.enable_sh2ee_world_fixes
    }

    /// Returns whether `tile` matches the requested `(quality, enable_sh2ee_world_fixes)` policy.
    #[inline]
    #[must_use]
    pub fn tile_matches_policy(
        tile: &ResidentOutdoorTile,
        quality: WorldTextureQuality,
        enable_sh2ee_world_fixes: bool,
    ) -> bool {
        tile.texture_quality == quality
            && (quality != WorldTextureQuality::OriginalPs2
                || tile.enable_sh2ee_world_fixes == enable_sh2ee_world_fixes)
    }

    /// Updates the active [`WorldTextureQuality`] tier (`SH2-183`, `SH2-202`).
    ///
    /// When the tier changes, bumps `generation` and cancels pending in-flight jobs so stale
    /// completions are discarded, while **keeping previously uploaded resident tiles visible in
    /// place** until replacement tiles at `quality` finish uploading. This prevents void frames
    /// while stationary during asynchronous `OriginalPs2 <-> Sh2eeHd <-> Ai4kMaster` hot-swaps.
    ///
    /// Returns `true` if the quality tier changed and the caller should immediately re-plan via
    /// [`sh2_core::world::OutdoorTileStreamer::force_replan_at`] and call [`Self::apply_plan`].
    pub fn set_texture_quality(&mut self, quality: WorldTextureQuality) -> bool {
        self.set_texture_quality_with_fixes(quality, self.enable_sh2ee_world_fixes)
    }

    /// Updates both [`WorldTextureQuality`] and `enable_sh2ee_world_fixes` (`SH2-270`).
    ///
    /// Bumps `generation` and triggers re-streaming whenever `quality` changes OR when
    /// `enable_sh2ee_world_fixes` changes while in [`WorldTextureQuality::OriginalPs2`].
    pub fn set_texture_quality_with_fixes(
        &mut self,
        quality: WorldTextureQuality,
        enable_sh2ee_world_fixes: bool,
    ) -> bool {
        let quality_changed = self.texture_quality != quality;
        let fixes_matter = quality == WorldTextureQuality::OriginalPs2
            || self.texture_quality == WorldTextureQuality::OriginalPs2;
        let fixes_changed =
            fixes_matter && self.enable_sh2ee_world_fixes != enable_sh2ee_world_fixes;
        self.enable_sh2ee_world_fixes = enable_sh2ee_world_fixes;
        if !quality_changed && !fixes_changed {
            return false;
        }
        self.texture_quality = quality;
        self.generation = self.generation.wrapping_add(1);
        self.in_flight.clear();
        self.tex_cache.prune_dead();
        true
    }

    /// Clears all resident tiles and cancels in-flight results (e.g. when entering an indoor stage
    /// or returning to the title screen).
    pub fn clear(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.active_area = None;
        self.resident.clear();
        self.in_flight.clear();
        self.collision_dirty = false;
        self.tex_cache.prune_dead();
    }

    /// Seeds an already-loaded tile (e.g. the initial outdoor tile loaded synchronously on stage
    /// entry) directly into the resident pool so frame 0 renders immediately without a redundant
    /// disk load (`SH2-183`).
    pub fn seed_tile(
        &mut self,
        area: OutdoorArea,
        block_no: u16,
        gpu_map: Arc<GpuMap>,
        texture_bind_groups: Vec<Arc<wgpu::BindGroup>>,
        collision: Option<CollisionWorld>,
    ) {
        if self.active_area != Some(area) {
            self.generation = self.generation.wrapping_add(1);
            self.active_area = Some(area);
            self.resident.clear();
            self.in_flight.clear();
            self.tex_cache.prune_dead();
        }
        self.in_flight.remove(&(area, block_no));
        if collision.is_some() {
            self.collision_dirty = true;
        }
        self.resident.insert(
            block_no,
            ResidentOutdoorTile {
                block_no,
                texture_quality: self.texture_quality,
                enable_sh2ee_world_fixes: self.enable_sh2ee_world_fixes,
                gpu_map,
                texture_bind_groups,
                _cached_textures: Vec::new(),
                collision,
            },
        );
    }

    /// Submits new tile load requests and evicts out-of-range tiles according to `plan`.
    ///
    /// Returns the number of newly queued background load jobs.
    pub fn apply_plan(&mut self, plan: &TileStreamingPlan) -> usize {
        let Some(area) = plan.area else {
            return 0;
        };

        if self.active_area != Some(area) {
            self.generation = self.generation.wrapping_add(1);
            self.active_area = Some(area);
            self.resident.clear();
            self.in_flight.clear();
            self.collision_dirty = false;
            self.tex_cache.prune_dead();
        }

        let desired: HashSet<u16> = plan.desired_blocks.iter().copied().collect();
        let mut evicted_collision = false;
        let prev_resident_len = self.resident.len();
        self.resident.retain(|&block_no, tile| {
            let keep = desired.contains(&block_no) && !plan.evict_blocks.contains(&block_no);
            if !keep && tile.collision.is_some() {
                evicted_collision = true;
            }
            keep
        });
        if self.resident.len() != prev_resident_len {
            self.tex_cache.prune_dead();
        }
        if evicted_collision {
            self.collision_dirty = true;
        }
        self.in_flight.retain(|&(in_area, block_no)| {
            in_area == area && desired.contains(&block_no) && !plan.evict_blocks.contains(&block_no)
        });

        let mut queued = 0usize;
        if let Some(tx) = &self.job_tx {
            for req in &plan.load_queue {
                let block_no = req.tile.block_no;
                let already_at_target_quality = self.resident.get(&block_no).is_some_and(|t| {
                    Self::tile_matches_policy(
                        t,
                        self.texture_quality,
                        self.enable_sh2ee_world_fixes,
                    )
                });
                if already_at_target_quality || self.in_flight.contains(&(area, block_no)) {
                    continue;
                }
                let map_name = format!("{}{:02}", area.prefix(), block_no);
                if tx
                    .send(LoadJob {
                        generation: self.generation,
                        area,
                        block_no,
                        map_rel_path: req.map_rel_path.clone(),
                        cld_rel_path: req.tile.cld_rel_path(),
                        map_name,
                        data_dir: self.data_dir.clone(),
                        texture_loader: Arc::clone(&self.texture_loader),
                        resident_tex_keys: self.tex_cache.resident_keys_handle(),
                        texture_quality: self.texture_quality,
                        enable_sh2ee_world_fixes: self.enable_sh2ee_world_fixes,
                        supports_bc: self.supports_bc,
                    })
                    .is_ok()
                {
                    self.in_flight.insert((area, block_no));
                    queued += 1;
                }
            }
        }
        queued
    }

    /// Drains up to `max_uploads_per_frame` completed `.map` + `.cld` tiles from background
    /// workers and uploads their GPU geometry and pre-prepared textures on the render thread.
    ///
    /// Returns the list of `block_no` IDs newly uploaded this frame so the caller can notify
    /// [`sh2_core::world::OutdoorTileStreamer::mark_resident`].
    pub fn poll_uploads(
        &mut self,
        render_ctx: &RenderContext,
        max_uploads_per_frame: usize,
    ) -> Vec<u16> {
        let mut uploaded = Vec::new();
        let limit = max_uploads_per_frame.max(1);

        while uploaded.len() < limit {
            let Ok(done) = self.result_rx.try_recv() else {
                break;
            };
            // Check generation and active area BEFORE removing from `in_flight` so a stale
            // generation-N completion can never delete a live generation-(N+1) `in_flight`
            // entry, and stale completions do not consume `max_uploads_per_frame` budget.
            if done.generation != self.generation || self.active_area != Some(done.area) {
                continue;
            }
            // If this tile was evicted from `in_flight` (e.g. player walked out of range while
            // its background load was still running), discard the late completion so it cannot
            // re-insert itself into `resident` or consume `max_uploads_per_frame` budget (`SH2-202`).
            if !self.in_flight.remove(&(done.area, done.block_no)) {
                continue;
            }
            if let Some(mut map) = done.map {
                let gpu_map = Arc::new(GpuMap::from_map_with_room_id(
                    &render_ctx.device,
                    &map,
                    done.block_no,
                ));
                let (texture_bind_groups, cached_textures) = self.tex_cache.resolve_tile_materials(
                    render_ctx,
                    &self.texture_loader,
                    self.supports_bc,
                    done.area,
                    done.texture_quality,
                    done.enable_sh2ee_world_fixes,
                    &mut map,
                    &done.prepared_textures,
                );
                if done.collision.is_some() {
                    self.collision_dirty = true;
                }
                let replaced = self.resident.insert(
                    done.block_no,
                    ResidentOutdoorTile {
                        block_no: done.block_no,
                        texture_quality: done.texture_quality,
                        enable_sh2ee_world_fixes: done.enable_sh2ee_world_fixes,
                        gpu_map,
                        texture_bind_groups,
                        _cached_textures: cached_textures,
                        collision: done.collision,
                    },
                );
                if let Some(old_tile) = replaced {
                    drop(old_tile);
                    self.tex_cache.prune_dead();
                }
                uploaded.push(done.block_no);
            }
        }
        uploaded
    }

    /// Rebuilds the merged multi-tile outdoor [`CollisionWorld`] via [`CollisionWorld::merge`]
    /// whenever resident `.cld` tiles have been added or evicted (`loadBgCLD_GetLoadedDataAddrList`
    /// `SLUS_202.28` `0x00272330`, `SH2-183`).
    pub fn take_merged_collision_if_dirty(&mut self) -> Option<CollisionWorld> {
        if !self.collision_dirty {
            return None;
        }
        self.collision_dirty = false;
        let mut block_ids: Vec<u16> = self.resident.keys().copied().collect();
        block_ids.sort_unstable();
        let parts: Vec<&CollisionWorld> = block_ids
            .iter()
            .filter_map(|id| self.resident.get(id)?.collision.as_ref())
            .collect();
        if parts.is_empty() {
            None
        } else {
            Some(CollisionWorld::merge(&parts))
        }
    }

    /// Collects borrowed [`MapDrawItem`] references for all currently resident outdoor tiles in
    /// deterministic `block_no` order for unified single-pass multi-map rendering (`SH2-183`).
    pub fn collect_draw_items<'a>(&'a self, out: &mut Vec<MapDrawItem<'a>>) {
        out.clear();
        let mut tiles: Vec<&ResidentOutdoorTile> = self.resident.values().collect();
        tiles.sort_unstable_by_key(|t| t.block_no);
        for tile in tiles {
            out.push(MapDrawItem::new(
                &tile.gpu_map,
                Some(tile.texture_bind_groups.as_slice()),
            ));
        }
    }

    /// Returns a resident [`GpuMap`] by `block_no`.
    #[must_use]
    pub fn get(&self, block_no: u16) -> Option<&GpuMap> {
        self.resident.get(&block_no).map(|t| t.gpu_map.as_ref())
    }

    /// Returns a resident [`ResidentOutdoorTile`] by `block_no`.
    #[must_use]
    pub fn get_tile(&self, block_no: u16) -> Option<&ResidentOutdoorTile> {
        self.resident.get(&block_no)
    }

    /// Iterates over all currently GPU-resident `(block_no, &GpuMap)` outdoor tiles.
    pub fn resident_tiles(&self) -> impl Iterator<Item = (u16, &GpuMap)> {
        self.resident
            .iter()
            .map(|(&id, tile)| (id, tile.gpu_map.as_ref()))
    }

    /// Number of currently GPU-resident outdoor tiles.
    #[must_use]
    pub fn resident_count(&self) -> usize {
        self.resident.len()
    }

    /// Number of tiles currently being read/parsed on background worker threads.
    #[must_use]
    pub fn in_flight_count(&self) -> usize {
        self.in_flight.len()
    }

    /// Total GPU vertex + index buffer bytes currently resident across all loaded outdoor tiles.
    #[must_use]
    pub fn total_gpu_bytes(&self) -> usize {
        self.resident
            .values()
            .map(|t| t.gpu_map.total_gpu_bytes)
            .sum()
    }
    /// Number of live deduplicated GPU texture surfaces currently cached across resident tiles (`SH2-295`).
    #[must_use]
    pub fn cached_texture_count(&self) -> usize {
        self.tex_cache.live_texture_count()
    }

    /// Number of live wrap-mode bind groups currently cached across resident tiles (`SH2-295`).
    #[must_use]
    pub fn cached_bind_group_count(&self) -> usize {
        self.tex_cache.live_bind_group_count()
    }
}

impl Drop for GpuOutdoorTilePool {
    fn drop(&mut self) {
        self.job_tx.take();
        for handle in self.workers.drain(..) {
            let _ = handle.join();
        }
    }
}

mod loader;
mod tex_cache;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tex_cache_tests;
