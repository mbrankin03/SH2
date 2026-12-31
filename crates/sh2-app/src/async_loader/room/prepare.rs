//! Pure-CPU stage/room asset preparation using a bounded worker pool and abstract
//! [`TextureLoader`] / [`sh2_assets::AssetPathResolver`] I/O (`.pak` VFS `SH2-94` ready).

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use sh2_assets::formats::cld::parse_cld;
use sh2_assets::formats::map::MapFile;
use sh2_assets::formats::texture::TextureLoader;
use sh2_core::campaign::{RoomLoadManifest, BOAT_ANM_REL_PATH, BOAT_MDL_REL_PATH};
use sh2_core::config::WorldTextureQuality;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::{extract_indoor_area_prefix, IndoorMapTextureKey};
use sh2_ui::menu::TestRoomKind;

use crate::assets::{
    find_map_file_for_room_for_quality_with_fixes, load_indoor_companion_maps_with_loader,
    prepare_character_asset_cpu, EnemyAssetSlot, PreparedMapAssets,
};

use super::{
    initial_outdoor_neighbor_tiles, NpcPrepSpec, PickupPrepSpec, PreparedRoomLoad, PropPrepSpec,
    RoomExtraPrepSpecs, StageModelPrepSpec,
};

/// Maximum parallel CPU prep workers spawned per room load to avoid thread oversubscription when
/// a stage enters with ~30 unique `Model_List` props (e.g. Stage 5 Town East; `native-upgrade`
/// async loader concurrency cap with no PS2 counterpart).
const MAX_ROOM_PREP_WORKERS: usize = 4;

enum PrepTask {
    NeighborTile {
        block_no: u16,
        tile_name: String,
        map_rel: String,
        cld_rel: String,
    },
    Enemy(EnemyAssetSlot),
    Npc(NpcPrepSpec),
    Prop(PropPrepSpec),
    StageModel(StageModelPrepSpec),
    Pickup(PickupPrepSpec),
    CompanionMaria,
    Boat,
}

fn is_cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::Acquire))
}

fn load_map_via_loader(
    loader: &TextureLoader,
    rel_map_path: &str,
    map_name: &str,
    quality: WorldTextureQuality,
    enable_sh2ee_world_fixes: bool,
) -> Option<MapFile> {
    let prefer_sh2ee = quality != WorldTextureQuality::OriginalPs2;
    let apply_4k = quality.uses_4k_albedo();
    loader
        .load_map_for_enhancement_with_fixes(
            rel_map_path,
            map_name,
            prefer_sh2ee,
            apply_4k,
            enable_sh2ee_world_fixes,
        )
        .or_else(|err| match quality {
            WorldTextureQuality::Sh2eeHd => {
                loader.load_map_with_hd_overrides(rel_map_path, map_name)
            }
            WorldTextureQuality::OriginalPs2 => loader.load_sh2e_map(rel_map_path, map_name),
            WorldTextureQuality::Ai4kMaster | WorldTextureQuality::Ai4kNeuralPbr => Err(err),
        })
        .ok()
}

pub(super) fn fallback_test_room_for_stage(stage_id: u16) -> TestRoomKind {
    match stage_id {
        2 => TestRoomKind::RestroomStart,
        3 => TestRoomKind::ObservationDeck,
        _ => TestRoomKind::HotelBoilerRoom,
    }
}

/// Pure-CPU room preparation shared by foreground transitions (`spawn_room_load_with_extras`) and
/// the background adjacent-room preloader (`preload.rs`). Returns `None` if cancelled via `cancel`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_room_load_cpu(
    manifest: RoomLoadManifest,
    quality: WorldTextureQuality,
    prefer_sh2ee: bool,
    enable_sh2ee_world_fixes: bool,
    supports_bc: bool,
    needed_enemy_slots: Vec<EnemyAssetSlot>,
    missing_enemy_slots: Vec<EnemyAssetSlot>,
    extras: RoomExtraPrepSpecs,
    player_pos_mm: [f32; 3],
    texture_loader: Option<Arc<TextureLoader>>,
    indoor_tex_keys: Option<Arc<RwLock<HashSet<IndoorMapTextureKey>>>>,
    cancel: Option<&AtomicBool>,
) -> Option<PreparedRoomLoad> {
    if is_cancelled(cancel) {
        return None;
    }
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let loader = texture_loader.unwrap_or_else(|| {
        Arc::new(TextureLoader::new(
            &resolver.data_dir,
            resolver.sh2e_dir.as_deref(),
        ))
    });

    let indoor_snapshot: Option<HashSet<IndoorMapTextureKey>> = if !manifest.is_outdoor {
        indoor_tex_keys
            .as_ref()
            .and_then(|lk| lk.read().ok().map(|g| g.clone()))
    } else {
        None
    };
    let area_prefix = extract_indoor_area_prefix(&manifest.room_id);
    let skip_indoor_tex = |tex_id: u32, is_packed_atlas: bool, suppress_normal: bool| -> bool {
        indoor_snapshot.as_ref().is_some_and(|set| {
            let key = IndoorMapTextureKey::new(
                &area_prefix,
                tex_id,
                quality,
                enable_sh2ee_world_fixes,
                is_packed_atlas,
            )
            .with_suppress_normal(suppress_normal);
            set.contains(&key)
        })
    };

    let mut prepared_map = None;
    let mut companion_maps = Vec::new();
    let mut fallback_map: Option<(PreparedMapAssets, FogUniforms)> = None;
    if let Some(active_map) = load_map_via_loader(
        &loader,
        &manifest.map_rel_path,
        &manifest.room_id,
        quality,
        enable_sh2ee_world_fixes,
    ) {
        if is_cancelled(cancel) {
            return None;
        }
        if !manifest.is_outdoor {
            for comp in load_indoor_companion_maps_with_loader(
                &resolver,
                &loader,
                &active_map,
                &manifest.map_rel_path,
                &manifest.room_id,
                quality,
                enable_sh2ee_world_fixes,
            ) {
                if is_cancelled(cancel) {
                    return None;
                }
                companion_maps.push(PreparedMapAssets::prepare_cpu_skipping(
                    comp,
                    quality,
                    supports_bc,
                    skip_indoor_tex,
                ));
            }
            prepared_map = Some(PreparedMapAssets::prepare_cpu_skipping(
                active_map,
                quality,
                supports_bc,
                skip_indoor_tex,
            ));
        } else {
            prepared_map = Some(PreparedMapAssets::prepare_cpu(
                active_map,
                quality,
                supports_bc,
            ));
        }
    } else {
        let fb_room = fallback_test_room_for_stage(manifest.stage_id);
        let (fb_map, _fb_pos, _fb_yaw, fb_fog) = find_map_file_for_room_for_quality_with_fixes(
            fb_room,
            quality,
            enable_sh2ee_world_fixes,
        );
        fallback_map = Some((
            PreparedMapAssets::prepare_cpu(fb_map, quality, supports_bc),
            fb_fog,
        ));
    }

    if is_cancelled(cancel) {
        return None;
    }

    let parsed_cld = resolver
        .resolve_file(&manifest.cld_rel_path)
        .and_then(|p| std::fs::read(&p).ok())
        .and_then(|bytes| parse_cld(&bytes).ok());

    let primary_block_no = if manifest.is_outdoor {
        sh2_renderer::GpuMap::parse_base_room_id_from_map_name(&manifest.room_id)
    } else {
        0
    };
    let neighbor_specs = if manifest.is_outdoor && prepared_map.is_some() {
        initial_outdoor_neighbor_tiles(manifest.stage_id, primary_block_no, player_pos_mm)
    } else {
        Vec::new()
    };

    // Build a single unified task queue executed across at most `MAX_ROOM_PREP_WORKERS` threads.
    let mut tasks = Vec::with_capacity(
        neighbor_specs.len()
            + missing_enemy_slots.len()
            + extras.missing_npcs.len()
            + extras.missing_props.len()
            + extras.missing_stage_models.len()
            + extras.missing_pickups.len()
            + usize::from(extras.prepare_companion_maria)
            + usize::from(extras.prepare_boat),
    );
    for (block_no, tile_name, map_rel, cld_rel) in neighbor_specs {
        tasks.push(PrepTask::NeighborTile {
            block_no,
            tile_name,
            map_rel,
            cld_rel,
        });
    }
    for slot in missing_enemy_slots {
        tasks.push(PrepTask::Enemy(slot));
    }
    for npc in extras.missing_npcs {
        tasks.push(PrepTask::Npc(npc));
    }
    for prop in extras.missing_props {
        tasks.push(PrepTask::Prop(prop));
    }
    for sm in extras.missing_stage_models {
        tasks.push(PrepTask::StageModel(sm));
    }
    for pickup in extras.missing_pickups {
        tasks.push(PrepTask::Pickup(pickup));
    }
    if extras.prepare_companion_maria {
        tasks.push(PrepTask::CompanionMaria);
    }
    if extras.prepare_boat {
        tasks.push(PrepTask::Boat);
    }

    let neighbor_tiles_mutex = Mutex::new(Vec::new());
    let prepared_enemies_mutex = Mutex::new(Vec::new());
    let prepared_npcs_mutex = Mutex::new(Vec::new());
    let prepared_props_mutex = Mutex::new(Vec::new());
    let prepared_stage_models_mutex = Mutex::new(Vec::new());
    let prepared_pickups_mutex = Mutex::new(Vec::new());
    let prepared_maria_mutex = Mutex::new(None);
    let prepared_boat_mutex = Mutex::new(None);

    let worker_count = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(MAX_ROOM_PREP_WORKERS)
        .min(tasks.len().max(1));
    let next_idx = AtomicUsize::new(0);
    let tasks_ref = &tasks;
    let loader_ref = &loader;
    let resolver_ref = &resolver;

    if !tasks.is_empty() {
        std::thread::scope(|scope| {
            for _ in 0..worker_count {
                scope.spawn(|| loop {
                    if is_cancelled(cancel) {
                        break;
                    }
                    let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                    let Some(task) = tasks_ref.get(idx) else {
                        break;
                    };
                    match task {
                        PrepTask::NeighborTile {
                            block_no,
                            tile_name,
                            map_rel,
                            cld_rel,
                        } => {
                            let Some(tile_map) = load_map_via_loader(
                                loader_ref,
                                map_rel,
                                tile_name,
                                quality,
                                enable_sh2ee_world_fixes,
                            ) else {
                                continue;
                            };
                            let prep_tile =
                                PreparedMapAssets::prepare_cpu(tile_map, quality, supports_bc);
                            let tile_cld = resolver_ref
                                .resolve_file(cld_rel)
                                .and_then(|p| std::fs::read(&p).ok())
                                .and_then(|bytes| parse_cld(&bytes).ok());
                            if let Ok(mut guard) = neighbor_tiles_mutex.lock() {
                                guard.push((*block_no, prep_tile, tile_cld));
                            }
                        }
                        PrepTask::Enemy(slot) => {
                            let (name, mdl_paths, anm_paths) = slot.asset_spec();
                            if let Some(asset) = prepare_character_asset_cpu(
                                name,
                                mdl_paths,
                                anm_paths,
                                quality,
                                supports_bc,
                            ) {
                                if let Ok(mut guard) = prepared_enemies_mutex.lock() {
                                    guard.push((*slot, asset));
                                }
                            }
                        }
                        PrepTask::Npc(spec) => {
                            if let Some(asset) = prepare_character_asset_cpu(
                                spec.display_name,
                                &[spec.mdl_rel_path],
                                &[spec.anm_rel_path],
                                quality,
                                supports_bc,
                            ) {
                                if let Ok(mut guard) = prepared_npcs_mutex.lock() {
                                    guard.push((spec.kind, spec.anm_rel_path, asset));
                                }
                            }
                        }
                        PrepTask::Prop(spec) => {
                            if let Some(asset) = prepare_character_asset_cpu(
                                spec.mdl_rel_path,
                                &[spec.mdl_rel_path],
                                &[],
                                quality,
                                supports_bc,
                            ) {
                                if let Ok(mut guard) = prepared_props_mutex.lock() {
                                    guard.push((spec.kind, asset));
                                }
                            }
                        }
                        PrepTask::StageModel(spec) => {
                            let data_prefixed = format!("data/{}", spec.asset_rel_path);
                            let anm_prefixed = spec.anm_rel_path.map(|p| format!("data/{p}"));
                            let anm_cands: Vec<&str> = match (&anm_prefixed, spec.anm_rel_path) {
                                (Some(pref), Some(raw)) => vec![pref.as_str(), raw],
                                _ => Vec::new(),
                            };
                            if let Some(asset) = prepare_character_asset_cpu(
                                spec.asset_rel_path,
                                &[data_prefixed.as_str(), spec.asset_rel_path],
                                &anm_cands,
                                quality,
                                supports_bc,
                            ) {
                                if let Ok(mut guard) = prepared_stage_models_mutex.lock() {
                                    guard.push((spec.kind, asset));
                                }
                            }
                        }
                        PrepTask::Pickup(spec) => {
                            let data_prefixed = if spec.asset_rel_path.starts_with("data/") {
                                spec.asset_rel_path.to_string()
                            } else {
                                format!("data/{}", spec.asset_rel_path)
                            };
                            if let Some(asset) = prepare_character_asset_cpu(
                                spec.asset_rel_path,
                                &[data_prefixed.as_str(), spec.asset_rel_path],
                                &[],
                                quality,
                                supports_bc,
                            ) {
                                if let Ok(mut guard) = prepared_pickups_mutex.lock() {
                                    guard.push((spec.chr_id, asset));
                                }
                            }
                        }
                        PrepTask::CompanionMaria => {
                            if let Some(asset) = prepare_character_asset_cpu(
                                "Maria Companion",
                                &["data/chr/mar/lll_mar.mdl", "data/chr/mar/hhh_mar.mdl"],
                                &["data/chr/mar/lll_mar.anm", "data/chr/mar/p_hhh_mar.anm"],
                                quality,
                                supports_bc,
                            ) {
                                if let Ok(mut guard) = prepared_maria_mutex.lock() {
                                    *guard = Some(asset);
                                }
                            }
                        }
                        PrepTask::Boat => {
                            if let Some(asset) = prepare_character_asset_cpu(
                                "Toluca Lake Rowboat",
                                &[BOAT_MDL_REL_PATH],
                                &[BOAT_ANM_REL_PATH],
                                quality,
                                supports_bc,
                            ) {
                                if let Ok(mut guard) = prepared_boat_mutex.lock() {
                                    *guard = Some(asset);
                                }
                            }
                        }
                    }
                });
            }
        });
    }

    if is_cancelled(cancel) {
        return None;
    }

    let mut neighbor_outdoor_tiles = neighbor_tiles_mutex.into_inner().unwrap_or_default();
    neighbor_outdoor_tiles.sort_by_key(|(block_no, _, _)| *block_no);

    Some(PreparedRoomLoad {
        manifest,
        quality,
        prefer_sh2ee,
        enable_sh2ee_world_fixes,
        prepared_map,
        companion_maps,
        neighbor_outdoor_tiles,
        fallback_map,
        parsed_cld,
        needed_enemy_slots,
        prepared_enemies: prepared_enemies_mutex.into_inner().unwrap_or_default(),
        prepared_npcs: prepared_npcs_mutex.into_inner().unwrap_or_default(),
        prepared_props: prepared_props_mutex.into_inner().unwrap_or_default(),
        prepared_stage_models: prepared_stage_models_mutex.into_inner().unwrap_or_default(),
        prepared_pickups: prepared_pickups_mutex.into_inner().unwrap_or_default(),
        prepared_companion_maria: prepared_maria_mutex.into_inner().unwrap_or_default(),
        prepared_boat: prepared_boat_mutex.into_inner().unwrap_or_default(),
    })
}
