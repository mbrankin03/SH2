//! 3D Stage Exploration & Combat Testing Arena room controller (`SH2-13` / `SH2-57` / `SH2-63`).
//!
//! Modularized into:
//! - [`input`]: Keyboard & controller bindings, weapon shortcuts, fog/debug toggles, and cutscene lockouts.
//! - [`render`]: Fixed 60 Hz simulation step, skeletal animation skinning, cutscene camera/light overrides, and 3D draw submission.
//! - [`hud`]: 2D HUD telemetry overlay and `.mes` subtitle rendering.

pub(crate) mod camera_wiring;
mod hud;
mod input;
pub(crate) mod render;
#[cfg(feature = "dev-tools")]
pub(crate) mod story_input;
#[cfg(feature = "dev-tools")]
pub(crate) mod story_overlay;
#[cfg(feature = "dev-tools")]
pub(crate) mod story_progression_3d;
#[cfg(feature = "dev-tools")]
pub(crate) mod story_stage_loader;
#[cfg(test)]
mod tests;

use std::time::Duration;
use winit::keyboard::KeyCode;

use crate::rooms::RoomController;
use crate::state::AppState;

/// All 8 James Sunderland weapon item IDs (`ITEM_CATALOG`, `sh2pc.exe` `0x00892640`)
/// populated in the Combat Arena test room inventory.
pub(crate) const COMBAT_ARENA_WEAPON_IDS: [u8; 8] = [
    13, // Wooden Plank
    14, // Steel Pipe
    4,  // Handgun
    6,  // Shotgun
    8,  // Hunting Rifle
    15, // Great Knife
    16, // Chainsaw
    12, // Hyper Spray
];

/// Firearm ammunition `(item_id, quantity)` populated in the Combat Arena test room inventory
/// (`ITEM_CATALOG`, `sh2pc.exe` `0x00892640`).
pub(crate) const COMBAT_ARENA_AMMO_ITEMS: [(u8, u16); 3] = [
    (5, 50), // Handgun Bullets
    (7, 30), // Shotgun Shells
    (9, 20), // Rifle Shells
];

/// Populates `inv` with all 8 James weapons and firearm ammunition so any weapon can be
/// equipped immediately from the Inventory menu (`I`) in [`sh2_ui::menu::TestRoomKind::CombatArena`].
pub(crate) fn populate_combat_arena_inventory(inv: &mut sh2_core::inventory::InventoryManager) {
    for id in COMBAT_ARENA_WEAPON_IDS {
        if !inv.has_item(id) {
            inv.give_raw(id, 1);
        }
    }
    for (ammo_id, min_qty) in COMBAT_ARENA_AMMO_ITEMS {
        let cur = inv.count(ammo_id);
        if cur < min_qty {
            inv.give_raw(ammo_id, i32::from(min_qty - cur));
        }
    }
}

pub(crate) struct CombatArenaRoomController;

impl RoomController for CombatArenaRoomController {
    fn handle_key_input(state: &mut AppState, key_code: KeyCode, pressed: bool, repeat: bool) {
        input::handle_combat_arena_key_input(state, key_code, pressed, repeat);
    }

    fn tick_and_render_3d(
        state: &mut AppState,
        dt: Duration,
        dt_sec: f32,
        aspect: f32,
        _grain_pct: u32,
        is_paused: bool,
        is_in_game: bool,
    ) {
        #[cfg(feature = "dev-tools")]
        story_progression_3d::tick_3d_story_progression(state, dt_sec, is_paused);
        #[cfg(not(feature = "dev-tools"))]
        let _ = dt_sec;
        render::tick_and_render_combat_arena_3d(state, dt, aspect, is_paused, is_in_game);
    }

    fn render_hud(
        state: &mut AppState,
        encoder: &mut wgpu::CommandEncoder,
        surface_view: &wgpu::TextureView,
    ) {
        hud::render_combat_arena_hud(state, encoder, surface_view);
    }
}
