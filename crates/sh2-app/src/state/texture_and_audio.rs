//! On-demand texture quality switching, async loader polling, and BGM state resolution on [`AppState`].

use crate::assets::{
    find_map_file_for_room_for_quality, load_indoor_companion_maps_for_quality,
    load_map_for_quality_from_roots, MapTierAssets,
};
use sh2_audio::BgmEventFlags;
use sh2_ui::menu::{LaunchTarget, TestRoomKind};

use super::{ActiveMapSource, AppState};

impl AppState {
    /// Reloads ONLY the active map geometry + texture bind groups, characters, resident enemies,
    /// and active cutscene stage assets on demand when [`sh2_core::config::WorldTextureQuality`]
    /// changes (`Ai4kMaster` / `Sh2eeHd` / `OriginalPs2`), keeping only a single tier resident in
    /// VRAM (`SH2-181`).
    pub fn apply_texture_quality(&mut self, quality: sh2_core::config::WorldTextureQuality) {
        if self.loaded_texture_quality == quality {
            return;
        }

        match self.active_map_source {
            ActiveMapSource::TestRoom(room) => {
                let (map, _, _, _) = find_map_file_for_room_for_quality(room, quality);
                let assets = MapTierAssets::from_map_for_quality(&self.render_ctx, map, quality);
                self.gpu_map = assets.gpu_map;
                self.map_texture_bind_groups = assets.texture_bind_groups;
            }
            #[cfg(feature = "dev-tools")]
            ActiveMapSource::StoryCheckpoint(cp_idx) => {
                let cp = &crate::rooms::combat_arena::story_progression_3d::STORY_3D_CHECKPOINTS
                    [cp_idx
                        % crate::rooms::combat_arena::story_progression_3d::STORY_3D_CHECKPOINT_COUNT];
                let map = load_map_for_quality_from_roots(cp.map_rel_path, cp.room_id, quality)
                    .unwrap_or_else(|| {
                        find_map_file_for_room_for_quality(cp.target_room, quality).0
                    });
                let assets = MapTierAssets::from_map_for_quality(&self.render_ctx, map, quality);
                self.gpu_map = assets.gpu_map;
                self.map_texture_bind_groups = assets.texture_bind_groups;
            }
            ActiveMapSource::Campaign => {
                if let Some((ref manifest, ref mut loaded_q)) = self.campaign_loaded_room {
                    if *loaded_q != quality {
                        // For outdoor streamed stages with resident tiles in `outdoor_tile_pool`,
                        // `outdoor_tile_pool` renders the active multi-tile neighborhood around
                        // James's current position (not the stage-entry `manifest.map_rel_path`),
                        // so skip blocking the main thread on the stale entry tile and let
                        // `sync_outdoor_texture_quality` seamlessly re-stream all active tiles
                        // in place (`SH2-202`).
                        if !manifest.is_outdoor || self.outdoor_tile_pool.resident_count() == 0 {
                            if let Some(map) = load_map_for_quality_from_roots(
                                &manifest.map_rel_path,
                                &manifest.room_id,
                                quality,
                            ) {
                                // Discover & inherit textures for 2x2 indoor companion maps
                                // (e.g. `ru74.map`) before `from_map_for_quality` consumes `map`.
                                let companions = load_indoor_companion_maps_for_quality(
                                    &map,
                                    &manifest.map_rel_path,
                                    &manifest.room_id,
                                    quality,
                                );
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
        if let Some(ref mut session) = self.drama_demo_session {
            session.reload_for_quality(&self.render_ctx, quality);
        }

        self.loaded_texture_quality = quality;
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
    /// commits Options changes (`Apply`), avoiding main-thread ANR stalls (`SH2-219`, Bug #24).
    pub fn apply_texture_quality_async(&mut self, quality: sh2_core::config::WorldTextureQuality) {
        self.sync_outdoor_texture_quality(quality);
        if self.target_texture_quality() == quality {
            return;
        }
        self.async_loader.pending_texture_upload = None;
        let gen = self.async_loader.next_generation();
        let pending = crate::async_loader::spawn_texture_reload(self, gen, quality);
        self.async_loader.pending_texture_reload = Some(pending);
    }

    /// Polls all in-flight background asset preparation jobs (`room`, `fmv`, `cutscene`,
    /// `texture_reload`) and performs fast main-thread GPU uploads when ready (`SH2-219`).
    pub fn poll_async_loaders(&mut self) {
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
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.async_loader.pending_fmv = Some(pending);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    tracing::warn!(
                        "[AsyncLoader] FMV open worker gen={} disconnected unexpectedly",
                        pending.generation
                    );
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
                    let resident = crate::async_loader::find_resident_cutscene_stage_map(
                        self, stage_path, quality,
                    );
                    let session = crate::async_loader::finalize_drama_demo(
                        prepared,
                        resident,
                        &self.render_ctx,
                    );
                    self.drama_demo_session = Some(session);
                    if !pending.is_background_preload {
                        self.last_frame = std::time::Instant::now();
                    }
                }
                Ok(None) => {
                    tracing::warn!(
                        "[AsyncLoader] Cutscene gen={} catalog_index={} failed to prepare",
                        pending.generation,
                        pending.catalog_index
                    );
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.async_loader.pending_cutscene = Some(pending);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    tracing::warn!(
                        "[AsyncLoader] Cutscene load worker gen={} disconnected unexpectedly",
                        pending.generation
                    );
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
        if !self.outdoor_tile_pool.set_texture_quality(quality) {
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
                    if self
                        .outdoor_tile_pool
                        .get_tile(block_no)
                        .is_some_and(|t| t.texture_quality == quality)
                    {
                        orch.outdoor_streamer.mark_resident(block_no);
                    }
                }
            }
        }
    }

    /// Maps the active Campaign [`ScenarioState`] (or [`TestRoomKind`] / user stage override)
    /// to a retail Silent Hill 2 stage ID and [`BgmEventFlags`] so `SeBgmChange` (`0x00515fd0`)
    /// and `SeBgmManager` (`0x00516430`) stream and spatially mix the authentic stage BGM / AIX layers.
    pub fn active_bgm_stage_and_flags(&self) -> (u32, BgmEventFlags) {
        let enable_restored_cut_audio = self
            .menu_ctrl
            .options_menu
            .original_config
            .audio
            .enable_restored_cut_audio;

        if matches!(self.active_launch_target, LaunchTarget::Campaign { .. })
            || self.campaign_orchestrator.is_some()
        {
            let stage_id = self
                .bgm_stage_override
                .unwrap_or_else(|| u32::from(self.sim_core.scenario.current_stage));
            // Match `sh2pc.exe` `0x00932194 & 0x40` (`EvBgmControl` event-mode gate): asserted
            // while any `DramaDemo` or stage `ev_prog` is active, and while transitioning into
            // Stage 3 (`ob01`) before `tenbou` (`flag(33)` = `0x21`) has played so `ob01` Calm
            // ambient tracks (`Tracks 2..4`) cannot bleed into `tenbou` before frame 0 (`SH2-160`).
            let in_campaign_demo_or_pending_tenbou =
                self.campaign_orchestrator.as_ref().is_some_and(|o| {
                    matches!(o.phase, sh2_core::campaign::CampaignPhase::DramaDemo { .. })
                        || (stage_id == 3
                            && !self.sim_core.scenario.has_flag(0x0021)
                            && matches!(
                                o.phase,
                                sh2_core::campaign::CampaignPhase::DoorTransition { .. }
                            ))
                });
            let event_mode_active = in_campaign_demo_or_pending_tenbou
                || self.sim_core.scenario.prog_runner.is_running()
                || self
                    .drama_demo_session
                    .as_ref()
                    .is_some_and(|s| s.player.step != sh2_core::cutscene::DramaDemoStep::Finished);
            let hotel_music_box_active = stage_id == 40
                && self
                    .sim_core
                    .scenario
                    .cutaway_overlay
                    .active_picture()
                    .is_some();
            let mut flags = BgmEventFlags::from_event_flag_bytes(
                self.sim_core.scenario.flags.as_bytes(),
                hotel_music_box_active,
                event_mode_active,
                enable_restored_cut_audio,
            );
            flags.active_demo_no = self
                .campaign_orchestrator
                .as_ref()
                .and_then(|o| match o.phase {
                    sh2_core::campaign::CampaignPhase::DramaDemo { demo_no, .. } => Some(demo_no),
                    _ => None,
                })
                .or_else(|| {
                    self.drama_demo_session
                        .as_ref()
                        .filter(|s| s.player.step != sh2_core::cutscene::DramaDemoStep::Finished)
                        .map(|s| u32::from(s.player.info.demo_no))
                });
            return (stage_id, flags);
        }

        if let Some(stage_override) = self.bgm_stage_override {
            let mut flags = BgmEventFlags {
                enable_restored_cut_audio,
                ..Default::default()
            };
            if stage_override == 2 {
                flags.flag_5e4 = 0x02;
            }
            return (stage_override, flags);
        }

        let mut flags = BgmEventFlags {
            enable_restored_cut_audio,
            ..Default::default()
        };
        let stage_id = match self.active_test_room {
            TestRoomKind::RestroomStart => {
                // Stage 2 (`Stg_toilet`, `er01`): set `flag_5e4 = 0x02` so `SeBgmChange` selects Page 47 (`forest/bgm_114_b.aix`, 6 layers)
                flags.flag_5e4 = 0x02;
                2
            }
            TestRoomKind::ObservationDeck | TestRoomKind::AudioDebugRoom => {
                // Stage 3 (`Stg_observation`, `ob01`): Page 47 (`forest/bgm_114_b.aix`, 6 layers with 5 spatial bounding boxes)
                3
            }
            TestRoomKind::HotelBoilerRoom => {
                // Stage 45 (`Stg_hotel_2f_b`, `ru`): Page 40 (`hotel/bgm_122.aix`, 5 layers) with active multi-channel spatial mixing
                45
            }
            TestRoomKind::CombatArena => {
                // Stage 24 (`Stg_hospital_3f_b`): Page 20 (`hospital/bgm_105.aix`, 5 layers) with dynamic Calm (0), LowHP (2) & EnemyNear (3) mixing
                24
            }
            TestRoomKind::SyntheticFogRunway | TestRoomKind::FallbackSandbox => {
                // Stage 4 (`Stg_forest`): Page 47 (`forest/bgm_114_b.aix`)
                4
            }
            TestRoomKind::ModelAndTextureViewer
            | TestRoomKind::FmvCutsceneViewer
            | TestRoomKind::GrappleAnimationRoom
            | TestRoomKind::LoadingScreenTest
            | TestRoomKind::SurfaceSfxTestRoom
            | TestRoomKind::InventoryAndItemsRoom
            | TestRoomKind::PuzzleAndCutawayRoom
            | TestRoomKind::HorrorTriggersRoom
            | TestRoomKind::StoryStagesAndEndingsRoom => 0,
        };
        (stage_id, flags)
    }
}
