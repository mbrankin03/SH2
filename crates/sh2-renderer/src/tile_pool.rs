//! Background-streamed multi-tile outdoor `.map` + `.cld` GPU residency pool (`SH2-78`, `SH2-183`).
//!
//! Executes [`sh2_core::world::TileStreamingPlan`] (`loadbg_2x2` parity, `5x5` grid, or
//! Whole-Town GPU residency) by loading `.map` tiles via [`TextureLoader`] (merging shared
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

use sh2_assets::formats::cld::parse_cld;
use sh2_assets::formats::map::MapFile;
use sh2_assets::formats::texture::TextureLoader;
use sh2_core::collision::CollisionWorld;
use sh2_core::config::WorldTextureQuality;
use sh2_core::world::{OutdoorArea, TileStreamingPlan};

use crate::context::{
    prepare_map_texture_from_map_tex, prepare_normal_roughness_texture_cpu_owned,
    prepare_precompressed_dds_cpu, PreparedGpuTexture, RenderContext,
};
use crate::gpu_map::GpuMap;
use crate::scene::MapDrawItem;

/// Number of background I/O + texture-prep worker threads serving outdoor tile streaming.
const OUTDOOR_WORKER_THREADS: usize = 2;

struct LoadJob {
    generation: u64,
    area: OutdoorArea,
    block_no: u16,
    map_rel_path: String,
    cld_rel_path: String,
    map_name: String,
    data_dir: PathBuf,
    sh2e_dir: Option<PathBuf>,
    texture_quality: WorldTextureQuality,
    supports_bc: bool,
}

struct PreparedTileTexture {
    tex_id: u32,
    wrap_u: bool,
    wrap_v: bool,
    prepared: PreparedGpuTexture,
    normal_prepared: Option<PreparedGpuTexture>,
}

struct LoadedTile {
    generation: u64,
    area: OutdoorArea,
    block_no: u16,
    texture_quality: WorldTextureQuality,
    map: Option<MapFile>,
    prepared_textures: Vec<PreparedTileTexture>,
    collision: Option<CollisionWorld>,
}

/// A single GPU-resident outdoor tile holding its compiled [`GpuMap`], per-material diffuse
/// texture bind groups, and parsed `.cld` [`CollisionWorld`] (`SH2-183`).
pub struct ResidentOutdoorTile {
    /// Numeric block index (e.g. `11` for `ca11.map`, `54` for `cb54.map`).
    pub block_no: u16,
    /// Active [`WorldTextureQuality`] tier this resident tile was built with (`SH2-202`).
    pub texture_quality: WorldTextureQuality,
    /// Consolidated GPU vertex/index buffers and sorted batches.
    pub gpu_map: Arc<GpuMap>,
    /// Per-material diffuse texture bind groups indexed by [`crate::GpuMapBatch::material_index`].
    pub texture_bind_groups: Vec<Arc<wgpu::BindGroup>>,
    /// Parsed `.cld` collision sector for this tile, if present on disk.
    pub collision: Option<CollisionWorld>,
}

/// Manages GPU-resident outdoor `.map` + `.cld` tiles and asynchronous background worker I/O.
pub struct GpuOutdoorTilePool {
    data_dir: PathBuf,
    sh2e_dir: Option<PathBuf>,
    texture_quality: WorldTextureQuality,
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

        Self {
            data_dir,
            sh2e_dir,
            texture_quality,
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
        if self.texture_quality == quality {
            return false;
        }
        self.texture_quality = quality;
        self.generation = self.generation.wrapping_add(1);
        self.in_flight.clear();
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
                gpu_map,
                texture_bind_groups,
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
        }

        let desired: HashSet<u16> = plan.desired_blocks.iter().copied().collect();
        let mut evicted_collision = false;
        self.resident.retain(|&block_no, tile| {
            let keep = desired.contains(&block_no) && !plan.evict_blocks.contains(&block_no);
            if !keep && tile.collision.is_some() {
                evicted_collision = true;
            }
            keep
        });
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
                let already_at_target_quality = self
                    .resident
                    .get(&block_no)
                    .is_some_and(|t| t.texture_quality == self.texture_quality);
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
                        sh2e_dir: self.sh2e_dir.clone(),
                        texture_quality: self.texture_quality,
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
            if let Some(map) = done.map {
                let gpu_map = Arc::new(GpuMap::from_map_with_room_id(
                    &render_ctx.device,
                    &map,
                    done.block_no,
                ));
                let mut tex_bg_cache: HashMap<u32, Arc<wgpu::BindGroup>> =
                    HashMap::with_capacity(done.prepared_textures.len());
                for pt in &done.prepared_textures {
                    let bg = render_ctx.upload_prepared_texture_bind_group_with_normal(
                        &pt.prepared,
                        pt.normal_prepared.as_ref(),
                        pt.wrap_u,
                        pt.wrap_v,
                        Some(&format!("Outdoor Tile {} Texture {}", map.name, pt.tex_id)),
                    );
                    tex_bg_cache.insert(pt.tex_id, bg);
                }
                let mut texture_bind_groups = Vec::with_capacity(map.materials.len());
                for mat in &map.materials {
                    let tex_id = u32::from(mat.texture_id);
                    if let Some(bg) = tex_bg_cache.get(&tex_id) {
                        texture_bind_groups.push(Arc::clone(bg));
                    } else {
                        texture_bind_groups
                            .push(Arc::clone(&render_ctx.default_texture_bind_group));
                    }
                }
                if done.collision.is_some() {
                    self.collision_dirty = true;
                }
                self.resident.insert(
                    done.block_no,
                    ResidentOutdoorTile {
                        block_no: done.block_no,
                        texture_quality: done.texture_quality,
                        gpu_map,
                        texture_bind_groups,
                        collision: done.collision,
                    },
                );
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
}

fn process_load_job(job: LoadJob) -> LoadedTile {
    let loader = TextureLoader::new(job.data_dir.clone(), job.sh2e_dir.clone());
    let prefer_sh2ee = job.texture_quality != WorldTextureQuality::OriginalPs2;
    let apply_4k = job.texture_quality.uses_4k_albedo();
    let mut map = loader
        .load_map_for_enhancement(&job.map_rel_path, &job.map_name, prefer_sh2ee, apply_4k)
        .or_else(|err| match job.texture_quality {
            WorldTextureQuality::Sh2eeHd => {
                loader.load_map_with_hd_overrides(&job.map_rel_path, &job.map_name)
            }
            WorldTextureQuality::OriginalPs2 => {
                loader.load_sh2e_map(&job.map_rel_path, &job.map_name)
            }
            WorldTextureQuality::Ai4kMaster | WorldTextureQuality::Ai4kNeuralPbr => Err(err),
        })
        .ok();

    let mut prepared_textures = Vec::new();
    if let Some(ref mut map_file) = map {
        let mut seen = HashSet::new();
        let mut unique_tids = Vec::new();
        for mat in &map_file.materials {
            let tid = u32::from(mat.texture_id);
            if seen.insert(tid) {
                unique_tids.push(tid);
            }
        }
        let use_pbr = job.texture_quality.uses_pbr_normals();
        let prefer_neural = job.texture_quality.prefers_neural_pbr();
        for tid in unique_tids {
            let (wrap_u, wrap_v) = map_file.texture_uv_wrap_axes(tid);
            if let Some(tex) = map_file.textures.remove(&tid) {
                if let Some(prepared) = prepare_map_texture_from_map_tex(tex, job.supports_bc) {
                    let normal_prepared = if use_pbr && !loader.is_4k_map_tid_excluded(tid) {
                        loader
                            .load_4k_normal_dds_for_mode(tid, prefer_neural)
                            .and_then(|dds| {
                                prepare_precompressed_dds_cpu(dds, true, job.supports_bc)
                            })
                            .or_else(|| {
                                loader
                                    .load_4k_normal_map_for_mode(tid, prefer_neural)
                                    .map(|n| {
                                        prepare_normal_roughness_texture_cpu_owned(
                                            n.width as u32,
                                            n.height as u32,
                                            n.rgba,
                                            job.supports_bc,
                                        )
                                    })
                            })
                    } else {
                        None
                    };
                    prepared_textures.push(PreparedTileTexture {
                        tex_id: tid,
                        wrap_u,
                        wrap_v,
                        prepared,
                        normal_prepared,
                    });
                }
            }
        }
    }

    let cld_path = job.data_dir.join(&job.cld_rel_path);
    let collision = std::fs::read(&cld_path)
        .ok()
        .and_then(|bytes| parse_cld(&bytes).ok())
        .map(|cld| CollisionWorld::from_cld(&cld));

    LoadedTile {
        generation: job.generation,
        area: job.area,
        block_no: job.block_no,
        texture_quality: job.texture_quality,
        map,
        prepared_textures,
        collision,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RendererConfig;

    #[test]
    fn stale_generation_result_preserves_live_in_flight_and_upload_budget() {
        let Some(ctx) = RenderContext::new_headless(RendererConfig::default()) else {
            return;
        };

        let (result_tx, result_rx) = mpsc::channel::<LoadedTile>();
        let mut pool = GpuOutdoorTilePool {
            data_dir: PathBuf::new(),
            sh2e_dir: None,
            texture_quality: WorldTextureQuality::OriginalPs2,
            supports_bc: false,
            generation: 2,
            active_area: Some(OutdoorArea::Ca),
            resident: HashMap::new(),
            in_flight: HashSet::from([(OutdoorArea::Ca, 11), (OutdoorArea::Ca, 12)]),
            collision_dirty: false,
            job_tx: None,
            result_rx,
            workers: Vec::new(),
        };

        // Enqueue 3 stale generation-1 completions for (Ca, 11) followed by 1 live generation-2
        // completion for (Ca, 12) with an empty MapFile.
        for _ in 0..3 {
            result_tx
                .send(LoadedTile {
                    generation: 1,
                    area: OutdoorArea::Ca,
                    block_no: 11,
                    texture_quality: WorldTextureQuality::OriginalPs2,
                    map: None,
                    prepared_textures: Vec::new(),
                    collision: None,
                })
                .unwrap();
        }
        result_tx
            .send(LoadedTile {
                generation: 2,
                area: OutdoorArea::Ca,
                block_no: 12,
                texture_quality: WorldTextureQuality::OriginalPs2,
                map: Some(MapFile {
                    name: "ca12".to_string(),
                    batches: Vec::new(),
                    materials: Vec::new(),
                    textures: HashMap::new(),
                }),
                prepared_textures: Vec::new(),
                collision: None,
            })
            .unwrap();

        // With max_uploads_per_frame = 1, all 3 stale results must be drained without consuming
        // upload budget, live (Ca, 11) must remain in_flight, and live (Ca, 12) must upload.
        let uploaded = pool.poll_uploads(&ctx, 1);
        assert_eq!(uploaded, vec![12]);
        assert!(
            pool.in_flight.contains(&(OutdoorArea::Ca, 11)),
            "stale generation-1 completion must not remove live generation-2 in_flight entry"
        );
        assert!(!pool.in_flight.contains(&(OutdoorArea::Ca, 12)));
        assert!(pool.get(12).is_some());
    }

    #[test]
    fn texture_quality_hot_swap_keeps_resident_tiles_visible_and_requeues_while_stationary() {
        let Some(ctx) = RenderContext::new_headless(RendererConfig::default()) else {
            return;
        };

        let (job_tx, job_rx) = mpsc::channel::<LoadJob>();
        let (result_tx, result_rx) = mpsc::channel::<LoadedTile>();
        let mut pool = GpuOutdoorTilePool {
            data_dir: PathBuf::new(),
            sh2e_dir: None,
            texture_quality: WorldTextureQuality::OriginalPs2,
            supports_bc: false,
            generation: 0,
            active_area: None,
            resident: HashMap::new(),
            in_flight: HashSet::new(),
            collision_dirty: false,
            job_tx: Some(job_tx),
            result_rx,
            workers: Vec::new(),
        };

        let empty_map = |name: &str| MapFile {
            name: name.to_string(),
            batches: Vec::new(),
            materials: Vec::new(),
            textures: HashMap::new(),
        };

        // Seed `ca11` at OriginalPs2 (simulating stationary player in Stage 4 Forest Trail).
        let gpu_map_11 = Arc::new(GpuMap::from_map_with_room_id(
            &ctx.device,
            &empty_map("ca11"),
            11,
        ));
        pool.seed_tile(OutdoorArea::Ca, 11, gpu_map_11, Vec::new(), None);
        assert_eq!(pool.resident_count(), 1);
        assert_eq!(
            pool.get_tile(11).unwrap().texture_quality,
            WorldTextureQuality::OriginalPs2
        );

        let mut streamer = sh2_core::world::OutdoorTileStreamer::new(
            sh2_core::config::OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        );
        streamer.mark_resident_for_area(OutdoorArea::Ca, 11);
        let initial_plan = streamer.plan(4, 5_000.0, -15_000.0);
        assert_eq!(pool.apply_plan(&initial_plan), 2); // ca12, ca14 queued
        while job_rx.try_recv().is_ok() {}

        // Hot-swap OriginalPs2 -> Ai4kMaster while stationary.
        assert!(pool.set_texture_quality(WorldTextureQuality::Ai4kMaster));
        assert_eq!(pool.texture_quality(), WorldTextureQuality::Ai4kMaster);
        // Zero void frames: previously resident `ca11` MUST remain visible until 4K tile uploads.
        assert_eq!(pool.resident_count(), 1);
        let mut draw_items = Vec::new();
        pool.collect_draw_items(&mut draw_items);
        assert_eq!(draw_items.len(), 1);

        // Immediately re-plan at the exact same stationary coordinates and apply.
        let replan = streamer
            .force_replan_at(4, 5_000.0, -15_000.0)
            .expect("outdoor replan must emit while stationary");
        let queued = pool.apply_plan(&replan);
        assert_eq!(
            queued,
            replan.desired_blocks.len(),
            "all desired tiles including stale-tier resident ca11 must be re-queued at Ai4kMaster"
        );

        // Verify worker jobs received the new generation and Ai4kMaster quality tier.
        let mut jobs = Vec::new();
        while let Ok(job) = job_rx.try_recv() {
            assert_eq!(job.texture_quality, WorldTextureQuality::Ai4kMaster);
            assert_eq!(job.generation, pool.generation);
            jobs.push(job);
        }
        assert_eq!(jobs.len(), replan.desired_blocks.len());

        // Deliver completed 4K tiles and verify atomic in-place upgrade.
        for job in jobs {
            result_tx
                .send(LoadedTile {
                    generation: job.generation,
                    area: job.area,
                    block_no: job.block_no,
                    texture_quality: job.texture_quality,
                    map: Some(empty_map(&job.map_name)),
                    prepared_textures: Vec::new(),
                    collision: None,
                })
                .unwrap();
        }
        let uploaded = pool.poll_uploads(&ctx, 8);
        assert_eq!(uploaded.len(), replan.desired_blocks.len());
        assert_eq!(pool.resident_count(), replan.desired_blocks.len());
        for &b in &replan.desired_blocks {
            assert_eq!(
                pool.get_tile(b).unwrap().texture_quality,
                WorldTextureQuality::Ai4kMaster
            );
        }

        // Hot-swap back Ai4kMaster -> OriginalPs2 while still stationary.
        assert!(pool.set_texture_quality(WorldTextureQuality::OriginalPs2));
        assert_eq!(
            pool.resident_count(),
            replan.desired_blocks.len(),
            "all tiles must remain visible during 4K -> OriginalPs2 downgrade"
        );
        let replan_ps2 = streamer
            .force_replan_at(4, 5_000.0, -15_000.0)
            .expect("outdoor replan must emit on downgrade");
        assert_eq!(
            pool.apply_plan(&replan_ps2),
            replan_ps2.desired_blocks.len()
        );
    }

    #[test]
    fn rapid_toggle_and_mid_upgrade_walk_away_evicts_stale_and_late_completions() {
        let Some(ctx) = RenderContext::new_headless(RendererConfig::default()) else {
            return;
        };

        let (job_tx, job_rx) = mpsc::channel::<LoadJob>();
        let (result_tx, result_rx) = mpsc::channel::<LoadedTile>();
        let mut pool = GpuOutdoorTilePool {
            data_dir: PathBuf::new(),
            sh2e_dir: None,
            texture_quality: WorldTextureQuality::OriginalPs2,
            supports_bc: false,
            generation: 0,
            active_area: None,
            resident: HashMap::new(),
            in_flight: HashSet::new(),
            collision_dirty: false,
            job_tx: Some(job_tx),
            result_rx,
            workers: Vec::new(),
        };

        let empty_map = |name: &str| MapFile {
            name: name.to_string(),
            batches: Vec::new(),
            materials: Vec::new(),
            textures: HashMap::new(),
        };

        // Seed `ca11` at OriginalPs2 with a collision sector so we can verify `collision_dirty`.
        let gpu_map_11 = Arc::new(GpuMap::from_map_with_room_id(
            &ctx.device,
            &empty_map("ca11"),
            11,
        ));
        pool.seed_tile(
            OutdoorArea::Ca,
            11,
            gpu_map_11,
            Vec::new(),
            Some(CollisionWorld::default()),
        );
        let _ = pool.take_merged_collision_if_dirty();

        let mut streamer = sh2_core::world::OutdoorTileStreamer::new(
            sh2_core::config::OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        );
        streamer.mark_resident_for_area(OutdoorArea::Ca, 11);

        // --- Failure Path A: Rapid toggle OriginalPs2 -> Ai4kMaster -> OriginalPs2 before upload ---
        assert!(pool.set_texture_quality(WorldTextureQuality::Ai4kMaster));
        let replan_4k = streamer
            .force_replan_at(4, 5_000.0, -15_000.0)
            .expect("replan at 4K");
        assert_eq!(pool.apply_plan(&replan_4k), replan_4k.desired_blocks.len());
        while job_rx.try_recv().is_ok() {}

        // Immediately toggle back to OriginalPs2 before any 4K upload finishes.
        assert!(pool.set_texture_quality(WorldTextureQuality::OriginalPs2));
        let replan_back = streamer
            .force_replan_at(4, 5_000.0, -15_000.0)
            .expect("replan back to OriginalPs2");
        let queued_back = pool.apply_plan(&replan_back);
        // `ca11` is already resident at OriginalPs2 so it is skipped by `apply_plan`.
        assert_eq!(queued_back, replan_back.desired_blocks.len() - 1);
        // Re-sync already-resident target-quality tiles onto `streamer` (matching `AppState::sync_outdoor_texture_quality`).
        for &b in &replan_back.desired_blocks {
            if pool
                .get_tile(b)
                .is_some_and(|t| t.texture_quality == WorldTextureQuality::OriginalPs2)
            {
                streamer.mark_resident(b);
            }
        }
        while job_rx.try_recv().is_ok() {}

        // Walk away to Graveyard (`ca20`): `ca11` must be emitted in `evict_blocks` and evicted.
        let plan_graveyard = streamer.plan(4, -75_000.0, -15_000.0);
        assert!(
            plan_graveyard.evict_blocks.contains(&11),
            "re-synced OriginalPs2 tile ca11 must be in evict_blocks when walking away"
        );
        let _ = pool.apply_plan(&plan_graveyard);
        assert!(pool.get(11).is_none(), "ca11 must be evicted from pool");
        assert!(
            pool.collision_dirty,
            "evicting resident tile with .cld must mark collision_dirty"
        );
        let _ = pool.take_merged_collision_if_dirty();
        while job_rx.try_recv().is_ok() {}

        // --- Failure Path B: Mid-upgrade quadrant movement & late completion guard ---
        // Re-seed `ca11` at OriginalPs2 and start an upgrade to Ai4kMaster.
        let gpu_map_11_b = Arc::new(GpuMap::from_map_with_room_id(
            &ctx.device,
            &empty_map("ca11"),
            11,
        ));
        pool.seed_tile(
            OutdoorArea::Ca,
            11,
            gpu_map_11_b,
            Vec::new(),
            Some(CollisionWorld::default()),
        );
        let _ = pool.take_merged_collision_if_dirty();
        assert!(pool.set_texture_quality(WorldTextureQuality::Ai4kMaster));
        let upgrade_gen = pool.generation;
        let replan_upgrade = streamer
            .force_replan_at(4, 5_000.0, -15_000.0)
            .expect("upgrade replan");
        assert_eq!(
            pool.apply_plan(&replan_upgrade),
            replan_upgrade.desired_blocks.len()
        );
        assert!(pool.in_flight.contains(&(OutdoorArea::Ca, 11)));
        while job_rx.try_recv().is_ok() {}

        // Walk away to Graveyard (`ca20`) BEFORE `ca11`'s 4K upgrade completes.
        // Note: `streamer.resident_blocks` is empty, so `plan_move.evict_blocks` is empty!
        let plan_move = streamer.plan(4, -75_000.0, -15_000.0);
        assert!(plan_move.evict_blocks.is_empty());
        assert!(!plan_move.desired_blocks.contains(&11));
        let _ = pool.apply_plan(&plan_move);
        // `apply_plan` must still evict stale-tier `ca11` from both `resident` and `in_flight`.
        assert!(
            pool.get(11).is_none(),
            "stale-tier resident ca11 outside desired_blocks must be evicted"
        );
        assert!(
            !pool.in_flight.contains(&(OutdoorArea::Ca, 11)),
            "in-flight ca11 outside desired_blocks must be dropped"
        );
        assert!(
            pool.collision_dirty,
            "evicting stale-tier resident ca11 with .cld must mark collision_dirty"
        );

        // Late completion for evicted `(Ca, 11)` at the SAME generation followed by live `(Ca, 20)`.
        result_tx
            .send(LoadedTile {
                generation: upgrade_gen,
                area: OutdoorArea::Ca,
                block_no: 11,
                texture_quality: WorldTextureQuality::Ai4kMaster,
                map: Some(empty_map("ca11")),
                prepared_textures: Vec::new(),
                collision: None,
            })
            .unwrap();
        result_tx
            .send(LoadedTile {
                generation: upgrade_gen,
                area: OutdoorArea::Ca,
                block_no: 20,
                texture_quality: WorldTextureQuality::Ai4kMaster,
                map: Some(empty_map("ca20")),
                prepared_textures: Vec::new(),
                collision: None,
            })
            .unwrap();

        // With budget = 1, late `(Ca, 11)` must be discarded without consuming budget, and live `(Ca, 20)` must upload.
        let uploaded = pool.poll_uploads(&ctx, 1);
        assert_eq!(uploaded, vec![20]);
        assert!(
            pool.get(11).is_none(),
            "evicted in-flight ca11 must not re-insert itself on late completion"
        );
        assert!(pool.get(20).is_some());
    }
}
