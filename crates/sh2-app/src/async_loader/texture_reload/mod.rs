//! Non-blocking background texture-quality tier reload (`SH2-219`, Bug #24, `SH2-294`).

mod upload;
pub(crate) use upload::step_prepared_texture_reload_upload;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;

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
///
/// Dropping this handle (e.g. via `cancel_all()` or a newer `apply_texture_quality_async`)
/// sets `cancel` so the background worker aborts before the next decode step (`SH2-294`).
pub(crate) struct PendingTextureReload {
    pub generation: u64,
    pub quality: WorldTextureQuality,
    pub enable_sh2ee_world_fixes: bool,
    pub cancel: Arc<AtomicBool>,
    pub rx: Receiver<PreparedTextureReload>,
}

impl Drop for PendingTextureReload {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

fn prepare_char_tasks_cancellable<K>(
    tasks: Vec<ReloadCharTask<K>>,
    quality: WorldTextureQuality,
    supports_bc: bool,
    cancel: &AtomicBool,
) -> Option<Vec<(K, Vec<PreparedCharacterTextureSlot>)>> {
    let mut out = Vec::with_capacity(tasks.len());
    for t in tasks {
        if cancel.load(Ordering::Acquire) {
            return None;
        }
        let slots = prepare_character_texture_reload_cpu(t.name, &t.source, quality, supports_bc);
        out.push((t.key, slots));
    }
    Some(out)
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
        ActiveMapSource::None => None,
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

    let cancel = Arc::new(AtomicBool::new(false));
    let worker_cancel = Arc::clone(&cancel);
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("sh2-tex-quality-reload".to_string())
        .spawn(move || {
            if worker_cancel.load(Ordering::Acquire) {
                return;
            }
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
                .and_then(|m| {
                    if worker_cancel.load(Ordering::Acquire) {
                        return None;
                    }
                    let companions = load_indoor_companion_maps_for_quality_with_fixes(
                        &m,
                        &map_rel_path,
                        &room_id,
                        quality,
                        enable_sh2ee_world_fixes,
                    );
                    for comp in companions {
                        if worker_cancel.load(Ordering::Acquire) {
                            return None;
                        }
                        indoor_companion_maps.push(PreparedMapAssets::prepare_cpu(
                            comp,
                            quality,
                            supports_bc,
                        ));
                    }
                    if worker_cancel.load(Ordering::Acquire) {
                        return None;
                    }
                    Some(PreparedMapAssets::prepare_cpu(m, quality, supports_bc))
                }),
                MapReloadSpec::TestRoom(room) => {
                    let (map, _, _, _) = find_map_file_for_room_for_quality_with_fixes(
                        room,
                        quality,
                        enable_sh2ee_world_fixes,
                    );
                    if worker_cancel.load(Ordering::Acquire) {
                        return None;
                    }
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
                    if worker_cancel.load(Ordering::Acquire) {
                        return None;
                    }
                    Some(PreparedMapAssets::prepare_cpu(map, quality, supports_bc))
                }
            });
            if worker_cancel.load(Ordering::Acquire) {
                return;
            }
            let character = character_task.map(|t| {
                prepare_character_texture_reload_cpu(t.name, &t.source, quality, supports_bc)
            });
            if worker_cancel.load(Ordering::Acquire) {
                return;
            }
            let maria = maria_task.map(|t| {
                prepare_character_texture_reload_cpu(t.name, &t.source, quality, supports_bc)
            });
            let Some(npcs) =
                prepare_char_tasks_cancellable(npc_tasks, quality, supports_bc, &worker_cancel)
            else {
                return;
            };
            let Some(props) =
                prepare_char_tasks_cancellable(prop_tasks, quality, supports_bc, &worker_cancel)
            else {
                return;
            };
            let Some(pickups) =
                prepare_char_tasks_cancellable(pickup_tasks, quality, supports_bc, &worker_cancel)
            else {
                return;
            };
            let Some(enemies) =
                prepare_char_tasks_cancellable(enemy_tasks, quality, supports_bc, &worker_cancel)
            else {
                return;
            };
            let Some(drama_actors) = prepare_char_tasks_cancellable(
                drama_actor_tasks,
                quality,
                supports_bc,
                &worker_cancel,
            ) else {
                return;
            };
            if worker_cancel.load(Ordering::Acquire) {
                return;
            }
            let mut drama_companion_maps = Vec::new();
            let drama_stage_map = drama_stage_map_spec.and_then(|(path, stage_name)| {
                load_map_for_quality_from_roots_with_fixes(
                    &path,
                    &stage_name,
                    quality,
                    enable_sh2ee_world_fixes,
                )
                .and_then(|m| {
                    if worker_cancel.load(Ordering::Acquire) {
                        return None;
                    }
                    let companions = load_indoor_companion_maps_for_quality_with_fixes(
                        &m,
                        &path,
                        &stage_name,
                        quality,
                        enable_sh2ee_world_fixes,
                    );
                    for comp in companions {
                        if worker_cancel.load(Ordering::Acquire) {
                            return None;
                        }
                        drama_companion_maps.push(PreparedMapAssets::prepare_cpu(
                            comp,
                            quality,
                            supports_bc,
                        ));
                    }
                    if worker_cancel.load(Ordering::Acquire) {
                        return None;
                    }
                    Some(PreparedMapAssets::prepare_cpu(m, quality, supports_bc))
                })
            });
            if worker_cancel.load(Ordering::Acquire) {
                return;
            }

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
        cancel,
        rx,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_texture_reload_drop_sets_cancel_flag() {
        let cancel = Arc::new(AtomicBool::new(false));
        let (_tx, rx) = mpsc::channel();
        let pending = PendingTextureReload {
            generation: 1,
            quality: WorldTextureQuality::Sh2eeHd,
            enable_sh2ee_world_fixes: false,
            cancel: Arc::clone(&cancel),
            rx,
        };
        assert!(!cancel.load(Ordering::Acquire));
        drop(pending);
        assert!(cancel.load(Ordering::Acquire));
    }
}
