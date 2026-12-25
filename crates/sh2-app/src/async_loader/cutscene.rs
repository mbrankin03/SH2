//! Non-blocking background cutscene (`.dds` DramaDemo) loader with GPU-resident tile reuse
//! (`SH2-219`, Bugs #2, #13, #14).

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;

use sh2_core::config::WorldTextureQuality;
use sh2_renderer::{GpuMap, RenderContext};

use crate::assets::{
    load_cutscene_voice_wav_for_source, load_indoor_companion_maps_for_quality_with_fixes,
    load_map_for_quality_from_roots_with_fixes, prepare_character_asset_cpu,
    ActiveDramaDemoSession, PreparedCharacterAsset, PreparedMapAssets,
};
use crate::state::AppState;

/// Pure-CPU prepared DramaDemo cutscene ready for fast main-thread GPU upload (`SH2-219`).
pub(crate) struct PreparedDramaDemo {
    pub catalog_index: usize,
    pub player: sh2_core::DramaDemoPlayer,
    pub messages: Option<sh2_assets::formats::mes::MessageTable>,
    pub preloaded_voice_wav: Option<sh2_assets::WavEntry>,
    pub actor_assets: Vec<Option<PreparedCharacterAsset>>,
    pub stage_map: Option<PreparedMapAssets>,
    pub companion_stage_maps: Vec<PreparedMapAssets>,
    pub quality: WorldTextureQuality,
    pub enable_sh2ee_world_fixes: bool,
    pub maria_replacement: sh2_core::cutscene::MariaCutsceneReplacementState,
}

/// GPU-resident stage map + optional indoor `2x2` companions reused by a DramaDemo without disk I/O.
pub(crate) struct ResidentCutsceneStageMap {
    pub gpu_map: Arc<GpuMap>,
    pub texture_bind_groups: Vec<Arc<wgpu::BindGroup>>,
    pub companion_maps: Vec<(Arc<GpuMap>, Vec<Arc<wgpu::BindGroup>>)>,
}

/// Handle to an in-flight background DramaDemo load or FMV `post_demo` preload.
pub(crate) struct PendingDramaDemoLoad {
    pub generation: u64,
    pub catalog_index: usize,
    /// `true` when preloading a chained `post_demo` in the background while an FMV plays (`Bug #2`).
    pub is_background_preload: bool,
    pub rx: Receiver<Option<PreparedDramaDemo>>,
}

/// Checks whether the stage `.map` required by `stage_map_path` is already GPU-resident in
/// `state.outdoor_tile_pool` or `state.campaign_loaded_room` at `quality`, allowing O(1) `Arc`
/// reuse instead of reloading and re-encoding `.map` + shared `<area>.map` from disk (`SH2-219`).
pub(crate) fn find_resident_cutscene_stage_map(
    state: &AppState,
    stage_map_path: &str,
    quality: WorldTextureQuality,
    enable_sh2ee_world_fixes: bool,
) -> Option<ResidentCutsceneStageMap> {
    if stage_map_path.is_empty() {
        return None;
    }

    let normalized = stage_map_path.replace('\\', "/").to_ascii_lowercase();
    let stem = normalized
        .rsplit('/')
        .next()
        .and_then(|f| f.strip_suffix(".map"))
        .unwrap_or("");

    // 1. Check outdoor tile pool (e.g. `bg/cb/cb05.map`, `bg/cb/cb54.map`, `bg/ca/ca11.map`).
    if stem.len() >= 3 {
        let prefix = &stem[..2];
        let stage_area = match prefix {
            "ca" => Some(sh2_core::world::OutdoorArea::Ca),
            "cb" => Some(sh2_core::world::OutdoorArea::Cb),
            "cc" => Some(sh2_core::world::OutdoorArea::Cc),
            "cd" => Some(sh2_core::world::OutdoorArea::Cd),
            "qt" => Some(sh2_core::world::OutdoorArea::Qt),
            _ => None,
        };
        if let Some(area) = stage_area {
            if state.outdoor_tile_pool.active_area() == Some(area) {
                let block_no = GpuMap::parse_base_room_id_from_map_name(stem);
                if let Some(tile) = state.outdoor_tile_pool.get_tile(block_no) {
                    if sh2_renderer::GpuOutdoorTilePool::tile_matches_policy(
                        tile,
                        quality,
                        enable_sh2ee_world_fixes,
                    ) {
                        tracing::info!(
                            "[Cutscene Player] Reusing GPU-resident outdoor tile '{}' (block={}, tier={:?}) — skipped disk reload",
                            stage_map_path,
                            block_no,
                            quality
                        );
                        return Some(ResidentCutsceneStageMap {
                            gpu_map: Arc::clone(&tile.gpu_map),
                            texture_bind_groups: tile.texture_bind_groups.clone(),
                            companion_maps: Vec::new(),
                        });
                    }
                }
            }
        }
    }

    // 2. Check currently loaded indoor campaign room (e.g. `bg/er/er01.map`, `bg/ob/ob01.map`).
    //    Outdoor stages transfer ownership of their initial tile to `outdoor_tile_pool` and
    //    replace `state.gpu_map` with `GpuMap::empty()` (`SH2-225`), so never reuse `state.gpu_map`
    //    for outdoor manifests or empty placeholders.
    if let Some((ref manifest, loaded_q)) = state.campaign_loaded_room {
        let fixes_match = quality != WorldTextureQuality::OriginalPs2
            || state.loaded_sh2ee_world_fixes == enable_sh2ee_world_fixes;
        if loaded_q == quality
            && fixes_match
            && !manifest.is_outdoor
            && !state.gpu_map.batches.is_empty()
        {
            let loaded_norm = manifest
                .map_rel_path
                .replace('\\', "/")
                .to_ascii_lowercase();
            if loaded_norm == normalized || loaded_norm.ends_with(&format!("/{stem}.map")) {
                tracing::info!(
                    "[Cutscene Player] Reusing GPU-resident room map '{}' (tier={:?}) — skipped disk reload",
                    stage_map_path,
                    quality
                );
                return Some(ResidentCutsceneStageMap {
                    gpu_map: Arc::clone(&state.gpu_map),
                    texture_bind_groups: state.map_texture_bind_groups.clone(),
                    companion_maps: state.companion_gpu_maps.clone(),
                });
            }
        }
    }

    None
}

/// Spawns a background worker thread to parse `.dds`/`.mes`, decode `voice.afs`, prepare all
/// cutscene actors in parallel, and (only if `skip_stage_map_load == false`) prepare the stage
/// `.map` on CPU without touching `wgpu` (`SH2-219`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_drama_demo_load(
    generation: u64,
    catalog_index: usize,
    viewport_aspect: f32,
    widescreen_mode: sh2_assets::formats::demo::CutsceneWidescreenMode,
    border_mode: sh2_assets::formats::demo::CutsceneBorderMode,
    quality: WorldTextureQuality,
    enable_sh2ee_world_fixes: bool,
    audio_pack: sh2_core::AudioPackSource,
    language: sh2_core::config::GameLanguage,
    supports_bc: bool,
    skip_stage_map_load: bool,
    is_background_preload: bool,
) -> PendingDramaDemoLoad {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new()
        .name(format!("sh2-cutscene-load-{catalog_index}"))
        .spawn(move || {
            let prepared = prepare_drama_demo_cpu(
                catalog_index,
                viewport_aspect,
                widescreen_mode,
                border_mode,
                quality,
                enable_sh2ee_world_fixes,
                audio_pack,
                language,
                supports_bc,
                skip_stage_map_load,
            );
            let _ = tx.send(prepared);
        });
    PendingDramaDemoLoad {
        generation,
        catalog_index,
        is_background_preload,
        rx,
    }
}

#[allow(clippy::too_many_arguments)]
fn prepare_drama_demo_cpu(
    catalog_index: usize,
    viewport_aspect: f32,
    widescreen_mode: sh2_assets::formats::demo::CutsceneWidescreenMode,
    border_mode: sh2_assets::formats::demo::CutsceneBorderMode,
    quality: WorldTextureQuality,
    enable_sh2ee_world_fixes: bool,
    audio_pack: sh2_core::AudioPackSource,
    language: sh2_core::config::GameLanguage,
    supports_bc: bool,
    skip_stage_map_load: bool,
) -> Option<PreparedDramaDemo> {
    let total = sh2_core::drama_demo_catalog_len();
    if total == 0 {
        return None;
    }
    let idx = catalog_index % total;
    let info = *sh2_core::drama_demo_catalog_get(idx)?;

    let resolver = sh2_assets::AssetPathResolver::resolve();
    let base_roots = [
        resolver.game_root.to_string_lossy().to_string(),
        "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2".to_string(),
    ];

    let mut dds_bytes = None;
    for base in &base_roots {
        let p = PathBuf::from(base).join(info.dds_path);
        if let Ok(bytes) = std::fs::read(&p) {
            dds_bytes = Some(bytes);
            break;
        }
    }
    let dds_bytes = dds_bytes?;
    let script = sh2_assets::formats::demo::parse_demo_dds(&dds_bytes).ok()?;

    let fallback_root =
        PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    let mes_roots = [resolver.game_root.as_path(), fallback_root.as_path()];
    let messages = sh2_assets::formats::mes::load_localized_mes_table(
        &mes_roots,
        info.mes_path,
        language.code(),
        quality != WorldTextureQuality::OriginalPs2,
    );

    let mut player = sh2_core::DramaDemoPlayer::new_with_framing(
        info,
        script,
        viewport_aspect,
        widescreen_mode,
        border_mode,
    );
    player.set_sh2ee_world_fixes(enable_sh2ee_world_fixes);
    let resolved_room_id =
        sh2_core::cutscene::resolve_cutscene_room_id(info.demo_no, info.stage_name);
    let dmr_glb_available = resolver.resolve_file("sh2e/model/dmr.glb").is_some();
    let maria_replacement = sh2_core::cutscene::evaluate_maria_cutscene_replacement(
        info.demo_no,
        resolved_room_id,
        dmr_glb_available,
        enable_sh2ee_world_fixes,
    );
    let is_born_from_a_wish = info.dds_path.starts_with("data/demo2/");

    // Prepare actors in parallel alongside voice.afs and optional stage .map prep (`SH2-219`).
    let actor_slots: Vec<std::sync::Mutex<Option<PreparedCharacterAsset>>> =
        (0..player.actors.len())
            .map(|_| std::sync::Mutex::new(None))
            .collect();
    let stage_map_slot: std::sync::Mutex<Option<PreparedMapAssets>> = std::sync::Mutex::new(None);
    let companion_maps_slot: std::sync::Mutex<Vec<PreparedMapAssets>> =
        std::sync::Mutex::new(Vec::new());
    let voice_slot: std::sync::Mutex<Option<sh2_assets::WavEntry>> = std::sync::Mutex::new(None);

    std::thread::scope(|scope| {
        for (a_idx, actor) in player.actors.iter().enumerate() {
            let slot_ref = &actor_slots[a_idx];
            scope.spawn(move || {
                let loaded = if let Some(anim_info) = actor.anim_info {
                    if maria_replacement.use_dmr_glb_replacement
                        && anim_info.mdl_path.ends_with("dmr.mdl")
                    {
                        None
                    } else {
                        let dc_override = anim_info
                            .mdl_path
                            .strip_prefix("data/chr/")
                            .map(|rest| format!("data/chr2/{rest}"));
                        let mdl_candidates: Vec<&str> = if is_born_from_a_wish {
                            if let Some(ref dc) = dc_override {
                                vec![dc.as_str(), anim_info.mdl_path]
                            } else {
                                vec![anim_info.mdl_path]
                            }
                        } else {
                            vec![anim_info.mdl_path]
                        };
                        let anm_candidates = [actor.anm_path.as_str()];
                        prepare_character_asset_cpu(
                            anim_info.actor_name,
                            &mdl_candidates,
                            &anm_candidates,
                            quality,
                            supports_bc,
                        )
                    }
                } else {
                    None
                };
                if let Ok(mut guard) = slot_ref.lock() {
                    *guard = loaded;
                }
            });
        }

        if !skip_stage_map_load && !info.stage_map_path.is_empty() {
            let map_slot_ref = &stage_map_slot;
            let comp_slot_ref = &companion_maps_slot;
            scope.spawn(move || {
                if let Some(map) = load_map_for_quality_from_roots_with_fixes(
                    info.stage_map_path,
                    info.stage_name,
                    quality,
                    enable_sh2ee_world_fixes,
                ) {
                    let companions: Vec<PreparedMapAssets> =
                        load_indoor_companion_maps_for_quality_with_fixes(
                            &map,
                            info.stage_map_path,
                            info.stage_name,
                            quality,
                            enable_sh2ee_world_fixes,
                        )
                        .into_iter()
                        .map(|comp| PreparedMapAssets::prepare_cpu(comp, quality, supports_bc))
                        .collect();
                    let prepared = PreparedMapAssets::prepare_cpu(map, quality, supports_bc);
                    if let Ok(mut guard) = map_slot_ref.lock() {
                        *guard = Some(prepared);
                    }
                    if let Ok(mut guard) = comp_slot_ref.lock() {
                        *guard = companions;
                    }
                }
            });
        }

        if let Some(afs_idx) = player.info.voice_afs_index() {
            let voice_slot_ref = &voice_slot;
            scope.spawn(move || {
                let wav = load_cutscene_voice_wav_for_source(afs_idx, audio_pack);
                if let Ok(mut guard) = voice_slot_ref.lock() {
                    *guard = wav;
                }
            });
        }
    });

    let actor_assets = actor_slots
        .into_iter()
        .map(|m| m.into_inner().ok().flatten())
        .collect();
    let stage_map = stage_map_slot.into_inner().ok().flatten();
    let companion_stage_maps = companion_maps_slot.into_inner().unwrap_or_default();
    let preloaded_voice_wav = voice_slot.into_inner().ok().flatten();

    Some(PreparedDramaDemo {
        catalog_index: idx,
        player,
        messages,
        preloaded_voice_wav,
        actor_assets,
        stage_map,
        companion_stage_maps,
        quality,
        enable_sh2ee_world_fixes,
        maria_replacement,
    })
}

/// Uploads a CPU-prepared [`PreparedDramaDemo`] to the GPU on the main thread, reusing
/// `resident_stage_map` when available (`SH2-219`).
pub(crate) fn finalize_drama_demo(
    prepared: PreparedDramaDemo,
    resident_stage_map: Option<ResidentCutsceneStageMap>,
    render_ctx: &RenderContext,
) -> ActiveDramaDemoSession {
    let mut actor_assets = Vec::with_capacity(prepared.actor_assets.len());
    let mut actor_mirror_skin_scratch = Vec::with_capacity(prepared.actor_assets.len());

    for opt_actor in prepared.actor_assets {
        let uploaded = opt_actor.map(|a| a.upload_to_gpu(render_ctx));
        let bone_cap = uploaded.as_ref().map(|a| a.model.bone_count).unwrap_or(0);
        actor_mirror_skin_scratch.push(Vec::with_capacity(bone_cap));
        actor_assets.push(uploaded);
    }

    let loaded_actor_count = actor_assets.iter().filter(|a| a.is_some()).count();

    let (stage_gpu_map, stage_texture_bind_groups, companion_stage_maps) =
        if let Some(resident) = resident_stage_map {
            (
                Some(resident.gpu_map),
                Some(resident.texture_bind_groups),
                resident.companion_maps,
            )
        } else if let Some(prepared_map) = prepared.stage_map {
            let assets = prepared_map.upload_to_gpu(render_ctx);
            let companions = prepared
                .companion_stage_maps
                .into_iter()
                .map(|c| {
                    let ca = c.upload_to_gpu(render_ctx);
                    (ca.gpu_map, ca.texture_bind_groups)
                })
                .collect();
            (
                Some(assets.gpu_map),
                Some(assets.texture_bind_groups),
                companions,
            )
        } else {
            (None, None, Vec::new())
        };

    let info = prepared.player.info;
    tracing::info!(
        "[Cutscene Player] Finalized async DramaDemo #{}: '{}' ({}, stage={}, tier={:?}) -> {} frames, {}/{} actors, voice_afs={:?} (preloaded={})",
        info.demo_no,
        info.title,
        info.dds_path,
        info.stage_map_path,
        prepared.quality,
        prepared.player.total_frames(),
        loaded_actor_count,
        prepared.player.actors.len(),
        info.voice_afs_index(),
        prepared.preloaded_voice_wav.is_some(),
    );

    ActiveDramaDemoSession {
        player: prepared.player,
        messages: prepared.messages,
        preloaded_voice_wav: prepared.preloaded_voice_wav,
        actor_assets,
        actor_mirror_skin_scratch,
        stage_gpu_map,
        stage_texture_bind_groups,
        companion_stage_maps,
        loaded_quality: prepared.quality,
        loaded_sh2ee_world_fixes: prepared.enable_sh2ee_world_fixes,
        maria_replacement: prepared.maria_replacement,
        closet_gunshot_tracker: sh2_core::ClosetGunshotTracker::default(),
        clock_push_se_fired: false,
        cached_handgun_muzzle_ray: None,
        cached_james_chest_light: None,
        catalog_index: prepared.catalog_index,
    }
}
