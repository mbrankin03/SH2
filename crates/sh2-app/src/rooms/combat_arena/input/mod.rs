//! Keyboard input handling for 3D Stage Exploration & Combat Arena (`SH2-13` / `SH2-57` / `SH2-63`).
//!
//! Modularized into:
//! - [`cutscene`]: `DramaDemo` cutscene input locking, skip routing, and catalog preview controls.
//! - [`debug_hotkeys`]: Test-room weapon, enemy, audio-pack, BGM preset, and texture-tier shortcuts.

mod cutscene;
mod debug_hotkeys;

pub(crate) use cutscene::is_cutscene_input_locked;

use winit::keyboard::KeyCode;

use crate::gamepad_routing::suppresses_gameplay_menus;
use crate::state::AppState;
use sh2_audio::{play_menu_sound, SoundCueKind};

use self::cutscene::{
    handle_cutscene_locked_input, open_current_drama_demo, step_selected_drama_demo,
};
use self::debug_hotkeys::{
    cycle_and_teleport_active_enemy, cycle_bgm_stage_preset, cycle_world_texture_quality,
    equip_weapon_shortcut, toggle_audio_pack_source,
};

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
            // `sh2pc.exe` `FUN_00401d10` (`0x00401d10`) & `FUN_0048e800` (`0x0048e800`,
            // `DAT_01f7a958 == 0`): suppress Pause menu during player death collapse, Game Over,
            // Save fade, room/door transitions, or any active cutaway/stage-program/elevator/
            // message lock (`SH2-226`, `SH2-340`, `SH2-521`).
            if suppresses_gameplay_menus(state) {
                return;
            }
            state.clear_held_gameplay_keys();
            let stage_name = state.active_test_room.label();
            // Retail PC `FUN_0044c630` (`sh2pc.exe` `0x0044c630`): gate Pause Menu entry `[2]`
            // ("Save") on `DAT_0079b830` (`can_quicksave`), forbidden boss/ending stages, and
            // `DAT_01fb8117` (player dying/dead), composed with the `save_anywhere` Options toggle.
            let player_dying_or_dead = matches!(
                state.combat_arena.player.mode,
                sh2_core::combat::CombatMode::Dying | sh2_core::combat::CombatMode::Dead
            );
            let can_save = sh2_core::campaign::evaluate_pause_quicksave(
                &mut state.sim_core.scenario.can_quicksave,
                state.sim_core.scenario.current_stage,
                player_dying_or_dead,
                state
                    .menu_ctrl
                    .options_menu
                    .original_config
                    .game
                    .save_anywhere,
            );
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
            if suppresses_gameplay_menus(state) {
                return;
            }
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
            if suppresses_gameplay_menus(state) {
                return;
            }
            let next_shoulder = state.sim_core.modern_camera.ots.shoulder_side.toggle();
            state.sim_core.input.press_shoulder_swap();
            tracing::info!(
                "[Camera] Swapping OTS shoulder -> {:?} ({})",
                next_shoulder,
                next_shoulder.label()
            );
        }
        KeyCode::KeyQ if pressed && !repeat => {
            if suppresses_gameplay_menus(state) {
                return;
            }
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

fn update_accumulated_directional_input(state: &mut AppState) {
    super::camera_wiring::sync_host_input_and_handoffs(state);
}
