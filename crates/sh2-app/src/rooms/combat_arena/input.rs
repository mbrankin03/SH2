//! Keyboard input handling for 3D Stage Exploration & Combat Arena (`SH2-13` / `SH2-57` / `SH2-63`).

use std::time::Duration;
use winit::keyboard::KeyCode;

use crate::assets::open_drama_demo_session;
use crate::state::AppState;
use sh2_audio::{play_menu_sound, SoundCueKind};
use sh2_core::{drama_demo_catalog_get, drama_demo_catalog_len};

/// Returns `true` while a `DramaDemo` cutscene locks gameplay input — including the async load
/// window where `CampaignPhase::DramaDemo` is active while `pending_cutscene.is_some()` and
/// `drama_demo_session` is still `None` (`SH2-340`).
#[must_use]
pub(crate) fn is_cutscene_input_locked(
    drama_demo_locks_input: bool,
    campaign_phase: Option<&sh2_core::campaign::CampaignPhase>,
) -> bool {
    drama_demo_locks_input
        || matches!(
            campaign_phase,
            Some(sh2_core::campaign::CampaignPhase::DramaDemo { .. })
        )
}

pub(super) fn handle_combat_arena_key_input(
    state: &mut AppState,
    key_code: KeyCode,
    pressed: bool,
    repeat: bool,
) {
    // When an in-engine real-time 3D cutscene (`DramaDemoPlayer`) is active or loading async,
    // lock gameplay locomotion and pause menu (`SH2-63`, `SH2-340`); allow `Escape` / `Backspace`
    // / `Enter` to skip (`DramaDemoSkipLast`) or `,` / `.` to cycle the cutscene catalog.
    let drama_demo_locks = state
        .drama_demo_session
        .as_ref()
        .is_some_and(|s| s.player.locks_gameplay_input());
    if is_cutscene_input_locked(
        drama_demo_locks,
        state.campaign_orchestrator.as_ref().map(|o| &o.phase),
    ) {
        handle_cutscene_locked_input(state, key_code, pressed, repeat);
        return;
    }

    let is_campaign = state.campaign_orchestrator.is_some();

    // Route 3D Story Progression Checkpoints (`[PgUp/PgDn]`), interactive cutaway modal (`[E/Enter]`),
    // and NG+ Secret Weapon / UFO / Ending Judge shortcuts (`[7/8/U/L]`) (`SH2-65`).
    // Never execute debug Story Checkpoint shortcuts during unified Campaign mode (`SH2-162`).
    #[cfg(feature = "dev-tools")]
    if !is_campaign
        && super::story_input::handle_3d_story_key_input(state, key_code, pressed, repeat)
    {
        update_accumulated_directional_input(state);
        return;
    }

    match key_code {
        KeyCode::Escape | KeyCode::Backspace if pressed => {
            // `SLUS_202.28` `EventMain` (`0x001a7810`, `Event/event.c:258-302`): suppress Pause
            // menu during player death collapse, Game Over, Save fade, or room/door transitions
            // (`SH2-226`, `SH2-340`).
            let death_or_gameover_locked = matches!(
                state.combat_arena.player.mode,
                sh2_core::combat::CombatMode::Dying | sh2_core::combat::CombatMode::Dead
            ) || matches!(
                state.campaign_orchestrator.as_ref().map(|o| &o.phase),
                Some(
                    sh2_core::campaign::CampaignPhase::GameOverFadeOut
                        | sh2_core::campaign::CampaignPhase::GameOver
                        | sh2_core::campaign::CampaignPhase::SavePointFadeOut { .. }
                        | sh2_core::campaign::CampaignPhase::SaveMenuFadeOut
                        | sh2_core::campaign::CampaignPhase::DoorTransition { .. }
                        | sh2_core::campaign::CampaignPhase::RoomLoading { .. }
                )
            );
            if death_or_gameover_locked {
                return;
            }
            state.clear_held_gameplay_keys();
            let stage_name = state.active_test_room.label();
            let can_save = state
                .menu_ctrl
                .options_menu
                .original_config
                .game
                .save_anywhere;
            state
                .menu_ctrl
                .pause_menu
                .open(can_save, stage_name, state.sim_time as f64);
            state.sync_cursor_grab_for_camera();
            if let Some(ref mut engine) = state.audio_engine {
                let _ =
                    play_menu_sound(engine, state.audio_bank.as_ref(), SoundCueKind::CursorMove);
            }
            tracing::info!("Paused gameplay -> In-Game Pause Menu opened.");
            return;
        }
        KeyCode::KeyW | KeyCode::ArrowUp => state.key_forward = pressed,
        KeyCode::KeyS | KeyCode::ArrowDown => state.key_backward = pressed,
        KeyCode::KeyA | KeyCode::ArrowLeft => state.key_left = pressed,
        KeyCode::KeyD | KeyCode::ArrowRight => state.key_right = pressed,
        KeyCode::KeyI => state.key_look_up = pressed,
        KeyCode::KeyK => state.key_look_down = pressed,
        KeyCode::KeyJ => state.key_look_left = pressed,
        KeyCode::KeyL => state.key_look_right = pressed,
        KeyCode::ShiftLeft | KeyCode::ShiftRight => {
            // Authentic Run / Guard binding (`_DAT_0116db3c` in `SLUS_202.28` `PlayerChectGuardSuccess`
            // `0x001101d0`; `DAT_00932ca4` in `sh2pc.exe` `0x00534210`).
            if pressed && !state.key_run_held {
                state.key_guard_pressed = true;
            }
            state.key_run_held = pressed;
            state.sim_core.input.state.is_running = pressed;
        }
        KeyCode::KeyV if pressed && !repeat => {
            let next_mode = state
                .sim_core
                .active_camera_mode()
                .cycle_with_preset(state.sim_core.modern_camera.cycle_preset);
            state.sim_core.input.press_camera_mode_cycle();
            tracing::info!(
                "[Camera] Cycling gameplay camera mode -> {:?} ({})",
                next_mode,
                next_mode.label()
            );
        }
        KeyCode::KeyX if pressed && !repeat => {
            let next_shoulder = state.sim_core.modern_camera.ots.shoulder_side.toggle();
            state.sim_core.input.press_shoulder_swap();
            tracing::info!(
                "[Camera] Swapping OTS shoulder -> {:?} ({})",
                next_shoulder,
                next_shoulder.label()
            );
        }
        KeyCode::KeyQ if pressed && !repeat => {
            state.sim_core.input.press_quick_turn();
            tracing::info!("[Camera] Triggered 180° Quick Turn");
        }
        KeyCode::KeyF if pressed && !repeat => {
            let locked_in_campaign = is_campaign
                && (state
                    .campaign_orchestrator
                    .as_ref()
                    .is_some_and(|o| o.player_locked)
                    || state.campaign_messages.has_standalone_active());
            if !locked_in_campaign
                && state.sim_core.scenario.has_flashlight()
                && !state.sim_core.scenario.flags.get(272)
            {
                let is_on = state.sim_core.scenario.toggle_flashlight();
                if let (Some(eng), Some(bank)) =
                    (state.audio_engine.as_mut(), state.audio_bank.as_ref())
                {
                    let _ = bank.play_flashlight_toggle(eng, is_on);
                }
            }
        }
        KeyCode::KeyC if pressed && !repeat && !is_campaign => {
            state.active_maria = !state.active_maria;
            state.sim_core.scenario.character = if state.active_maria {
                sh2_core::scenario::PlayableCharacter::Maria
            } else {
                sh2_core::scenario::PlayableCharacter::James
            };
            let locomotion_clips = if state.active_maria {
                sh2_core::CharacterLocomotionClips::MARIA
            } else {
                sh2_core::CharacterLocomotionClips::JAMES
            };
            state.sim_core.set_locomotion_clips(locomotion_clips);
            tracing::info!(
                "Switched active character to: {}",
                if state.active_maria { "Maria" } else { "James" }
            );
        }
        // Volumetric Fog calibration shortcuts (matching PS2 dbg_fogparm_ctl / dbg_ambifog_ctl; debug rooms only)
        KeyCode::BracketLeft | KeyCode::BracketRight if pressed && !is_campaign => {
            let delta = if key_code == KeyCode::BracketRight {
                0.05
            } else {
                -0.05
            };
            state.fog_uniforms.density = (state.fog_uniforms.density + delta).clamp(0.0, 2.0);
            state.render_ctx.update_fog(&state.fog_uniforms);
            tracing::info!("[Fog Tweak] Density: {:.2}", state.fog_uniforms.density);
        }
        KeyCode::Minus | KeyCode::Equal if pressed && !is_campaign => {
            let delta = if key_code == KeyCode::Equal {
                1000.0
            } else {
                -1000.0
            };
            state.fog_uniforms.fog_far = (state.fog_uniforms.fog_far + delta)
                .clamp(state.fog_uniforms.fog_near + 500.0, 60000.0);
            state.render_ctx.update_fog(&state.fog_uniforms);
            tracing::info!("[Fog Tweak] fog_far: {:.0}", state.fog_uniforms.fog_far);
        }
        KeyCode::KeyM if pressed && !is_campaign => {
            state.fog_uniforms.curve_type = (state.fog_uniforms.curve_type + 1) % 3;
            state.render_ctx.update_fog(&state.fog_uniforms);
        }
        KeyCode::F2 if pressed && !repeat && !is_campaign => {
            state.debug_collision_overlay = !state.debug_collision_overlay;
            state
                .menu_ctrl
                .options_menu
                .original_config
                .debug
                .show_collision_wireframe = state.debug_collision_overlay;
            state
                .menu_ctrl
                .options_menu
                .draft_config
                .debug
                .show_collision_wireframe = state.debug_collision_overlay;
        }
        KeyCode::F1 if pressed && !is_campaign => {
            state.debug_camera_hud = !state.debug_camera_hud;
        }
        // Authentic Combat controls (Space to Attack, R to Ready; 1..8 debug weapon shortcuts in Test Rooms only)
        KeyCode::KeyR => {
            state.key_ready_held = pressed;
        }
        KeyCode::Space => {
            if pressed && !state.key_attack_held {
                state.key_attack_pressed = true;
            }
            state.key_attack_held = pressed;
        }
        KeyCode::Digit1
        | KeyCode::Digit2
        | KeyCode::Digit3
        | KeyCode::Digit4
        | KeyCode::Digit5
        | KeyCode::Digit6
        | KeyCode::Digit7
        | KeyCode::Digit8
            if pressed && !is_campaign =>
        {
            equip_weapon_shortcut(state, key_code);
        }
        // Teleport / cycle selected enemy right in front of James for testing combat & grab interactions (debug rooms only)
        KeyCode::Tab if pressed && !is_campaign && !state.combat_arena.ai.enemies.is_empty() => {
            cycle_and_teleport_active_enemy(state);
        }
        // Toggle between 4K AI Master, SH2:EE HD, and Original PS2 world & character textures (`SH2-92`)
        KeyCode::KeyT if pressed && !repeat => {
            cycle_world_texture_quality(state);
        }
        // Toggle between SH2:EE 48kHz Lossless (`sh2e/sound/`) and Original PS2/PC (`data/sound/`) BGM & SFX packs (`SH2-60` / `SH2-61`; debug rooms only)
        KeyCode::KeyB if pressed && !repeat && !is_campaign => {
            toggle_audio_pack_source(state);
        }
        // Cycle BGM stage presets (`SeBgmChange` / `SeBgmManager` multi-channel AIX & ADX verification; debug rooms only)
        KeyCode::KeyN if pressed && !repeat && !is_campaign => {
            cycle_bgm_stage_preset(state);
        }
        // Launch or cycle in-engine real-time 3D cutscene (`DramaDemoPlayer`, `SH2-63`; debug rooms only)
        KeyCode::KeyG if pressed && !repeat && !is_campaign => {
            open_current_drama_demo(state);
        }
        KeyCode::Period | KeyCode::Comma if pressed && !repeat && !is_campaign => {
            step_selected_drama_demo(state, key_code == KeyCode::Period, false);
        }
        _ => {}
    }

    // Count any key press while held in grapple for authentic struggle meter drain (0x5565c0).
    // Filter out OS key repeat so holding a movement/run key does not drain 4s in 0.45s.
    if pressed && !repeat && state.combat_arena.player.mode == sh2_core::combat::CombatMode::Held {
        state.struggle_button_press_count += 1;
    }

    update_accumulated_directional_input(state);
}

fn handle_cutscene_locked_input(
    state: &mut AppState,
    key_code: KeyCode,
    pressed: bool,
    repeat: bool,
) {
    state.clear_held_gameplay_keys();
    let is_campaign = state.campaign_orchestrator.is_some();

    if pressed {
        match key_code {
            KeyCode::Escape | KeyCode::Backspace | KeyCode::Enter if !repeat => {
                if is_campaign {
                    // Route campaign cutscene skip through `CampaignOrchestrator` so
                    // `apply_post_demo_stage_flags_with_rng` and exact `sh2pc.exe`
                    // `CharaSetPos` (`post_pos`/`post_yaw`) execute atomically (`SH2-207`).
                    state.campaign_pending_input.cancel_pressed = true;
                    if let Some(ref mut eng) = state.audio_engine {
                        eng.stop_voice(Duration::from_millis(40));
                    }
                } else {
                    skip_active_drama_demo(state);
                }
            }
            KeyCode::KeyG if !repeat && !is_campaign => {
                skip_active_drama_demo(state);
            }
            KeyCode::Period | KeyCode::Comma if !repeat && !is_campaign => {
                step_selected_drama_demo(state, key_code == KeyCode::Period, true);
            }
            KeyCode::KeyT if !repeat => {
                cycle_world_texture_quality(state);
            }
            KeyCode::KeyV if !repeat && !is_campaign => {
                if let Some(ref mut session) = state.drama_demo_session {
                    let next_mode = session.player.widescreen_mode.next();
                    let aspect = session.player.viewport_aspect;
                    session.player.set_widescreen_config(aspect, next_mode);
                    tracing::info!(
                        "[Cutscene Widescreen] Switched CutsceneWidescreenMode -> {:?} ({})",
                        next_mode,
                        next_mode.label()
                    );
                }
            }
            KeyCode::ArrowRight | KeyCode::BracketRight if !is_campaign => {
                let subs = state.menu_ctrl.options_menu.original_config.game.subtitles;
                if let Some(ref mut session) = state.drama_demo_session {
                    let target = (session.player.scene_frame + 150.0)
                        .min(session.player.total_frames() as f32 - 1.0);
                    session.player.seek_to_frame(target, subs);
                }
            }
            KeyCode::ArrowLeft | KeyCode::BracketLeft if !is_campaign => {
                let subs = state.menu_ctrl.options_menu.original_config.game.subtitles;
                if let Some(ref mut session) = state.drama_demo_session {
                    let target = (session.player.scene_frame - 150.0).max(0.0);
                    session.player.seek_to_frame(target, subs);
                }
            }
            _ => {}
        }
    }
}

fn skip_active_drama_demo(state: &mut AppState) {
    if let Some(mut session) = state.drama_demo_session.take() {
        session.player.skip();
        if let Some((final_pos, final_yaw)) = session.player.player_handoff_transform() {
            state
                .sim_core
                .handoff_player_after_cutscene(final_pos, final_yaw);
        } else {
            state.sim_core.sync_cutscene_handoff(None);
        }
        if let Some(ref mut eng) = state.audio_engine {
            eng.stop_voice(Duration::from_millis(40));
        }
        tracing::info!(
            "[Cutscene Player] Skipped DramaDemo #{}: '{}' -> returned control to gameplay.",
            session.player.info.demo_no,
            session.player.info.title
        );
    }
}

fn equip_weapon_shortcut(state: &mut AppState, key_code: KeyCode) {
    use sh2_core::combat::{CombatMode, WeaponGrip};
    let ready_held = state.key_ready_held || state.sim_core.input.state.ready_weapon_pressed;
    let p = &mut state.combat_arena.player;
    match key_code {
        KeyCode::Digit1 => p.weapon = WeaponGrip::WoodenPlank,
        KeyCode::Digit2 => p.weapon = WeaponGrip::SteelPipe,
        KeyCode::Digit3 => {
            p.weapon = WeaponGrip::Handgun;
            (p.loaded_rounds[0], p.spare_rounds[0]) = (10, 50);
        }
        KeyCode::Digit4 => {
            p.weapon = WeaponGrip::Shotgun;
            (p.loaded_rounds[1], p.spare_rounds[1]) = (6, 30);
        }
        KeyCode::Digit5 => {
            p.weapon = WeaponGrip::HuntingRifle;
            (p.loaded_rounds[2], p.spare_rounds[2]) = (4, 20);
        }
        KeyCode::Digit6 => p.weapon = WeaponGrip::GreatKnife,
        KeyCode::Digit7 => p.weapon = WeaponGrip::Chainsaw,
        KeyCode::Digit8 => {
            if p.weapon == WeaponGrip::HyperSpray {
                p.hyper_spray_color = match p.hyper_spray_color {
                    sh2_core::combat::HyperSprayColor::Green => {
                        sh2_core::combat::HyperSprayColor::Yellow
                    }
                    sh2_core::combat::HyperSprayColor::Yellow => {
                        sh2_core::combat::HyperSprayColor::White
                    }
                    sh2_core::combat::HyperSprayColor::White => {
                        sh2_core::combat::HyperSprayColor::Purple
                    }
                    sh2_core::combat::HyperSprayColor::Purple => {
                        sh2_core::combat::HyperSprayColor::Green
                    }
                };
            } else {
                p.weapon = WeaponGrip::HyperSpray;
            }
        }
        _ => {}
    }
    p.clear_active_combat_action();
    p.mode = if ready_held && p.weapon != WeaponGrip::None {
        CombatMode::Ready
    } else {
        CombatMode::Free
    };
    p.anim_frame = 0.0;
    p.anim_ended = false;
    tracing::info!("[Combat] Equipped {:?}", p.weapon);
}

fn cycle_and_teleport_active_enemy(state: &mut AppState) {
    let fwd = glam::Vec3::new(
        state.sim_core.scenario.player_yaw.sin(),
        0.0,
        state.sim_core.scenario.player_yaw.cos(),
    );
    let target_pos = state.combat_arena.player_position + fwd * 350.0;
    let facing_yaw = state.sim_core.scenario.player_yaw + std::f32::consts::PI;

    if let Some(prev_idx) = state.combat_arena.grappling_enemy_idx {
        if let Some(prev_enemy) = state.combat_arena.ai.enemies.get_mut(prev_idx) {
            prev_enemy.is_grappling_player = false;
        }
    }
    if let Some(prev_enemy) = state
        .combat_arena
        .ai
        .enemies
        .get_mut(state.combat_enemy_idx)
    {
        prev_enemy.is_grappling_player = false;
    }

    state.combat_enemy_idx = (state.combat_enemy_idx + 1) % state.combat_arena.ai.enemies.len();
    let target_enemy = &mut state.combat_arena.ai.enemies[state.combat_enemy_idx];

    target_enemy.snap_pose(target_pos, facing_yaw);
    target_enemy.force_aggro();

    let target_id = target_enemy.id();
    let target_name = target_enemy.name();

    state.combat_arena.player.clear_active_combat_action();
    state.combat_arena.player.health = state.combat_arena.player.max_health;
    state.combat_arena.player.mode = sh2_core::combat::CombatMode::Free;
    state.combat_arena.player.invulnerability_timer = 0.0;
    state.combat_arena.player.struggle_meter = 0.0;
    state.combat_arena.prev_blade_tip = None;
    state.combat_arena.attack_hit_registered = false;
    state.combat_arena.locked_target_idx = None;
    state.combat_arena.grapple_session = None;
    state.combat_arena.grappling_enemy_idx = None;
    state.sim_core.animation_locked = false;
    state.upper_body_split_active = false;

    tracing::info!(
        "[Combat] Cycled to Enemy #{}: {} (teleported to X:{:.1} Z:{:.1})",
        target_id,
        target_name,
        target_pos.x,
        target_pos.z
    );
}

fn toggle_audio_pack_source(state: &mut AppState) {
    let next_source = state
        .bgm_manager
        .audio_pack_source
        .toggle_concrete(&state.menu_ctrl.audio_pack_status);
    if let Err(e) = state
        .bgm_manager
        .set_audio_pack_source(next_source, state.audio_engine.as_mut())
    {
        tracing::warn!("[BGM] Failed to switch audio pack source: {:?}", e);
    } else {
        let resolver = sh2_assets::AssetPathResolver::resolve();
        state.audio_bank = Some(sh2_audio::MenuAudioBank::load_from_dirs_for_source(
            &resolver.data_dir,
            resolver.sh2e_dir.as_deref(),
            next_source,
        ));
        tracing::info!(
            "[Audio] Switched AudioPackSource -> {:?} ({})",
            next_source,
            state.bgm_manager.hud_summary()
        );
    }
}

fn cycle_bgm_stage_preset(state: &mut AppState) {
    const STAGE_PRESETS: &[u32] = &[3, 2, 18, 24, 45, 7, 14, 32, 47, 48];
    let current_stage = state.active_bgm_stage_and_flags().0;
    let next_idx = STAGE_PRESETS
        .iter()
        .position(|&s| s == current_stage)
        .map(|i| (i + 1) % STAGE_PRESETS.len())
        .unwrap_or(0);
    let next_stage = STAGE_PRESETS[next_idx];
    state.bgm_stage_override = Some(next_stage);
    let (stg, flags) = state.active_bgm_stage_and_flags();
    state.bgm_manager.event_flags = flags;
    let page = state
        .bgm_manager
        .update_stage_and_position(stg, state.sim_core.scenario.player_position);
    tracing::info!(
        "[BGM] Cycled BGM stage preset -> Stage {} (BGM Page {})",
        stg,
        page
    );
}

fn cycle_world_texture_quality(state: &mut AppState) {
    let next = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .texture_quality
        .next();
    state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .texture_quality = next;
    state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .texture_quality = next;
    state.apply_texture_quality_async(next);
    tracing::info!(
        "[4K Textures] Switched Textures -> {:?} ({})",
        next,
        next.label()
    );
}

fn open_current_drama_demo(state: &mut AppState) {
    if let Some(ref mut eng) = state.audio_engine {
        eng.stop_voice(Duration::from_millis(30));
    }
    let cfg = state.menu_ctrl.committed_config();
    let q = cfg.video.texture_quality;
    let cutscene_widescreen = cfg.video.cutscene_widescreen_mode;
    let cutscene_border = cfg.video.cutscene_border_mode;
    let language = cfg.game.language;
    let viewport_aspect =
        state.surface_config.width.max(1) as f32 / state.surface_config.height.max(1) as f32;
    let enable_sh2ee_world_fixes = state.configured_sh2ee_world_fixes();
    state.drama_demo_session = open_drama_demo_session(
        &state.render_ctx,
        state.selected_drama_demo_idx,
        viewport_aspect,
        cutscene_widescreen,
        cutscene_border,
        q,
        enable_sh2ee_world_fixes,
        state.bgm_manager.audio_pack_source,
        language,
    );
}

fn step_selected_drama_demo(state: &mut AppState, forward: bool, reopen_now: bool) {
    let len = drama_demo_catalog_len();
    state.selected_drama_demo_idx = if forward {
        (state.selected_drama_demo_idx + 1) % len
    } else if state.selected_drama_demo_idx == 0 {
        len - 1
    } else {
        state.selected_drama_demo_idx - 1
    };
    if reopen_now {
        open_current_drama_demo(state);
    } else if let Some(entry) = drama_demo_catalog_get(state.selected_drama_demo_idx) {
        tracing::info!(
            "[Cutscene Player] Selected DramaDemo [{}/{}]: {} (Press [G] to Play)",
            state.selected_drama_demo_idx + 1,
            len,
            entry.title
        );
    }
}

fn update_accumulated_directional_input(state: &mut AppState) {
    super::camera_wiring::sync_host_input_and_handoffs(state);
}
