//! Fast main-thread GPU upload and state synchronization for [`PreparedRoomLoad`] (`SH2-219`, `SH2-456`).

use std::collections::HashMap;
use std::sync::Arc;

use sh2_core::collision::CollisionWorld;
use sh2_core::config::WorldTextureQuality;
use sh2_core::scenario::PlayableCharacter;
use sh2_renderer::{
    classify_map_texture_uv_layout, extract_indoor_area_prefix,
    prepare_4k_map_normal_cpu_for_layout, prepare_map_texture_from_map_tex_with_policy, GpuMap,
    IndoorMapTextureCache, IndoorMapTextureKey, MapCutoutMipPolicy, RenderContext, SeedTileTexture,
};

use crate::assets::{find_cld_file_for_room, MapTierAssets, PreparedMapAssets};
use crate::async_loader::warm_cache::{trim_combined_warm_caches, warm_cache_budget_bytes};
use crate::rooms::campaign_room::loader::fog_for_campaign_manifest;
use crate::state::{ActiveMapSource, AppState};

use super::prepare::fallback_test_room_for_stage;
use super::PreparedRoomLoad;

fn into_seed_tile_textures(
    prep: PreparedMapAssets,
) -> (sh2_assets::formats::map::MapFile, Vec<SeedTileTexture>) {
    let map = prep.map_file;
    let seed_textures = prep
        .prepared_textures
        .into_iter()
        .map(|entry| SeedTileTexture {
            tex_id: entry.tex_id,
            wrap_u: entry.wrap_u,
            wrap_v: entry.wrap_v,
            suppress_normal: entry.uv_layout.suppresses_whole_atlas_normal(),
            diffuse: entry.diffuse,
            normal: entry.normal,
        })
        .collect();
    (map, seed_textures)
}

struct IndoorUploadParams<'a> {
    area_prefix: &'a str,
    quality: WorldTextureQuality,
    enable_sh2ee_world_fixes: bool,
    supports_bc: bool,
    build_contact_bvh: bool,
}

fn upload_prepared_map_with_indoor_cache(
    render_ctx: &RenderContext,
    cache: &mut IndoorMapTextureCache,
    mut prep: PreparedMapAssets,
    params: &IndoorUploadParams<'_>,
) -> (
    MapTierAssets,
    Option<sh2_core::presentation::StaticMapContactBvh>,
) {
    let IndoorUploadParams {
        area_prefix,
        quality,
        enable_sh2ee_world_fixes,
        supports_bc,
        build_contact_bvh,
    } = *params;
    let contact_bvh = build_contact_bvh
        .then(|| sh2_core::presentation::StaticMapContactBvh::from_map(&prep.map_file));
    let gpu_map = Arc::new(GpuMap::from_map(&render_ctx.device, &prep.map_file));
    let mut tex_bg_cache: HashMap<u32, Arc<wgpu::BindGroup>> =
        HashMap::with_capacity(prep.map_file.materials.len());

    // Upload freshly CPU-prepared textures into the bounded indoor cache using precomputed UV layout.
    for entry in &prep.prepared_textures {
        let (wrap_u, wrap_v) = (entry.wrap_u, entry.wrap_v);
        let is_packed_atlas = !wrap_u && !wrap_v;
        let key = IndoorMapTextureKey::new(
            area_prefix,
            entry.tex_id,
            quality,
            enable_sh2ee_world_fixes,
            is_packed_atlas,
        )
        .with_suppress_normal(entry.uv_layout.suppresses_whole_atlas_normal());
        let label = format!(
            "Indoor {} Material {} Texture {}",
            prep.map_file.name, entry.m_idx, entry.tex_id
        );
        let (_, bg) = cache.get_or_upload(
            render_ctx,
            key,
            &entry.diffuse,
            entry.normal.as_ref(),
            wrap_u,
            wrap_v,
            Some(&label),
        );
        tex_bg_cache.insert(entry.tex_id, bg);
    }

    // Resolve any textures whose CPU prep was skipped on a cache-key hit (with safe fallback if
    // LRU evicted the key between worker snapshot and upload).
    let mut fallback_loader = None;
    let unique_tids: Vec<u32> = {
        let mut seen = std::collections::HashSet::new();
        prep.map_file
            .materials
            .iter()
            .map(|m| u32::from(m.texture_id))
            .filter(|&tid| tid != 0 && !tex_bg_cache.contains_key(&tid) && seen.insert(tid))
            .collect()
    };
    for tid in unique_tids {
        let uv_analysis = classify_map_texture_uv_layout(&prep.map_file, tid);
        let (wrap_u, wrap_v) = (uv_analysis.wrap_u, uv_analysis.wrap_v);
        let is_packed_atlas = !wrap_u && !wrap_v;
        let key = IndoorMapTextureKey::new(
            area_prefix,
            tid,
            quality,
            enable_sh2ee_world_fixes,
            is_packed_atlas,
        )
        .with_suppress_normal(uv_analysis.layout.suppresses_whole_atlas_normal());
        let label = format!("Indoor {} Texture {tid}", prep.map_file.name);
        if let Some((_, bg)) = cache.get_if_cached(render_ctx, &key, wrap_u, wrap_v, Some(&label)) {
            tex_bg_cache.insert(tid, bg);
            continue;
        }
        if let Some(raw_tex) = prep.map_file.textures.remove(&tid) {
            let cutout_policy = MapCutoutMipPolicy::for_4k_albedo(quality.uses_4k_albedo());
            if let Some(diffuse) = prepare_map_texture_from_map_tex_with_policy(
                raw_tex,
                supports_bc,
                is_packed_atlas,
                cutout_policy,
            ) {
                let normal = if quality.uses_pbr_normals() {
                    let tl = fallback_loader.get_or_insert_with(|| {
                        let resolver = sh2_assets::AssetPathResolver::resolve();
                        sh2_assets::formats::TextureLoader::new(
                            resolver.data_dir,
                            resolver.sh2e_dir,
                        )
                    });
                    prepare_4k_map_normal_cpu_for_layout(
                        tl,
                        tid,
                        quality.prefers_neural_pbr(),
                        supports_bc,
                        uv_analysis.layout,
                    )
                } else {
                    None
                };
                let (_, bg) = cache.get_or_upload(
                    render_ctx,
                    key,
                    &diffuse,
                    normal.as_ref(),
                    wrap_u,
                    wrap_v,
                    Some(&label),
                );
                tex_bg_cache.insert(tid, bg);
            }
        }
    }

    let mut texture_bind_groups = Vec::with_capacity(prep.map_file.materials.len());
    for mat in &prep.map_file.materials {
        let tid = u32::from(mat.texture_id);
        if let Some(bg) = tex_bg_cache.get(&tid) {
            texture_bind_groups.push(Arc::clone(bg));
        } else {
            texture_bind_groups.push(Arc::clone(&render_ctx.default_texture_bind_group));
        }
    }
    (
        MapTierAssets {
            gpu_map,
            texture_bind_groups,
        },
        contact_bvh,
    )
}

/// Applies a completed [`PreparedRoomLoad`] to [`AppState`] on the main thread (`SH2-219`, `SH2-456`).
pub(crate) fn apply_prepared_room_load(
    state: &mut AppState,
    prepared: PreparedRoomLoad,
) -> Option<(sh2_core::world::OutdoorArea, u16)> {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let manifest = &prepared.manifest;
    let active_tex_quality = prepared.quality;
    let low_ram = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .handheld_low_ram_mode;
    let warm_budget = warm_cache_budget_bytes(low_ram);
    let supports_bc = state.render_ctx.supports_bc_compression();
    // Discard any stale preloaded targets from the previous room (`SH2-456`) and clear any
    // interrupted seamless doorway cross-fade (`SH2-515`) so it never bleeds into a new load.
    state.async_loader.room_preloader.cancel_and_clear();
    state.seamless_door.clear(&state.render_ctx);

    // Ensure warm caches align with the incoming room's policy/budget before promoting or storing.
    state.campaign_pickups.set_warm_policy_and_budget(
        active_tex_quality,
        prepared.enable_sh2ee_world_fixes,
        warm_budget,
    );
    state.campaign_stage_props.set_warm_policy_and_budget(
        active_tex_quality,
        prepared.enable_sh2ee_world_fixes,
        warm_budget,
    );
    state.campaign_stage_models.set_warm_policy_and_budget(
        active_tex_quality,
        prepared.enable_sh2ee_world_fixes,
        warm_budget,
    );
    state.enemy_assets.set_warm_policy_and_budget(
        active_tex_quality,
        prepared.enable_sh2ee_world_fixes,
        warm_budget,
    );
    state
        .async_loader
        .indoor_tex_cache
        .set_budget_bytes(warm_budget);

    if u32::from(manifest.stage_id) != state.bgm_manager.stage_id {
        state.se_pool.reset();
        state.sync_james_stage_gameplay_model(manifest.stage_id);
    }

    let build_contact_bvh = !manifest.is_outdoor
        && sh2_core::presentation::needs_static_contact_bvh(
            &state.menu_ctrl.options_menu.original_config.game,
        );
    if manifest.is_outdoor || !build_contact_bvh {
        state.static_contact_bvh = None;
        state.companion_contact_bvhs.clear();
    }
    state.active_map_visibility_filter = None;
    state.last_map_geo_vis_key = None;
    state.clear_enemy_post_pose_caches();
    // Defer outdoor primary tile registration into `seed_prepared_tile` below so `OutdoorTextureCache`
    // owns and deduplicates all initial `2×2` outdoor tile textures immediately (`SH2-456`).
    let mut deferred_outdoor_primary: Option<PreparedMapAssets> = None;
    if let Some(prep_map) = prepared.prepared_map {
        if manifest.is_outdoor {
            state.companion_gpu_maps.clear();
            state.static_contact_bvh = None;
            state.companion_contact_bvhs.clear();
            deferred_outdoor_primary = Some(prep_map);
        } else {
            let area_prefix = extract_indoor_area_prefix(&manifest.room_id);
            let upload_params = IndoorUploadParams {
                area_prefix: &area_prefix,
                quality: active_tex_quality,
                enable_sh2ee_world_fixes: prepared.enable_sh2ee_world_fixes,
                supports_bc,
                build_contact_bvh,
            };
            let (active_assets, primary_bvh) = upload_prepared_map_with_indoor_cache(
                &state.render_ctx,
                &mut state.async_loader.indoor_tex_cache,
                prep_map,
                &upload_params,
            );
            state.gpu_map = active_assets.gpu_map;
            state.map_texture_bind_groups = active_assets.texture_bind_groups;
            state.static_contact_bvh = primary_bvh;
            state.companion_contact_bvhs.clear();
            state.companion_gpu_maps = prepared
                .companion_maps
                .into_iter()
                .map(|c| {
                    let (uploaded, comp_bvh) = upload_prepared_map_with_indoor_cache(
                        &state.render_ctx,
                        &mut state.async_loader.indoor_tex_cache,
                        c,
                        &upload_params,
                    );
                    if let Some(bvh) = comp_bvh {
                        state.companion_contact_bvhs.push(bvh);
                    }
                    (uploaded.gpu_map, uploaded.texture_bind_groups)
                })
                .collect();
        }

        let video = &state.menu_ctrl.options_menu.original_config.video;
        let enable_sh2ee_world_fixes = state
            .menu_ctrl
            .options_menu
            .original_config
            .game
            .enable_sh2ee_world_fixes;
        state.fog_uniforms =
            fog_for_campaign_manifest(manifest, video.fog_quality, false, enable_sh2ee_world_fixes);
        tracing::info!(
            "[Campaign] Finalized async Stage {} '{}' ({}, tier={:?}, enemies={}, pickups={}, props_prepped={}, pickups_prepped={}, npcs_prepped={}, stagemdl_prepped={})",
            manifest.stage_id,
            manifest.stage_name,
            manifest.map_rel_path,
            active_tex_quality,
            manifest.enemy_spawns.len(),
            manifest.room_pickups.len(),
            prepared.prepared_props.len(),
            prepared.prepared_pickups.len(),
            prepared.prepared_npcs.len(),
            prepared.prepared_stage_models.len(),
        );
    } else if let Some((fb_prep, fb_fog)) = prepared.fallback_map {
        state.static_contact_bvh = build_contact_bvh
            .then(|| sh2_core::presentation::StaticMapContactBvh::from_map(&fb_prep.map_file));
        let fb_assets = fb_prep.upload_to_gpu(&state.render_ctx);
        state.gpu_map = fb_assets.gpu_map;
        state.map_texture_bind_groups = fb_assets.texture_bind_groups;
        state.companion_gpu_maps.clear();
        state.companion_contact_bvhs.clear();
        state.fog_uniforms = fb_fog;
    }

    state.sim_core.collision = prepared
        .parsed_cld
        .as_ref()
        .map(CollisionWorld::from_cld)
        .unwrap_or_else(|| find_cld_file_for_room(fallback_test_room_for_stage(manifest.stage_id)));
    // `SLUS_202.28` `connectRoomInit` (`0x0020be10`): snap player Y onto the freshly loaded `.cld`
    // floor before finalizing camera init (`SH2-365`).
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
            state.gpu_map = Arc::new(GpuMap::empty());
            state.map_texture_bind_groups.clear();
            let mut seeded_blocks = Vec::new();
            if let Some(primary_prep) = deferred_outdoor_primary {
                let (map, seed_textures) = into_seed_tile_textures(primary_prep);
                let tile_gpu_map = Arc::new(GpuMap::from_map(&state.render_ctx.device, &map));
                state.outdoor_tile_pool.seed_prepared_tile(
                    &state.render_ctx,
                    area,
                    block_no,
                    tile_gpu_map,
                    map,
                    seed_textures,
                    tile_cld,
                );
                seeded_blocks.push(block_no);
            }
            for (nbr_block, nbr_prep, nbr_cld) in prepared.neighbor_outdoor_tiles {
                let (nbr_map, nbr_seed_textures) = into_seed_tile_textures(nbr_prep);
                let nbr_gpu_map = Arc::new(GpuMap::from_map(&state.render_ctx.device, &nbr_map));
                let nbr_collision = nbr_cld.as_ref().map(CollisionWorld::from_cld);
                state.outdoor_tile_pool.seed_prepared_tile(
                    &state.render_ctx,
                    area,
                    nbr_block,
                    nbr_gpu_map,
                    nbr_map,
                    nbr_seed_textures,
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

    // Trim stale previous-room warm entries FIRST, then install the incoming room's freshly
    // uploaded assets directly into active `shared_assets` so they can never be evicted or dropped
    // before frame 1 even under `handheld_low_ram_mode` (64 MiB) (`SH2-456`).
    trim_combined_warm_caches(
        warm_budget,
        &mut state.campaign_pickups,
        &mut state.campaign_stage_props,
        &mut state.campaign_stage_models,
        &mut state.enemy_assets,
    );
    state
        .enemy_assets
        .retain_only_slots(&prepared.needed_enemy_slots);
    for (slot, prep_enemy) in prepared.prepared_enemies {
        let uploaded = prep_enemy.upload_to_gpu(&state.render_ctx);
        state.enemy_assets.insert_loaded_slot(slot, uploaded);
    }
    for (kind, anm_rel_path, prep_npc) in prepared.prepared_npcs {
        let uploaded = prep_npc.upload_to_gpu(&state.render_ctx);
        state
            .campaign_npcs
            .insert_loaded_npc(kind, anm_rel_path, uploaded);
    }
    for (kind, prep_prop) in prepared.prepared_props {
        let uploaded = prep_prop.upload_to_gpu(&state.render_ctx);
        state
            .campaign_stage_props
            .insert_active_preloaded_asset(kind, uploaded);
    }
    for (kind, prep_sm) in prepared.prepared_stage_models {
        let uploaded = prep_sm.upload_to_gpu(&state.render_ctx);
        state
            .campaign_stage_models
            .insert_active_preloaded_asset(kind, uploaded);
    }
    for (chr_id, prep_pickup) in prepared.prepared_pickups {
        let uploaded = prep_pickup.upload_to_gpu(&state.render_ctx);
        state
            .campaign_pickups
            .insert_active_preloaded_asset(chr_id, uploaded);
    }
    if !state.active_maria && state.companion_maria.is_none() {
        if let Some(prep_maria) = prepared.prepared_companion_maria {
            state.companion_maria = Some(prep_maria.upload_to_gpu(&state.render_ctx));
        }
    }
    if manifest.stage_id == sh2_core::campaign::STAGE_LAKE_ID && state.campaign_boat_asset.is_none()
    {
        if let Some(prep_boat) = prepared.prepared_boat {
            state.campaign_boat_asset = Some(prep_boat.upload_to_gpu(&state.render_ctx));
        }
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
    state.hp170_rain_ramp_secs = 0.0;
    // Stage 22 `EvInit` (`sh2pc.exe` `0x0058bdc0..0x0058bde9`): Room `0x49` (`hp170`, Otherworld
    // 1F Garden) immediately spawns `32` (`0x20`) rain particles via `FUN_004ee9a0(0x20, 0)` when
    // `flag(216)` (courtyard rain already seen) or `flag(214)` (`go_to_ura_b` done) is set.
    if manifest.stage_id == 22
        && (room_name == 0x49 || manifest.room_id.eq_ignore_ascii_case("hp170"))
        && (state.sim_core.scenario.has_flag(216) || state.sim_core.scenario.has_flag(214))
    {
        let cam_eye = state.sim_core.active_camera_eye(1.0);
        let player_yaw = state.sim_core.scenario.player_yaw;
        state.rain_system.spawn_around_yaw(
            cam_eye,
            player_yaw,
            crate::rooms::combat_arena::render::weather_fx::STG22_GARDEN_RAIN_PARTICLE_COUNT,
            &mut state.fx_rng,
        );
    }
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
            orch.outdoor_streamer.reset();
        }
        orch.notify_room_assets_loaded();
    }
    #[cfg(feature = "dev-tools")]
    crate::qa_tour_hud::apply_pending_post_room_load(state);
    state.last_frame = std::time::Instant::now();
    seeded_outdoor_block.and_then(|(area, blocks, _)| blocks.first().copied().map(|b| (area, b)))
}
