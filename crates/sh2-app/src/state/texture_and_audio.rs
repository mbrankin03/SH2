//! On-demand texture quality switching and async loader polling on [`AppState`].

use crate::assets::{
    find_map_file_for_room_for_quality_with_fixes,
    load_indoor_companion_maps_for_quality_with_fixes, load_map_for_quality_from_roots_with_fixes,
    MapTierAssets,
};

use super::{ActiveMapSource, AppState};

impl AppState {
    /// Returns the committed `enable_sh2ee_world_fixes` option (`SH2-270`).
    #[must_use]
    pub fn configured_sh2ee_world_fixes(&self) -> bool {
        self.menu_ctrl
            .options_menu
            .original_config
            .game
            .enable_sh2ee_world_fixes
    }

    /// Returns the committed target `enable_sh2ee_world_fixes` state, accounting for any in-flight
    /// async texture reload (`SH2-270`).
    #[must_use]
    pub fn target_sh2ee_world_fixes(&self) -> bool {
        self.async_loader
            .pending_texture_reload
            .as_ref()
            .map(|p| p.enable_sh2ee_world_fixes)
            .or_else(|| {
                self.async_loader
                    .pending_texture_upload
                    .as_ref()
                    .map(|p| p.enable_sh2ee_world_fixes)
            })
            .unwrap_or(self.loaded_sh2ee_world_fixes)
    }

    /// Reloads ONLY the active map geometry + texture bind groups, characters, resident enemies,
    /// and active cutscene stage assets on demand when [`sh2_core::config::WorldTextureQuality`]
    /// or `enable_sh2ee_world_fixes` (in `OriginalPs2`) changes (`SH2-181`, `SH2-270`).
    pub fn apply_texture_quality(&mut self, quality: sh2_core::config::WorldTextureQuality) {
        let enable_sh2ee_world_fixes = self.configured_sh2ee_world_fixes();
        let quality_changed = self.loaded_texture_quality != quality;
        let fixes_changed = (quality == sh2_core::config::WorldTextureQuality::OriginalPs2
            || self.loaded_texture_quality == sh2_core::config::WorldTextureQuality::OriginalPs2)
            && self.loaded_sh2ee_world_fixes != enable_sh2ee_world_fixes;
        if !quality_changed && !fixes_changed {
            self.loaded_sh2ee_world_fixes = enable_sh2ee_world_fixes;
            return;
        }
        self.purge_warm_caches_for_policy(quality, enable_sh2ee_world_fixes);

        match self.active_map_source {
            ActiveMapSource::None => {}
            ActiveMapSource::TestRoom(room) => {
                let (map, _, _, _) = find_map_file_for_room_for_quality_with_fixes(
                    room,
                    quality,
                    enable_sh2ee_world_fixes,
                );
                let build_contact_bvh = crate::state::contact_bvh::is_indoor_test_room(room)
                    && sh2_core::presentation::needs_static_contact_bvh(
                        &self.menu_ctrl.options_menu.original_config.game,
                    );
                self.static_contact_bvh = build_contact_bvh
                    .then(|| sh2_core::presentation::StaticMapContactBvh::from_map(&map));
                self.companion_contact_bvhs.clear();
                self.clear_enemy_post_pose_caches();
                let assets = MapTierAssets::from_map_for_quality(&self.render_ctx, map, quality);
                self.gpu_map = assets.gpu_map;
                self.map_texture_bind_groups = assets.texture_bind_groups;
            }
            #[cfg(feature = "dev-tools")]
            ActiveMapSource::StoryCheckpoint(cp_idx) => {
                let cp = &crate::rooms::combat_arena::story_progression_3d::STORY_3D_CHECKPOINTS
                    [cp_idx
                        % crate::rooms::combat_arena::story_progression_3d::STORY_3D_CHECKPOINT_COUNT];
                let map = load_map_for_quality_from_roots_with_fixes(
                    cp.map_rel_path,
                    cp.room_id,
                    quality,
                    enable_sh2ee_world_fixes,
                )
                .unwrap_or_else(|| {
                    find_map_file_for_room_for_quality_with_fixes(
                        cp.target_room,
                        quality,
                        enable_sh2ee_world_fixes,
                    )
                    .0
                });
                let build_contact_bvh =
                    crate::rooms::combat_arena::story_stage_loader::is_indoor_story_checkpoint_room(
                        cp.room_id,
                    ) && sh2_core::presentation::needs_static_contact_bvh(
                        &self.menu_ctrl.options_menu.original_config.game,
                    );
                self.static_contact_bvh = build_contact_bvh
                    .then(|| sh2_core::presentation::StaticMapContactBvh::from_map(&map));
                self.companion_contact_bvhs.clear();
                self.clear_enemy_post_pose_caches();
                let assets = MapTierAssets::from_map_for_quality(&self.render_ctx, map, quality);
                self.gpu_map = assets.gpu_map;
                self.map_texture_bind_groups = assets.texture_bind_groups;
            }
            ActiveMapSource::Campaign => {
                if let Some((ref manifest, ref mut loaded_q)) = self.campaign_loaded_room {
                    if *loaded_q != quality || fixes_changed {
                        // For outdoor streamed stages with resident tiles in `outdoor_tile_pool`,
                        // `outdoor_tile_pool` renders the active multi-tile neighborhood around
                        // James's current position (not the stage-entry `manifest.map_rel_path`),
                        // so skip blocking the main thread on the stale entry tile and let
                        // `sync_outdoor_texture_quality` seamlessly re-stream all active tiles
                        // in place (`SH2-202`).
                        if !manifest.is_outdoor || self.outdoor_tile_pool.resident_count() == 0 {
                            if let Some(map) = load_map_for_quality_from_roots_with_fixes(
                                &manifest.map_rel_path,
                                &manifest.room_id,
                                quality,
                                enable_sh2ee_world_fixes,
                            ) {
                                // Discover & inherit textures for 2x2 indoor companion maps
                                // (e.g. `ru74.map`) before `from_map_for_quality` consumes `map`.
                                let companions = load_indoor_companion_maps_for_quality_with_fixes(
                                    &map,
                                    &manifest.map_rel_path,
                                    &manifest.room_id,
                                    quality,
                                    enable_sh2ee_world_fixes,
                                );
                                let build_contact_bvh = !manifest.is_outdoor
                                    && sh2_core::presentation::needs_static_contact_bvh(
                                        &self.menu_ctrl.options_menu.original_config.game,
                                    );
                                self.static_contact_bvh = build_contact_bvh.then(|| {
                                    sh2_core::presentation::StaticMapContactBvh::from_map(&map)
                                });
                                self.companion_contact_bvhs = if build_contact_bvh {
                                    companions
                                        .iter()
                                        .map(sh2_core::presentation::StaticMapContactBvh::from_map)
                                        .collect()
                                } else {
                                    Vec::new()
                                };
                                self.enemy_foot_ik_solvers.clear();
                                self.enemy_corpse_settle_cache.clear();
                                self.enemy_hit_react_system.clear();
                                self.enemy_ragdoll_system.clear();
                                self.enemy_pose_ik_scratch.clear();
                                let assets = MapTierAssets::from_map_for_quality(
                                    &self.render_ctx,
                                    map,
                                    quality,
                                );
                                self.gpu_map = assets.gpu_map;
                                self.map_texture_bind_groups = assets.texture_bind_groups;
                                self.companion_gpu_maps = companions
                                    .into_iter()
                                    .map(|comp| {
                                        let comp_assets = MapTierAssets::from_map_for_quality(
                                            &self.render_ctx,
                                            comp,
                                            quality,
                                        );
                                        (comp_assets.gpu_map, comp_assets.texture_bind_groups)
                                    })
                                    .collect();
                            }
                        }
                        *loaded_q = quality;
                    }
                }
            }
        }

        self.sync_outdoor_texture_quality(quality);

        if quality_changed {
            if let Some(ref mut asset) = self.character {
                asset.reload_textures_for_quality(&self.render_ctx, quality);
            }
            if self.active_maria {
                if let Some(ref mut asset) = self.maria {
                    asset.reload_textures_for_quality(&self.render_ctx, quality);
                }
            }
            self.campaign_npcs
                .reload_textures_for_quality(&self.render_ctx, quality);
            self.campaign_stage_props
                .reload_textures_for_quality(&self.render_ctx, quality);
            self.campaign_stage_models
                .reload_textures_for_quality(&self.render_ctx, quality);
            self.campaign_pickups
                .reload_textures_for_quality(&self.render_ctx, quality);
            #[cfg(feature = "dev-tools")]
            if let Some(ref mut asset) = self.viewer_asset {
                asset.reload_textures_for_quality(&self.render_ctx, quality);
            }
            #[cfg(feature = "dev-tools")]
            if let Some(ref mut asset) = self.inventory_room.item_3d_asset {
                asset.reload_textures_for_quality(&self.render_ctx, quality);
            }
            self.enemy_assets.reload_textures(&self.render_ctx, quality);
        }
        if let Some(ref mut session) = self.drama_demo_session {
            session.reload_for_quality(&self.render_ctx, quality, enable_sh2ee_world_fixes);
        }
        self.ingame_menus.invalidate_texture_caches();

        self.loaded_texture_quality = quality;
        self.loaded_sh2ee_world_fixes = enable_sh2ee_world_fixes;
    }

    /// Returns the committed target [`sh2_core::config::WorldTextureQuality`], accounting for
    /// any in-flight async texture reload so new rooms/cutscenes/NPCs never load at a stale tier
    /// (`SH2-219`).
    #[must_use]
    pub fn target_texture_quality(&self) -> sh2_core::config::WorldTextureQuality {
        self.async_loader
            .pending_texture_reload
            .as_ref()
            .map(|p| p.quality)
            .or_else(|| {
                self.async_loader
                    .pending_texture_upload
                    .as_ref()
                    .map(|p| p.quality)
            })
            .unwrap_or(self.loaded_texture_quality)
    }

    /// Kicks off a non-blocking background texture-quality reload when the user explicitly
    /// commits Options changes (`Apply`), avoiding main-thread ANR stalls (`SH2-219`, Bug #24, `SH2-270`).
    pub fn apply_texture_quality_async(&mut self, quality: sh2_core::config::WorldTextureQuality) {
        let enable_sh2ee_world_fixes = self.configured_sh2ee_world_fixes();
        self.sync_outdoor_texture_quality(quality);
        let target_q = self.target_texture_quality();
        let target_fixes = self.target_sh2ee_world_fixes();
        let fixes_changed = (quality == sh2_core::config::WorldTextureQuality::OriginalPs2
            || target_q == sh2_core::config::WorldTextureQuality::OriginalPs2)
            && target_fixes != enable_sh2ee_world_fixes;
        if target_q == quality && !fixes_changed {
            self.loaded_sh2ee_world_fixes = enable_sh2ee_world_fixes;
            if let Some(ref mut session) = self.drama_demo_session {
                session
                    .player
                    .set_sh2ee_world_fixes(enable_sh2ee_world_fixes);
                if !enable_sh2ee_world_fixes {
                    session.stop_closet_bonus_audio();
                }
            }
            return;
        }
        self.purge_warm_caches_for_policy(quality, enable_sh2ee_world_fixes);
        self.ingame_menus.invalidate_texture_caches();
        self.async_loader.pending_texture_upload = None;
        let gen = self.async_loader.next_generation();
        let pending =
            crate::async_loader::spawn_texture_reload(self, gen, quality, enable_sh2ee_world_fixes);
        self.async_loader.pending_texture_reload = Some(pending);
    }

    /// Purges all warm/preloaded/indoor-texture caches when texture quality or
    /// `enable_sh2ee_world_fixes` changes in Options (`SH2-456`).
    pub fn purge_warm_caches_for_policy(
        &mut self,
        quality: sh2_core::config::WorldTextureQuality,
        enable_sh2ee_world_fixes: bool,
    ) {
        let low_ram = self
            .menu_ctrl
            .options_menu
            .original_config
            .video
            .handheld_low_ram_mode;
        let budget = crate::async_loader::warm_cache::warm_cache_budget_bytes(low_ram);
        self.async_loader.room_preloader.cancel_and_clear();
        self.async_loader.indoor_tex_cache.clear();
        self.async_loader.indoor_tex_cache.set_budget_bytes(budget);
        self.campaign_pickups
            .set_warm_policy_and_budget(quality, enable_sh2ee_world_fixes, budget);
        self.campaign_stage_props.set_warm_policy_and_budget(
            quality,
            enable_sh2ee_world_fixes,
            budget,
        );
        self.campaign_stage_models.set_warm_policy_and_budget(
            quality,
            enable_sh2ee_world_fixes,
            budget,
        );
        self.enemy_assets
            .set_warm_policy_and_budget(quality, enable_sh2ee_world_fixes, budget);
    }

    /// Re-applies warm-cache and preloader budgets when `handheld_low_ram_mode` changes (`SH2-456`).
    pub fn sync_warm_cache_budget(&mut self, handheld_low_ram_mode: bool) {
        let quality = self.target_texture_quality();
        let fixes = self.configured_sh2ee_world_fixes();
        let budget =
            crate::async_loader::warm_cache::warm_cache_budget_bytes(handheld_low_ram_mode);
        self.async_loader
            .room_preloader
            .configure(handheld_low_ram_mode, quality, fixes);
        self.async_loader.indoor_tex_cache.set_budget_bytes(budget);
        self.campaign_pickups
            .set_warm_policy_and_budget(quality, fixes, budget);
        self.campaign_stage_props
            .set_warm_policy_and_budget(quality, fixes, budget);
        self.campaign_stage_models
            .set_warm_policy_and_budget(quality, fixes, budget);
        self.enemy_assets
            .set_warm_policy_and_budget(quality, fixes, budget);
        crate::async_loader::warm_cache::trim_combined_warm_caches(
            budget,
            &mut self.campaign_pickups,
            &mut self.campaign_stage_props,
            &mut self.campaign_stage_models,
            &mut self.enemy_assets,
        );
        self.cutaway_cache
            .set_low_ram_profile(handheld_low_ram_mode);
        #[cfg(feature = "dev-tools")]
        self.story_progression_room
            .cutaway_cache
            .set_low_ram_profile(handheld_low_ram_mode);
        self.resize_ui_overlays_for_profile(
            self.surface_config.width,
            self.surface_config.height,
            handheld_low_ram_mode,
        );
    }

    /// Polls all in-flight background asset preparation jobs (`room`, `fmv`, `cutscene`,
    /// `texture_reload`, `room_preloader`) and performs fast main-thread GPU uploads (`SH2-219`, `SH2-456`).
    pub fn poll_async_loaders(&mut self) {
        self.async_loader.room_preloader.poll_completions();
        if let Some(pending) = self.async_loader.pending_room.take() {
            match pending.rx.try_recv() {
                Ok(prepared) => {
                    tracing::debug!(
                        "[AsyncLoader] Applying room load gen={}",
                        pending.generation
                    );
                    let _ = crate::async_loader::apply_prepared_room_load(self, prepared);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.async_loader.pending_room = Some(pending);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    tracing::warn!(
                        "[AsyncLoader] Room load worker gen={} disconnected unexpectedly",
                        pending.generation
                    );
                    if let Some(ref mut ls) = self.loading_screen {
                        ls.mark_completed();
                    }
                    if let Some(ref mut orch) = self.campaign_orchestrator {
                        orch.notify_room_assets_loaded();
                    }
                }
            }
        }

        if let Some(pending) = self.async_loader.pending_fmv.take() {
            match pending.rx.try_recv() {
                Ok(prepared) => {
                    tracing::debug!(
                        "[AsyncLoader] Finalizing FMV open gen={}",
                        pending.generation
                    );
                    crate::async_loader::finalize_fmv_open(prepared, self);
                    #[cfg(feature = "dev-tools")]
                    if let Some(ref mut orch) = self.campaign_orchestrator {
                        crate::qa_tour_hud::trigger_pending_cutscene_fade_in(
                            orch,
                            &mut self.qa_tour_pending_cutscene_fade_in,
                        );
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.async_loader.pending_fmv = Some(pending);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    tracing::warn!(
                        "[AsyncLoader] FMV open worker gen={} disconnected unexpectedly",
                        pending.generation
                    );
                    #[cfg(feature = "dev-tools")]
                    if let Some(ref mut orch) = self.campaign_orchestrator {
                        crate::qa_tour_hud::trigger_pending_cutscene_fade_in(
                            orch,
                            &mut self.qa_tour_pending_cutscene_fade_in,
                        );
                    }
                }
            }
        }

        if let Some(pending) = self.async_loader.pending_cutscene.take() {
            match pending.rx.try_recv() {
                Ok(Some(prepared)) => {
                    tracing::debug!(
                        "[AsyncLoader] Finalizing cutscene gen={} (bg={})",
                        pending.generation,
                        pending.is_background_preload
                    );
                    let stage_path = prepared.player.info.stage_map_path;
                    let quality = prepared.quality;
                    let enable_sh2ee_world_fixes = prepared.enable_sh2ee_world_fixes;
                    let resident = crate::async_loader::find_resident_cutscene_stage_map(
                        self,
                        stage_path,
                        quality,
                        enable_sh2ee_world_fixes,
                    );
                    let session = crate::async_loader::finalize_drama_demo(
                        prepared,
                        resident,
                        &self.render_ctx,
                    );
                    self.drama_demo_session = Some(session);
                    if !pending.is_background_preload {
                        self.last_frame = std::time::Instant::now();
                        #[cfg(feature = "dev-tools")]
                        if let Some(ref mut orch) = self.campaign_orchestrator {
                            crate::qa_tour_hud::trigger_pending_cutscene_fade_in(
                                orch,
                                &mut self.qa_tour_pending_cutscene_fade_in,
                            );
                        }
                    }
                }
                Ok(None) => {
                    tracing::warn!(
                        "[AsyncLoader] Cutscene gen={} catalog_index={} failed to prepare",
                        pending.generation,
                        pending.catalog_index
                    );
                    #[cfg(feature = "dev-tools")]
                    if !pending.is_background_preload {
                        if let Some(ref mut orch) = self.campaign_orchestrator {
                            crate::qa_tour_hud::trigger_pending_cutscene_fade_in(
                                orch,
                                &mut self.qa_tour_pending_cutscene_fade_in,
                            );
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.async_loader.pending_cutscene = Some(pending);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    tracing::warn!(
                        "[AsyncLoader] Cutscene load worker gen={} disconnected unexpectedly",
                        pending.generation
                    );
                    #[cfg(feature = "dev-tools")]
                    if !pending.is_background_preload {
                        if let Some(ref mut orch) = self.campaign_orchestrator {
                            crate::qa_tour_hud::trigger_pending_cutscene_fade_in(
                                orch,
                                &mut self.qa_tour_pending_cutscene_fade_in,
                            );
                        }
                    }
                }
            }
        }

        if let Some(pending) = self.async_loader.pending_texture_reload.take() {
            match pending.rx.try_recv() {
                Ok(prepared) => {
                    tracing::debug!(
                        "[AsyncLoader] Queuing incremental texture upload gen={}",
                        pending.generation
                    );
                    self.async_loader.pending_texture_upload = Some(prepared);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.async_loader.pending_texture_reload = Some(pending);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    tracing::warn!(
                        "[AsyncLoader] Texture reload worker gen={} disconnected unexpectedly",
                        pending.generation
                    );
                }
            }
        }

        if let Some(mut prepared) = self.async_loader.pending_texture_upload.take() {
            let done =
                crate::async_loader::step_prepared_texture_reload_upload(self, &mut prepared);
            if !done {
                self.async_loader.pending_texture_upload = Some(prepared);
            }
        }
    }

    /// Synchronizes [`Self::outdoor_tile_pool`] with `quality` and, when the tier changes during
    /// an active outdoor campaign stage, immediately re-plans and queues all active outdoor tiles
    /// for the player's current stationary position (even while paused in Options or during a
    /// cutscene/overlay) while keeping existing tiles visible until replacements upload (`SH2-202`).
    pub fn sync_outdoor_texture_quality(&mut self, quality: sh2_core::config::WorldTextureQuality) {
        let enable_sh2ee_world_fixes = self.configured_sh2ee_world_fixes();
        if !self
            .outdoor_tile_pool
            .set_texture_quality_with_fixes(quality, enable_sh2ee_world_fixes)
        {
            return;
        }
        if let Some(ref mut orch) = self.campaign_orchestrator {
            let stage_id = self.sim_core.scenario.current_stage;
            let pos = self.sim_core.scenario.player_position;
            if let Some(plan) = orch
                .outdoor_streamer
                .force_replan_at(stage_id, pos.x, pos.z)
            {
                let _ = self.outdoor_tile_pool.apply_plan(&plan);
                for &evicted in &plan.evict_blocks {
                    orch.outdoor_streamer.mark_evicted(evicted);
                }
                // Re-mark any desired tiles already resident at `quality` (e.g. after a rapid
                // `OriginalPs2 -> Ai4kMaster -> OriginalPs2` toggle before uploads finished) so
                // `OutdoorTileStreamer::resident_blocks` stays in sync with `outdoor_tile_pool`
                // and emits `evict_blocks` cleanly when the player walks away (`SH2-202`).
                for &block_no in &plan.desired_blocks {
                    if self.outdoor_tile_pool.get_tile(block_no).is_some_and(|t| {
                        sh2_renderer::GpuOutdoorTilePool::tile_matches_policy(
                            t,
                            quality,
                            enable_sh2ee_world_fixes,
                        )
                    }) {
                        orch.outdoor_streamer.mark_resident(block_no);
                    }
                }
            }
        }
    }
}
