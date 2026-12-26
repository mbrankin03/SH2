//! Unified per-frame gamepad polling and input routing across Title Screen, Options, Save/Load,
//! Pause Menu, In-Game Menus (Inventory, Map, Memo), and 3D Gameplay (`SH2-279`).
//!
//! Mirrors the exact priority order in `main.rs` keyboard dispatch and `SLUS_202.28` `GameMain`
//! (`gamemain.c:462-465, 632`, `EventMain` `0x001a7810`):
//! 1. Diagnostic overlays (`BugReporter`, `DevConsole`) — suppress all gamepad dispatch.
//! 2. Title Screen / Main Menu (`!in_game_active`) — Save/Load or Title/Options/Movies/Credits.
//! 3. In-Game Pause Menu (`pause_menu.is_open`) — Pause nav, Pause -> Options, `SELECT`/`START` resume.
//! 4. In-Game Menus (`ingame_menus.is_any_open()`) — Save/Load, Inventory, Map (+ analog pan), Memo, Options.
//! 5. Active Gameplay — `SELECT` (`0x0008`) Pause, `START` (`0x0004`) Inventory, `TRIANGLE` (`0x1000`) Map,
//!    otherwise hand `frame_gamepad_snapshot` to Campaign / CombatArena / `SimulationCore`.

mod activity;
mod struggle;

pub(crate) use struggle::GamepadStruggleTracker;

use activity::has_gamepad_activity;
use winit::keyboard::KeyCode;

use crate::menu_events::{
    apply_pending_audio_preview, emit_menu_sound, handle_pause_menu_key_input,
    handle_title_menu_key_input, sync_audio_config,
};
use crate::state::AppState;
use sh2_core::events::{PROG_KEY_DOWN, PROG_KEY_LEFT, PROG_KEY_RIGHT, PROG_KEY_UP};
use sh2_core::GamepadSnapshot;
use sh2_ui::menu::{MenuNavAction, MenuSoundCue, TitlePhase};
use sh2_ui::options::OptionsSubScreen;
use sh2_ui::pause::PauseSubPhase;

/// High-level routing target selected for a single frame's polled gamepad snapshot (`SH2-279`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GamepadRouteTarget {
    /// Suppress gamepad input while Bug Reporter or Dev Console modal is open.
    SuppressedByOverlay,
    /// Title-screen Save/Load screen (`!in_game_active && save_load.is_some()`).
    TitleSaveLoad,
    /// Title Screen, Main Menu, Options, Movies, Credits, Attract FMV, or Loading Screen.
    TitleMenu,
    /// In-Game Pause Menu (or Pause -> Options).
    InGamePauseMenu,
    /// In-Game single-screen menu (Inventory, Map, Memo, Save/Load, Inventory -> Options).
    InGameSubMenu,
    /// Live 3D gameplay / Campaign / Cutscene / FMV.
    Gameplay,
}

/// Pure routing classifier matching `main.rs` keyboard priority order (`SH2-279`).
#[inline]
#[must_use]
pub(crate) const fn classify_gamepad_target(
    bug_reporter_open: bool,
    dev_console_open: bool,
    in_game_active: bool,
    title_save_load_open: bool,
    pause_menu_open: bool,
    ingame_menu_open: bool,
) -> GamepadRouteTarget {
    if bug_reporter_open || dev_console_open {
        return GamepadRouteTarget::SuppressedByOverlay;
    }
    if !in_game_active {
        if title_save_load_open {
            return GamepadRouteTarget::TitleSaveLoad;
        }
        return GamepadRouteTarget::TitleMenu;
    }
    if pause_menu_open {
        return GamepadRouteTarget::InGamePauseMenu;
    }
    if ingame_menu_open {
        return GamepadRouteTarget::InGameSubMenu;
    }
    GamepadRouteTarget::Gameplay
}

/// Converts a discrete [`MenuNavAction`] to the canonical `KeyCode` consumed by existing menu handlers.
#[inline]
const fn nav_to_keycode(nav: MenuNavAction) -> KeyCode {
    match nav {
        MenuNavAction::Up => KeyCode::ArrowUp,
        MenuNavAction::Down => KeyCode::ArrowDown,
        MenuNavAction::Left => KeyCode::ArrowLeft,
        MenuNavAction::Right => KeyCode::ArrowRight,
        MenuNavAction::Confirm => KeyCode::Enter,
        MenuNavAction::Cancel => KeyCode::Escape,
    }
}

/// Polls the active gamepad backend once per frame and routes inputs across all screens (`SH2-279`).
pub(crate) fn poll_and_route_gamepad(state: &mut AppState, dt_sec: f32) {
    // Suppress background controller input when the window is unfocused (SDL3 sets
    // `SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS=1` for `winit` coexistence).
    if !state.window_focused {
        state.gamepad.clear_held_state();
        state.pad_menu_repeat.reset();
        state.gamepad_struggle_tracker.reset();
        state.frame_gamepad_snapshot = None;
        return;
    }

    let gp = state.gamepad.poll();

    // Forward active `sh2-core` haptic rumble commands to SDL3 hardware rumble.
    let haptic = state.sim_core.input.state.active_haptic;
    let vib_scale = state
        .menu_ctrl
        .committed_config()
        .controls
        .vibration_intensity
        .clamp(0.0, 1.0);
    if gp.connected && haptic.duration_ticks > 0 && vib_scale > 0.0 {
        let dur_ms = (u32::from(haptic.duration_ticks) * 1000 / 60).max(16);
        state.gamepad.rumble(
            haptic.heavy_rumble * vib_scale,
            haptic.light_rumble * vib_scale,
            dur_ms,
        );
    }

    #[cfg(feature = "dev-tools")]
    let (bug_reporter_open, dev_console_open) =
        (state.bug_reporter.is_open, state.dev_console.is_open);
    #[cfg(not(feature = "dev-tools"))]
    let (bug_reporter_open, dev_console_open) = (false, false);

    let target = classify_gamepad_target(
        bug_reporter_open,
        dev_console_open,
        state.menu_ctrl.in_game_active,
        state.ingame_menus.save_load.is_some(),
        state.menu_ctrl.pause_menu.is_open,
        state.ingame_menus.is_any_open(),
    );

    if !gp.connected {
        state.pad_menu_repeat.reset();
        state.gamepad_struggle_tracker.reset();
        state.frame_gamepad_snapshot = None;
        return;
    }

    let dz = state.menu_ctrl.committed_config().controls.stick_deadzone;
    if has_gamepad_activity(&gp, dz) {
        state.last_input_was_gamepad = true;
        state.hide_software_cursor();
    }

    #[cfg(feature = "dev-tools")]
    if target == GamepadRouteTarget::Gameplay
        && !state.photo_mode.active
        && crate::repro_hud::handle_repro_gamepad(state, &gp)
    {
        state.pad_menu_repeat.reset();
        state.frame_gamepad_snapshot = None;
        return;
    }

    match target {
        GamepadRouteTarget::SuppressedByOverlay => {
            #[cfg(feature = "dev-tools")]
            if !bug_reporter_open && dev_console_open {
                crate::dev_console_hud::handle_dev_console_gamepad(state, &gp, dt_sec);
            } else {
                state.pad_menu_repeat.reset();
            }
            #[cfg(not(feature = "dev-tools"))]
            state.pad_menu_repeat.reset();
            state.gamepad_struggle_tracker.reset();
            state.frame_gamepad_snapshot = None;
        }
        GamepadRouteTarget::TitleSaveLoad => {
            route_save_load_gamepad(state, &gp, dt_sec);
            state.gamepad_struggle_tracker.reset();
            state.frame_gamepad_snapshot = None;
        }
        GamepadRouteTarget::TitleMenu => {
            route_title_menu_gamepad(state, &gp, dt_sec);
            state.gamepad_struggle_tracker.reset();
            state.frame_gamepad_snapshot = None;
        }
        GamepadRouteTarget::InGamePauseMenu => {
            route_pause_menu_gamepad(state, &gp, dt_sec);
            state.gamepad_struggle_tracker.reset();
            state.frame_gamepad_snapshot = None;
        }
        GamepadRouteTarget::InGameSubMenu => {
            route_ingame_submenu_gamepad(state, &gp, dt_sec);
            state.gamepad_struggle_tracker.reset();
            state.frame_gamepad_snapshot = None;
        }
        GamepadRouteTarget::Gameplay => {
            state.pad_menu_repeat.reset();
            route_gameplay_hotkeys_or_store(state, gp);
        }
    }
}

fn route_save_load_gamepad(state: &mut AppState, gp: &GamepadSnapshot, dt_sec: f32) {
    for nav in state.pad_menu_repeat.step(gp, dt_sec) {
        crate::ingame_menus::handle_key_input(state, nav_to_keycode(nav), true);
    }
    // `SLUS_202.28` `mcSelectData` (`0x00244a50`, `MC/mc_menu.c:1009-1060`):
    // - Cross (`_key_config`) -> Confirm (`return 1`)
    // - Cancel -> Back (`return 2`)
    // - Raw `SELECT` (`0x0008`, `shPadTrigger(0, 8)` even if Pause is remapped), `pause_pressed`,
    //   or West/Square (`guard_pressed`, matching `KeyX`) -> Delete (`return 3`)
    // - `Triangle` / North (`light_toggle_pressed`) -> cycle `add_info_mode` (`KeyCode::Tab`)
    const PS2_PAD_SELECT_BIT: u32 = 0x0008;
    if gp.action_triggered {
        crate::ingame_menus::handle_key_input(state, KeyCode::Enter, true);
    } else if gp.cancel_triggered {
        crate::ingame_menus::handle_key_input(state, KeyCode::Escape, true);
    } else if (gp.raw_ps2_bit_triggered & PS2_PAD_SELECT_BIT) != 0
        || gp.pause_pressed
        || gp.guard_pressed
    {
        crate::ingame_menus::handle_key_input(state, KeyCode::Delete, true);
    } else if gp.light_toggle_pressed {
        crate::ingame_menus::handle_key_input(state, KeyCode::Tab, true);
    }
}

fn try_route_controller_config_remap(state: &mut AppState, gp: &GamepadSnapshot) -> bool {
    if state.menu_ctrl.options_menu.sub_screen != OptionsSubScreen::ControllerConfig
        || state.menu_ctrl.options_menu.config_row == 0
        || gp.raw_ps2_bit_triggered == 0
    {
        return false;
    }
    let cue = state
        .menu_ctrl
        .options_menu
        .handle_controller_config_pad_bit(gp.raw_ps2_bit_triggered);
    if cue != sh2_ui::options::OptionsSoundCue::None {
        state.menu_ctrl.revision = state.menu_ctrl.revision.wrapping_add(1);
        emit_menu_sound(state, MenuSoundCue::Confirm, "ControllerConfig");
    }
    // Always consume the button press on action rows 1..=13 so a rejected remap
    // (e.g. attempting to clear a required binding) never falls through to Cancel/Exit.
    true
}

fn try_unlock_extra_options_from_pad(state: &mut AppState, gp: &GamepadSnapshot) -> bool {
    let mut bits = 0u32;
    if gp.strafe_left || gp.l1_triggered {
        bits |= sh2_ui::options::PS2_EXTRA_OPTIONS_L1_BIT;
    }
    if gp.strafe_right || gp.r1_triggered {
        bits |= sh2_ui::options::PS2_EXTRA_OPTIONS_R1_BIT;
    }
    let cue = state
        .menu_ctrl
        .options_menu
        .try_unlock_extra_options_chord(bits);
    if cue != sh2_ui::options::OptionsSoundCue::None {
        state.menu_ctrl.revision = state.menu_ctrl.revision.wrapping_add(1);
        emit_menu_sound(state, MenuSoundCue::Confirm, "ExtraOptions");
        return true;
    }
    false
}

fn route_title_menu_gamepad(state: &mut AppState, gp: &GamepadSnapshot, dt_sec: f32) {
    // Any face/start button cancels Attract FMV (`MoviePlayOPMovie` `0x00287910`).
    if state.menu_ctrl.title_sm.attract_movie_requested && state.fmv_session.is_some() {
        if gp.action_triggered
            || gp.cancel_triggered
            || gp.start_triggered
            || gp.pause_pressed
            || gp.skip_pressed
        {
            handle_title_menu_key_input(state, KeyCode::Enter, true);
            state.pad_menu_repeat.reset();
        }
        return;
    }

    // Live PS2 button remapping inside Options -> Controller Config (`config_main` `0x00213a50`).
    if state.menu_ctrl.title_sm.phase == TitlePhase::OptionsMenu
        && try_route_controller_config_remap(state, gp)
    {
        return;
    }

    for nav in state.pad_menu_repeat.step(gp, dt_sec) {
        handle_title_menu_key_input(state, nav_to_keycode(nav), true);
    }

    // Options L1 / R1 category switching (only on main tabbed view, never inside subscreens).
    if state.menu_ctrl.title_sm.phase == TitlePhase::OptionsMenu
        && state.menu_ctrl.options_menu.sub_screen == OptionsSubScreen::None
    {
        if try_unlock_extra_options_from_pad(state, gp) {
            return;
        }
        if gp.l1_triggered {
            handle_title_menu_key_input(state, KeyCode::KeyQ, true);
            return;
        }
        if gp.r1_triggered {
            handle_title_menu_key_input(state, KeyCode::KeyE, true);
            return;
        }
    }

    if gp.action_triggered
        || (gp.start_triggered && state.menu_ctrl.title_sm.phase != TitlePhase::OptionsMenu)
    {
        handle_title_menu_key_input(state, KeyCode::Enter, true);
        state.pad_menu_repeat.reset();
    } else if gp.cancel_triggered {
        handle_title_menu_key_input(state, KeyCode::Escape, true);
        state.pad_menu_repeat.reset();
    }
}

fn route_pause_menu_gamepad(state: &mut AppState, gp: &GamepadSnapshot, dt_sec: f32) {
    let in_options = state.menu_ctrl.pause_menu.sub_phase == PauseSubPhase::InOptionsMenu;

    // `SLUS_202.28` `gamemain.c:632`: pressing `SELECT` (`_DAT_0116db50`) or `START` (`0x0c`)
    // on the Pause Main screen resumes gameplay immediately.
    if !in_options && (gp.pause_pressed || gp.start_triggered) {
        handle_pause_menu_key_input(state, KeyCode::Escape, true);
        state.pad_menu_repeat.reset();
        return;
    }

    if in_options && try_route_controller_config_remap(state, gp) {
        return;
    }

    for nav in state.pad_menu_repeat.step(gp, dt_sec) {
        handle_pause_menu_key_input(state, nav_to_keycode(nav), true);
    }

    if in_options && state.menu_ctrl.options_menu.sub_screen == OptionsSubScreen::None {
        if try_unlock_extra_options_from_pad(state, gp) {
            return;
        }
        if gp.l1_triggered || gp.r1_triggered {
            let cue = state.menu_ctrl.switch_options_tab(gp.r1_triggered);
            apply_pending_audio_preview(state);
            if let Some(cfg) = state.menu_ctrl.config_applied_pending.clone() {
                sync_audio_config(state, &cfg);
            }
            emit_menu_sound(state, cue, "Pause options");
            return;
        }
    }

    if gp.action_triggered {
        handle_pause_menu_key_input(state, KeyCode::Enter, true);
        state.pad_menu_repeat.reset();
    } else if gp.cancel_triggered {
        handle_pause_menu_key_input(state, KeyCode::Escape, true);
        state.pad_menu_repeat.reset();
    }
}

fn route_ingame_submenu_gamepad(state: &mut AppState, gp: &GamepadSnapshot, dt_sec: f32) {
    if state.ingame_menus.save_load.is_some() {
        route_save_load_gamepad(state, gp, dt_sec);
        return;
    }

    // Inventory -> Options subscreen: support live remap + L1/R1 tab switch (main view only).
    if state.ingame_menus.options_from_inventory {
        if try_route_controller_config_remap(state, gp) {
            return;
        }
        if state.menu_ctrl.options_menu.sub_screen == OptionsSubScreen::None {
            if try_unlock_extra_options_from_pad(state, gp) {
                return;
            }
            if gp.l1_triggered || gp.r1_triggered {
                state.menu_ctrl.options_menu.switch_tab(gp.r1_triggered);
                state.menu_ctrl.revision = state.menu_ctrl.revision.wrapping_add(1);
                emit_menu_sound(state, MenuSoundCue::CursorMove, "Inventory Options");
                return;
            }
        }
    }

    // Paper Map: continuous analog stick + D-pad panning (`ChizuControl` 307.2/384.0 px/s).
    if state.ingame_menus.map_viewer.is_open {
        let dpad_x = (((gp.dpad_held_mask & PROG_KEY_RIGHT) != 0) as i32
            - ((gp.dpad_held_mask & PROG_KEY_LEFT) != 0) as i32) as f32;
        let dpad_y = (((gp.dpad_held_mask & PROG_KEY_DOWN) != 0) as i32
            - ((gp.dpad_held_mask & PROG_KEY_UP) != 0) as i32) as f32;
        let dz = state
            .menu_ctrl
            .committed_config()
            .controls
            .stick_deadzone
            .clamp(0.0, 0.5);
        let (stick_x, raw_stick_y) =
            sh2_core::input::filter_radial_deadzone(gp.raw_left_stick_x, gp.raw_left_stick_y, dz);
        let stick_y = -raw_stick_y;
        let pan_x = (dpad_x + stick_x).clamp(-1.0, 1.0);
        let pan_y = (dpad_y + stick_y).clamp(-1.0, 1.0);
        if pan_x.abs() > 0.01 || pan_y.abs() > 0.01 {
            state
                .ingame_menus
                .map_viewer
                .pan_continuous(pan_x, pan_y, dt_sec);
        }
        if gp.action_triggered {
            crate::ingame_menus::handle_key_input(state, KeyCode::Enter, true);
        } else if gp.cancel_triggered
            || (gp.map_pressed && state.ingame_menus.map_viewer.no_map_message.is_none())
        {
            crate::ingame_menus::handle_key_input(state, KeyCode::Escape, true);
            state.pad_menu_repeat.reset();
        }
        return;
    }

    for nav in state.pad_menu_repeat.step(gp, dt_sec) {
        crate::ingame_menus::handle_key_input(state, nav_to_keycode(nav), true);
    }

    if state.ingame_menus.inventory.is_open && gp.map_pressed {
        crate::ingame_menus::open_map_direct(state, true);
        state.pad_menu_repeat.reset();
        return;
    }

    if gp.action_triggered {
        crate::ingame_menus::handle_key_input(state, KeyCode::Enter, true);
        state.pad_menu_repeat.reset();
    } else if gp.cancel_triggered || (state.ingame_menus.inventory.is_open && gp.inventory_pressed)
    {
        crate::ingame_menus::handle_key_input(state, KeyCode::Escape, true);
        state.pad_menu_repeat.reset();
    }
}

/// Returns `true` when gameplay Pause/Inventory/Map hotkeys (`START`/`SELECT`) must be
/// suppressed for the active [`sh2_core::campaign::CampaignPhase`] (`SLUS_202.28` `EventMain`
/// `0x001a7810` / `sh2pc.exe` `FUN_0048e800` `0x0048e800`, `SH2-340`).
#[must_use]
pub(crate) fn suppresses_gameplay_hotkeys_for_phase(
    phase: Option<&sh2_core::campaign::CampaignPhase>,
) -> bool {
    matches!(
        phase,
        Some(
            sh2_core::campaign::CampaignPhase::FmvPlayback { .. }
                | sh2_core::campaign::CampaignPhase::DramaDemo { .. }
                | sh2_core::campaign::CampaignPhase::DoorTransition { .. }
                | sh2_core::campaign::CampaignPhase::RoomLoading { .. }
                | sh2_core::campaign::CampaignPhase::GameOverFadeOut
                | sh2_core::campaign::CampaignPhase::GameOver
                | sh2_core::campaign::CampaignPhase::SavePointFadeOut { .. }
                | sh2_core::campaign::CampaignPhase::SaveMenuFadeOut
        )
    )
}

fn route_gameplay_hotkeys_or_store(state: &mut AppState, gp: GamepadSnapshot) {
    #[cfg(feature = "dev-tools")]
    if crate::qa_tour_hud::handle_qa_tour_gamepad(state, &gp) {
        state.frame_gamepad_snapshot = None;
        return;
    }

    if state.is_3d_gameplay_room() {
        // `PlayerCheckHuggingButton` (`SLUS_202.28` `0x0021c360` / `sh2pc.exe` `0x00556970`) &
        // `PlayerCheckKeyLStickTrg` (`0x0021c260` / `0x0052e260`): detect controller struggle
        // rising edges (Action, Run/Guard, D-pad, Strafe L/R, L-stick sign crossings) BEFORE
        // locomotion lock suppresses stick/strafe axes for `sim_core` (`SH2-408`).
        if state.combat_arena.player.mode == sh2_core::combat::CombatMode::Held {
            let bindings = state
                .menu_ctrl
                .committed_config()
                .controls
                .ps2_bindings
                .actions;
            let count = state
                .gamepad_struggle_tracker
                .sample_struggle_triggers(&gp, &bindings);
            state.struggle_button_press_count =
                state.struggle_button_press_count.saturating_add(count);
        } else {
            state.gamepad_struggle_tracker.reset();
        }

        // `SLUS_202.28` `EventMain` (`0x001a7810`, `Event/event.c:258-302`):
        // suppress Pause/Inventory/Map hotkeys while player is dying/dead, in Game Over,
        // in FMV/DramaDemo, or during DoorTransition/RoomLoading (`SH2-340`).
        let hotkeys_suppressed = matches!(
            state.combat_arena.player.mode,
            sh2_core::combat::CombatMode::Dying | sh2_core::combat::CombatMode::Dead
        ) || suppresses_gameplay_hotkeys_for_phase(
            state.campaign_orchestrator.as_ref().map(|o| &o.phase),
        );

        // `SLUS_202.28` `gamemain.c:462-464`: check Pause (`SELECT` `0x0008`) BEFORE `EventMain`.
        if gp.pause_pressed && !hotkeys_suppressed {
            crate::rooms::dispatch_key_input(state, KeyCode::Escape, true, false);
            state.frame_gamepad_snapshot = None;
            return;
        }
        if !hotkeys_suppressed {
            if gp.inventory_pressed {
                crate::ingame_menus::open_inventory(state);
                state.frame_gamepad_snapshot = None;
                return;
            }
            if gp.map_pressed {
                crate::ingame_menus::open_map_direct(state, false);
                state.frame_gamepad_snapshot = None;
                return;
            }
        }
    }

    state.frame_gamepad_snapshot = Some(gp);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sh2_279_classify_gamepad_target_priority() {
        // 1. Bug Reporter or Dev Console suppresses everything.
        assert_eq!(
            classify_gamepad_target(true, false, true, false, false, false),
            GamepadRouteTarget::SuppressedByOverlay
        );
        assert_eq!(
            classify_gamepad_target(false, true, false, false, false, false),
            GamepadRouteTarget::SuppressedByOverlay
        );
        // 2. Title Screen (Main Menu / Options / Load).
        assert_eq!(
            classify_gamepad_target(false, false, false, false, false, false),
            GamepadRouteTarget::TitleMenu
        );
        assert_eq!(
            classify_gamepad_target(false, false, false, true, false, false),
            GamepadRouteTarget::TitleSaveLoad
        );
        // 3. In-game Pause Menu takes priority over In-Game SubMenu & Gameplay.
        assert_eq!(
            classify_gamepad_target(false, false, true, false, true, true),
            GamepadRouteTarget::InGamePauseMenu
        );
        // 4. In-game SubMenu (Inventory / Map / Memo / SaveLoad).
        assert_eq!(
            classify_gamepad_target(false, false, true, false, false, true),
            GamepadRouteTarget::InGameSubMenu
        );
        // 5. Active Gameplay.
        assert_eq!(
            classify_gamepad_target(false, false, true, false, false, false),
            GamepadRouteTarget::Gameplay
        );
    }
}
