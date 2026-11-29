//! Modular per-room controllers (`audio_room`, `combat_arena`, `grapple_room`, `model_viewer`, `fmv_room`).

#[cfg(feature = "dev-tools")]
pub(crate) mod audio_room;
pub(crate) mod campaign_room;
pub(crate) mod combat_arena;
pub(crate) mod cutaway_blit;
pub(crate) mod cutaway_cache;
pub(crate) mod fmv_player;
#[cfg(feature = "dev-tools")]
pub(crate) mod fmv_room;
#[cfg(feature = "dev-tools")]
pub(crate) mod grapple_room;
#[cfg(feature = "dev-tools")]
pub(crate) mod horror_triggers_room;
#[cfg(feature = "dev-tools")]
pub(crate) mod inventory_room;
#[cfg(feature = "dev-tools")]
pub(crate) mod loading_screen_room;
#[cfg(feature = "dev-tools")]
pub(crate) mod model_viewer;
#[cfg(feature = "dev-tools")]
pub(crate) mod puzzle_cutaway_room;
pub(crate) mod sh2ee_glb_hooks;
#[cfg(feature = "dev-tools")]
pub(crate) mod story_progression_room;
#[cfg(feature = "dev-tools")]
pub(crate) mod surface_sfx_room;

use std::time::Duration;
use winit::keyboard::KeyCode;

use crate::state::AppState;
use sh2_ui::menu::LaunchTarget;
#[cfg(feature = "dev-tools")]
use sh2_ui::menu::TestRoomKind;

/// Default perspective camera near clip plane in Silent Hill 2 world units (`25.0` = ~5 cm)
/// used by studio viewer rooms (`model_viewer`, `grapple_room`, `inventory_room`).
#[cfg(feature = "dev-tools")]
pub(crate) const DEFAULT_CAMERA_Z_NEAR: f32 = 25.0;
/// Default perspective camera far clip plane in Silent Hill 2 world units, calibrated
/// to encompass the full Toluca Lake / Observation Deck (`ob01.map`) vista (~68,000 units).
pub(crate) const DEFAULT_CAMERA_Z_FAR: f32 = 150_000.0;

/// Common controller interface for interactive rooms and inspection environments.
pub(crate) trait RoomController {
    /// Handles keyboard input while this room is active in-game.
    fn handle_key_input(state: &mut AppState, key_code: KeyCode, pressed: bool, repeat: bool);

    /// Advances room simulation state and renders the 3D scene or video surface into the offscreen target.
    fn tick_and_render_3d(
        state: &mut AppState,
        dt: Duration,
        dt_sec: f32,
        aspect: f32,
        grain_pct: u32,
        is_paused: bool,
        is_in_game: bool,
    );

    /// Renders the room's 2D telemetry/controls HUD overlay onto the swapchain surface view.
    fn render_hud(
        state: &mut AppState,
        encoder: &mut wgpu::CommandEncoder,
        surface_view: &wgpu::TextureView,
    );
}

/// Dispatches in-game keyboard input to the active room's [`RoomController`].
pub(crate) fn dispatch_key_input(
    state: &mut AppState,
    key_code: KeyCode,
    pressed: bool,
    repeat: bool,
) {
    if matches!(state.active_launch_target, LaunchTarget::Campaign { .. }) {
        campaign_room::CampaignRoomController::handle_key_input(state, key_code, pressed, repeat);
        return;
    }
    match state.active_test_room {
        #[cfg(feature = "dev-tools")]
        TestRoomKind::FmvCutsceneViewer => {
            fmv_room::FmvRoomController::handle_key_input(state, key_code, pressed, repeat);
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::LoadingScreenTest => {
            loading_screen_room::LoadingScreenTestRoomController::handle_key_input(
                state, key_code, pressed, repeat,
            );
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::ModelAndTextureViewer => {
            model_viewer::ModelViewerRoomController::handle_key_input(
                state, key_code, pressed, repeat,
            );
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::GrappleAnimationRoom => {
            grapple_room::GrappleRoomController::handle_key_input(state, key_code, pressed, repeat);
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::AudioDebugRoom => {
            audio_room::AudioDebugRoomController::handle_key_input(
                state, key_code, pressed, repeat,
            );
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::SurfaceSfxTestRoom => {
            surface_sfx_room::SurfaceSfxRoomController::handle_key_input(
                state, key_code, pressed, repeat,
            );
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::InventoryAndItemsRoom => {
            inventory_room::InventoryRoomController::handle_key_input(
                state, key_code, pressed, repeat,
            );
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::PuzzleAndCutawayRoom => {
            puzzle_cutaway_room::PuzzleCutawayRoomController::handle_key_input(
                state, key_code, pressed, repeat,
            );
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::HorrorTriggersRoom => {
            horror_triggers_room::HorrorTriggersRoomController::handle_key_input(
                state, key_code, pressed, repeat,
            );
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::StoryStagesAndEndingsRoom => {
            story_progression_room::StoryProgressionRoomController::handle_key_input(
                state, key_code, pressed, repeat,
            );
        }
        _ => {
            combat_arena::CombatArenaRoomController::handle_key_input(
                state, key_code, pressed, repeat,
            );
        }
    }
}

/// Dispatches 3D scene or video simulation and rendering to the active room's [`RoomController`].
pub(crate) fn dispatch_tick_and_render_3d(
    state: &mut AppState,
    dt: Duration,
    dt_sec: f32,
    aspect: f32,
    grain_pct: u32,
    is_paused: bool,
    is_in_game: bool,
) {
    if is_in_game {
        if matches!(state.active_launch_target, LaunchTarget::Campaign { .. }) {
            campaign_room::CampaignRoomController::tick_and_render_3d(
                state, dt, dt_sec, aspect, grain_pct, is_paused, is_in_game,
            );
            return;
        }
        match state.active_test_room {
            #[cfg(feature = "dev-tools")]
            TestRoomKind::FmvCutsceneViewer => {
                fmv_room::FmvRoomController::tick_and_render_3d(
                    state, dt, dt_sec, aspect, grain_pct, is_paused, is_in_game,
                );
                return;
            }
            #[cfg(feature = "dev-tools")]
            TestRoomKind::LoadingScreenTest => {
                loading_screen_room::LoadingScreenTestRoomController::tick_and_render_3d(
                    state, dt, dt_sec, aspect, grain_pct, is_paused, is_in_game,
                );
                return;
            }
            #[cfg(feature = "dev-tools")]
            TestRoomKind::ModelAndTextureViewer => {
                model_viewer::ModelViewerRoomController::tick_and_render_3d(
                    state, dt, dt_sec, aspect, grain_pct, is_paused, is_in_game,
                );
                return;
            }
            #[cfg(feature = "dev-tools")]
            TestRoomKind::GrappleAnimationRoom => {
                grapple_room::GrappleRoomController::tick_and_render_3d(
                    state, dt, dt_sec, aspect, grain_pct, is_paused, is_in_game,
                );
                return;
            }
            #[cfg(feature = "dev-tools")]
            TestRoomKind::AudioDebugRoom => {
                audio_room::AudioDebugRoomController::tick_and_render_3d(
                    state, dt, dt_sec, aspect, grain_pct, is_paused, is_in_game,
                );
                return;
            }
            #[cfg(feature = "dev-tools")]
            TestRoomKind::SurfaceSfxTestRoom => {
                surface_sfx_room::SurfaceSfxRoomController::tick_and_render_3d(
                    state, dt, dt_sec, aspect, grain_pct, is_paused, is_in_game,
                );
                return;
            }
            #[cfg(feature = "dev-tools")]
            TestRoomKind::InventoryAndItemsRoom => {
                inventory_room::InventoryRoomController::tick_and_render_3d(
                    state, dt, dt_sec, aspect, grain_pct, is_paused, is_in_game,
                );
                return;
            }
            #[cfg(feature = "dev-tools")]
            TestRoomKind::PuzzleAndCutawayRoom => {
                puzzle_cutaway_room::PuzzleCutawayRoomController::tick_and_render_3d(
                    state, dt, dt_sec, aspect, grain_pct, is_paused, is_in_game,
                );
                return;
            }
            #[cfg(feature = "dev-tools")]
            TestRoomKind::HorrorTriggersRoom => {
                horror_triggers_room::HorrorTriggersRoomController::tick_and_render_3d(
                    state, dt, dt_sec, aspect, grain_pct, is_paused, is_in_game,
                );
                return;
            }
            #[cfg(feature = "dev-tools")]
            TestRoomKind::StoryStagesAndEndingsRoom => {
                story_progression_room::StoryProgressionRoomController::tick_and_render_3d(
                    state, dt, dt_sec, aspect, grain_pct, is_paused, is_in_game,
                );
                return;
            }
            _ => {}
        }
    }

    combat_arena::CombatArenaRoomController::tick_and_render_3d(
        state, dt, dt_sec, aspect, grain_pct, is_paused, is_in_game,
    );
}

/// Dispatches 2D HUD overlay rendering to the active room's [`RoomController`].
pub(crate) fn dispatch_render_hud(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
) {
    if matches!(state.active_launch_target, LaunchTarget::Campaign { .. }) {
        campaign_room::CampaignRoomController::render_hud(state, encoder, surface_view);
        return;
    }
    match state.active_test_room {
        #[cfg(feature = "dev-tools")]
        TestRoomKind::ModelAndTextureViewer => {
            model_viewer::ModelViewerRoomController::render_hud(state, encoder, surface_view);
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::FmvCutsceneViewer => {
            fmv_room::FmvRoomController::render_hud(state, encoder, surface_view);
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::LoadingScreenTest => {
            loading_screen_room::LoadingScreenTestRoomController::render_hud(
                state,
                encoder,
                surface_view,
            );
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::GrappleAnimationRoom => {
            grapple_room::GrappleRoomController::render_hud(state, encoder, surface_view);
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::AudioDebugRoom => {
            audio_room::AudioDebugRoomController::render_hud(state, encoder, surface_view);
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::SurfaceSfxTestRoom => {
            surface_sfx_room::SurfaceSfxRoomController::render_hud(state, encoder, surface_view);
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::InventoryAndItemsRoom => {
            inventory_room::InventoryRoomController::render_hud(state, encoder, surface_view);
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::PuzzleAndCutawayRoom => {
            puzzle_cutaway_room::PuzzleCutawayRoomController::render_hud(
                state,
                encoder,
                surface_view,
            );
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::HorrorTriggersRoom => {
            horror_triggers_room::HorrorTriggersRoomController::render_hud(
                state,
                encoder,
                surface_view,
            );
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::StoryStagesAndEndingsRoom => {
            story_progression_room::StoryProgressionRoomController::render_hud(
                state,
                encoder,
                surface_view,
            );
        }
        _ => {
            combat_arena::CombatArenaRoomController::render_hud(state, encoder, surface_view);
        }
    }
}
