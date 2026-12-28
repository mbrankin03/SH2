//! Non-blocking background room / stage transition asset preparation (`SH2-219`, Bug #10).

use std::sync::mpsc::{self, Receiver};

use sh2_assets::formats::cld::{parse_cld, CldFile};
use sh2_core::campaign::RoomLoadManifest;
use sh2_core::collision::CollisionWorld;
use sh2_core::config::WorldTextureQuality;
use sh2_core::scenario::PlayableCharacter;
use sh2_core::world::{OutdoorArea, OutdoorTileStreamer};
use sh2_renderer::fog::FogUniforms;
use sh2_ui::menu::TestRoomKind;

use crate::assets::{
    find_cld_file_for_room, find_map_file_for_room_for_quality_with_fixes,
    load_indoor_companion_maps_for_quality_with_fixes, load_map_for_quality_from_roots_with_fixes,
    prepare_character_asset_cpu, EnemyAssetSlot, PreparedCharacterAsset, PreparedMapAssets,
};
use crate::rooms::campaign_room::loader::fog_for_campaign_manifest;
use crate::state::{ActiveMapSource, AppState};

/// Pure-CPU prepared stage/room transition bundle ready for fast main-thread GPU upload (`SH2-219`).
pub(crate) struct PreparedRoomLoad {
    pub manifest: RoomLoadManifest,
    pub quality: WorldTextureQuality,
    pub prefer_sh2ee: bool,
    pub enable_sh2ee_world_fixes: bool,
    pub prepared_map: Option<PreparedMapAssets>,
    pub companion_maps: Vec<PreparedMapAssets>,
    /// Preloaded neighbor outdoor `.map` + `.cld` tiles from the initial PS2 2×2 quadrant
    /// (`SLUS_202.28` `loadBgAll_PrepareAround` `0x002715d0` / `loadBgAll_ExecLoadRequestOutdoor2x2`
    /// `0x00271310`, `SH2-429`) so frame 0 renders all adjacent tiles before dismissing the loading screen.
    pub neighbor_outdoor_tiles: Vec<(u16, PreparedMapAssets, Option<CldFile>)>,
    pub fallback_map: Option<(PreparedMapAssets, FogUniforms)>,
    pub parsed_cld: Option<CldFile>,
    pub needed_enemy_slots: Vec<EnemyAssetSlot>,
    pub prepared_enemies: Vec<(EnemyAssetSlot, PreparedCharacterAsset)>,
}

/// Handle to an in-flight background room/stage load job.
pub(crate) struct PendingRoomLoad {
    pub generation: u64,
    pub rx: Receiver<PreparedRoomLoad>,
}

/// Spawns a background worker thread to load & CPU-prepare the `.map`, 4K textures, `.cld`, and
/// any newly needed enemy species assets for `manifest` without blocking `RedrawRequested` (`SH2-219`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_room_load(
    generation: u64,
    manifest: RoomLoadManifest,
    quality: WorldTextureQuality,
    prefer_sh2ee: bool,
    enable_sh2ee_world_fixes: bool,
    supports_bc: bool,
    needed_enemy_slots: Vec<EnemyAssetSlot>,
    missing_enemy_slots: Vec<EnemyAssetSlot>,
    player_pos_mm: [f32; 3],
) -> PendingRoomLoad {
    let (tx, rx) = mpsc::channel();
    let room_name = manifest.room_id.clone();
    let _ = std::thread::Builder::new()
        .name(format!("sh2-room-load-{room_name}"))
        .spawn(move || {
            let prepared = prepare_room_load_cpu(
                manifest,
                quality,
                prefer_sh2ee,
                enable_sh2ee_world_fixes,
                supports_bc,
                needed_enemy_slots,
                missing_enemy_slots,
                player_pos_mm,
            );
            let _ = tx.send(prepared);
        });
    PendingRoomLoad { generation, rx }
}

/// Computes the initial PS2 `2×2` outdoor neighbor block requests excluding `primary_block_no`
/// (`SLUS_202.28` `loadBgAll_PrepareAround` `0x002715d0` / `loadBgAll_ExecLoadRequestOutdoor2x2`
/// `0x00271310`, `SH2-429`). Always returns `0..=3` neighbor tiles.
pub(crate) fn initial_outdoor_neighbor_tiles(
    stage_id: u16,
    primary_block_no: u16,
    player_pos_mm: [f32; 3],
) -> Vec<(u16, String, String, String)> {
    let Some(area) = OutdoorArea::from_stage_id(stage_id) else {
        return Vec::new();
    };
    let mut streamer =
        OutdoorTileStreamer::new(sh2_core::config::OutdoorStreamingMode::ClassicPs2LoadBg2x2);
    let plan = streamer.plan(stage_id, player_pos_mm[0], player_pos_mm[2]);
    plan.desired_blocks
        .into_iter()
        .filter(|&block_no| block_no != primary_block_no)
        .map(|block_no| {
            let tile_name = format!("{}{:02}", area.prefix(), block_no);
            let map_rel = area.map_rel_path(block_no);
            let cld_rel = area.cld_rel_path(block_no);
            (block_no, tile_name, map_rel, cld_rel)
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn prepare_room_load_cpu(
    manifest: RoomLoadManifest,
    quality: WorldTextureQuality,
    prefer_sh2ee: bool,
    enable_sh2ee_world_fixes: bool,
    supports_bc: bool,
    needed_enemy_slots: Vec<EnemyAssetSlot>,
    missing_enemy_slots: Vec<EnemyAssetSlot>,
    player_pos_mm: [f32; 3],
) -> PreparedRoomLoad {
    let resolver = sh2_assets::AssetPathResolver::resolve();

    let mut prepared_map = None;
    let mut companion_maps = Vec::new();
    let mut fallback_map = None;
    if let Some(active_map) = load_map_for_quality_from_roots_with_fixes(
        &manifest.map_rel_path,
        &manifest.room_id,
        quality,
        enable_sh2ee_world_fixes,
    ) {
        if !manifest.is_outdoor {
            for comp in load_indoor_companion_maps_for_quality_with_fixes(
                &active_map,
                &manifest.map_rel_path,
                &manifest.room_id,
                quality,
                enable_sh2ee_world_fixes,
            ) {
                companion_maps.push(PreparedMapAssets::prepare_cpu(comp, quality, supports_bc));
            }
        }
        prepared_map = Some(PreparedMapAssets::prepare_cpu(
            active_map,
            quality,
            supports_bc,
        ));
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

    let parsed_cld = resolver
        .resolve_file(&manifest.cld_rel_path)
        .and_then(|p| std::fs::read(&p).ok())
        .and_then(|bytes| parse_cld(&bytes).ok());

    let prepared_enemies_mutex = std::sync::Mutex::new(Vec::new());
    let neighbor_tiles_mutex = std::sync::Mutex::new(Vec::new());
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
    std::thread::scope(|scope| {
        for (block_no, tile_name, map_rel, cld_rel) in &neighbor_specs {
            let block_no = *block_no;
            let out_ref = &neighbor_tiles_mutex;
            let resolver_ref = &resolver;
            scope.spawn(move || {
                let Some(tile_map) = load_map_for_quality_from_roots_with_fixes(
                    map_rel,
                    tile_name,
                    quality,
                    enable_sh2ee_world_fixes,
                ) else {
                    return;
                };
                let prep_tile = PreparedMapAssets::prepare_cpu(tile_map, quality, supports_bc);
                let tile_cld = resolver_ref
                    .resolve_file(cld_rel)
                    .and_then(|p| std::fs::read(&p).ok())
                    .and_then(|bytes| parse_cld(&bytes).ok());
                if let Ok(mut guard) = out_ref.lock() {
                    guard.push((block_no, prep_tile, tile_cld));
                }
            });
        }
        for slot in &missing_enemy_slots {
            let slot = *slot;
            let out_ref = &prepared_enemies_mutex;
            scope.spawn(move || {
                let (name, mdl_paths, anm_paths) = slot.asset_spec();
                if let Some(asset) =
                    prepare_character_asset_cpu(name, mdl_paths, anm_paths, quality, supports_bc)
                {
                    if let Ok(mut guard) = out_ref.lock() {
                        guard.push((slot, asset));
                    }
                }
            });
        }
    });
    let mut neighbor_outdoor_tiles = neighbor_tiles_mutex.into_inner().unwrap_or_default();
    neighbor_outdoor_tiles.sort_by_key(|(block_no, _, _)| *block_no);
    let prepared_enemies = prepared_enemies_mutex.into_inner().unwrap_or_default();

    PreparedRoomLoad {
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
        prepared_enemies,
    }
}

/// Applies a completed [`PreparedRoomLoad`] to [`AppState`] on the main thread (fast GPU uploads
/// and state synchronization only) (`SH2-219`).
pub(crate) fn apply_prepared_room_load(
    state: &mut AppState,
    prepared: PreparedRoomLoad,
) -> Option<(sh2_core::world::OutdoorArea, u16)> {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let manifest = &prepared.manifest;
    let active_tex_quality = prepared.quality;

    if u32::from(manifest.stage_id) != state.bgm_manager.stage_id {
        state.se_pool.reset();
        state.sync_james_stage_gameplay_model(manifest.stage_id);
    }

    if let Some(prep_map) = prepared.prepared_map {
        let active_assets = prep_map.upload_to_gpu(&state.render_ctx);
        state.gpu_map = active_assets.gpu_map;
        state.map_texture_bind_groups = active_assets.texture_bind_groups;
        state.companion_gpu_maps = prepared
            .companion_maps
            .into_iter()
            .map(|c| {
                let uploaded = c.upload_to_gpu(&state.render_ctx);
                (uploaded.gpu_map, uploaded.texture_bind_groups)
            })
            .collect();

        let video = &state.menu_ctrl.options_menu.original_config.video;
        let enable_sh2ee_world_fixes = state
            .menu_ctrl
            .options_menu
            .original_config
            .game
            .enable_sh2ee_world_fixes;
        state.fog_uniforms = fog_for_campaign_manifest(
            manifest,
            video.fog_quality,
            video.volumetric_light,
            enable_sh2ee_world_fixes,
        );
        tracing::info!(
            "[Campaign] Finalized async Stage {} '{}' ({}, tier={:?}, enemies={}, pickups={})",
            manifest.stage_id,
            manifest.stage_name,
            manifest.map_rel_path,
            active_tex_quality,
            manifest.enemy_spawns.len(),
            manifest.room_pickups.len()
        );
    } else if let Some((fb_prep, fb_fog)) = prepared.fallback_map {
        let fb_assets = fb_prep.upload_to_gpu(&state.render_ctx);
        state.gpu_map = fb_assets.gpu_map;
        state.map_texture_bind_groups = fb_assets.texture_bind_groups;
        state.companion_gpu_maps.clear();
        state.fog_uniforms = fb_fog;
    }

    state.sim_core.collision = prepared
        .parsed_cld
        .as_ref()
        .map(CollisionWorld::from_cld)
        .unwrap_or_else(|| find_cld_file_for_room(fallback_test_room_for_stage(manifest.stage_id)));
    // `SLUS_202.28` `connectRoomInit` (`0x0020be10`): snap player Y onto the freshly loaded `.cld`
    // floor before finalizing camera init so multi-floor rooms (e.g. `ap10` 2F at `-1610 mm`)
    // never start on a 1F `.cam` record and pan upward on tick 1 (`SH2-365`).
    state
        .sim_core
        .ground_player_and_reset_cameras_on_room_load();

    let seeded_outdoor_block = if manifest.is_outdoor {
        if let Some(area) = sh2_core::world::OutdoorArea::from_stage_id(manifest.stage_id) {
            let block_no =
                sh2_renderer::GpuMap::parse_base_room_id_from_map_name(&manifest.room_id);
            let tile_cld = prepared.parsed_cld.as_ref().map(CollisionWorld::from_cld);
            let quality_changed = state.outdoor_tile_pool.set_texture_quality_with_fixes(
                active_tex_quality,
                prepared.enable_sh2ee_world_fixes,
            );
            // Transfer ownership of the starting outdoor tile into `outdoor_tile_pool` and
            // release `AppState`'s strong refs so its VRAM is freed once evicted (`SH2-225`).
            let tile_gpu_map = std::mem::replace(
                &mut state.gpu_map,
                std::sync::Arc::new(sh2_renderer::GpuMap::empty()),
            );
            let tile_bind_groups = std::mem::take(&mut state.map_texture_bind_groups);
            state.outdoor_tile_pool.seed_tile(
                area,
                block_no,
                tile_gpu_map,
                tile_bind_groups,
                tile_cld,
            );
            let mut seeded_blocks = vec![block_no];
            for (nbr_block, nbr_prep, nbr_cld) in prepared.neighbor_outdoor_tiles {
                let uploaded = nbr_prep.upload_to_gpu(&state.render_ctx);
                let nbr_collision = nbr_cld.as_ref().map(CollisionWorld::from_cld);
                state.outdoor_tile_pool.seed_tile(
                    area,
                    nbr_block,
                    uploaded.gpu_map,
                    uploaded.texture_bind_groups,
                    nbr_collision,
                );
                seeded_blocks.push(nbr_block);
            }
            if let Some(merged_collision) = state.outdoor_tile_pool.take_merged_collision_if_dirty()
            {
                state.sim_core.collision = merged_collision;
            }
            Some((area, seeded_blocks, quality_changed))
        } else {
            state.outdoor_tile_pool.clear();
            None
        }
    } else {
        state.outdoor_tile_pool.clear();
        None
    };

    state.render_ctx.update_fog(&state.fog_uniforms);
    state.active_maria = state.sim_core.scenario.character == PlayableCharacter::Maria;

    let ai_diff = state.sim_core.scenario.action_difficulty.into();
    let player_pos = state.sim_core.scenario.player_position;
    let room_name = if manifest.is_outdoor {
        0
    } else {
        sh2_core::campaign::room_name::room_name_for_stage_pos(
            manifest.stage_id,
            player_pos.to_array(),
        )
    };
    let spawn_ctx = sh2_core::ai::spawn::EnemySpawnConditionContext::from_flags(
        ai_diff,
        &state.sim_core.scenario.flags,
    )
    .with_player_x(player_pos.x)
    .with_room_name(room_name)
    .with_inventory(&state.sim_core.scenario.inventory_mgr);
    state.combat_arena.ai.is_outdoor = manifest.is_outdoor;
    state.combat_arena.ai.spawn_from_manifest_with_context(
        &manifest.enemy_spawns,
        manifest.stage_id,
        &spawn_ctx,
    );

    state
        .enemy_assets
        .retain_only_slots(&prepared.needed_enemy_slots);
    for (slot, prep_enemy) in prepared.prepared_enemies {
        let uploaded = prep_enemy.upload_to_gpu(&state.render_ctx);
        state.enemy_assets.insert_loaded_slot(slot, uploaded);
    }

    state.active_map_source = ActiveMapSource::Campaign;
    state.cutaway_cache.clear();
    state.native_cutaway_surface = None;
    let ps2_room_id = sh2_core::fog::room_id_from_stage_code(&manifest.room_id);
    crate::rooms::sh2ee_glb_hooks::preload_room_glb_models(
        state,
        &resolver,
        ps2_room_id,
        sh2_core::DOG_ROOM_PRELOAD_EVENT_INDEX,
    );

    let prev_room_id = state
        .campaign_loaded_room
        .as_ref()
        .map(|(m, _)| m.room_id.clone())
        .unwrap_or_default();
    state.campaign_loaded_room = Some((manifest.clone(), active_tex_quality));
    state.campaign_messages.clear_active();
    let language = state.menu_ctrl.committed_config().game.language;
    state.campaign_messages.ensure_tables_loaded(
        manifest.stage_id,
        prepared.prefer_sh2ee,
        language,
    );
    crate::audio_dispatch::sync_se_pool_3d_bank(state);

    let persistent_blood = state
        .menu_ctrl
        .options_menu
        .original_config
        .game
        .enable_persistent_blood_decals;
    state
        .blood_system
        .on_room_change(&prev_room_id, &manifest.room_id, persistent_blood);
    state.rain_system.clear();
    state.glass_system.clear();
    state.dust_system.clear();
    state.vfx.clear_room_vfx();
    state.render_ctx.disable_boatmask();

    if let Some(ref mut ls) = state.loading_screen {
        ls.mark_completed();
    }
    if let Some(ref mut orch) = state.campaign_orchestrator {
        if let Some((area, ref seeded_blocks, quality_changed)) = seeded_outdoor_block {
            if quality_changed {
                orch.outdoor_streamer.reset();
            }
            for &b in seeded_blocks {
                orch.outdoor_streamer.mark_resident_for_area(area, b);
            }
        } else {
            // Keep `OutdoorTileStreamer` in lockstep with `outdoor_tile_pool.clear()` above
            // (`SLUS_202.28` `loadBg2x2_CleanupNonRequest` `0x0026fd90` / `sh2pc.exe`
            // `FUN_00513440` `0x00513440`) so returning from an indoor room never retains stale
            // outdoor residency (`SH2-314`).
            orch.outdoor_streamer.reset();
        }
        orch.notify_room_assets_loaded();
    }
    #[cfg(feature = "dev-tools")]
    crate::qa_tour_hud::apply_pending_post_room_load(state);
    state.last_frame = std::time::Instant::now();
    seeded_outdoor_block.and_then(|(area, blocks, _)| blocks.first().copied().map(|b| (area, b)))
}

fn fallback_test_room_for_stage(stage_id: u16) -> TestRoomKind {
    match stage_id {
        2 => TestRoomKind::RestroomStart,
        3 => TestRoomKind::ObservationDeck,
        _ => TestRoomKind::HotelBoilerRoom,
    }
}

#[cfg(test)]
mod tests {
    use super::initial_outdoor_neighbor_tiles;

    #[test]
    fn sh2_429_cc76_preloads_cc77_neighbor_during_async_stage_entry() {
        let neighbors = initial_outdoor_neighbor_tiles(14, 76, [79_550.05, 0.0, -60_002.504]);
        assert!(
            neighbors.iter().any(|(b, ..)| *b == 77),
            "expected cc77 to preload with cc76 at spawn (2.5 mm from border), got {neighbors:?}"
        );
        assert!(!neighbors.iter().any(|(b, ..)| *b == 76));
    }

    #[test]
    fn sh2_429_indoor_stage_returns_no_outdoor_neighbors() {
        assert!(initial_outdoor_neighbor_tiles(10, 92, [100_243.3, -10.0, -58_899.3]).is_empty());
    }
}
