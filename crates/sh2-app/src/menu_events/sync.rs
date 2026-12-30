//! Debug-overlay, dev-console, and unit-test helpers extracted from `menu_events.rs`.

use crate::state::AppState;
use sh2_core::config::AppConfig;

/// Event index (`3`) passed to `preload_room_glb_models` on Options Apply — derived directly from
/// `sh2_core::DOG_ROOM_PRELOAD_EVENT_INDEX` (`DogRoomEnhanced.cpp:142`, matching
/// `async_loader/room/apply.rs:440`) so Dog Room `mon.glb` (`R_END_DOG_RM = 0xBD`) is preserved.
pub(super) const OPTIONS_GLB_PRELOAD_EVENT_INDEX: u32 = sh2_core::DOG_ROOM_PRELOAD_EVENT_INDEX;

/// Returns `true` only when `enable_sh2ee_world_fixes` actually changed, avoiding disk and
/// `AssetPathResolver::resolve()` overhead on unrelated Options Apply commits (`SH2-474`).
#[inline]
#[must_use]
pub(super) const fn should_refresh_room_glb_models(
    prev_enable_sh2ee_world_fixes: bool,
    next_enable_sh2ee_world_fixes: bool,
) -> bool {
    prev_enable_sh2ee_world_fixes != next_enable_sh2ee_world_fixes
}

/// Refreshes room-scoped SH2:EE `.glb` overlays only when `enable_sh2ee_world_fixes` changed,
/// passing [`OPTIONS_GLB_PRELOAD_EVENT_INDEX`] so Dog Room `mon.glb` stays resident (`SH2-474`).
pub(super) fn refresh_room_glb_models_if_changed(
    state: &mut AppState,
    prev_enable_sh2ee_world_fixes: bool,
    next_enable_sh2ee_world_fixes: bool,
) {
    if !should_refresh_room_glb_models(prev_enable_sh2ee_world_fixes, next_enable_sh2ee_world_fixes)
    {
        return;
    }
    if let Some(room_id) = state
        .campaign_loaded_room
        .as_ref()
        .map(|(m, _)| sh2_core::fog::room_id_from_stage_code(&m.room_id))
    {
        let resolver = sh2_assets::AssetPathResolver::resolve();
        crate::rooms::sh2ee_glb_hooks::preload_room_glb_models(
            state,
            &resolver,
            room_id,
            OPTIONS_GLB_PRELOAD_EVENT_INDEX,
        );
    }
}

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
    use super::super::{desired_frame_latency, select_present_mode};

    #[test]
    fn desired_frame_latency_maps_both_states() {
        assert_eq!(desired_frame_latency(true), 1);
        assert_eq!(desired_frame_latency(false), 2);
    }

    #[test]
    fn select_present_mode_fallback_matrix_covers_all_capability_combinations() {
        use wgpu::PresentMode::{AutoNoVsync, AutoVsync, Fifo, FifoRelaxed, Immediate, Mailbox};

        // vsync=true, low_latency=true: Mailbox -> FifoRelaxed -> Fifo -> AutoVsync
        assert_eq!(
            select_present_mode(true, true, &[Fifo, FifoRelaxed, Mailbox, Immediate]),
            Mailbox
        );
        assert_eq!(
            select_present_mode(true, true, &[Fifo, FifoRelaxed, Immediate]),
            FifoRelaxed
        );
        assert_eq!(select_present_mode(true, true, &[Fifo, Immediate]), Fifo);
        assert_eq!(select_present_mode(true, true, &[Immediate]), AutoVsync);
        assert_eq!(select_present_mode(true, true, &[]), AutoVsync);

        // vsync=true, low_latency=false: Fifo (if supported) -> AutoVsync
        assert_eq!(
            select_present_mode(true, false, &[Mailbox, FifoRelaxed, Fifo, Immediate]),
            Fifo
        );
        assert_eq!(
            select_present_mode(true, false, &[Mailbox, FifoRelaxed]),
            AutoVsync
        );
        assert_eq!(select_present_mode(true, false, &[]), AutoVsync);

        // vsync=false, low_latency=true: Immediate -> Mailbox -> FifoRelaxed -> AutoNoVsync
        assert_eq!(
            select_present_mode(false, true, &[Fifo, FifoRelaxed, Mailbox, Immediate]),
            Immediate
        );
        assert_eq!(
            select_present_mode(false, true, &[Fifo, FifoRelaxed, Mailbox]),
            Mailbox
        );
        assert_eq!(
            select_present_mode(false, true, &[Fifo, FifoRelaxed]),
            FifoRelaxed
        );
        assert_eq!(select_present_mode(false, true, &[Fifo]), AutoNoVsync);
        assert_eq!(select_present_mode(false, true, &[]), AutoNoVsync);

        // vsync=false, low_latency=false: always AutoNoVsync
        assert_eq!(
            select_present_mode(false, false, &[Fifo, FifoRelaxed, Mailbox, Immediate]),
            AutoNoVsync
        );
        assert_eq!(select_present_mode(false, false, &[]), AutoNoVsync);
    }

    #[test]
    fn sh2_474_options_glb_refresh_gates_on_toggle_change_and_preserves_dog_room_mon_glb() {
        assert!(!super::should_refresh_room_glb_models(false, false));
        assert!(!super::should_refresh_room_glb_models(true, true));
        assert!(super::should_refresh_room_glb_models(false, true));
        assert!(super::should_refresh_room_glb_models(true, false));

        assert_eq!(
            super::OPTIONS_GLB_PRELOAD_EVENT_INDEX,
            sh2_core::DOG_ROOM_PRELOAD_EVENT_INDEX
        );
        assert!(sh2_core::DogRoomLeversState::should_preload(
            sh2_core::R_END_DOG_RM_ID,
            super::OPTIONS_GLB_PRELOAD_EVENT_INDEX,
            true,
            true,
        ));
        assert!(!sh2_core::DogRoomLeversState::should_preload(
            sh2_core::R_END_DOG_RM_ID,
            0,
            true,
            true,
        ));
    }
}
