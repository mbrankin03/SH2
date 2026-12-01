//! Non-blocking background texture-quality tier reload (`SH2-219`, Bug #24).

use std::sync::mpsc::{self, Receiver};

use sh2_core::campaign::CampaignNpcKind;
use sh2_core::config::WorldTextureQuality;

use crate::assets::{
    load_map_for_quality_from_roots, prepare_character_texture_reload_cpu, CharacterTextureSource,
    EnemyAssetSlot, PreparedCharacterTextureSlot, PreparedMapAssets,
};
use crate::state::{ActiveMapSource, AppState};

/// Snapshot of a single character/entity texture source to reload on a background thread.
struct ReloadCharTask<K> {
    key: K,
    name: &'static str,
    source: CharacterTextureSource,
}

/// Pure-CPU prepared texture reload bundle ready for fast main-thread GPU bind-group swap (`SH2-219`).
pub(crate) struct PreparedTextureReload {
    pub quality: WorldTextureQuality,
    pub indoor_map: Option<PreparedMapAssets>,
    pub character: Option<Vec<PreparedCharacterTextureSlot>>,
    pub maria: Option<Vec<PreparedCharacterTextureSlot>>,
    pub npcs: Vec<(
        (CampaignNpcKind, &'static str),
        Vec<PreparedCharacterTextureSlot>,
    )>,
    pub props: Vec<((u16, i16), Vec<PreparedCharacterTextureSlot>)>,
    pub enemies: Vec<(EnemyAssetSlot, Vec<PreparedCharacterTextureSlot>)>,
    pub drama_actors: Vec<(usize, Vec<PreparedCharacterTextureSlot>)>,
    pub drama_stage_map: Option<PreparedMapAssets>,
}

/// Handle to an in-flight background texture quality reload job.
pub(crate) struct PendingTextureReload {
    pub generation: u64,
    pub quality: WorldTextureQuality,
    pub rx: Receiver<PreparedTextureReload>,
}

/// Spawns a background worker thread that prepares all active character, NPC, prop, enemy,
/// indoor-room `.map`, and cutscene texture bind groups for `quality` without stalling the main
/// thread (`SH2-219`).
///
/// Inactive characters (such as `maria` when `!state.active_maria`) are skipped cleanly.
pub(crate) fn spawn_texture_reload(
    state: &AppState,
    generation: u64,
    quality: WorldTextureQuality,
) -> PendingTextureReload {
    let supports_bc = state.render_ctx.supports_bc_compression();

    let indoor_map_spec: Option<(String, String)> = match state.active_map_source {
        ActiveMapSource::Campaign => {
            state
                .campaign_loaded_room
                .as_ref()
                .and_then(|(manifest, loaded_q)| {
                    if *loaded_q != quality
                        && (!manifest.is_outdoor || state.outdoor_tile_pool.resident_count() == 0)
                    {
                        Some((manifest.map_rel_path.clone(), manifest.room_id.clone()))
                    } else {
                        None
                    }
                })
        }
        ActiveMapSource::TestRoom(_) => None,
        #[cfg(feature = "dev-tools")]
        ActiveMapSource::StoryCheckpoint(_) => None,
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

    let prop_tasks: Vec<ReloadCharTask<(u16, i16)>> = state
        .campaign_stage_props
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
            if session.loaded_quality != quality {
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
            let indoor_map = indoor_map_spec.and_then(|(path, room_id)| {
                load_map_for_quality_from_roots(&path, &room_id, quality)
                    .map(|m| PreparedMapAssets::prepare_cpu(m, quality, supports_bc))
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
            let drama_stage_map = drama_stage_map_spec.and_then(|(path, stage_name)| {
                load_map_for_quality_from_roots(&path, &stage_name, quality)
                    .map(|m| PreparedMapAssets::prepare_cpu(m, quality, supports_bc))
            });

            let _ = tx.send(PreparedTextureReload {
                quality,
                indoor_map,
                character,
                maria,
                npcs,
                props,
                enemies,
                drama_actors,
                drama_stage_map,
            });
        });

    PendingTextureReload {
        generation,
        quality,
        rx,
    }
}

/// Applies a completed [`PreparedTextureReload`] to [`AppState`] on the main thread (`SH2-219`).
pub(crate) fn apply_prepared_texture_reload(state: &mut AppState, prepared: PreparedTextureReload) {
    let quality = prepared.quality;

    if let Some(prep_map) = prepared.indoor_map {
        let assets = prep_map.upload_to_gpu(&state.render_ctx);
        state.gpu_map = assets.gpu_map;
        state.map_texture_bind_groups = assets.texture_bind_groups;
        if let Some((_, ref mut loaded_q)) = state.campaign_loaded_room {
            *loaded_q = quality;
        }
    }

    if let (Some(ref mut asset), Some(slots)) = (&mut state.character, prepared.character) {
        asset.apply_prepared_textures(&state.render_ctx, quality, &slots);
    }
    if let (Some(ref mut asset), Some(slots)) = (&mut state.maria, prepared.maria) {
        asset.apply_prepared_textures(&state.render_ctx, quality, &slots);
    }
    for (key, slots) in prepared.npcs {
        state
            .campaign_npcs
            .apply_prepared_texture_reload(&state.render_ctx, key, quality, &slots);
    }
    for (key, slots) in prepared.props {
        state.campaign_stage_props.apply_prepared_texture_reload(
            &state.render_ctx,
            key,
            quality,
            &slots,
        );
    }
    for (slot, slots) in prepared.enemies {
        state
            .enemy_assets
            .apply_prepared_texture_reload(&state.render_ctx, slot, quality, &slots);
    }
    if let Some(ref mut session) = state.drama_demo_session {
        for (idx, slots) in prepared.drama_actors {
            if let Some(Some(actor)) = session.actor_assets.get_mut(idx) {
                actor.apply_prepared_textures(&state.render_ctx, quality, &slots);
            }
        }
        if let Some(prep_map) = prepared.drama_stage_map {
            let assets = prep_map.upload_to_gpu(&state.render_ctx);
            session.stage_gpu_map = Some(assets.gpu_map);
            session.stage_texture_bind_groups = Some(assets.texture_bind_groups);
        }
        session.loaded_quality = quality;
    }

    state.loaded_texture_quality = quality;
    tracing::info!(
        "[Options] Completed async texture quality reload (tier={:?})",
        quality
    );
}
