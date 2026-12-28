//! Effect dispatch from [`sh2_core::campaign::CampaignEffects`] into `AppState` (async room/FMV/cutscene
//! loads, outdoor tile streaming, NPC/prop/pickup caches, scripted enemy spawns, and audio).

use crate::assets::EnemyAssetSlot;
use crate::rooms::fmv_player::lookup_retail_fmv_meta;
use crate::state::AppState;
use sh2_core::campaign::CampaignEffects;
use sh2_core::cutscene::{
    drama_demo_catalog_get, drama_demo_catalog_len, drama_demo_catalog_position_by_id,
    drama_demo_catalog_position_for_stage,
};
use sh2_ui::menu::TitlePhase;
use sh2_ui::LoadingScreen;

use super::CampaignRoomController;

impl CampaignRoomController {
    pub(crate) fn apply_effects(state: &mut AppState, effects: CampaignEffects) -> bool {
        let mut performed_sync_load = false;
        if let Some(ref label) = effects.show_loading_screen {
            state.loading_screen =
                LoadingScreen::from_config(label, &state.menu_ctrl.options_menu.original_config);
        }

        let prefer_sh2ee = state
            .menu_ctrl
            .options_menu
            .original_config
            .video
            .texture_quality
            != sh2_core::config::WorldTextureQuality::OriginalPs2;
        let enable_sh2ee_world_fixes = state.configured_sh2ee_world_fixes();

        if let Some(ref manifest) = effects.load_room {
            // Offload heavy `.map` / 4K texture / `.cld` / enemy CPU preparation to a background
            // worker thread so `RedrawRequested` keeps pumping events without OS ANR freezes
            // (`SH2-219`, Bug #10).
            let active_tex_quality = state.target_texture_quality();
            if let Some(prewarm) = state.async_loader.prewarm_room.take() {
                if prewarm.stage_id == manifest.stage_id
                    && prewarm.room_id == manifest.room_id
                    && prewarm.quality == active_tex_quality
                    && (active_tex_quality != sh2_core::config::WorldTextureQuality::OriginalPs2
                        || prewarm.enable_sh2ee_world_fixes == enable_sh2ee_world_fixes)
                {
                    state.async_loader.pending_room = Some(prewarm.pending);
                }
            }
            if state.async_loader.pending_room.is_none() {
                let supports_bc = state.render_ctx.supports_bc_compression();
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
                let mut needed_slots = Vec::new();
                for spawn in &manifest.enemy_spawns {
                    if !sh2_core::ai::spawn::enemy_entry_check(manifest.stage_id, spawn, &spawn_ctx)
                    {
                        continue;
                    }
                    if let Some((species, _)) =
                        sh2_core::ai::spawn::EnemySpawnVariant::from_kind_and_status(
                            spawn.kind,
                            spawn.status,
                        )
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
                    .filter(|&slot| !state.enemy_assets.has_loaded_slot(slot))
                    .collect();
                let gen = state.async_loader.next_generation();
                state.async_loader.pending_room = Some(crate::async_loader::spawn_room_load(
                    gen,
                    manifest.clone(),
                    active_tex_quality,
                    prefer_sh2ee,
                    enable_sh2ee_world_fixes,
                    supports_bc,
                    needed_slots,
                    missing_slots,
                    player_pos.to_array(),
                ));
            }
        }

        if let Some(ref plan) = effects.outdoor_plan {
            let _ = state.outdoor_tile_pool.apply_plan(plan);
            if let Some(ref mut orch) = state.campaign_orchestrator {
                for &evicted in &plan.evict_blocks {
                    orch.outdoor_streamer.mark_evicted(evicted);
                }
            }
        }

        if effects.hide_loading_screen {
            state.loading_screen = None;
        }

        let stage_id = state.sim_core.scenario.current_stage;
        let prog_running = state.sim_core.scenario.prog_runner.is_running();
        let language = state.menu_ctrl.committed_config().game.language;
        state.campaign_messages.apply_effects_with_language(
            stage_id,
            prefer_sh2ee,
            language,
            effects.stage_message,
            effects.common_message,
            &effects.message_var_slots,
            effects.clear_message,
            prog_running,
        );

        let _ = effects.bgm_stage_id;

        // Sync live campaign NPCs (`EvRoomInit` `CharaSet` `0x0048f810`, e.g. Angela `0x0107`
        // in Stage 4 Graveyard `SH2-198`) and `Model_List` 3D props (`ConnectCharaWorkAdminOut`
        // `0x001cafe0`) into the GPU asset cache. Record any synchronous first-time disk loads in
        // `performed_sync_load` so `shSetDFZero` (`SLUS_202.28` `0x00220220`) resets `last_frame`.
        let active_tex_quality = state.target_texture_quality();
        performed_sync_load |= state.campaign_npcs.sync_active_npcs(
            &state.render_ctx,
            &effects.active_npcs,
            active_tex_quality,
        );
        performed_sync_load |= state.campaign_stage_props.sync_active_props(
            &state.render_ctx,
            &effects.active_stage_props,
            active_tex_quality,
        );
        // Exclude any `StageModelInstance` whose `model_kind_id` is already owned by
        // `effects.active_npcs` (e.g. Stage 20 Maria Resting Room S3 `0x0106`, where
        // `campaign_npcs` renders her `0x0d49` pose and casts her `.kg1` shadow volume)
        // so the model is never double-rendered (`SH2-395`).
        let deduped_stage_models: Vec<_> = effects
            .active_stage_models
            .iter()
            .filter(|m| {
                !effects
                    .active_npcs
                    .iter()
                    .any(|npc| npc.chara_kind == m.model_kind_id)
            })
            .cloned()
            .collect();
        performed_sync_load |= state.campaign_stage_models.sync_active_models(
            &state.render_ctx,
            &deduped_stage_models,
            active_tex_quality,
        );
        performed_sync_load |= state.campaign_pickups.sync_active_pickups(
            &state.render_ctx,
            &effects.active_room_pickups,
            active_tex_quality,
        );
        // Apply unified per-frame `.map` display-control visibility filter (`stageparts` +
        // Act 1 `door_overrides` + `horror_triggers` `model_states`) and dynamic room fake-spot.
        state
            .render_ctx
            .set_map_visibility_filter(effects.map_visibility_filter.clone());
        state
            .render_ctx
            .set_room_translations(&effects.room_translations);
        state.campaign_room_fake_spot = effects.room_fake_spot;

        // Sync live Maria companion (`MariaInitOnConnect` `SLUS_202.28` `0x00227e30`, `flag(15)`).
        if let Some(sync_cmd) = effects.maria_connect_sync {
            match sync_cmd {
                sh2_core::campaign::MariaConnectSync::SpawnOrTeleport {
                    james_pos,
                    james_yaw,
                } => {
                    state
                        .combat_arena
                        .ai
                        .maria
                        .teleport_on_room_connect(glam::Vec3::from_array(james_pos), james_yaw);
                }
                sh2_core::campaign::MariaConnectSync::Despawn => {
                    state.combat_arena.ai.maria.reset();
                }
            }
        } else {
            let is_main = state.sim_core.scenario.scenario
                == sh2_core::scenario::ScenarioKind::LetterFromSilentHeaven;
            let should_follow = is_main && state.sim_core.scenario.flags.get(15);
            if should_follow && !state.combat_arena.ai.maria.is_present {
                state.combat_arena.ai.maria.teleport_on_room_connect(
                    state.sim_core.scenario.player_position,
                    state.sim_core.scenario.player_yaw,
                );
            } else if !should_follow && state.combat_arena.ai.maria.is_present {
                state.combat_arena.ai.maria.reset();
            }
        }
        if !state.active_maria && state.combat_arena.ai.maria.is_present {
            if state.companion_maria.is_none() {
                state.companion_maria = crate::assets::load_character_asset(
                    &state.render_ctx,
                    "Maria Companion",
                    &["data/chr/mar/lll_mar.mdl", "data/chr/mar/hhh_mar.mdl"],
                    &["data/chr/mar/lll_mar.anm", "data/chr/mar/p_hhh_mar.anm"],
                    active_tex_quality,
                );
                performed_sync_load = true;
            }
        } else {
            // Reclaim Maria companion GPU buffers/textures once she despawns or becomes playable (`SH2-294`).
            state.companion_maria = None;
        }

        // Non-blocking ambient voice + 30 Hz subtitle stream (`FUN_004a02c0`, e.g. Stage 44 `ru69`).
        if let Some(cmd) = effects.ambient_voice_stream {
            performed_sync_load |=
                crate::rooms::campaign_room::ambient_voice::CampaignAmbientVoiceState::start(
                    state, cmd,
                );
        } else if effects.stop_ambient_voice {
            crate::rooms::campaign_room::ambient_voice::CampaignAmbientVoiceState::stop(state);
        }

        // Sync Stage 38 Toluca Lake rowboat render state & lazy-load `boat.mdl` + `boat.anm`.
        state.campaign_boat_render = effects.boat_state;
        if effects.boat_state.is_some() {
            performed_sync_load |= super::boat::ensure_campaign_boat_assets_loaded(state);
        } else if stage_id != sh2_core::campaign::STAGE_LAKE_ID {
            // Reclaim rowboat GPU mesh/textures once outside Stage 38 while avoiding reload
            // stutter across transient Stage 38 menus or cutscenes (`SH2-294`).
            state.campaign_boat_asset = None;
        }

        // Re-evaluate flag-gated manifest enemy spawns mid-stage (`ConnectCharaWorkAdminOut`
        // `0x001cafe0` / `sh2pc.exe` `0x0059dbf3..0x0059dc02`, e.g. Stage 5 `flag(43)` unlocking
        // the 57 daytime Town East street enemies after exiting the Vachss Rd tunnel).
        if let Some((manifest, _)) = state.campaign_loaded_room.as_ref() {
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
            let newly_spawned = state.combat_arena.ai.sync_manifest_spawns_with_context(
                &manifest.enemy_spawns,
                manifest.stage_id,
                &spawn_ctx,
            );
            for species in newly_spawned {
                let _ = state.ensure_enemy_asset_for_species_mut(species, false);
                performed_sync_load = true;
            }
        }

        // Apply post-cutscene weapon auto-equip (e.g. Stage 5 `ev_prog[5]` `0x0059d8c2`:
        // `mov byte ptr [0x01f7a809], 0x0d` auto-equips Wooden Plank).
        if let Some(grip) = effects.equip_weapon {
            state.combat_arena.player.weapon = grip;
            let _ = state.ensure_james_weapon_asset_mut(grip);
            if state.active_maria {
                let _ = state
                    .ensure_maria_anm_path(sh2_core::animation::maria_weapon_anm_rel_path(grip));
            } else {
                let _ = state
                    .ensure_james_anm_path(sh2_core::animation::james_weapon_anm_rel_path(grip));
            }
        }

        // Apply scripted mid-room enemy despawns (`shCharacter_Manage_Delete` `0x001c6610` /
        // `sh2pc.exe` `FUN_0053a700`, e.g. Stage 5 `ev_prog[3]` step `0x0d` `0x0059d69b`:
        // `FUN_0053a700(0, 0x200, 0)`).
        for despawn in &effects.scripted_enemy_despawns {
            state.combat_arena.ai.apply_scripted_enemy_despawn(despawn);
        }
        if let Some(dmg) = effects.scripted_player_damage {
            super::player_damage::apply_scripted_player_damage(state, dmg);
        }

        // Apply scripted mid-room enemy spawns/replacements (e.g. Stage 5 `ev_prog[3]` `0x0059d4e3`
        // `FUN_0048f810(0x200, 0, 0x8e6bb0, &zero, 0x11)` and `ev_prog[5]` `0x0059d939`
        // `FUN_0048f890(0x200, 4, 0, 0x8e6c28, 0x8e6c38, 0x10)` First Lying Figure).
        if let Some((kind, arg)) = effects.enemy_wake_kind {
            state.combat_arena.ai.apply_enemy_wake_kind(kind, arg);
        }
        for spawn in &effects.scripted_enemy_spawns {
            state.combat_arena.ai.apply_scripted_enemy_spawn(spawn);
            if let Some((species, _)) = sh2_core::ai::spawn::EnemySpawnVariant::from_kind_and_status(
                spawn.kind,
                spawn.sub_type,
            ) {
                let _ = state.ensure_enemy_asset_for_species_mut(species, false);
            }
        }

        // Dispatch 2D looping ambient SEs, live volume updates, stops, 2D one-shots, and 3D positional SFX.
        crate::audio_dispatch::dispatch_campaign_stage_audio(state, &effects);

        if let Some(demo) = effects.start_drama_demo {
            let catalog_idx = demo
                .demo_id
                .and_then(drama_demo_catalog_position_by_id)
                .or_else(|| drama_demo_catalog_position_for_stage(stage_id, demo.demo_no as u16));
            if let Some(catalog_idx) = catalog_idx {
                state.selected_drama_demo_idx = catalog_idx;
                let already_preloaded = state
                    .drama_demo_session
                    .as_ref()
                    .is_some_and(|s| s.catalog_index == catalog_idx);
                if !already_preloaded {
                    // If a background FMV `post_demo` preload for this exact cutscene is already
                    // in-flight, promote it to foreground instead of spawning a duplicate load.
                    let already_in_flight = state
                        .async_loader
                        .pending_cutscene
                        .as_mut()
                        .is_some_and(|pending| {
                            if pending.catalog_index == catalog_idx {
                                pending.is_background_preload = false;
                                true
                            } else {
                                false
                            }
                        });
                    if !already_in_flight {
                        let tex_quality = state.target_texture_quality();
                        let info = drama_demo_catalog_get(catalog_idx % drama_demo_catalog_len())
                            .expect("non-empty drama demo catalog");
                        let skip_stage_map = crate::async_loader::find_resident_cutscene_stage_map(
                            state,
                            info.stage_map_path,
                            tex_quality,
                            enable_sh2ee_world_fixes,
                        )
                        .is_some();
                        let gen = state.async_loader.next_generation();
                        let cfg = state.menu_ctrl.committed_config();
                        let language = cfg.game.language;
                        let cutscene_widescreen = cfg.video.cutscene_widescreen_mode;
                        let cutscene_border = cfg.video.cutscene_border_mode;
                        let viewport_aspect = state.surface_config.width.max(1) as f32
                            / state.surface_config.height.max(1) as f32;
                        state.async_loader.pending_cutscene =
                            Some(crate::async_loader::spawn_drama_demo_load(
                                gen,
                                catalog_idx,
                                viewport_aspect,
                                cutscene_widescreen,
                                cutscene_border,
                                tex_quality,
                                enable_sh2ee_world_fixes,
                                state.bgm_manager.audio_pack_source,
                                language,
                                state.render_ctx.supports_bc_compression(),
                                skip_stage_map,
                                false,
                            ));
                    }
                }
            } else {
                tracing::warn!(
                    "[Campaign] No DRAMA_DEMO_CATALOG entry for demo_no={} (id={:?}); skipping cutscene playback",
                    demo.demo_no,
                    demo.demo_id
                );
                state.drama_demo_session = None;
            }
        }

        if let Some(fmv) = effects.start_fmv {
            // Open the FMV asynchronously first so `ffprobe`/`ffmpeg` cold-start and chained
            // `post_demo` loading never stall the main thread (`SH2-219`, Bug #2).
            if let Some(meta) = lookup_retail_fmv_meta(fmv.movie_id) {
                state.fmv_playback.audio_track = fmv.audio_track;
                state.fmv_playback.is_paused = false;
                crate::rooms::fmv_player::stop_active_fmv_session(state);
                let promoted = state
                    .async_loader
                    .prewarm_fmv
                    .take()
                    .filter(|pw| {
                        pw.movie_id.eq_ignore_ascii_case(fmv.movie_id)
                            && pw.audio_track == fmv.audio_track
                    })
                    .map(|pw| pw.pending);
                state.async_loader.pending_fmv = Some(promoted.unwrap_or_else(|| {
                    let source = state.fmv_playback.video_source;
                    let audio_pack = state.bgm_manager.audio_pack_source;
                    let default_track = state.fmv_playback.default_audio_track_for(meta.filename);
                    let gen = state.async_loader.next_generation();
                    crate::async_loader::spawn_fmv_open(
                        gen,
                        meta,
                        source,
                        audio_pack,
                        fmv.audio_track,
                        default_track,
                    )
                }));
            }
            // Kick off chained `post_demo` (e.g. `haka_agl` after `hakaba.bik`, `first_toilet`
            // after `toilet.bik`) in the background *during* FMV playback so FMV EOF still
            // transitions into frame 0 with zero hitch without delaying FMV startup (`SH2-219`).
            if let Some(ref post_demo) = fmv.post_demo {
                let catalog_idx = post_demo
                    .demo_id
                    .and_then(drama_demo_catalog_position_by_id)
                    .or_else(|| {
                        drama_demo_catalog_position_for_stage(stage_id, post_demo.demo_no as u16)
                    });
                if let Some(catalog_idx) = catalog_idx {
                    let already_preloaded = state
                        .drama_demo_session
                        .as_ref()
                        .is_some_and(|s| s.catalog_index == catalog_idx);
                    let already_pending = state
                        .async_loader
                        .pending_cutscene
                        .as_ref()
                        .is_some_and(|p| p.catalog_index == catalog_idx);
                    if !already_preloaded && !already_pending {
                        let tex_quality = state.target_texture_quality();
                        let info = drama_demo_catalog_get(catalog_idx % drama_demo_catalog_len())
                            .expect("non-empty drama demo catalog");
                        let skip_stage_map = crate::async_loader::find_resident_cutscene_stage_map(
                            state,
                            info.stage_map_path,
                            tex_quality,
                            enable_sh2ee_world_fixes,
                        )
                        .is_some();
                        let gen = state.async_loader.next_generation();
                        let cfg = state.menu_ctrl.committed_config();
                        let language = cfg.game.language;
                        let cutscene_widescreen = cfg.video.cutscene_widescreen_mode;
                        let cutscene_border = cfg.video.cutscene_border_mode;
                        let viewport_aspect = state.surface_config.width.max(1) as f32
                            / state.surface_config.height.max(1) as f32;
                        state.selected_drama_demo_idx = catalog_idx;
                        state.async_loader.pending_cutscene =
                            Some(crate::async_loader::spawn_drama_demo_load(
                                gen,
                                catalog_idx,
                                viewport_aspect,
                                cutscene_widescreen,
                                cutscene_border,
                                tex_quality,
                                enable_sh2ee_world_fixes,
                                state.bgm_manager.audio_pack_source,
                                language,
                                state.render_ctx.supports_bc_compression(),
                                skip_stage_map,
                                true,
                            ));
                    }
                }
            }
        }

        if effects.return_to_title {
            state.exit_room_to_menu_silent(TitlePhase::MainMenu);
        }

        // Reset wall-clock frame timer after synchronous asset/FMV/cutscene loads (`shSetDFZero`
        // `SLUS_202.28` `0x00220220`) so a 200-1000 ms disk load stall never leaks into the next
        // frame's `dt_sec` and devours the `ScreenFadeState` fade-in in a single tick (`SH2-150`).
        if performed_sync_load {
            state.last_frame = std::time::Instant::now();
        }
        performed_sync_load
    }
}
