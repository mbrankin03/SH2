//! Campaign keyboard & gamepad input routing, cutaway exit handling, and event-lock input
//! gating extracted from `campaign_room/mod.rs` (`AGENTS.md` §2, `SH2-521`).

use winit::keyboard::KeyCode;

use crate::rooms::combat_arena::CombatArenaRoomController;
use crate::rooms::RoomController;
use crate::state::AppState;
use sh2_core::campaign::{CampaignPhase, OverlayMenuKind};

use super::{cutaway, messages};

/// Returns `true` when a 2D cutaway still, `StageProgramRunner` (`ev_prog`), or multi-floor
/// elevator panel is currently active in Campaign mode (`sh2pc.exe` `DAT_01f7a958 != 0`, `SH2-521`).
#[inline]
#[must_use]
pub(crate) fn is_cutaway_or_prog_active(state: &AppState) -> bool {
    cutaway::has_active_cutaway(state)
        || state.sim_core.scenario.prog_runner.is_running()
        || state.sim_core.scenario.active_elevator.is_some()
}

/// Routes a rising-edge Confirm (`KeyE` / `Enter` / `Space` / gamepad `South`) or Cancel
/// (`Escape` / `Backspace` / `MouseButton::Right` / gamepad `East`) input through
/// [`messages::CampaignMessageState`] and into [`sh2_core::campaign::CampaignTickInput`],
/// matching PS2 `EventCheck` (`0x001a7ed0`) and `EventExecMessage` (`0x001a9cc0`) /
/// `fontNextMessage` (`0x001b9cb0`) / `fontGetStatus` (`0x001b9e30`).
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
            if let Some(choice) = campaign_messages.active_yes_no_selected() {
                // `EvSubQuestion` (`0x004a2330`) / `fontGetYesNo` (`0x0047ed70`):
                // Confirm with `No` (`1`) selected or Cancel routes `cancel_pressed` (`PROG_KEY_B`);
                // Confirm with `Yes` (`0`) selected routes `action_pressed` (`PROG_KEY_A`).
                if cancel_edge || (confirm_edge && choice != 0) {
                    pending.cancel_pressed = true;
                } else if confirm_edge {
                    pending.action_pressed = true;
                }
                return true;
            }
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

/// Clears discrete button edges on a [`sh2_core::GamepadSnapshot`] consumed during an active
/// FMV or `DramaDemo` cutscene so no button edges (`START`/`B`/`A`/`SELECT`/etc.) can leak into
/// `CombatArenaRoomController` on the same frame when the cutscene exits to `ActiveGameplay`
/// (`SH2-340`).
fn clear_cutscene_gamepad_edges(gp: &mut sh2_core::GamepadSnapshot) {
    gp.action_pressed = false;
    gp.action_triggered = false;
    gp.cancel_pressed = false;
    gp.cancel_triggered = false;
    gp.skip_pressed = false;
    gp.inventory_pressed = false;
    gp.start_triggered = false;
    gp.pause_pressed = false;
    gp.map_pressed = false;
    gp.light_toggle_pressed = false;
    gp.quick_turn_pressed = false;
    gp.camera_mode_cycle_pressed = false;
    gp.shoulder_swap_pressed = false;
    gp.guard_pressed = false;
    gp.dpad_triggered_mask = 0;
    gp.l1_triggered = false;
    gp.r1_triggered = false;
    gp.raw_ps2_bit_triggered = 0;
}

/// Applies a polled [`sh2_core::GamepadSnapshot`] to Campaign Confirm/Cancel/Skip input and
/// suppresses consumed action/cancel/skip buttons from leaking into `CombatArenaRoomController`
/// on the same frame (e.g., when skipping a `DramaDemo` or dismissing a message unlocks the
/// player on that tick, `SH2-213`, `SH2-340`).
pub(crate) fn apply_campaign_gamepad_snapshot(
    campaign_messages: &mut messages::CampaignMessageState,
    pending: &mut sh2_core::campaign::CampaignTickInput,
    in_fmv: bool,
    in_drama_demo: bool,
    gp: &mut sh2_core::GamepadSnapshot,
) -> bool {
    if in_fmv || in_drama_demo {
        // `sh2pc.exe` `EvSubDemo` (`FUN_004a2110` `0x004a2110`, `sh2pc_004a0000.c:1445`):
        // skip (`START` / `skip_pressed`) and `B`/`Circle` (`cancel_triggered`) skip `DramaDemo`
        // (FMV additionally accepts `A`/`Cross` `action_triggered`). Scrub all discrete button
        // edges on `gp` so zero edges leak into the first gameplay frame (`SH2-340`).
        let skip_triggered =
            gp.skip_pressed || gp.cancel_triggered || (in_fmv && gp.action_triggered);
        if skip_triggered {
            pending.cancel_pressed = true;
        }
        clear_cutscene_gamepad_edges(gp);
        return skip_triggered;
    }
    let consumed = apply_campaign_confirm_or_cancel(
        campaign_messages,
        pending,
        false,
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

/// Forwards gamepad D-pad and left-stick directional input into `pending.prog_dir_down` while an
/// interactive cutaway, stage program, or elevator panel is active (`SH2-254`), returning the
/// current frame's gamepad directional held mask (`PROG_KEY_*`) so `tick.rs` can OR it into
/// `tick_input.prog_dir_held` without latching released gamepad axes into keyboard held state.
///
/// Tracks `prev_stick_mask` across frames so holding the left stick fires a single rising-edge
/// `prog_dir_down` on initial deflection rather than repeating every frame.
///
/// Analog deadzone threshold `27.0 / 128.0` (`≈ 0.2109`) matches `sh2pc.exe` `FUN_004a2a50`
/// (`0x004a2b7c..0x004a2bd4`, raw axis `0..=255` centered at `128` with neutral band `0x65..0x9b`
/// = `101..155`).
pub(crate) fn apply_campaign_gamepad_directions(
    pending: &mut sh2_core::campaign::CampaignTickInput,
    prev_stick_mask: &mut u32,
    prog_or_elevator_active: bool,
    gp: &mut sh2_core::GamepadSnapshot,
) -> u32 {
    if !prog_or_elevator_active {
        *prev_stick_mask = 0;
        return 0;
    }
    // `sh2pc.exe` `FUN_004a2a50` (`0x004a2b7c..0x004a2bd4`): neutral band `101..155` around `128`.
    const STICK_DEADZONE: f32 = 27.0 / 128.0;
    let mut stick_mask = 0u32;
    if gp.raw_left_stick_y > STICK_DEADZONE {
        stick_mask |= sh2_core::events::PROG_KEY_UP;
    } else if gp.raw_left_stick_y < -STICK_DEADZONE {
        stick_mask |= sh2_core::events::PROG_KEY_DOWN;
    }
    if gp.raw_left_stick_x < -STICK_DEADZONE {
        stick_mask |= sh2_core::events::PROG_KEY_LEFT;
    } else if gp.raw_left_stick_x > STICK_DEADZONE {
        stick_mask |= sh2_core::events::PROG_KEY_RIGHT;
    }
    let stick_edges = stick_mask & !*prev_stick_mask;
    *prev_stick_mask = stick_mask;
    let combined_held = gp.dpad_held_mask | stick_mask;
    pending.prog_dir_down |= gp.dpad_triggered_mask | stick_edges;
    gp.quick_turn_pressed = false;
    gp.raw_left_stick_x = 0.0;
    gp.raw_left_stick_y = 0.0;
    combined_held
}

/// Routes keyboard events during Campaign mode (`SH2-112`, `SH2-227`, `SH2-521`).
///
/// While a 2D cutaway, `StageProgramRunner` (`ev_prog`), or multi-floor elevator is active:
/// - `Escape | Backspace` (pressed, `!repeat`) routes directly to `PROG_KEY_B` (`cancel_pressed`)
///   so players can always exit cutaways without opening the Pause Menu.
/// - `KeyE | Enter | NumpadEnter | Space` (pressed, `!repeat`) routes to `PROG_KEY_A` (`action_pressed`).
/// - Directional keys (`WASD` / Arrows) route to `prog_dir_down` / `prog_dir_held`.
/// - All other key presses (`KeyQ`, `Tab`, `KeyI`, `KeyM`, `KeyV`, `KeyX`, `KeyR`, `Shift`,
///   `KeyF`, etc.) are swallowed (`sh2pc.exe` `FUN_0048e800` `0x0048e800`, `DAT_01f7a958 != 0`),
///   while key-release (`!pressed`) events still forward to `CombatArenaRoomController` so held
///   locomotion/combat keys never latch on exit (`SH2-227`).
pub(super) fn handle_campaign_key_input(
    state: &mut AppState,
    key_code: KeyCode,
    pressed: bool,
    repeat: bool,
) {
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

    let cutaway_or_prog_active = is_cutaway_or_prog_active(state);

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
                    if (dir_bit
                        & (sh2_core::events::PROG_KEY_LEFT | sh2_core::events::PROG_KEY_RIGHT))
                        != 0
                        && state.campaign_messages.toggle_yes_no_selection()
                    {
                        return;
                    }
                    state.campaign_pending_input.prog_dir_down |= dir_bit;
                }
                state.campaign_pending_input.prog_dir_held |= dir_bit;
            } else {
                state.campaign_pending_input.prog_dir_held &= !dir_bit;
                // Always clear the corresponding held locomotion key on release (`SH2-227`).
                CombatArenaRoomController::handle_key_input(state, key_code, false, repeat);
            }
            return;
        }

        if !pressed {
            // Never swallow key-release events while in a cutaway/prog so releasing held keys
            // (`Shift`, `Space`, `KeyR`, `IJKL`, etc.) never latches on exit (`SH2-227`).
            CombatArenaRoomController::handle_key_input(state, key_code, false, repeat);
            return;
        }

        if !repeat {
            match key_code {
                KeyCode::KeyE | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                    let _ = apply_campaign_confirm_or_cancel(
                        &mut state.campaign_messages,
                        &mut state.campaign_pending_input,
                        false,
                        true,
                        false,
                    );
                }
                KeyCode::Escape | KeyCode::Backspace => {
                    let _ = apply_campaign_confirm_or_cancel(
                        &mut state.campaign_messages,
                        &mut state.campaign_pending_input,
                        false,
                        false,
                        true,
                    );
                }
                _ => {}
            }
        }
        // Swallow all other key presses while a cutaway/program/elevator is active so gameplay
        // actions (`KeyQ`, `Tab`, `KeyI`, `KeyM`, `KeyV`, `KeyX`, `KeyR`, `Shift`, `KeyF`, etc.)
        // cannot leak (`sh2pc.exe` `FUN_0048e800` `0x0048e800`, `DAT_01f7a958 != 0`, `SH2-521`).
        return;
    }

    let menu_suppressed = crate::gamepad_routing::suppresses_gameplay_menus(state);

    if pressed && !repeat {
        match key_code {
            KeyCode::KeyE | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                let consumed = apply_campaign_confirm_or_cancel(
                    &mut state.campaign_messages,
                    &mut state.campaign_pending_input,
                    false,
                    true,
                    false,
                );
                if consumed || key_code != KeyCode::Space {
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
                if consumed {
                    return;
                }
            }
            KeyCode::KeyM if !menu_suppressed => {
                state.campaign_pending_input.overlay_toggle = Some(OverlayMenuKind::Map);
                return;
            }
            KeyCode::KeyI | KeyCode::Tab if !menu_suppressed => {
                state.campaign_pending_input.overlay_toggle = Some(OverlayMenuKind::Inventory);
                return;
            }
            _ => {}
        }
    }
    CombatArenaRoomController::handle_key_input(state, key_code, pressed, repeat);
}
