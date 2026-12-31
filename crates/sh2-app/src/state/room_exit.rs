//! Clean gameplay/campaign/test-room teardown when returning to the Title / Main Menu
//! (`SLUS_202.28` `GameMain` `case 0xb`/`0xc` `GameendMain`/`GameoverMain` -> `_Sh2sys = 2`,
//! `gamemain.c:544-573`, `SH2-277`).

use sh2_core::campaign::CampaignTickInput;
use sh2_ui::menu::TitlePhase;

use super::AppState;

impl AppState {
    /// Exits the current in-game room and returns to `target_phase` (e.g. `TitlePhase::MainMenu`
    /// or `TitlePhase::TestRoomsSelect`), playing the menu Cancel cue for user-initiated exits.
    pub fn exit_room_to_menu(&mut self, target_phase: TitlePhase) {
        self.exit_room_to_menu_with_sfx(target_phase, true);
    }

    /// Exits the current in-game room and returns to `target_phase` silently (used by automatic
    /// `GameoverMain` `0x001c4c70` / `GameendMain` `0x001c4830` -> `TitleMain` transitions).
    pub fn exit_room_to_menu_silent(&mut self, target_phase: TitlePhase) {
        self.exit_room_to_menu_with_sfx(target_phase, false);
    }

    /// Stops all active gameplay audio, resets simulation/combat/campaign/cutscene state,
    /// clears held keyboard & gamepad inputs, and transitions back to `target_phase`.
    fn exit_room_to_menu_with_sfx(&mut self, target_phase: TitlePhase, play_cancel_sfx: bool) {
        self.async_loader.cancel_all();
        self.clear_held_gameplay_keys();
        self.mouse_left_pressed = false;
        self.mouse_right_pressed = false;
        self.gamepad.clear_held_state();
        self.pad_menu_repeat.reset();
        self.frame_gamepad_snapshot = None;
        self.ingame_menus.close_all();
        self.ingame_menus.gameover = sh2_ui::GameOverScreen::default();
        self.ingame_menus.red_cross = sh2_ui::RedCrossIconState::default();
        self.drama_demo_session = None;
        crate::rooms::fmv_player::stop_active_fmv_session(self);
        self.loading_screen = None;
        #[cfg(feature = "dev-tools")]
        {
            crate::qa_tour_hud::reset_pending_cutscene_fade_in(
                &mut self.qa_tour_pending_cutscene_fade_in,
            );
            self.photo_mode.exit();
            self.photo_mode_hud.clear_held_keys();
            self.photo_mode_hud.release_surface();
            self.story_progression_room.cutaway_cache.clear();
            self.story_progression_room.ufo_tex_cache.clear();
            self.puzzle_cutaway_room.sheet_cache.clear();
            self.puzzle_cutaway_room.base_tex = None;
            self.puzzle_cutaway_room.loaded_base_key = None;
            self.viewer_asset = None;
            self.inventory_room.item_3d_asset = None;
            self.inventory_room.item_2d_tex = None;
            self.inventory_room.loaded_item_id = None;
        }
        self.cutaway_cache.clear();
        self.native_cutaway_surface = None;
        self.sh2ee_ty3_glb = None;
        self.sh2ee_mon_glb = None;
        self.sh2ee_dmr_glb = None;
        self.sh2ee_b_doo_glb = None;
        self.campaign_orchestrator = None;
        self.campaign_loaded_room = None;
        self.campaign_pending_input = CampaignTickInput::default();
        self.campaign_gamepad_stick_mask = 0;
        self.campaign_messages.reset();
        crate::rooms::campaign_room::ambient_voice::CampaignAmbientVoiceState::stop(self);
        self.campaign_npcs.clear();
        self.campaign_stage_props.clear();
        self.campaign_stage_models.clear();
        self.campaign_room_fake_spot = None;
        self.campaign_pickups.clear();
        self.campaign_boat_render = None;
        self.campaign_boat_asset = None;
        self.render_ctx.disable_boatmask();
        self.vfx.clear_room_vfx();
        self.blood_system.reset_all();
        self.rain_system.clear();
        self.glass_system.clear();
        self.dust_system.clear();
        self.gun_fx_system.clear();
        sh2_core::campaign::clear_indoor_area_cache();
        self.campaign_credits_seq = None;
        self.companion_maria = None;
        self.outdoor_tile_pool.clear();
        self.gpu_map = std::sync::Arc::new(sh2_renderer::GpuMap::empty());
        self.map_texture_bind_groups.clear();
        self.active_map_source = super::ActiveMapSource::None;
        self.companion_gpu_maps.clear();
        self.static_contact_bvh = None;
        self.companion_contact_bvhs.clear();
        self.active_map_visibility_filter = None;
        self.enemy_foot_ik_solvers.clear();
        self.enemy_pose_ik_scratch.clear();
        self.render_ctx.set_room_translations(&[]);
        self.seamless_door.clear(&self.render_ctx);
        self.enemy_assets.evict_all();
        self.james_anm_cache.clear();
        self.weapon_assets.clear();
        sh2_ui::options::clear_hdr_wizard_caches();

        // Reset combat & 60 Hz simulation state so dead player HP/mode, active enemies,
        // spray particles, pending footsteps, and stale inputs never leak onto the Title Screen
        // (`shCharacterPlayerWorkInitAtGameStart` `0x0010fcf0` base HP = `100.0`).
        let base_hp = sh2_core::scenario::player_base_max_hp(
            sh2_core::scenario::ScenarioKind::LetterFromSilentHeaven,
            sh2_core::config::ActionDifficulty::Normal,
        );
        self.combat_arena
            .reset_for_session(base_hp, base_hp, sh2_core::combat::WeaponGrip::None);
        self.sim_core.scenario.puzzle_state = sh2_core::events::PuzzleState::new();
        self.sim_core.scenario.reset_transient_runtime();
        self.ap88_water_drain.reset();
        self.combat_arena.ai.maria.reset();
        self.combat_arena.ai.spray_emitter.clear();
        self.upper_body_split_active = false;
        self.last_combat_anim_key = None;
        self.last_combat_anim_frame = 0.0;
        self.struggle_button_press_count = 0;
        self.gamepad_struggle_tracker.reset();
        self.sim_core.reset_for_title_menu();

        // Stop all gameplay BGM, radio static, looping SFX, spatial handles, ambient voice, and FMV audio.
        self.bgm_manager.stop_all(self.audio_engine.as_mut());
        self.se_pool.reset();
        self.chainsaw_sfx.stop();
        self.standalone_stage_audio.reset();
        if let Some(ref mut bank) = self.audio_bank {
            bank.stop_all_gameplay_se();
            bank.clear_non_core_voice_afs_cache();
        }
        if let Some(ref mut engine) = self.audio_engine {
            engine.stop_radio_tracks();
            engine.stop_bgm(std::time::Duration::from_millis(120));
            engine.stop_fmv_audio(std::time::Duration::from_millis(120));
            engine.stop_voice(std::time::Duration::from_millis(50));
            if play_cancel_sfx {
                let _ = sh2_audio::play_menu_sound(
                    engine,
                    self.audio_bank.as_ref(),
                    sh2_audio::SoundCueKind::Cancel,
                );
            }
        }
        self.menu_ctrl.return_to_menu(target_phase);
        self.sync_cursor_grab_for_camera();
    }
}

#[cfg(test)]
mod tests {
    use super::super::ActiveMapSource;
    use sh2_ui::menu::TestRoomKind;

    #[test]
    fn active_map_source_none_forces_same_test_room_reload_check() {
        let exited = ActiveMapSource::None;
        let same_room = ActiveMapSource::TestRoom(TestRoomKind::RestroomStart);
        assert_ne!(exited, same_room);
    }
}
