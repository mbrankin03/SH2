//! Non-blocking background texture-quality tier reload (`SH2-219`, Bug #24).

use std::sync::mpsc::{self, Receiver};

use sh2_core::campaign::CampaignNpcKind;
use sh2_core::config::WorldTextureQuality;

use crate::assets::{
    find_map_file_for_room_for_quality_with_fixes,
    load_indoor_companion_maps_for_quality_with_fixes, load_map_for_quality_from_roots_with_fixes,
    prepare_character_texture_reload_cpu, CharacterTextureSource, EnemyAssetSlot,
    PreparedCharacterTextureSlot, PreparedMapAssets,
};
use crate::state::{ActiveMapSource, AppState};

enum MapReloadSpec {
    Campaign {
        map_rel_path: String,
        room_id: String,
    },
    TestRoom(sh2_ui::menu::TestRoomKind),
    #[cfg(feature = "dev-tools")]
    StoryCheckpoint {
        map_rel_path: &'static str,
        room_id: &'static str,
        fallback_room: sh2_ui::menu::TestRoomKind,
    },
}

/// Snapshot of a single character/entity texture source to reload on a background thread.
struct ReloadCharTask<K> {
    key: K,
    name: &'static str,
    source: CharacterTextureSource,
}

/// Pure-CPU prepared texture reload bundle ready for fast main-thread GPU bind-group swap (`SH2-219`).
pub(crate) struct PreparedTextureReload {
    pub quality: WorldTextureQuality,
    pub enable_sh2ee_world_fixes: bool,
    /// Snapshot of `state.active_map_source` when spawned, preventing stale overwrites after transitions.
    pub expected_map_source: ActiveMapSource,
    /// Snapshot of `campaign_loaded_room` ID when spawned, preventing stale overwrites across room loads.
    pub expected_campaign_room_id: Option<String>,
    /// Snapshot of `drama_demo_session.catalog_index` when spawned, preventing stale overwrites.
    pub expected_drama_catalog_index: Option<usize>,
    pub indoor_map: Option<PreparedMapAssets>,
    pub indoor_companion_maps: Vec<PreparedMapAssets>,
    pub character: Option<Vec<PreparedCharacterTextureSlot>>,
    pub maria: Option<Vec<PreparedCharacterTextureSlot>>,
    pub npcs: Vec<(
        (CampaignNpcKind, &'static str),
        Vec<PreparedCharacterTextureSlot>,
    )>,
    pub props: Vec<(u16, Vec<PreparedCharacterTextureSlot>)>,
    pub pickups: Vec<(u16, Vec<PreparedCharacterTextureSlot>)>,
    pub enemies: Vec<(EnemyAssetSlot, Vec<PreparedCharacterTextureSlot>)>,
    pub drama_actors: Vec<(usize, Vec<PreparedCharacterTextureSlot>)>,
    pub drama_stage_map: Option<PreparedMapAssets>,
    pub drama_companion_maps: Vec<PreparedMapAssets>,
}

/// Handle to an in-flight background texture quality reload job.
pub(crate) struct PendingTextureReload {
    pub generation: u64,
    pub quality: WorldTextureQuality,
    pub enable_sh2ee_world_fixes: bool,
    pub rx: Receiver<PreparedTextureReload>,
}

/// Spawns a background worker thread that prepares all active character, NPC, prop, enemy,
/// indoor-room `.map`, and cutscene texture bind groups for `quality` without stalling the main
/// thread (`SH2-219`, `SH2-270`).
///
/// Inactive characters (such as `maria` when `!state.active_maria`) are skipped cleanly.
pub(crate) fn spawn_texture_reload(
    state: &AppState,
    generation: u64,
    quality: WorldTextureQuality,
    enable_sh2ee_world_fixes: bool,
) -> PendingTextureReload {
    let supports_bc = state.render_ctx.supports_bc_compression();
    let expected_map_source = state.active_map_source;
    let expected_campaign_room_id = state
        .campaign_loaded_room
        .as_ref()
        .map(|(m, _)| m.room_id.clone());
    let expected_drama_catalog_index = state.drama_demo_session.as_ref().map(|s| s.catalog_index);
    let fixes_changed = (quality == WorldTextureQuality::OriginalPs2
        || state.loaded_texture_quality == WorldTextureQuality::OriginalPs2)
        && state.loaded_sh2ee_world_fixes != enable_sh2ee_world_fixes;

    let map_reload_spec: Option<MapReloadSpec> = match state.active_map_source {
        ActiveMapSource::Campaign => {
            state
                .campaign_loaded_room
                .as_ref()
                .and_then(|(manifest, loaded_q)| {
                    if (*loaded_q != quality || fixes_changed)
                        && (!manifest.is_outdoor || state.outdoor_tile_pool.resident_count() == 0)
                    {
                        Some(MapReloadSpec::Campaign {
                            map_rel_path: manifest.map_rel_path.clone(),
                            room_id: manifest.room_id.clone(),
                        })
                    } else {
                        None
                    }
                })
        }
        ActiveMapSource::TestRoom(room) => Some(MapReloadSpec::TestRoom(room)),
        #[cfg(feature = "dev-tools")]
        ActiveMapSource::StoryCheckpoint(cp_idx) => {
            let cp = &crate::rooms::combat_arena::story_progression_3d::STORY_3D_CHECKPOINTS[cp_idx
                % crate::rooms::combat_arena::story_progression_3d::STORY_3D_CHECKPOINT_COUNT];
            Some(MapReloadSpec::StoryCheckpoint {
                map_rel_path: cp.map_rel_path,
                room_id: cp.room_id,
                fallback_room: cp.target_room,
            })
        }
    };

    let character_task = state.character.as_ref().and_then(|c| {
        if c.loaded_texture_quality != quality {
            c.texture_source.clone().map(|src| ReloadCharTask {
                key: (),
                name: c.name,
                source: src,
            })
        } else {
            None
        }
    });

    // Skip inactive Maria in main scenario (`Bug #24`).
    let maria_task = if state.active_maria {
        state.maria.as_ref().and_then(|m| {
            if m.loaded_texture_quality != quality {
                m.texture_source.clone().map(|src| ReloadCharTask {
                    key: (),
                    name: m.name,
                    source: src,
                })
            } else {
                None
            }
        })
    } else {
        None
    };

    let npc_tasks: Vec<ReloadCharTask<(CampaignNpcKind, &'static str)>> = state
        .campaign_npcs
        .loaded_texture_sources_needing_quality(quality)
        .into_iter()
        .map(|(key, name, source)| ReloadCharTask { key, name, source })
        .collect();

    let prop_tasks: Vec<ReloadCharTask<u16>> = state
        .campaign_stage_props
        .loaded_texture_sources_needing_quality(quality)
        .into_iter()
        .map(|(key, name, source)| ReloadCharTask { key, name, source })
        .collect();

    let pickup_tasks: Vec<ReloadCharTask<u16>> = state
        .campaign_pickups
        .loaded_texture_sources_needing_quality(quality)
        .into_iter()
        .map(|(key, name, source)| ReloadCharTask { key, name, source })
        .collect();

    let enemy_tasks: Vec<ReloadCharTask<EnemyAssetSlot>> = state
        .enemy_assets
        .loaded_texture_sources_needing_quality(quality)
        .into_iter()
        .map(|(key, name, source)| ReloadCharTask { key, name, source })
        .collect();

    let (drama_actor_tasks, drama_stage_map_spec) =
        if let Some(ref session) = state.drama_demo_session {
            let drama_fixes_changed = (quality == WorldTextureQuality::OriginalPs2
                || session.loaded_quality == WorldTextureQuality::OriginalPs2)
                && session.loaded_sh2ee_world_fixes != enable_sh2ee_world_fixes;
            if session.loaded_quality != quality || drama_fixes_changed {
                let actors = session
                    .actor_assets
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, opt)| {
                        let a = opt.as_ref()?;
                        if a.loaded_texture_quality != quality {
                            a.texture_source.clone().map(|source| ReloadCharTask {
                                key: idx,
                                name: a.name,
                                source,
                            })
                        } else {
                            None
                        }
                    })
                    .collect();
                let info = session.player.info;
                let map_spec = if !info.stage_map_path.is_empty() {
                    Some((info.stage_map_path.to_string(), info.stage_name.to_string()))
                } else {
                    None
                };
                (actors, map_spec)
            } else {
                (Vec::new(), None)
            }
        } else {
            (Vec::new(), None)
        };

    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("sh2-tex-quality-reload".to_string())
        .spawn(move || {
            let mut indoor_companion_maps = Vec::new();
            let indoor_map = map_reload_spec.and_then(|spec| match spec {
                MapReloadSpec::Campaign {
                    map_rel_path,
                    room_id,
                } => load_map_for_quality_from_roots_with_fixes(
                    &map_rel_path,
                    &room_id,
                    quality,
                    enable_sh2ee_world_fixes,
                )
                .map(|m| {
                    indoor_companion_maps = load_indoor_companion_maps_for_quality_with_fixes(
                        &m,
                        &map_rel_path,
                        &room_id,
                        quality,
                        enable_sh2ee_world_fixes,
                    )
                    .into_iter()
                    .map(|comp| PreparedMapAssets::prepare_cpu(comp, quality, supports_bc))
                    .collect();
                    PreparedMapAssets::prepare_cpu(m, quality, supports_bc)
                }),
                MapReloadSpec::TestRoom(room) => {
                    let (map, _, _, _) = find_map_file_for_room_for_quality_with_fixes(
                        room,
                        quality,
                        enable_sh2ee_world_fixes,
                    );
                    Some(PreparedMapAssets::prepare_cpu(map, quality, supports_bc))
                }
                #[cfg(feature = "dev-tools")]
                MapReloadSpec::StoryCheckpoint {
                    map_rel_path,
                    room_id,
                    fallback_room,
                } => {
                    let map = load_map_for_quality_from_roots_with_fixes(
                        map_rel_path,
                        room_id,
                        quality,
                        enable_sh2ee_world_fixes,
                    )
                    .unwrap_or_else(|| {
                        find_map_file_for_room_for_quality_with_fixes(
                            fallback_room,
                            quality,
                            enable_sh2ee_world_fixes,
                        )
                        .0
                    });
                    Some(PreparedMapAssets::prepare_cpu(map, quality, supports_bc))
                }
            });
            let character = character_task.map(|t| {
                prepare_character_texture_reload_cpu(t.name, &t.source, quality, supports_bc)
            });
            let maria = maria_task.map(|t| {
                prepare_character_texture_reload_cpu(t.name, &t.source, quality, supports_bc)
            });
            let npcs = npc_tasks
                .into_iter()
                .map(|t| {
                    let slots = prepare_character_texture_reload_cpu(
                        t.name,
                        &t.source,
                        quality,
                        supports_bc,
                    );
                    (t.key, slots)
                })
                .collect();
            let props = prop_tasks
                .into_iter()
                .map(|t| {
                    let slots = prepare_character_texture_reload_cpu(
                        t.name,
                        &t.source,
                        quality,
                        supports_bc,
                    );
                    (t.key, slots)
                })
                .collect();
            let pickups = pickup_tasks
                .into_iter()
                .map(|t| {
                    let slots = prepare_character_texture_reload_cpu(
                        t.name,
                        &t.source,
                        quality,
                        supports_bc,
                    );
                    (t.key, slots)
                })
                .collect();
            let enemies = enemy_tasks
                .into_iter()
                .map(|t| {
                    let slots = prepare_character_texture_reload_cpu(
                        t.name,
                        &t.source,
                        quality,
                        supports_bc,
                    );
                    (t.key, slots)
                })
                .collect();
            let drama_actors = drama_actor_tasks
                .into_iter()
                .map(|t| {
                    let slots = prepare_character_texture_reload_cpu(
                        t.name,
                        &t.source,
                        quality,
                        supports_bc,
                    );
                    (t.key, slots)
                })
                .collect();
            let mut drama_companion_maps = Vec::new();
            let drama_stage_map = drama_stage_map_spec.and_then(|(path, stage_name)| {
                load_map_for_quality_from_roots_with_fixes(
                    &path,
                    &stage_name,
                    quality,
                    enable_sh2ee_world_fixes,
                )
                .map(|m| {
                    drama_companion_maps = load_indoor_companion_maps_for_quality_with_fixes(
                        &m,
                        &path,
                        &stage_name,
                        quality,
                        enable_sh2ee_world_fixes,
                    )
                    .into_iter()
                    .map(|comp| PreparedMapAssets::prepare_cpu(comp, quality, supports_bc))
                    .collect();
                    PreparedMapAssets::prepare_cpu(m, quality, supports_bc)
                })
            });

            let _ = tx.send(PreparedTextureReload {
                quality,
                enable_sh2ee_world_fixes,
                expected_map_source,
                expected_campaign_room_id,
                expected_drama_catalog_index,
                indoor_map,
                indoor_companion_maps,
                character,
                maria,
                npcs,
                props,
                pickups,
                enemies,
                drama_actors,
                drama_stage_map,
                drama_companion_maps,
            });
        });

    PendingTextureReload {
        generation,
        quality,
        enable_sh2ee_world_fixes,
        rx,
    }
}

/// Incrementally uploads at most ONE prepared asset group per frame (`indoor_map`, `character`,
/// `maria`, 1 NPC, 1 prop, 1 enemy, 1 cutscene actor, or `drama_stage_map`) so switching to 4K
/// textures never causes a single-frame GPU upload hitch (`SH2-219`, Bug #24).
///
/// Returns `true` when all prepared textures have been uploaded and `state.loaded_texture_quality`
/// has been updated.
pub(crate) fn step_prepared_texture_reload_upload(
    state: &mut AppState,
    prepared: &mut PreparedTextureReload,
) -> bool {
    let quality = prepared.quality;

    if let Some(prep_map) = prepared.indoor_map.take() {
        let map_still_matches = state.active_map_source == prepared.expected_map_source
            && match state.active_map_source {
                ActiveMapSource::Campaign => {
                    state
                        .campaign_loaded_room
                        .as_ref()
                        .map(|(m, _)| m.room_id.as_str())
                        == prepared.expected_campaign_room_id.as_deref()
                }
                _ => true,
            };
        if map_still_matches {
            let assets = prep_map.upload_to_gpu(&state.render_ctx);
            state.gpu_map = assets.gpu_map;
            state.map_texture_bind_groups = assets.texture_bind_groups;
            state.companion_gpu_maps = std::mem::take(&mut prepared.indoor_companion_maps)
                .into_iter()
                .map(|comp| {
                    let comp_assets = comp.upload_to_gpu(&state.render_ctx);
                    (comp_assets.gpu_map, comp_assets.texture_bind_groups)
                })
                .collect();
            if let Some((_, ref mut loaded_q)) = state.campaign_loaded_room {
                *loaded_q = quality;
            }
            return false;
        }
    }

    if let Some(slots) = prepared.character.take() {
        if let Some(ref mut asset) = state.character {
            asset.apply_prepared_textures(&state.render_ctx, quality, &slots);
            return false;
        }
    }

    if let Some(slots) = prepared.maria.take() {
        if let Some(ref mut asset) = state.maria {
            asset.apply_prepared_textures(&state.render_ctx, quality, &slots);
            return false;
        }
    }

    if let Some((key, slots)) = prepared.npcs.pop() {
        state
            .campaign_npcs
            .apply_prepared_texture_reload(&state.render_ctx, key, quality, &slots);
        return false;
    }

    if let Some((key, slots)) = prepared.props.pop() {
        state.campaign_stage_props.apply_prepared_texture_reload(
            &state.render_ctx,
            key,
            quality,
            &slots,
        );
        return false;
    }

    if let Some((key, slots)) = prepared.pickups.pop() {
        state.campaign_pickups.apply_prepared_texture_reload(
            &state.render_ctx,
            key,
            quality,
            &slots,
        );
        return false;
    }

    if let Some((slot, slots)) = prepared.enemies.pop() {
        state
            .enemy_assets
            .apply_prepared_texture_reload(&state.render_ctx, slot, quality, &slots);
        return false;
    }

    if let Some((idx, slots)) = prepared.drama_actors.pop() {
        if let Some(ref mut session) = state.drama_demo_session {
            if Some(session.catalog_index) == prepared.expected_drama_catalog_index {
                if let Some(Some(actor)) = session.actor_assets.get_mut(idx) {
                    actor.apply_prepared_textures(&state.render_ctx, quality, &slots);
                    return false;
                }
            }
        }
    }

    if let Some(prep_map) = prepared.drama_stage_map.take() {
        if let Some(ref mut session) = state.drama_demo_session {
            if Some(session.catalog_index) == prepared.expected_drama_catalog_index {
                let assets = prep_map.upload_to_gpu(&state.render_ctx);
                session.stage_gpu_map = Some(assets.gpu_map);
                session.stage_texture_bind_groups = Some(assets.texture_bind_groups);
                session.companion_stage_maps = std::mem::take(&mut prepared.drama_companion_maps)
                    .into_iter()
                    .map(|comp| {
                        let comp_assets = comp.upload_to_gpu(&state.render_ctx);
                        (comp_assets.gpu_map, comp_assets.texture_bind_groups)
                    })
                    .collect();
                session.loaded_quality = quality;
                session.loaded_sh2ee_world_fixes = prepared.enable_sh2ee_world_fixes;
                return false;
            }
        }
    }

    if let Some(ref mut session) = state.drama_demo_session {
        if Some(session.catalog_index) == prepared.expected_drama_catalog_index {
            session.loaded_quality = quality;
            session.loaded_sh2ee_world_fixes = prepared.enable_sh2ee_world_fixes;
        }
    }

    state.loaded_texture_quality = quality;
    state.loaded_sh2ee_world_fixes = prepared.enable_sh2ee_world_fixes;
    tracing::info!(
        "[Options] Completed incremental async texture quality reload (tier={:?})",
        quality
    );
    true
}
