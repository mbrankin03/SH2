//! Debug-overlay, dev-console, and unit-test helpers extracted from `menu_events.rs`.

use crate::state::AppState;
use sh2_core::config::AppConfig;

/// Synchronizes collision wireframe, Ending Tracker HUD, Playtest Debug Overlay, and Developer
/// Console state after Options are applied (`SH2-201`, `SH2-253`, `SH2-74`).
pub(super) fn sync_debug_overlays_and_dev_console(state: &mut AppState, cfg: &AppConfig) {
    state.debug_collision_overlay = cfg.debug.show_collision_wireframe;
    state.ending_tracker_mode = cfg.debug.ending_tracker_mode;
    if state.ending_tracker_mode == sh2_core::config::EndingTrackerMode::Off {
        state.ending_tracker_surface = None;
    } else if let Some(ref mut surf) = state.ending_tracker_surface {
        surf.last_refresh = None;
    }
    #[cfg(feature = "dev-tools")]
    {
        state
            .playtest_overlay
            .set_enabled(cfg.debug.show_playtest_overlay);
        if !cfg.debug.show_playtest_overlay {
            state.playtest_overlay_surface = None;
        }
        let dev_enabled = cfg.debug.enable_dev_console || state.cli_force_dev_console;
        state.dev_console.set_enabled(dev_enabled);
        if !dev_enabled {
            state.dev_console_surface = None;
            state.rosetta_tuner.active = false;
            state.dev_assists.reset_to_vanilla();
        }
        crate::dev_console_hud::sync_dev_assists_to_combat(
            dev_enabled,
            &state.dev_assists,
            &mut state.combat_arena,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::super::present_mode_for_vsync;

    #[test]
    fn present_mode_for_vsync_maps_both_states() {
        assert_eq!(present_mode_for_vsync(true), wgpu::PresentMode::AutoVsync);
        assert_eq!(
            present_mode_for_vsync(false),
            wgpu::PresentMode::AutoNoVsync
        );
    }
}
