use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use sh2_assets::formats::cld::parse_cld;
use sh2_assets::formats::map::{MapFile, MapTexture};
use sh2_assets::formats::texture::TextureLoader;
use sh2_core::collision::CollisionWorld;
use sh2_core::config::WorldTextureQuality;
use sh2_core::world::OutdoorArea;

use crate::context::{
    prepare_map_texture_from_map_tex, prepare_normal_roughness_texture_cpu_owned,
    prepare_precompressed_dds_cpu, PreparedGpuTexture,
};

use super::tex_cache::OutdoorTextureKey;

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

/// Prepares diffuse + optional PBR normal CPU mipmap/BC payloads for a single outdoor tile
/// texture. Shared by background worker threads and the `poll_uploads` concurrent-eviction
/// fallback (`SH2-295`).
pub(super) fn prepare_single_tile_texture_cpu(
    loader: &TextureLoader,
    tex: MapTexture,
    tid: u32,
    texture_quality: WorldTextureQuality,
    supports_bc: bool,
) -> Option<(PreparedGpuTexture, Option<PreparedGpuTexture>)> {
    let diffuse = prepare_map_texture_from_map_tex(tex, supports_bc)?;
    let use_pbr = texture_quality.uses_pbr_normals();
    let prefer_neural = texture_quality.prefers_neural_pbr();
    let normal = if use_pbr && !loader.is_4k_map_tid_excluded(tid) {
        loader
            .load_4k_normal_dds_for_mode(tid, prefer_neural)
            .and_then(|dds| prepare_precompressed_dds_cpu(dds, true, supports_bc))
            .or_else(|| {
                loader
                    .load_4k_normal_map_for_mode(tid, prefer_neural)
                    .map(|n| {
                        prepare_normal_roughness_texture_cpu_owned(
                            n.width as u32,
                            n.height as u32,
                            n.rgba,
                            supports_bc,
                        )
                    })
            })
    } else {
        None
    };
    Some((diffuse, normal))
}

pub(super) fn process_load_job(job: LoadJob) -> LoadedTile {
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
            let (wrap_u, wrap_v) = map_file.texture_uv_wrap_axes(tid);
            let key = OutdoorTextureKey::new(
                job.area,
                tid,
                job.texture_quality,
                job.enable_sh2ee_world_fixes,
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
        enable_sh2ee_world_fixes: job.enable_sh2ee_world_fixes,
        map,
        prepared_textures,
        collision,
    }
}
