use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};

use sh2_assets::formats::cld::parse_cld;
use sh2_assets::formats::map::{MapFile, MapTexture};
use sh2_assets::formats::texture::TextureLoader;
use sh2_core::collision::CollisionWorld;
use sh2_core::config::WorldTextureQuality;
use sh2_core::world::OutdoorArea;

use crate::context::{
    prepare_map_texture_from_map_tex_with_atlas_mode,
    prepare_normal_roughness_texture_cpu_with_atlas_mode,
    prepare_precompressed_dds_cpu_with_atlas_mode, PreparedGpuTexture,
};

use super::tex_cache::OutdoorTextureKey;

/// Number of background I/O + texture-prep worker threads serving outdoor tile streaming.
pub(super) const OUTDOOR_WORKER_THREADS: usize = 2;

pub(super) struct LoadJob {
    pub(super) generation: u64,
    pub(super) area: OutdoorArea,
    pub(super) block_no: u16,
    pub(super) map_rel_path: String,
    pub(super) cld_rel_path: String,
    pub(super) map_name: String,
    pub(super) data_dir: PathBuf,
    pub(super) texture_loader: Arc<TextureLoader>,
    pub(super) resident_tex_keys: Arc<RwLock<HashSet<OutdoorTextureKey>>>,
    pub(super) texture_quality: WorldTextureQuality,
    pub(super) enable_sh2ee_world_fixes: bool,
    pub(super) supports_bc: bool,
}

pub(super) enum TileTexturePayload {
    Prepared {
        diffuse: PreparedGpuTexture,
        normal: Option<PreparedGpuTexture>,
    },
    ReuseCached,
}

pub(super) struct PreparedTileTexture {
    pub(super) tex_id: u32,
    pub(super) wrap_u: bool,
    pub(super) wrap_v: bool,
    pub(super) payload: TileTexturePayload,
}

pub(super) struct LoadedTile {
    pub(super) generation: u64,
    pub(super) area: OutdoorArea,
    pub(super) block_no: u16,
    pub(super) texture_quality: WorldTextureQuality,
    pub(super) enable_sh2ee_world_fixes: bool,
    pub(super) map: Option<MapFile>,
    pub(super) prepared_textures: Vec<PreparedTileTexture>,
    pub(super) collision: Option<CollisionWorld>,
}

/// Spawns background outdoor tile loader threads sharing `current_generation` so stale
/// queued jobs are skipped before disk I/O and stale completions are dropped before sending
/// into `result_tx` (`SH2-294`).
pub(super) fn spawn_tile_workers(
    shared_rx: Arc<Mutex<Receiver<LoadJob>>>,
    result_tx: Sender<LoadedTile>,
    current_generation: Arc<AtomicU64>,
) -> Vec<JoinHandle<()>> {
    let mut workers = Vec::with_capacity(OUTDOOR_WORKER_THREADS);
    for idx in 0..OUTDOOR_WORKER_THREADS {
        let rx = Arc::clone(&shared_rx);
        let tx = result_tx.clone();
        let gen = Arc::clone(&current_generation);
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
                if job.generation != gen.load(Ordering::Acquire) {
                    continue;
                }
                let Some(loaded) = process_load_job(job, &gen) else {
                    continue;
                };
                if loaded.generation != gen.load(Ordering::Acquire) {
                    continue;
                }
                if tx.send(loaded).is_err() {
                    break;
                }
            })
        {
            workers.push(handle);
        }
    }
    workers
}

/// Prepares diffuse + optional PBR normal CPU mipmap/BC payloads for a single outdoor tile
/// texture, honoring `is_packed_atlas = !wrap_u && !wrap_v` so non-wrapping `.map` atlases cap
/// mips at `512` and use 1x bilinear filtering (`SLUS_202.28` `shGs_InitDefaultRegsEnv`
/// `0x001909e0` `MXL = 0`, `sh2pc.exe` `FUN_00457200`/`004590c0`/`0045aaa0` `Levels = 1`,
/// `SH2-257`, `SH2-315`). Shared by background worker threads and the `poll_uploads`
/// concurrent-eviction fallback (`SH2-295`).
pub(super) fn prepare_single_tile_texture_cpu(
    loader: &TextureLoader,
    tex: MapTexture,
    tid: u32,
    texture_quality: WorldTextureQuality,
    supports_bc: bool,
    is_packed_atlas: bool,
) -> Option<(PreparedGpuTexture, Option<PreparedGpuTexture>)> {
    let diffuse =
        prepare_map_texture_from_map_tex_with_atlas_mode(tex, supports_bc, is_packed_atlas)?;
    let use_pbr = texture_quality.uses_pbr_normals();
    let prefer_neural = texture_quality.prefers_neural_pbr();
    let normal = if use_pbr && !loader.is_4k_map_tid_excluded(tid) {
        loader
            .load_4k_normal_dds_for_mode(tid, prefer_neural)
            .and_then(|dds| {
                prepare_precompressed_dds_cpu_with_atlas_mode(
                    dds,
                    true,
                    supports_bc,
                    is_packed_atlas,
                )
            })
            .or_else(|| {
                loader
                    .load_4k_normal_map_for_mode(tid, prefer_neural)
                    .map(|n| {
                        prepare_normal_roughness_texture_cpu_with_atlas_mode(
                            n.width as u32,
                            n.height as u32,
                            n.rgba,
                            supports_bc,
                            is_packed_atlas,
                        )
                    })
            })
    } else {
        None
    };
    Some((diffuse, normal))
}

pub(super) fn process_load_job(job: LoadJob, current_generation: &AtomicU64) -> Option<LoadedTile> {
    if job.generation != current_generation.load(Ordering::Acquire) {
        return None;
    }
    let loader = &job.texture_loader;
    let prefer_sh2ee = job.texture_quality != WorldTextureQuality::OriginalPs2;
    let apply_4k = job.texture_quality.uses_4k_albedo();
    let mut map = loader
        .load_map_for_enhancement_with_fixes(
            &job.map_rel_path,
            &job.map_name,
            prefer_sh2ee,
            apply_4k,
            job.enable_sh2ee_world_fixes,
        )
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

    if job.generation != current_generation.load(Ordering::Acquire) {
        return None;
    }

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
        let resident_snapshot: HashSet<OutdoorTextureKey> = job
            .resident_tex_keys
            .read()
            .map(|g| g.clone())
            .unwrap_or_default();

        for tid in unique_tids {
            if job.generation != current_generation.load(Ordering::Acquire) {
                return None;
            }
            let (wrap_u, wrap_v) = map_file.texture_uv_wrap_axes(tid);
            let is_packed_atlas = !wrap_u && !wrap_v;
            let key = OutdoorTextureKey::new(
                job.area,
                tid,
                job.texture_quality,
                job.enable_sh2ee_world_fixes,
                is_packed_atlas,
            );
            // Skip redundant CPU mipgen/BC/normal prep if this texture is already GPU-resident
            // in the pool. Leave `tid` inside `map_file.textures` so `poll_uploads` can still
            // fall back cleanly if a concurrent eviction drops the cached `Weak` before upload.
            if resident_snapshot.contains(&key) && map_file.textures.contains_key(&tid) {
                prepared_textures.push(PreparedTileTexture {
                    tex_id: tid,
                    wrap_u,
                    wrap_v,
                    payload: TileTexturePayload::ReuseCached,
                });
                continue;
            }
            if let Some(tex) = map_file.textures.remove(&tid) {
                if let Some((diffuse, normal)) = prepare_single_tile_texture_cpu(
                    loader,
                    tex,
                    tid,
                    job.texture_quality,
                    job.supports_bc,
                    is_packed_atlas,
                ) {
                    prepared_textures.push(PreparedTileTexture {
                        tex_id: tid,
                        wrap_u,
                        wrap_v,
                        payload: TileTexturePayload::Prepared { diffuse, normal },
                    });
                }
            }
        }
    }

    if job.generation != current_generation.load(Ordering::Acquire) {
        return None;
    }

    let cld_path = job.data_dir.join(&job.cld_rel_path);
    let collision = std::fs::read(&cld_path)
        .ok()
        .and_then(|bytes| parse_cld(&bytes).ok())
        .map(|cld| CollisionWorld::from_cld(&cld));

    Some(LoadedTile {
        generation: job.generation,
        area: job.area,
        block_no: job.block_no,
        texture_quality: job.texture_quality,
        enable_sh2ee_world_fixes: job.enable_sh2ee_world_fixes,
        map,
        prepared_textures,
        collision,
    })
}
