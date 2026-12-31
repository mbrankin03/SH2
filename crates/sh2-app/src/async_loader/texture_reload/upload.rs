//! Incremental main-thread GPU upload step for [`super::PreparedTextureReload`] (`SH2-219`).

use crate::state::{ActiveMapSource, AppState};

use super::PreparedTextureReload;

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
            let build_contact_bvh = match state.active_map_source {
                ActiveMapSource::TestRoom(room) => {
                    crate::state::contact_bvh::is_indoor_test_room(room)
                }
                #[cfg(feature = "dev-tools")]
                ActiveMapSource::StoryCheckpoint(cp_idx) => {
                    let cp =
                        &crate::rooms::combat_arena::story_progression_3d::STORY_3D_CHECKPOINTS
                            [cp_idx
                                % crate::rooms::combat_arena::story_progression_3d::STORY_3D_CHECKPOINT_COUNT];
                    crate::rooms::combat_arena::story_stage_loader::is_indoor_story_checkpoint_room(
                        cp.room_id,
                    )
                }
                ActiveMapSource::Campaign => state
                    .campaign_loaded_room
                    .as_ref()
                    .is_some_and(|(m, _)| !m.is_outdoor),
                ActiveMapSource::None => false,
            } && sh2_core::presentation::needs_static_contact_bvh(
                &state.menu_ctrl.options_menu.original_config.game,
            );
            state.static_contact_bvh = build_contact_bvh
                .then(|| sh2_core::presentation::StaticMapContactBvh::from_map(&prep_map.map_file));
            state.companion_contact_bvhs = if build_contact_bvh {
                prepared
                    .indoor_companion_maps
                    .iter()
                    .map(|c| sh2_core::presentation::StaticMapContactBvh::from_map(&c.map_file))
                    .collect()
            } else {
                Vec::new()
            };
            state.clear_enemy_post_pose_caches();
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
