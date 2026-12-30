//! Campaign room-load dispatch and adjacent-room preload scheduling (`SH2-456`).

use std::collections::HashSet;
use std::sync::Arc;

use sh2_assets::formats::texture::TextureLoader;
use sh2_core::campaign::{
    adjacent_door_rooms, evaluate_stage_model_props_for_room_into, evaluate_stage_room_npcs,
    resolve_stage_manifest, CampaignPhase, RoomLoadManifest, STAGE_LAKE_ID,
};
use sh2_core::config::WorldTextureQuality;
use sh2_core::events::stagemdl::StageModelTickInput;
use sh2_core::scenario::{PlayableCharacter, ScenarioKind};
use sh2_core::world::resolve_active_room_pickups;

use crate::assets::EnemyAssetSlot;
use crate::state::AppState;

use super::super::room::{
    ready_pending_room_load, spawn_room_load_with_extras, NpcPrepSpec, PickupPrepSpec,
    PropPrepSpec, RoomExtraPrepSpecs, StageModelPrepSpec,
};
use super::{PreloadJob, PreloadRoomKey, PRELOAD_MAX_ROOMS};

/// Computes `(needed_enemy_slots, missing_enemy_slots, RoomExtraPrepSpecs)` for `manifest`
/// against currently resident/warm caches so both foreground transitions and background preloads
/// prepare every asset needed for frame 0 (`SH2-456`).
pub(crate) fn compute_room_prep_specs(
    state: &AppState,
    manifest: &RoomLoadManifest,
    target_pos_mm: [f32; 3],
    enable_sh2ee_world_fixes: bool,
) -> (Vec<EnemyAssetSlot>, Vec<EnemyAssetSlot>, RoomExtraPrepSpecs) {
    let ai_diff = state.sim_core.scenario.action_difficulty.into();
    let flags = &state.sim_core.scenario.flags;
    let room_name = if manifest.is_outdoor {
        0
    } else {
        sh2_core::campaign::room_name::room_name_for_stage_pos(manifest.stage_id, target_pos_mm)
    };
    let spawn_ctx = sh2_core::ai::spawn::EnemySpawnConditionContext::from_flags(ai_diff, flags)
        .with_player_x(target_pos_mm[0])
        .with_room_name(room_name)
        .with_inventory(&state.sim_core.scenario.inventory_mgr);

    let mut needed_slots = Vec::new();
    for spawn in &manifest.enemy_spawns {
        if !sh2_core::ai::spawn::enemy_entry_check(manifest.stage_id, spawn, &spawn_ctx) {
            continue;
        }
        if let Some((species, _)) =
            sh2_core::ai::spawn::EnemySpawnVariant::from_kind_and_status(spawn.kind, spawn.status)
        {
            if let Some(slot) = EnemyAssetSlot::from_species(species, false) {
                if !needed_slots.contains(&slot) {
                    needed_slots.push(slot);
                }
            }
        }
    }
    let missing_slots: Vec<EnemyAssetSlot> = needed_slots
        .iter()
        .copied()
        .filter(|&slot| !state.enemy_assets.has_loaded_or_warm_slot(slot))
        .collect();

    let mut missing_npcs = Vec::new();
    for npc in evaluate_stage_room_npcs(manifest.stage_id, flags) {
        if !state
            .campaign_npcs
            .has_loaded_npc(npc.kind, npc.anm_rel_path)
            && !missing_npcs
                .iter()
                .any(|n: &NpcPrepSpec| n.kind == npc.kind && n.anm_rel_path == npc.anm_rel_path)
        {
            missing_npcs.push(NpcPrepSpec {
                kind: npc.kind,
                anm_rel_path: npc.anm_rel_path,
                display_name: npc.kind.display_name(),
                mdl_rel_path: npc.kind.mdl_rel_path(),
            });
        }
    }

    let mut stage_props = Vec::new();
    evaluate_stage_model_props_for_room_into(
        manifest.stage_id,
        flags,
        (!manifest.is_outdoor).then_some(room_name),
        &mut stage_props,
    );
    let mut missing_props = Vec::new();
    let mut seen_props = HashSet::new();
    for prop in stage_props {
        if seen_props.insert(prop.kind) && !state.campaign_stage_props.has_loaded_or_warm(prop.kind)
        {
            missing_props.push(PropPrepSpec {
                kind: prop.kind,
                mdl_rel_path: prop.mdl_rel_path,
            });
        }
    }

    let mut tracker = state
        .campaign_orchestrator
        .as_ref()
        .map(|o| o.stage_models.clone())
        .unwrap_or_default();
    let mdl_out = tracker.tick(&StageModelTickInput {
        stage_id: manifest.stage_id,
        dt_secs: 0.0,
        flags,
        enable_sh2ee_fixes: enable_sh2ee_world_fixes,
        sixty_fps_mode: true,
        room_id: (!manifest.is_outdoor).then_some(room_name),
        camera_pos_mm: None,
        player_pos_mm: None,
        retract_doorway_piston: false,
    });
    let mut missing_stage_models = Vec::new();
    let mut seen_sm = HashSet::new();
    for inst in mdl_out.instances {
        if inst.visible
            && seen_sm.insert(inst.kind)
            && !state.campaign_stage_models.has_loaded_or_warm(inst.kind)
        {
            missing_stage_models.push(StageModelPrepSpec {
                kind: inst.kind,
                asset_rel_path: inst.asset_rel_path,
                anm_rel_path: inst.anm_rel_path,
            });
        }
    }

    let active_pickups = resolve_active_room_pickups(
        &manifest.room_pickups,
        flags,
        state.sim_core.scenario.action_difficulty,
        manifest.is_outdoor,
        target_pos_mm,
    );
    let mut missing_pickups = Vec::new();
    let mut seen_pickups = HashSet::new();
    for pickup in active_pickups {
        if seen_pickups.insert(pickup.chr_id)
            && !state.campaign_pickups.has_loaded_or_warm(pickup.chr_id)
        {
            missing_pickups.push(PickupPrepSpec {
                chr_id: pickup.chr_id,
                asset_rel_path: pickup.asset_rel_path,
            });
        }
    }

    let is_maria_playable = state.sim_core.scenario.character == PlayableCharacter::Maria;
    let is_main = state.sim_core.scenario.scenario == ScenarioKind::LetterFromSilentHeaven;
    let prepare_companion_maria =
        !is_maria_playable && is_main && flags.get(15) && state.companion_maria.is_none();
    let prepare_boat = manifest.stage_id == STAGE_LAKE_ID && state.campaign_boat_asset.is_none();

    (
        needed_slots,
        missing_slots,
        RoomExtraPrepSpecs {
            missing_npcs,
            missing_props,
            missing_stage_models,
            missing_pickups,
            prepare_companion_maria,
            prepare_boat,
        },
    )
}

/// Dispatches a campaign room load, checking New Game `prewarm_room` and background
/// `preloaded_rooms` before spawning a foreground async worker (`SH2-219`, `SH2-456`).
pub(crate) fn dispatch_campaign_room_load(
    state: &mut AppState,
    manifest: &RoomLoadManifest,
    prefer_sh2ee: bool,
    enable_sh2ee_world_fixes: bool,
) {
    let active_tex_quality = state.target_texture_quality();
    if let Some(prewarm) = state.async_loader.prewarm_room.take() {
        if prewarm.stage_id == manifest.stage_id
            && prewarm.room_id == manifest.room_id
            && prewarm.quality == active_tex_quality
            && (active_tex_quality != WorldTextureQuality::OriginalPs2
                || prewarm.enable_sh2ee_world_fixes == enable_sh2ee_world_fixes)
        {
            state.async_loader.pending_room = Some(prewarm.pending);
        }
    }
    if state.async_loader.pending_room.is_none() {
        if let Some(preloaded) = state.async_loader.room_preloader.take_if_ready(
            manifest.stage_id,
            &manifest.room_id,
            active_tex_quality,
            enable_sh2ee_world_fixes,
        ) {
            let gen = state.async_loader.next_generation();
            tracing::info!(
                "[Preload] Instant HIT for Stage {} '{}' ({})",
                manifest.stage_id,
                manifest.room_id,
                manifest.map_rel_path
            );
            state.async_loader.pending_room = Some(ready_pending_room_load(gen, preloaded));
        }
    }
    if state.async_loader.pending_room.is_none() {
        let supports_bc = state.render_ctx.supports_bc_compression();
        let player_pos = state.sim_core.scenario.player_position.to_array();
        let (needed_slots, missing_slots, extras) =
            compute_room_prep_specs(state, manifest, player_pos, enable_sh2ee_world_fixes);
        let resolver = sh2_assets::AssetPathResolver::resolve();
        let tex_loader = Arc::new(TextureLoader::new(
            resolver.data_dir,
            resolver.sh2e_dir.as_deref(),
        ));
        let indoor_keys = state.async_loader.indoor_tex_cache.resident_keys_handle();
        let gen = state.async_loader.next_generation();
        state.async_loader.pending_room = Some(spawn_room_load_with_extras(
            gen,
            manifest.clone(),
            active_tex_quality,
            prefer_sh2ee,
            enable_sh2ee_world_fixes,
            supports_bc,
            needed_slots,
            missing_slots,
            extras,
            player_pos,
            Some(tex_loader),
            Some(indoor_keys),
        ));
    }
}

/// Returns `true` when `manifest` is an eligible indoor target for the background adjacent room
/// preloader. Outdoor exits (`manifest.is_outdoor`) are skipped so the single indoor worker never
/// decodes an outdoor tile plus 3 neighbor 4K tiles only to blow the preload budget (`SH2-456`).
#[inline]
#[must_use]
pub(super) const fn should_preload_adjacent_manifest(manifest: &RoomLoadManifest) -> bool {
    !manifest.is_outdoor
}

/// Schedules background preloading of the nearest 1–2 adjacent indoor rooms reachable via
/// `Event_List` doors while in `ActiveGameplay` (`SH2-456`).
pub(crate) fn update_adjacent_room_preload(
    state: &mut AppState,
    prefer_sh2ee: bool,
    enable_sh2ee_world_fixes: bool,
) {
    let low_ram = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .handheld_low_ram_mode;
    let active_quality = state.target_texture_quality();
    state
        .async_loader
        .room_preloader
        .configure(low_ram, active_quality, enable_sh2ee_world_fixes);
    state.async_loader.room_preloader.poll_completions();
    if low_ram || state.async_loader.is_blocking_gameplay() {
        return;
    }
    let in_active_gameplay = state
        .campaign_orchestrator
        .as_ref()
        .is_some_and(|o| matches!(o.phase, CampaignPhase::ActiveGameplay));
    if !in_active_gameplay {
        return;
    }
    let Some((cur_manifest, _)) = state.campaign_loaded_room.as_ref() else {
        return;
    };
    if cur_manifest.is_outdoor {
        return;
    }
    let cur_stage = cur_manifest.stage_id;
    let cur_room = cur_manifest.room_id.clone();
    let player_pos = state.sim_core.scenario.player_position.to_array();
    let query_key = (
        cur_stage,
        cur_room.to_ascii_lowercase(),
        [
            player_pos[0].to_bits(),
            player_pos[1].to_bits(),
            player_pos[2].to_bits(),
        ],
    );
    if state.async_loader.room_preloader.last_query.as_ref() == Some(&query_key) {
        return;
    }
    state.async_loader.room_preloader.last_query = Some(query_key);
    let adjacent: Vec<_> = adjacent_door_rooms(cur_stage, &cur_room, player_pos)
        .into_iter()
        .filter(|a| sh2_core::world::OutdoorArea::from_stage_id(a.dest_stage_id).is_none())
        .take(PRELOAD_MAX_ROOMS)
        .collect();
    let desired: Vec<PreloadRoomKey> = adjacent
        .iter()
        .map(|a| (a.dest_stage_id, a.room_id.to_ascii_lowercase()))
        .collect();

    let supports_bc = state.render_ctx.supports_bc_compression();
    let cur_gen = state.async_loader.room_preloader.current_generation();
    let cancel = Arc::clone(&state.async_loader.room_preloader.current_cancel);
    let indoor_keys = state.async_loader.indoor_tex_cache.resident_keys_handle();
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let mut shared_loader: Option<Arc<TextureLoader>> = None;
    let mut jobs = Vec::new();
    for adj in adjacent {
        let key = (adj.dest_stage_id, adj.room_id.to_ascii_lowercase());
        if state
            .async_loader
            .room_preloader
            .preloaded_rooms
            .contains_key(&key)
            || state
                .async_loader
                .room_preloader
                .in_flight_keys
                .contains(&key)
        {
            continue;
        }
        let manifest = resolve_stage_manifest(adj.dest_stage_id, Some(&adj.room_id), false, false);
        if !should_preload_adjacent_manifest(&manifest) {
            continue;
        }
        let (needed_slots, missing_slots, extras) =
            compute_room_prep_specs(state, &manifest, adj.dest_pos_mm, enable_sh2ee_world_fixes);
        let loader = Arc::clone(shared_loader.get_or_insert_with(|| {
            Arc::new(TextureLoader::new(
                &resolver.data_dir,
                resolver.sh2e_dir.as_deref(),
            ))
        }));
        jobs.push(PreloadJob {
            generation: cur_gen,
            key,
            manifest,
            quality: active_quality,
            prefer_sh2ee,
            enable_sh2ee_world_fixes,
            supports_bc,
            needed_enemy_slots: needed_slots,
            missing_enemy_slots: missing_slots,
            extras,
            player_pos_mm: adj.dest_pos_mm,
            texture_loader: loader,
            indoor_tex_keys: Arc::clone(&indoor_keys),
            cancel: Arc::clone(&cancel),
        });
    }
    state
        .async_loader
        .room_preloader
        .sync_targets(&desired, jobs);
}
