//! Unified gameplay hotkey/menu suppression (`sh2pc.exe` `FUN_00401d10` `0x00401d10` &
//! `FUN_0048e800` `0x0048e800`, `DAT_01f7a958 == 0`) and gameplay gamepad routing (`SH2-521`).

use winit::keyboard::KeyCode;

use crate::state::AppState;
use sh2_core::GamepadSnapshot;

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

/// Unified retail gate mirroring `sh2pc.exe` `FUN_00401d10` (`0x00401d10`, `DAT_01f7a958 != 0`)
/// and `FUN_0048e800` (`0x0048e800`, `if (DAT_01f7a958 == 0)`): returns `true` whenever Pause,
/// Inventory, Map, Quick Turn, or camera-mode gameplay shortcuts must be suppressed (`SH2-521`).
#[must_use]
pub(crate) fn suppresses_gameplay_menus(state: &AppState) -> bool {
    matches!(
        state.combat_arena.player.mode,
        sh2_core::combat::CombatMode::Dying | sh2_core::combat::CombatMode::Dead
    ) || state
        .drama_demo_session
        .as_ref()
        .is_some_and(|s| s.player.locks_gameplay_input())
        || suppresses_gameplay_hotkeys_for_phase(
            state.campaign_orchestrator.as_ref().map(|o| &o.phase),
        )
        || state
            .campaign_orchestrator
            .as_ref()
            .is_some_and(|o| o.player_locked)
        || crate::rooms::campaign_room::input::is_cutaway_or_prog_active(state)
        || state.campaign_messages.has_standalone_active()
}

pub(super) fn route_gameplay_hotkeys_or_store(state: &mut AppState, gp: GamepadSnapshot) {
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

        // `sh2pc.exe` `FUN_00401d10` (`0x00401d10`) & `FUN_0048e800` (`0x0048e800`,
        // `DAT_01f7a958 == 0`): suppress Pause/Inventory/Map hotkeys while player is dying/dead,
        // in Game Over, in FMV/DramaDemo, during DoorTransition/RoomLoading, or while any
        // cutaway/stage-program/elevator/message locks gameplay (`SH2-340`, `SH2-521`).
        let hotkeys_suppressed = suppresses_gameplay_menus(state);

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
