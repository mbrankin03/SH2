//! Thin shell controller for the unified start-to-credits Campaign Game Loop (`SH2-112`).
//!
//! All lifecycle state transitions, `connectMain` staging, `EventMainStandard` evaluation,
//! cutscene handoffs, and outdoor `LoadBg` planning live in `sh2_core::campaign::CampaignOrchestrator`.

pub(crate) mod cutaway;
pub(crate) mod loader;
pub(crate) mod messages;
pub(crate) mod npcs;
pub(crate) mod pickups;
pub(crate) mod props;
#[cfg(test)]
mod props_visual_tests;
#[cfg(test)]
mod tests;

use std::time::Duration;
use winit::keyboard::KeyCode;

use crate::assets::EnemyAssetSlot;
use crate::rooms::combat_arena::CombatArenaRoomController;
use crate::rooms::fmv_player::{
    clear_ldr_output_black, fade_out_fmv_audio, lookup_retail_fmv_meta, render_fmv_subtitles,
    stop_active_fmv_session_with_bgm_policy, tick_and_render_fmv_frame,
};
use crate::rooms::RoomController;
use crate::state::AppState;
use sh2_core::campaign::{CampaignEffects, CampaignOrchestrator, CampaignPhase, OverlayMenuKind};
use sh2_core::cutscene::{DramaDemoStep, DRAMA_DEMO_CATALOG};
use sh2_ui::menu::TitlePhase;
use sh2_ui::LoadingScreen;

/// Advances [`CampaignOrchestrator`] by one frame only when `!is_paused`, returning
/// `Some(CampaignEffects)` when stepped and `None` while any overlay/pause menu is open.
///
/// Matches `SLUS_202.28` `PlayableMain` (`0x0020b3c0`, `gamemain.c:462-636`), `ChizuMain`
/// (`0x001c6b90`, `Event/chizu.c:23-165`), `PauseDisp` (`0x00298bb0`, `pause.c:89-217`), and
/// retail `sh2pc.exe` `FUN_0049e2e0` (`0x0049e2e0`) / `FUN_00401700` (`0x00401700`): opening
/// or closing Map (`M`), Pause, Inventory, Memo, Save/Load, or Options never evicts or reloads
/// resident 3D stage/NPC/prop models (`SH2-210`).
pub(crate) fn step_campaign_orchestrator_if_unpaused(
    orch: &mut CampaignOrchestrator,
    sim_core: &mut sh2_core::SimulationCore,
    tick_input: &sh2_core::campaign::CampaignTickInput,
    campaign_dt_sec: f32,
    streaming_mode: sh2_core::config::OutdoorStreamingMode,
    delayed_fade_in: bool,
    is_paused: bool,
) -> Option<CampaignEffects> {
    orch.outdoor_streamer.set_mode(streaming_mode);
    orch.delayed_fade_in_fix = delayed_fade_in;
    if is_paused {
        None
    } else {
        Some(orch.step(sim_core, tick_input, campaign_dt_sec))
    }
}

/// Routes a rising-edge Confirm (`KeyE` / `Enter` / `Space` / gamepad `South`) or Cancel
/// (`Backspace` / gamepad `East`) input through [`messages::CampaignMessageState`] and into
/// [`sh2_core::campaign::CampaignTickInput`], matching PS2 `EventCheck` (`0x001a7ed0`) and
/// `EventExecMessage` (`0x001a9cc0`) / `fontNextMessage` (`0x001b9cb0`) / `fontGetStatus`
/// (`0x001b9e30`).
///
/// Returns `true` when the input was consumed by an active standalone message or FMV skip
/// (preventing the same press from leaking into `action_pressed` or combat input).
pub(crate) fn apply_campaign_confirm_or_cancel(
    campaign_messages: &mut messages::CampaignMessageState,
    pending: &mut sh2_core::campaign::CampaignTickInput,
    in_fmv: bool,
    confirm_edge: bool,
    cancel_edge: bool,
) -> bool {
    if !confirm_edge && !cancel_edge {
        return false;
    }
    if in_fmv {
        pending.cancel_pressed = true;
        return true;
    }
    match campaign_messages.handle_dismiss_input() {
        messages::MessageInputOutcome::AdvancedPage => true,
        messages::MessageInputOutcome::Dismissed => {
            pending.message_dismissed = true;
            true
        }
        messages::MessageInputOutcome::NotActive => {
            if confirm_edge {
                pending.action_pressed = true;
                pending.confirm_terminal_exit = true;
            }
            if cancel_edge {
                pending.cancel_pressed = true;
            }
            false
        }
    }
}

/// Applies a polled [`sh2_core::GamepadSnapshot`] to Campaign Confirm/Cancel input and suppresses
/// consumed action/cancel buttons from leaking into `CombatArenaRoomController` on the same frame
/// (e.g., when dismissing a message unlocks the player on that tick, `SH2-213`).
pub(crate) fn apply_campaign_gamepad_snapshot(
    campaign_messages: &mut messages::CampaignMessageState,
    pending: &mut sh2_core::campaign::CampaignTickInput,
    in_fmv: bool,
    gp: &mut sh2_core::GamepadSnapshot,
) -> bool {
    let consumed = apply_campaign_confirm_or_cancel(
        campaign_messages,
        pending,
        in_fmv,
        gp.action_triggered,
        gp.cancel_triggered,
    );
    if consumed {
        gp.action_pressed = false;
        gp.action_triggered = false;
        gp.cancel_pressed = false;
        gp.cancel_triggered = false;
    }
    consumed
}

/// Thin [`RoomController`] bridging [`CampaignOrchestrator`] to `wgpu`, audio, FMV, and UI.
pub(crate) struct CampaignRoomController;

impl CampaignRoomController {
    /// Initializes a fresh [`CampaignOrchestrator`] on `AppState` when launching a campaign
    /// from the Title Screen (`NewGame` or `Continue`).
    pub(crate) fn start_session(state: &mut AppState, is_continue: bool) {
        let scenario = state.menu_ctrl.title_sm.selected_scenario;
        let action_diff = state.menu_ctrl.title_sm.action_difficulty;
        let riddle_diff = state.menu_ctrl.title_sm.riddle_difficulty;
        let streaming_mode = state
            .menu_ctrl
            .options_menu
            .draft_config
            .video
            .outdoor_streaming_mode;
        let delayed_fade_in = state
            .menu_ctrl
            .options_menu
            .draft_config
            .game
            .enable_delayed_fade_in;

        state.async_loader.cancel_active_preserving_prewarm();
        state.drama_demo_session = None;
        state.fmv_session = None;
        state.campaign_credits_seq = None;
        state.bgm_stage_override = None;
        state.bgm_manager.stop_all(state.audio_engine.as_mut());
        state.se_pool.reset();
        state.standalone_stage_audio.reset();
        if let Some(ref mut bank) = state.audio_bank {
            bank.stop_all_looping_se();
            bank.stop_all_spatial_handles();
        }
        crate::audio_dispatch::sync_se_pool_3d_bank(state);

        let orchestrator = if is_continue {
            let stage = state.sim_core.scenario.current_stage.max(2);
            let room = Some(state.sim_core.scenario.current_room.clone());
            let pos = state.sim_core.scenario.player_position.to_array();
            let yaw = state.sim_core.scenario.player_yaw;
            CampaignOrchestrator::from_saved_stage(
                stage,
                room,
                pos,
                yaw,
                streaming_mode,
                delayed_fade_in,
            )
        } else {
            let clear_profile =
                sh2_core::campaign::ClearDataProfile::load_from_dir(&state.menu_ctrl.save_dir);
            let rng_seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| (d.as_secs() as u32) ^ d.subsec_nanos().rotate_left(13))
                .unwrap_or(0x2001_0924);
            CampaignOrchestrator::new_game_with_clear_data(
                scenario,
                action_diff,
                riddle_diff,
                clear_profile.clear_data,
                rng_seed,
                streaming_mode,
                delayed_fade_in,
            )
        };

        state.campaign_orchestrator = Some(orchestrator);
        state.campaign_loaded_room = None;
        state.outdoor_tile_pool.clear();
        state.campaign_pending_input = Default::default();
        state.campaign_messages.reset();
        state.campaign_npcs.clear();
        state.campaign_stage_props.clear();
        state.campaign_pickups.clear();

        // Initialize or restore live combat/animation/UI state so loading a save or starting a new
        // game after dying never inherits `CombatMode::Dead`, `0 HP`, `animation_locked`, or a
        // stale weapon from a prior session (`SH2-226`).
        let initial_weapon = if !is_continue {
            let base_max_hp = sh2_core::scenario::player_base_max_hp(scenario, action_diff);
            state.sim_core.scenario.max_health = base_max_hp;
            state.sim_core.scenario.health = base_max_hp;
            sh2_core::combat::WeaponGrip::None
        } else {
            let max_hp = if state.sim_core.scenario.max_health.is_finite()
                && state.sim_core.scenario.max_health > 0.0
            {
                state.sim_core.scenario.max_health
            } else {
                sh2_core::scenario::player_base_max_hp(scenario, action_diff)
            };
            state.sim_core.scenario.max_health = max_hp;
            if !state.sim_core.scenario.health.is_finite() || state.sim_core.scenario.health <= 0.0
            {
                state.sim_core.scenario.health = max_hp;
            }
            let current_weapon = state.combat_arena.player.weapon;
            let still_owned =
                sh2_core::combat::CombatController::weapon_grip_to_item_id(current_weapon)
                    .is_some_and(|id| state.sim_core.scenario.inventory_mgr.has_item(id));
            if still_owned {
                current_weapon
            } else {
                sh2_core::combat::WeaponGrip::None
            }
        };
        state.combat_arena.reset_for_session(
            state.sim_core.scenario.health,
            state.sim_core.scenario.max_health,
            initial_weapon,
        );
        state.sim_core.animation_locked = false;
        state.upper_body_split_active = false;
        state.last_combat_anim_key = None;
        state.last_combat_anim_frame = 0.0;
        state.ingame_menus.gameover = sh2_ui::GameOverScreen::new();
        state.ingame_menus.red_cross = sh2_ui::inventory::RedCrossIconState::new();
        state.clear_held_gameplay_keys();

        state
            .sim_core
            .scenario
            .cutaway_overlay
            .set_picture(None, &state.sim_core.scenario.flags);
        tracing::info!(
            "[Campaign] Started unified campaign session (scenario={:?}, continue={})",
            scenario,
            is_continue
        );
    }

    fn apply_effects(state: &mut AppState, effects: CampaignEffects) -> bool {
        let mut performed_sync_load = false;
        if let Some(ref label) = effects.show_loading_screen {
            let min_dur = state
                .menu_ctrl
                .options_menu
                .draft_config
                .debug
                .min_loading_screen_seconds as f32;
            let require_press = state
                .menu_ctrl
                .options_menu
                .draft_config
                .debug
                .require_press_to_continue;
            if !state
                .menu_ctrl
                .options_menu
                .draft_config
                .debug
                .instant_room_transitions
            {
                state.loading_screen = Some(LoadingScreen::new(label, min_dur, require_press));
            }
        }

        let prefer_sh2ee = state
            .menu_ctrl
            .options_menu
            .draft_config
            .video
            .texture_quality
            != sh2_core::config::WorldTextureQuality::OriginalPs2;

        if let Some(ref manifest) = effects.load_room {
            // Offload heavy `.map` / 4K texture / `.cld` / enemy CPU preparation to a background
            // worker thread so `RedrawRequested` keeps pumping events without OS ANR freezes
            // (`SH2-219`, Bug #10).
            let active_tex_quality = state.target_texture_quality();
            if let Some(prewarm) = state.async_loader.prewarm_room.take() {
                if prewarm.stage_id == manifest.stage_id
                    && prewarm.room_id == manifest.room_id
                    && prewarm.quality == active_tex_quality
                {
                    state.async_loader.pending_room = Some(prewarm.pending);
                }
            }
            if state.async_loader.pending_room.is_none() {
                let supports_bc = state.render_ctx.supports_bc_compression();
                let ai_diff = state.sim_core.scenario.action_difficulty.into();
                let mut needed_slots = Vec::new();
                for spawn in &manifest.enemy_spawns {
                    if !sh2_core::ai::AiSubsystem::enemy_entry_condition_met(
                        spawn.condition,
                        ai_diff,
                        &state.sim_core.scenario.flags,
                    ) {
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
                    supports_bc,
                    needed_slots,
                    missing_slots,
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
        state.campaign_messages.apply_effects(
            stage_id,
            prefer_sh2ee,
            effects.stage_message,
            effects.common_message,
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
        performed_sync_load |= state.campaign_pickups.sync_active_pickups(
            &state.render_ctx,
            &effects.active_room_pickups,
            active_tex_quality,
        );

        // Re-evaluate flag-gated manifest enemy spawns mid-stage (`ConnectCharaWorkAdminOut`
        // `0x001cafe0` / `sh2pc.exe` `0x0059dbf3..0x0059dc02`, e.g. Stage 5 `flag(43)` unlocking
        // the 57 daytime Town East street enemies after exiting the Vachss Rd tunnel).
        if let Some((manifest, _)) = state.campaign_loaded_room.as_ref() {
            let ai_diff = state.sim_core.scenario.action_difficulty.into();
            let newly_spawned = state.combat_arena.ai.sync_manifest_spawns_with_flags(
                &manifest.enemy_spawns,
                ai_diff,
                manifest.stage_id,
                &state.sim_core.scenario.flags,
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
            let _ =
                state.ensure_james_anm_path(sh2_core::animation::james_weapon_anm_rel_path(grip));
        }

        // Apply scripted mid-room enemy despawns (`shCharacter_Manage_Delete` `0x001c6610` /
        // `sh2pc.exe` `FUN_0053a700`, e.g. Stage 5 `ev_prog[3]` step `0x0d` `0x0059d69b`:
        // `FUN_0053a700(0, 0x200, 0)`).
        for despawn in &effects.scripted_enemy_despawns {
            state.combat_arena.ai.apply_scripted_enemy_despawn(despawn);
        }

        // Apply scripted mid-room enemy spawns/replacements (e.g. Stage 5 `ev_prog[3]` `0x0059d4e3`
        // `FUN_0048f810(0x200, 0, 0x8e6bb0, &zero, 0x11)` and `ev_prog[5]` `0x0059d939`
        // `FUN_0048f890(0x200, 4, 0, 0x8e6c28, 0x8e6c38, 0x10)` First Lying Figure).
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
                .and_then(|id| DRAMA_DEMO_CATALOG.iter().position(|d| d.id == id))
                .or_else(|| {
                    DRAMA_DEMO_CATALOG
                        .iter()
                        .position(|d| u32::from(d.demo_no) == demo.demo_no)
                });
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
                        let info = DRAMA_DEMO_CATALOG[catalog_idx % DRAMA_DEMO_CATALOG.len()];
                        let skip_stage_map = crate::async_loader::find_resident_cutscene_stage_map(
                            state,
                            info.stage_map_path,
                            tex_quality,
                        )
                        .is_some();
                        let gen = state.async_loader.next_generation();
                        state.async_loader.pending_cutscene =
                            Some(crate::async_loader::spawn_drama_demo_load(
                                gen,
                                catalog_idx,
                                false,
                                tex_quality,
                                state.bgm_manager.audio_pack_source,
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
                state.fmv_session = None;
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
                    .and_then(|id| DRAMA_DEMO_CATALOG.iter().position(|d| d.id == id))
                    .or_else(|| {
                        DRAMA_DEMO_CATALOG
                            .iter()
                            .position(|d| u32::from(d.demo_no) == post_demo.demo_no)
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
                        let info = DRAMA_DEMO_CATALOG[catalog_idx % DRAMA_DEMO_CATALOG.len()];
                        let skip_stage_map = crate::async_loader::find_resident_cutscene_stage_map(
                            state,
                            info.stage_map_path,
                            tex_quality,
                        )
                        .is_some();
                        let gen = state.async_loader.next_generation();
                        state.selected_drama_demo_idx = catalog_idx;
                        state.async_loader.pending_cutscene =
                            Some(crate::async_loader::spawn_drama_demo_load(
                                gen,
                                catalog_idx,
                                false,
                                tex_quality,
                                state.bgm_manager.audio_pack_source,
                                state.render_ctx.supports_bc_compression(),
                                skip_stage_map,
                                true,
                            ));
                    }
                }
            }
        }

        if effects.return_to_title {
            state.async_loader.cancel_all();
            state.campaign_orchestrator = None;
            state.campaign_loaded_room = None;
            state.outdoor_tile_pool.clear();
            state.campaign_messages.reset();
            state.campaign_npcs.clear();
            state.campaign_stage_props.clear();
            state.exit_room_to_menu(TitlePhase::MainMenu);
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

impl RoomController for CampaignRoomController {
    fn handle_key_input(state: &mut AppState, key_code: KeyCode, pressed: bool, repeat: bool) {
        let in_fmv = state
            .campaign_orchestrator
            .as_ref()
            .is_some_and(|o| matches!(o.phase, CampaignPhase::FmvPlayback { .. }));
        if in_fmv {
            if !pressed {
                // Never swallow key-release events while an FMV is playing; otherwise releasing
                // `W`/`A`/`S`/`D` during the movie leaves `state.key_forward` latched on exit (`SH2-227`).
                CombatArenaRoomController::handle_key_input(state, key_code, false, repeat);
            } else if !repeat
                && matches!(
                    key_code,
                    KeyCode::Escape
                        | KeyCode::Backspace
                        | KeyCode::Space
                        | KeyCode::Enter
                        | KeyCode::NumpadEnter
                )
            {
                state.campaign_pending_input.cancel_pressed = true;
            }
            return;
        }

        let cutaway_or_prog_active =
            cutaway::has_active_cutaway(state) || state.sim_core.scenario.prog_runner.is_running();

        if cutaway_or_prog_active {
            let dir_bit = match key_code {
                KeyCode::ArrowUp | KeyCode::KeyW => sh2_core::events::PROG_KEY_UP,
                KeyCode::ArrowDown | KeyCode::KeyS => sh2_core::events::PROG_KEY_DOWN,
                KeyCode::ArrowLeft | KeyCode::KeyA => sh2_core::events::PROG_KEY_LEFT,
                KeyCode::ArrowRight | KeyCode::KeyD => sh2_core::events::PROG_KEY_RIGHT,
                _ => 0,
            };
            if dir_bit != 0 {
                if pressed {
                    if !repeat {
                        state.campaign_pending_input.prog_dir_down |= dir_bit;
                    }
                    state.campaign_pending_input.prog_dir_held |= dir_bit;
                } else {
                    state.campaign_pending_input.prog_dir_held &= !dir_bit;
                    // Always clear the corresponding held locomotion key on release so releasing
                    // `W`/`A`/`S`/`D` during an event program (e.g. Stage 5 `cb05` `ev_prog[3]`)
                    // never leaves James walking autonomously when control returns (`SH2-227`).
                    CombatArenaRoomController::handle_key_input(state, key_code, false, repeat);
                }
                return;
            }
        }

        if pressed && !repeat {
            match key_code {
                KeyCode::KeyE | KeyCode::Enter | KeyCode::Space => {
                    let consumed = apply_campaign_confirm_or_cancel(
                        &mut state.campaign_messages,
                        &mut state.campaign_pending_input,
                        false,
                        true,
                        false,
                    );
                    if consumed || cutaway_or_prog_active || key_code != KeyCode::Space {
                        return;
                    }
                }
                KeyCode::Backspace => {
                    let consumed = apply_campaign_confirm_or_cancel(
                        &mut state.campaign_messages,
                        &mut state.campaign_pending_input,
                        false,
                        false,
                        true,
                    );
                    if consumed || cutaway_or_prog_active {
                        return;
                    }
                }
                KeyCode::KeyM => {
                    state.campaign_pending_input.overlay_toggle = Some(OverlayMenuKind::Map);
                    return;
                }
                KeyCode::KeyI | KeyCode::Tab => {
                    state.campaign_pending_input.overlay_toggle = Some(OverlayMenuKind::Inventory);
                    return;
                }
                _ => {}
            }
        }
        CombatArenaRoomController::handle_key_input(state, key_code, pressed, repeat);
    }

    fn tick_and_render_3d(
        state: &mut AppState,
        dt: Duration,
        dt_sec: f32,
        aspect: f32,
        grain_pct: u32,
        is_paused: bool,
        is_in_game: bool,
    ) {
        if state.campaign_orchestrator.is_none() {
            Self::start_session(state, false);
        }

        // Texture quality reloads are triggered asynchronously on explicit Options Apply
        // (`menu_events.rs`), never eagerly while browsing `draft_config` (`SH2-219`, Bug #24).
        let streaming_mode = state
            .menu_ctrl
            .options_menu
            .draft_config
            .video
            .outdoor_streaming_mode;
        let delayed_fade_in = state
            .menu_ctrl
            .options_menu
            .draft_config
            .game
            .enable_delayed_fade_in;

        // Poll gamepad once per frame for Campaign Confirm/Cancel edges (`SH2-213`) and cache the
        // snapshot for `CombatArenaRoomController` (`camera_wiring.rs`) to avoid double-draining `gilrs`.
        let in_fmv_for_pad = state
            .campaign_orchestrator
            .as_ref()
            .is_some_and(|o| matches!(o.phase, CampaignPhase::FmvPlayback { .. }));
        if !is_paused {
            let mut gp = state.gamepad.poll();
            apply_campaign_gamepad_snapshot(
                &mut state.campaign_messages,
                &mut state.campaign_pending_input,
                in_fmv_for_pad,
                &mut gp,
            );
            state.frame_gamepad_snapshot = Some(gp);
        } else {
            state.frame_gamepad_snapshot = None;
        }

        // Preserve queued inputs (such as `item_use_id` from Inventory `Use`/`Combine`) while
        // `is_paused` is true during the 0.5s Inventory fade-out so they are not dropped before
        // `orch.step` runs on the first unpaused frame. Also keep held `StageProgramRunner`
        // D-pad directions across frames while unpaused (SH2-165).
        let mut tick_input = if is_paused {
            sh2_core::campaign::CampaignTickInput::default()
        } else {
            let held_dir = state.campaign_pending_input.prog_dir_held;
            let input = std::mem::take(&mut state.campaign_pending_input);
            state.campaign_pending_input.prog_dir_held = held_dir;
            input
        };
        tick_input.prefer_sh2ee = state
            .menu_ctrl
            .options_menu
            .draft_config
            .video
            .texture_quality
            != sh2_core::config::WorldTextureQuality::OriginalPs2;
        tick_input.enable_sh2ee_world_fixes = state
            .menu_ctrl
            .options_menu
            .draft_config
            .game
            .enable_sh2ee_world_fixes;
        let in_drama_demo = matches!(
            state.campaign_orchestrator.as_ref().map(|o| &o.phase),
            Some(CampaignPhase::DramaDemo { .. })
        );
        tick_input.drama_demo_finished = in_drama_demo
            && state.async_loader.pending_cutscene.is_none()
            && state
                .drama_demo_session
                .as_ref()
                .is_none_or(|s| s.player.step == DramaDemoStep::Finished);
        tick_input.drama_demo_frame = in_drama_demo
            .then(|| {
                state
                    .drama_demo_session
                    .as_ref()
                    .map(|s| s.player.msg_frame.max(s.player.scene_frame))
            })
            .flatten();
        let was_fmv = matches!(
            state.campaign_orchestrator.as_ref().map(|o| &o.phase),
            Some(CampaignPhase::FmvPlayback { .. })
        );
        let was_fmv_playing = matches!(
            state.campaign_orchestrator.as_ref().map(|o| &o.phase),
            Some(CampaignPhase::FmvPlayback {
                exit_state: sh2_core::campaign::FmvExitState::Playing,
                ..
            })
        );
        tick_input.fmv_finished = state.fmv_session.is_none()
            && state.async_loader.pending_fmv.is_none()
            && was_fmv_playing;
        tick_input.active_stage_se_ids = crate::audio_dispatch::collect_active_stage_se_ids(state);
        // `SLUS_202.28` `PlayerEventDeadAnimeFinish` (`0x00283820`, `DAT_003c8410 == 2`):
        // while `CombatMode::Dying` is playing, hold off Game Over fade-out until collapse finishes.
        tick_input.player_death_anim_in_progress =
            state.combat_arena.player.mode == sh2_core::combat::CombatMode::Dying;
        let was_player_locked = state
            .campaign_orchestrator
            .as_ref()
            .is_some_and(|o| o.player_locked);
        let was_game_over = matches!(
            state.campaign_orchestrator.as_ref().map(|o| &o.phase),
            Some(CampaignPhase::GameOver)
        );
        if was_game_over {
            // Confirm/Cancel during Game Over skips into smooth fade-out (`sh2pc.exe` `FUN_00497ad0`)
            // rather than hard-cutting straight to Title before `GameOverScreen` finishes fading.
            if tick_input.confirm_terminal_exit
                || tick_input.action_pressed
                || tick_input.cancel_pressed
            {
                state.ingame_menus.gameover.request_skip();
                tick_input.confirm_terminal_exit = false;
                tick_input.action_pressed = false;
                tick_input.cancel_pressed = false;
            }
            tick_input.gameover_finished = state.ingame_menus.gameover.is_done();
        }

        if let Some(ref mut ls) = state.loading_screen {
            ls.tick(dt_sec);
        }

        // Clamp single-frame campaign delta to PS2 `shSetDF(2)` (`2.0 / 60.0` s, `SLUS_202.28`
        // `0x00220170`) so any OS/load hiccup cannot consume an entire fade ramp in one tick.
        let campaign_dt_sec = dt_sec.min(2.0 / 60.0);
        // Only step `CampaignOrchestrator` and apply its `CampaignEffects` when `!is_paused`.
        // In `SLUS_202.28` `PlayableMain` (`0x0020b3c0`, `gamemain.c:462-636`), `ChizuMain`
        // (`0x001c6b90`, `Event/chizu.c:23-165`), `PauseDisp` (`0x00298bb0`, `pause.c:89-217`),
        // and retail `sh2pc.exe` `FUN_0049e2e0` (`0x0049e2e0`) / `FUN_00401700` (`0x00401700`),
        // opening or closing Map (`M`), Pause, Inventory, Memo, Save/Load, or Options never
        // evicts or reloads resident 3D stage/NPC/prop models. Applying a default (empty)
        // `CampaignEffects` while `is_paused` would evict every resident NPC (wiping
        // `anim_clocks`) and every `Model_List` prop, stalling on the first unpaused frame
        // (`SH2-210`).
        let effects = if let Some(mut orch) = state.campaign_orchestrator.take() {
            let eff = step_campaign_orchestrator_if_unpaused(
                &mut orch,
                &mut state.sim_core,
                &tick_input,
                campaign_dt_sec,
                streaming_mode,
                delayed_fade_in,
                is_paused,
            );
            state.campaign_orchestrator = Some(orch);
            eff
        } else {
            None
        };

        let is_fmv_now = matches!(
            state.campaign_orchestrator.as_ref().map(|o| &o.phase),
            Some(CampaignPhase::FmvPlayback { .. })
        );
        let now_fmv_fading_skip = matches!(
            state.campaign_orchestrator.as_ref().map(|o| &o.phase),
            Some(CampaignPhase::FmvPlayback {
                exit_state: sh2_core::campaign::FmvExitState::FadingOutSkip,
                ..
            })
        );
        if was_fmv_playing && now_fmv_fading_skip {
            let fade_dur =
                Duration::from_secs_f32(1.0 / sh2_core::campaign::PS2_DEFAULT_FADE_SPEED);
            fade_out_fmv_audio(state, fade_dur);
        }
        if was_fmv && !is_fmv_now {
            stop_active_fmv_session_with_bgm_policy(state, false);
        }

        let (allow_sim, performed_sync_load) = match effects {
            Some(effects) => {
                let allow = effects.allow_gameplay_sim;
                let synced = Self::apply_effects(state, effects);
                (allow, synced)
            }
            None => (false, false),
        };

        // Drain completed background outdoor `.map` + `.cld` tile loads (`SH2-183`, `SH2-219`).
        // Limit to 1 tile upload per frame so 4K tile swaps never spike frame time.
        const MAX_OUTDOOR_UPLOADS_PER_FRAME: usize = 1;
        let uploaded_blocks = state
            .outdoor_tile_pool
            .poll_uploads(&state.render_ctx, MAX_OUTDOOR_UPLOADS_PER_FRAME);
        if !uploaded_blocks.is_empty() {
            if let Some(ref mut orch) = state.campaign_orchestrator {
                for block_no in uploaded_blocks {
                    orch.outdoor_streamer.mark_resident(block_no);
                }
            }
        }
        if let Some(merged_collision) = state.outdoor_tile_pool.take_merged_collision_if_dirty() {
            state.sim_core.collision = merged_collision;
        }

        match state.campaign_orchestrator.as_ref().map(|o| &o.phase) {
            Some(CampaignPhase::GameOver) => {
                if !was_game_over {
                    state.ingame_menus.gameover = sh2_ui::GameOverScreen::new();
                    // `sh2pc.exe` `FUN_00497ad0` (`0x00497ad0`, `0x3f4` + `0xeaef`):
                    // silence active stage BGM and looping/spatial SEs when entering Game Over.
                    state.bgm_manager.stop_all(state.audio_engine.as_mut());
                    state.se_pool.reset();
                    state.standalone_stage_audio.reset();
                    if let Some(ref mut bank) = state.audio_bank {
                        bank.stop_all_looping_se();
                        bank.stop_all_spatial_handles();
                    }
                }
                state.ingame_menus.gameover.tick(dt_sec);
            }
            Some(CampaignPhase::ActiveGameplay) => {
                state.ingame_menus.red_cross.tick(
                    dt_sec,
                    state.sim_core.scenario.health,
                    state.sim_core.scenario.max_health,
                );
            }
            Some(CampaignPhase::OverlayMenu(OverlayMenuKind::Save)) => {
                if state.ingame_menus.save_load.is_none() {
                    state.clear_held_gameplay_keys();
                    state.ingame_menus.save_load =
                        Some(crate::ingame_menus::build_save_load_screen(
                            state,
                            sh2_ui::SaveLoadMode::Save,
                        ));
                }
                if let Some(ref mut sl) = state.ingame_menus.save_load {
                    sl.tick(dt_sec);
                }
            }
            Some(CampaignPhase::OverlayMenu(OverlayMenuKind::Map)) => {
                if !state.ingame_menus.map_viewer.is_open {
                    crate::ingame_menus::open_map_direct(state, false);
                }
            }
            Some(CampaignPhase::OverlayMenu(OverlayMenuKind::Inventory)) => {
                if !state.ingame_menus.inventory.is_open {
                    crate::ingame_menus::open_inventory(state);
                }
            }
            Some(CampaignPhase::OverlayMenu(OverlayMenuKind::Memo)) => {
                if !state.ingame_menus.memo_reader.is_open {
                    crate::ingame_menus::open_memo_reader(state, false);
                }
            }
            Some(CampaignPhase::EndingCredits {
                ending_stage,
                showing_results: false,
            }) => {
                let stage = *ending_stage;
                let seq = state.campaign_credits_seq.get_or_insert_with(|| {
                    let ending = match stage {
                        48 => sh2_core::endings::GameEnding::Leave,
                        49 => sh2_core::endings::GameEnding::Maria,
                        50 => sh2_core::endings::GameEnding::InWater,
                        51 => sh2_core::endings::GameEnding::Rebirth,
                        52 => sh2_core::endings::GameEnding::Dog,
                        53 => sh2_core::endings::GameEnding::Ufo,
                        54 => sh2_core::endings::GameEnding::BornFromAWish,
                        _ => sh2_core::endings::GameEnding::Leave,
                    };
                    sh2_ui::credits::EndingCreditsSequence::start(ending)
                });
                seq.tick(dt_sec, false);
                seq.prepare_ufo_slide_from_disk(&state.bgm_manager.game_root);
            }
            _ => {}
        }

        let now_in_drama_demo = matches!(
            state.campaign_orchestrator.as_ref().map(|o| &o.phase),
            Some(CampaignPhase::DramaDemo { .. })
        );
        let now_player_locked = state
            .campaign_orchestrator
            .as_ref()
            .is_some_and(|o| o.player_locked);
        if in_drama_demo != now_in_drama_demo
            || was_fmv != is_fmv_now
            || was_player_locked != now_player_locked
        {
            // Match `sh2pc.exe` `FUN_005389c0` / `FUN_0053b4a0` (`0x0059d6c0..0x0059d6c8`):
            // reset latched movement/action keys whenever entering or exiting a cutscene, FMV,
            // or locked stage event program so stale pre-cutscene input never drives James
            // autonomously once gameplay resumes (`SH2-227`).
            state.clear_held_gameplay_keys();
        }
        if (in_drama_demo && !now_in_drama_demo) || (was_fmv && !is_fmv_now && !now_in_drama_demo) {
            state.async_loader.pending_cutscene = None;
            state.drama_demo_session = None;
            if in_drama_demo && !now_in_drama_demo {
                // Re-anchor NPC gameplay idle clips on cutscene exit (`sh2pc.exe` `0x005a07d9`,
                // `0x0059f516`, `0x0059f636`: `shCharacterHumanAGLAnimeSetP(angela, 0x0f3e)`).
                state.campaign_npcs.reset_anim_clocks();
            }
            if let Some(ref mut eng) = state.audio_engine {
                eng.stop_voice(Duration::from_millis(50));
            }
        }

        let fmv_exit_state = match state.campaign_orchestrator.as_ref().map(|o| &o.phase) {
            Some(CampaignPhase::FmvPlayback { exit_state, .. }) => Some(*exit_state),
            _ => None,
        };
        if let Some(exit_state) = fmv_exit_state {
            let keep_bgm_active = state
                .fmv_session
                .as_ref()
                .and_then(|s| sh2_audio::cutscene_bgm::find_cutscene_audio_mapping(s.meta.id))
                .is_some_and(|m| {
                    m.bgm_action == sh2_audio::cutscene_bgm::CutsceneBgmAction::KeepActive
                });
            if keep_bgm_active && is_in_game {
                crate::rooms::combat_arena::render::step_audio_managers(state, dt, is_paused);
            }
            if state.fmv_session.is_none() {
                clear_ldr_output_black(state);
            } else {
                let effective_dt = match exit_state {
                    sh2_core::campaign::FmvExitState::Playing => dt_sec,
                    sh2_core::campaign::FmvExitState::FadingOutSkip => 0.0,
                };
                let _ = tick_and_render_fmv_frame(state, effective_dt, aspect, grain_pct, false);
            }
        } else if now_in_drama_demo && state.drama_demo_session.is_none() {
            // Cutscene is preparing on a background worker thread (`SH2-219`); keep the screen
            // cleanly black while pumping `winit` events.
            clear_ldr_output_black(state);
        } else {
            // During `DramaDemo`, keep `is_paused` false (unless user opened Pause Menu) so
            // `step_cutscene_player` advances the `.dds` cutscene while `locks_gameplay_input()`
            // suppresses player locomotion.
            let render_paused = if now_in_drama_demo {
                is_paused
            } else {
                is_paused || !allow_sim || state.async_loader.is_blocking_gameplay()
            };
            let (render_dt, render_dt_sec) = if performed_sync_load {
                (Duration::ZERO, 0.0)
            } else {
                (dt, campaign_dt_sec)
            };
            CombatArenaRoomController::tick_and_render_3d(
                state,
                render_dt,
                render_dt_sec,
                aspect,
                grain_pct,
                render_paused,
                is_in_game,
            );
        }

        // Always discard any unconsumed per-frame gamepad snapshot (e.g., during FMV, locked
        // message frames, overlays, or transitions) so stale input never leaks into a later frame.
        state.frame_gamepad_snapshot = None;
    }

    fn render_hud(
        state: &mut AppState,
        encoder: &mut wgpu::CommandEncoder,
        surface_view: &wgpu::TextureView,
    ) {
        let Some(ref orch) = state.campaign_orchestrator else {
            return;
        };
        let fade_alpha = orch.fade.black_alpha();
        let phase_snapshot = orch.phase.clone();
        let play_time_secs = orch.play_time_secs;

        let font = sh2_ui::AtlasFont::shared(None);
        match phase_snapshot {
            CampaignPhase::GameOver => {
                crate::ingame_menus::ensure_gameover_tex_loaded(state);
                state.begin_hud_overlay();
                let tex = state
                    .ingame_menus
                    .cached_gameover_tex
                    .as_ref()
                    .map(|(w, h, rgba)| (rgba.as_slice(), *w, *h));
                sh2_ui::draw_gameover_screen(
                    &state.ingame_menus.gameover,
                    tex,
                    font,
                    &mut state.menu_rasterizer,
                );
                state.finish_hud_overlay(encoder, surface_view);
                return;
            }
            CampaignPhase::OverlayMenu(OverlayMenuKind::Save) => {
                let scenario = state.menu_ctrl.title_sm.selected_scenario;
                crate::ingame_menus::ensure_savebg_loaded(state, scenario);
                if state.ingame_menus.save_load.is_none() {
                    state.ingame_menus.save_load =
                        Some(crate::ingame_menus::build_save_load_screen(
                            state,
                            sh2_ui::SaveLoadMode::Save,
                        ));
                }
                state.begin_hud_overlay();
                let bg = state
                    .ingame_menus
                    .cached_savebg_tex
                    .as_ref()
                    .map(|(w, h, rgba)| (rgba.as_slice(), *w, *h));
                if let Some(ref sl) = state.ingame_menus.save_load {
                    sh2_ui::draw_save_load_screen(sl, bg, font, &mut state.menu_rasterizer);
                }
                if let Some((mx, my)) = state.last_cursor_pos {
                    let norm_x = (mx as f32) / state.surface_config.width.max(1) as f32;
                    let norm_y = (my as f32) / state.surface_config.height.max(1) as f32;
                    sh2_ui::menu::draw_pc_mouse_cursor(&mut state.menu_rasterizer, norm_x, norm_y);
                }
                state.finish_hud_overlay(encoder, surface_view);
                return;
            }
            CampaignPhase::EndingCredits {
                showing_results: true,
                ending_stage,
            } => {
                let clear_profile =
                    sh2_core::campaign::ClearDataProfile::load_from_dir(&state.menu_ctrl.save_dir);
                let action = state.sim_core.scenario.action_difficulty;
                let riddle = state.sim_core.scenario.riddle_difficulty;
                let preset = state
                    .menu_ctrl
                    .options_menu
                    .original_config
                    .detect_enhanced_preset();
                let ruleset = if preset == sh2_core::config::EnhancedPreset::Ps2Authentic {
                    sh2_core::endings::RankingRuleset::Ps2Original
                } else {
                    sh2_core::endings::RankingRuleset::PcDirectorCut
                };
                let mut info = state.sim_core.scenario.playing_info.clone();
                info.stage = ending_stage as u8;
                info.time = play_time_secs as f32;
                info.savecount = info.savecount.max(
                    state
                        .ingame_menus
                        .save_load
                        .as_ref()
                        .and_then(|sl| sl.slots.iter().map(|s| s.snapshot.save_count).max())
                        .unwrap_or(0) as u16,
                );
                info.clear_end_kind =
                    sh2_core::endings::ClearEndKind::from_clear_data(clear_profile.clear_data);
                info.clear_end_number = clear_profile.clear_data.clear_count;
                info.battle_level = match action {
                    sh2_core::config::ActionDifficulty::Beginner => 0,
                    sh2_core::config::ActionDifficulty::Easy => 1,
                    sh2_core::config::ActionDifficulty::Normal => 2,
                    sh2_core::config::ActionDifficulty::Hard => 3,
                };
                info.riddle_level = match riddle {
                    sh2_core::config::RiddleDifficulty::Easy => 0,
                    sh2_core::config::RiddleDifficulty::Normal => 1,
                    sh2_core::config::RiddleDifficulty::Hard => 2,
                    sh2_core::config::RiddleDifficulty::Extra => 3,
                };
                info.item_get = info.item_get.max(
                    state
                        .sim_core
                        .scenario
                        .inventory_mgr
                        .total_items_picked_up(),
                );
                info.hidden_item_get = state.sim_core.scenario.inventory_mgr.secret_items_mask();
                let current_ending = sh2_ui::results::state::ending_from_stage(ending_stage as u8)
                    .unwrap_or(sh2_core::endings::GameEnding::Leave);
                let results = sh2_ui::ResultsScreen::from_playing_info_with_ending(
                    &info,
                    current_ending,
                    action,
                    riddle,
                    ruleset,
                );
                state.reset_hud_overlay_tint();
                let vp = (state.menu_rasterizer.width, state.menu_rasterizer.height);
                let fp = sh2_ui::results_render_fingerprint(&results, vp);
                let needs_redraw = state.menu_overlay_fingerprint != Some(fp);
                if needs_redraw {
                    sh2_ui::draw_results_screen(&results, font, &mut state.menu_rasterizer);
                    state.menu_overlay_fingerprint = Some(fp);
                }
                state.present_hud_overlay(encoder, surface_view, needs_redraw);
                return;
            }
            CampaignPhase::EndingCredits {
                showing_results: false,
                ..
            } => {
                state.begin_hud_overlay();
                if let Some(ref seq) = state.campaign_credits_seq {
                    seq.render(&mut state.menu_rasterizer, font);
                }
                state.finish_hud_overlay(encoder, surface_view);
                return;
            }
            CampaignPhase::FmvPlayback { .. } => {
                state.begin_hud_overlay();
                render_fmv_subtitles(state);
                if fade_alpha > 0.005 {
                    let w = state.menu_rasterizer.width;
                    let h = state.menu_rasterizer.height;
                    let a = (fade_alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
                    state.menu_rasterizer.fill_rect(0, 0, w, h, [0, 0, 0, a]);
                }
                state.finish_hud_overlay(encoder, surface_view);
                return;
            }
            CampaignPhase::OverlayMenu(_) => {
                crate::ingame_menus::render_overlay(state, encoder, surface_view);
                return;
            }
            _ => {}
        }

        let show_red_cross = state
            .menu_ctrl
            .options_menu
            .draft_config
            .game
            .show_low_health_cross
            && matches!(phase_snapshot, CampaignPhase::ActiveGameplay)
            && state.ingame_menus.red_cross.alpha_u8() > 0;
        let has_cutaway = cutaway::has_active_cutaway(state);
        if !has_cutaway {
            state.native_cutaway_surface = None;
        }
        let active_msg = state
            .campaign_messages
            .active_page_text()
            .map(str::to_string);
        let active_spans = state
            .campaign_messages
            .active_page_spans()
            .map(<[(u8, String)]>::to_vec);

        if fade_alpha <= 0.005 && !show_red_cross && !has_cutaway && active_msg.is_none() {
            CombatArenaRoomController::render_hud(state, encoder, surface_view);
            return;
        }

        if has_cutaway {
            cutaway::render_campaign_cutaway_native(state, encoder, surface_view);
        }

        let needs_hud_pass =
            (show_red_cross && !has_cutaway) || active_msg.is_some() || fade_alpha > 0.005;
        if needs_hud_pass {
            if show_red_cross && !has_cutaway {
                crate::ingame_menus::ensure_red_cross_tex_loaded(state);
            }
            state.begin_hud_overlay();
            if show_red_cross && !has_cutaway {
                let rc_tex = state
                    .ingame_menus
                    .cached_red_cross_tex
                    .as_ref()
                    .map(|(w, h, rgba)| (rgba.as_slice(), *w, *h));
                state
                    .ingame_menus
                    .red_cross
                    .draw(rc_tex, &mut state.menu_rasterizer);
            }
            if let Some(ref text) = active_msg {
                // Exact 1:1 `EvSubPictureFilter` (`0x001acdf0`) + `EvSubPictureEnd` (`0x001ace70`,
                // `Event/event_sub.c:590-604`) & `sh2pc.exe` `0x005a0b3d`: 50% black dim overlay
                // (`FIX = 64/128 -> alpha = 128`) over cutaway stills during item/inspect messages.
                if has_cutaway {
                    let w = state.menu_rasterizer.width;
                    let h = state.menu_rasterizer.height;
                    state.menu_rasterizer.fill_rect(
                        0,
                        0,
                        w,
                        h,
                        [0, 0, 0, cutaway::EV_SUB_PICTURE_FILTER_ALPHA_U8],
                    );
                }
                if let Some(ref spans) = active_spans {
                    messages::draw_campaign_message_spans(&mut state.menu_rasterizer, spans);
                } else {
                    messages::draw_campaign_message(&mut state.menu_rasterizer, text);
                }
            }
            if fade_alpha > 0.005 {
                let w = state.menu_rasterizer.width;
                let h = state.menu_rasterizer.height;
                let a = (fade_alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
                state.menu_rasterizer.fill_rect(0, 0, w, h, [0, 0, 0, a]);
            }
            state.finish_hud_overlay(encoder, surface_view);
        }
    }
}
