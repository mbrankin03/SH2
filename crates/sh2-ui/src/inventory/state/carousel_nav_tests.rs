//! `SH2-318` unit tests for 1:1 PS2/PC inventory carousel scroll-in-flight lock (`DAT_0116e3e7` /
//! `DAT_009417c3`), animation glide sign, and snapback suppression.

use super::*;
use crate::menu::{MenuNavAction, MenuSoundCue};
use sh2_core::inventory::InventoryManager;

fn settle_carousel(screen: &mut InventoryScreen, snap: &InventoryPlayerSnapshot) {
    for _ in 0..10 {
        screen.tick(1.0 / 30.0, snap);
    }
}

#[test]
fn test_carousel_scroll_lock_prevents_skipping_health_drink_on_snapback() {
    // Reproduces playtest note `20261209_125744` (`SH2-318`): 7 owned items with First-aid kit (2)
    // centered, Health Drink (1) at `-1`, and Wooden Plank (4) at `+1`.
    let mut inv = InventoryManager::new();
    for id in [1, 2, 4, 17, 18, 20, 21] {
        inv.give_raw(id, 1);
    }
    let snap = InventoryPlayerSnapshot::default();
    let mut screen = InventoryScreen::new();
    screen.open(&inv);
    screen.screen_fade_alpha = 0.0;
    screen.selected_index = 1; // First-aid kit (2)
    assert_eq!(screen.selected_item_id(), Some(2));

    // Step Left -> Health Drink (1). Offset starts at `-1.0` (left neighbor glides rightward to 0.0)
    // and `DAT_0116e3e7` (`carousel_scroll_locked`) locks out further steps until settled.
    let (cue, _) = screen.handle_nav(MenuNavAction::Left, &inv, &snap);
    assert_eq!(cue, MenuSoundCue::CursorMove);
    assert_eq!(screen.selected_item_id(), Some(1));
    assert!((screen.carousel_anim_offset + 1.0).abs() < 1e-4);
    assert!(screen.carousel_scroll_locked);

    // Simulate 144 FPS stick snapback (Right fired 2 frames / 14 ms later) and rapid extra Left:
    // both MUST be swallowed while `carousel_scroll_locked` is active.
    screen.tick(1.0 / 144.0, &snap);
    screen.tick(1.0 / 144.0, &snap);
    assert!(screen.carousel_scroll_locked);
    let (snapback_cue, _) = screen.handle_nav(MenuNavAction::Right, &inv, &snap);
    assert_eq!(snapback_cue, MenuSoundCue::None);
    assert_eq!(screen.selected_item_id(), Some(1));

    let (double_left_cue, _) = screen.handle_nav(MenuNavAction::Left, &inv, &snap);
    assert_eq!(double_left_cue, MenuSoundCue::None);
    assert_eq!(screen.selected_item_id(), Some(1));

    // Cancel-close is also gated while `DAT_0116e3e7 != 0` (`otn_itemmain.c:469`).
    let (cancel_cue, _) = screen.handle_nav(MenuNavAction::Cancel, &inv, &snap);
    assert_eq!(cancel_cue, MenuSoundCue::None);
    assert_eq!(screen.fade_transition, InventoryFadeTransition::None);

    // Once `move_near(20.0, 174.0)` settles (~5 ticks at 30 Hz = ~167 ms), lock clears and
    // stepping Right moves cleanly back to First-aid kit (2) with offset `+1.0`.
    settle_carousel(&mut screen, &snap);
    assert!(!screen.carousel_scroll_locked);
    assert_eq!(screen.carousel_anim_offset, 0.0);

    let (right_cue, _) = screen.handle_nav(MenuNavAction::Right, &inv, &snap);
    assert_eq!(right_cue, MenuSoundCue::CursorMove);
    assert_eq!(screen.selected_item_id(), Some(2));
    assert!((screen.carousel_anim_offset - 1.0).abs() < 1e-4);
    assert!(screen.carousel_scroll_locked);
}

#[test]
fn test_carousel_settle_timing_matches_ps2_move_near_174() {
    // `SLUS_202.28` `item_position` (`0x001d3270`, `otn_itemmain.c:1482`) with `_DAT_0116e3d4 = 64`:
    // `move_near(20.0, 174.0, 1000.0, 0.0)` at 30 Hz takes 5 ticks (~167 ms) to settle.
    let mut inv = InventoryManager::new();
    inv.give_raw(1, 1);
    inv.give_raw(2, 1);
    let snap = InventoryPlayerSnapshot::default();
    let mut screen = InventoryScreen::new();
    screen.open(&inv);
    screen.screen_fade_alpha = 0.0;

    screen.handle_nav(MenuNavAction::Right, &inv, &snap);
    assert!(screen.carousel_scroll_locked);

    // After 4 ticks (133 ms), still gliding and locked
    for _ in 0..4 {
        screen.tick(1.0 / 30.0, &snap);
    }
    assert!(screen.carousel_scroll_locked);
    assert!(screen.carousel_anim_offset > 0.0);

    // On tick 5 (167 ms), settles cleanly to 0.0 and unlocks
    screen.tick(1.0 / 30.0, &snap);
    assert!(!screen.carousel_scroll_locked);
    assert_eq!(screen.carousel_anim_offset, 0.0);
}

#[test]
fn test_single_item_carousel_does_not_lock() {
    let mut inv = InventoryManager::new();
    inv.give_raw(1, 1);
    let snap = InventoryPlayerSnapshot::default();
    let mut screen = InventoryScreen::new();
    screen.open(&inv);
    screen.screen_fade_alpha = 0.0;

    let (cue, _) = screen.handle_nav(MenuNavAction::Right, &inv, &snap);
    assert_eq!(cue, MenuSoundCue::None);
    assert!(!screen.carousel_scroll_locked);
    assert_eq!(screen.carousel_anim_offset, 0.0);
}

#[test]
fn test_combine_mode_enforces_carousel_scroll_lock_and_sign() {
    let mut inv = InventoryManager::new();
    inv.give_raw(1, 1);
    inv.give_raw(2, 1);
    inv.give_raw(4, 1);
    let snap = InventoryPlayerSnapshot::default();
    let mut screen = InventoryScreen::new();
    screen.open(&inv);
    screen.screen_fade_alpha = 0.0;
    screen.focus = InventoryFocus::CombineTarget;

    let (c1, _) = screen.handle_nav(MenuNavAction::Right, &inv, &snap);
    assert_eq!(c1, MenuSoundCue::CursorMove);
    assert_eq!(screen.selected_item_id(), Some(2));
    assert!((screen.carousel_anim_offset - 1.0).abs() < 1e-4);
    assert!(screen.carousel_scroll_locked);

    // Immediate second step in CombineTarget is blocked until settled
    let (c2, _) = screen.handle_nav(MenuNavAction::Right, &inv, &snap);
    assert_eq!(c2, MenuSoundCue::None);
    assert_eq!(screen.selected_item_id(), Some(2));

    settle_carousel(&mut screen, &snap);
    let (c3, _) = screen.handle_nav(MenuNavAction::Left, &inv, &snap);
    assert_eq!(c3, MenuSoundCue::CursorMove);
    assert_eq!(screen.selected_item_id(), Some(1));
    assert!((screen.carousel_anim_offset + 1.0).abs() < 1e-4);
}

#[test]
fn test_up_down_confirm_allowed_mid_scroll_and_lock_still_clears() {
    // `SLUS_202.28` `cur_step` (`otn_itemmain.c:410-431`) & `sh2pc.exe` `FUN_00473f60`
    // (`sh2pc_00470000.c:2958-3066`): `Up`/`Down`/`Confirm` are NOT gated by `DAT_0116e3e7`,
    // and `tick()` must continue clearing `carousel_scroll_locked` even after focus leaves Carousel.
    let mut inv = InventoryManager::new();
    inv.give_raw(1, 1);
    inv.give_raw(2, 1);
    let snap = InventoryPlayerSnapshot::default();
    let mut screen = InventoryScreen::new();
    screen.open(&inv);
    screen.screen_fade_alpha = 0.0;

    screen.handle_nav(MenuNavAction::Right, &inv, &snap);
    assert!(screen.carousel_scroll_locked);

    let (up_cue, _) = screen.handle_nav(MenuNavAction::Down, &inv, &snap);
    assert_eq!(up_cue, MenuSoundCue::CursorMove);
    assert_eq!(screen.focus, InventoryFocus::Corner(CornerButton::Memo));

    settle_carousel(&mut screen, &snap);
    assert!(!screen.carousel_scroll_locked);

    // Return to carousel, step Left, and immediately Confirm while locked -> CommandWindow opens.
    screen.handle_nav(MenuNavAction::Up, &inv, &snap);
    screen.handle_nav(MenuNavAction::Left, &inv, &snap);
    assert!(screen.carousel_scroll_locked);
    let (conf_cue, _) = screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    assert_eq!(conf_cue, MenuSoundCue::Confirm);
    assert_eq!(screen.focus, InventoryFocus::CommandWindow);
    settle_carousel(&mut screen, &snap);
    assert!(!screen.carousel_scroll_locked);
}

#[test]
fn test_mouse_wheel_and_side_clicks_respect_carousel_scroll_lock() {
    let mut inv = InventoryManager::new();
    inv.give_raw(1, 1);
    inv.give_raw(2, 1);
    inv.give_raw(4, 1);
    let snap = InventoryPlayerSnapshot::default();
    let mut screen = InventoryScreen::new();
    screen.open(&inv);
    screen.screen_fade_alpha = 0.0;
    let sx = 640.0 / 512.0;

    let (w1, _) = screen.handle_mouse_wheel(1, &inv, &snap);
    assert_eq!(w1, MenuSoundCue::CursorMove);
    assert_eq!(screen.selected_item_id(), Some(2));
    assert!(screen.carousel_scroll_locked);

    // Immediate second wheel tick and side-click are swallowed while locked.
    let (w2, _) = screen.handle_mouse_wheel(1, &inv, &snap);
    assert_eq!(w2, MenuSoundCue::None);
    let (c2, _) = screen.handle_mouse_click(360.0 * sx, 224.0 + 16.0, 640.0, 480.0, &inv, &snap);
    assert_eq!(c2, MenuSoundCue::None);
    assert_eq!(screen.selected_item_id(), Some(2));
}
