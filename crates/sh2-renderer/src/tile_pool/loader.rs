use std::collections::HashSet;

use sh2_assets::formats::cld::parse_cld;
use sh2_assets::formats::texture::TextureLoader;
use sh2_core::collision::CollisionWorld;
use sh2_core::config::WorldTextureQuality;

use crate::context::{
    prepare_map_texture_from_map_tex, prepare_normal_roughness_texture_cpu_owned,
    prepare_precompressed_dds_cpu,
};

use super::{LoadJob, LoadedTile, PreparedTileTexture};

pub(super) fn process_load_job(job: LoadJob) -> LoadedTile {
    let loader = TextureLoader::new(job.data_dir.clone(), job.sh2e_dir.clone());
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
        enable_sh2ee_world_fixes: job.enable_sh2ee_world_fixes,
        map,
        prepared_textures,
        collision,
    }
}
