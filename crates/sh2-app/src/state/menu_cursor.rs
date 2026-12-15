//! Pure state machine governing menu software mouse cursor visibility (`SH2-336`).
//!
//! # Ground Truth References
//! - **PS2 Prototype (`SLUS_202.28`):** No mouse cursor exists on PS2; pure controller play never
//!   renders a pointer on any menu.
//! - **Retail PC (`sh2pc.exe`):** `FUN_0045a4e0` (`0x0045a4e0`, `sh2pc_00450000.c:7325-7414`)
//!   polls DirectInput mouse deltas and sets per-frame motion flag `DAT_00941364 = 1`
//!   (`FUN_0045a700` `0x0045a700`) only when the cursor actually moves so stationary pointers
//!   never steal focus from keyboard/controller navigation; master visibility flag `DAT_00941365`
//!   initializes to `0` (`sh2pc_00450000.c:7313`).
//! - **SH2: Enhanced Edition (`SH2:EE`):** `Patches/InputTweaks.cpp:117-123, 207-250`
//!   (`DrawCursor_Hook`, `AutoHideMouseCursor`, `HasCursorMoved`) hides the software cursor during
//!   controller/non-mouse navigation and restores it only on genuine pointer motion.

/// Minimum Euclidean pointer displacement (in physical window pixels) from the hidden anchor
/// required to wake the software menu cursor (`SH2-336`).
///
/// Suppresses compositor focus-gain `CursorMoved` events and sub-pixel/desk-vibration jitter on
/// Wayland/X11/Windows while waking immediately on intentional mouse movement.
pub const MENU_CURSOR_WAKE_THRESHOLD_PX: f64 = 4.0;

/// Tracks whether the menu software pointer (`sh2_ui::menu::draw_pc_mouse_cursor`) should be
/// rendered and allowed to dispatch hover hit-testing (`SH2-336`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct MenuCursorState {
    /// Starts `false` (matching `sh2pc.exe` `DAT_00941365 = 0` at `0x0045a4a0` init) so
    /// controller-first launches never flash a pointer on initial window-focus `CursorMoved`.
    visible: bool,
    /// Physical pixel position latched when hidden (or on the first `CursorMoved` while hidden)
    /// to filter out sub-threshold jitter before waking.
    hidden_anchor_pos: Option<(f64, f64)>,
}

impl MenuCursorState {
    /// Creates a new [`MenuCursorState`] starting hidden with no latched anchor.
    #[inline]
    #[must_use]
    pub const fn new() -> Self {
        Self {
            visible: false,
            hidden_anchor_pos: None,
        }
    }

    /// Returns `true` when the software menu cursor should be drawn and dispatch hover events.
    #[inline]
    #[must_use]
    pub const fn is_visible(&self) -> bool {
        self.visible
    }

    /// Hides the software cursor (e.g. on gamepad activity, keyboard menu navigation, focus loss,
    /// or 3D camera cursor grab) and latches `current_pos` as the wake anchor.
    #[inline]
    pub fn hide(&mut self, current_pos: Option<(f64, f64)>) {
        self.visible = false;
        self.hidden_anchor_pos = current_pos;
    }

    /// Processes a physical-pixel `CursorMoved` event and returns whether the cursor is now
    /// visible (and therefore permitted to run menu hover hit-testing).
    ///
    /// While hidden:
    /// - If no anchor is latched yet (e.g. first focus `CursorMoved` on startup), latches `pos`
    ///   and keeps the cursor hidden.
    /// - Otherwise wakes only when the Euclidean distance from `hidden_anchor_pos` is
    ///   `>= MENU_CURSOR_WAKE_THRESHOLD_PX`.
    #[inline]
    pub fn on_cursor_moved(&mut self, pos: (f64, f64)) -> bool {
        if self.visible {
            return true;
        }
        match self.hidden_anchor_pos {
            None => {
                self.hidden_anchor_pos = Some(pos);
                false
            }
            Some((ax, ay)) => {
                let dx = pos.0 - ax;
                let dy = pos.1 - ay;
                let dist_sq = dx * dx + dy * dy;
                if dist_sq >= MENU_CURSOR_WAKE_THRESHOLD_PX * MENU_CURSOR_WAKE_THRESHOLD_PX {
                    self.visible = true;
                    self.hidden_anchor_pos = None;
                    true
                } else {
                    false
                }
            }
        }
    }

    /// Immediately wakes the software cursor on an explicit mouse button press or scroll wheel
    /// interaction in a menu.
    #[inline]
    pub fn on_mouse_button_or_wheel(&mut self) {
        self.visible = true;
        self.hidden_anchor_pos = None;
    }
}

/// Returns `true` only when a software-cursor menu surface is actively accepting pointer hover
/// and no OS-cursor or 3D-camera overlay (Dev Console, Bug Reporter, Photo Mode) owns the pointer
/// (`SH2-336`).
///
/// Prevents `CursorMoved` events during Classic-camera 3D gameplay, Photo Mode, Dev Console, or
/// Bug Reporter from waking the software menu cursor in the background.
#[inline]
#[must_use]
pub(crate) const fn should_accept_menu_cursor_motion(
    in_game_active: bool,
    pause_menu_open: bool,
    ingame_menu_open: bool,
    dev_console_open: bool,
    bug_reporter_open: bool,
    photo_mode_active: bool,
) -> bool {
    !dev_console_open
        && !bug_reporter_open
        && !photo_mode_active
        && (!in_game_active || pause_menu_open || ingame_menu_open)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sh2_336_starts_hidden_and_latches_initial_focus_cursor_move() {
        let mut cursor = MenuCursorState::new();
        assert!(!cursor.is_visible());

        // First WindowEvent::CursorMoved on window focus latches the anchor without showing.
        assert!(!cursor.on_cursor_moved((640.0, 360.0)));
        assert!(!cursor.is_visible());

        // Sub-threshold desk/compositor jitter stays hidden.
        assert!(!cursor.on_cursor_moved((642.0, 361.5)));
        assert!(!cursor.is_visible());

        // Intentional motion >= 4.0 px wakes the software cursor.
        assert!(cursor.on_cursor_moved((644.0, 360.0)));
        assert!(cursor.is_visible());

        // Subsequent moves while visible stay active.
        assert!(cursor.on_cursor_moved((644.5, 360.0)));
        assert!(cursor.is_visible());
    }

    #[test]
    fn sh2_336_hide_relatches_anchor_and_requires_threshold_to_rewake() {
        let mut cursor = MenuCursorState::new();
        cursor.on_mouse_button_or_wheel();
        assert!(cursor.is_visible());

        cursor.hide(Some((100.0, 200.0)));
        assert!(!cursor.is_visible());

        // 3.0 px diagonal (< 4.0 px) stays hidden.
        assert!(!cursor.on_cursor_moved((102.0, 202.0)));
        assert!(!cursor.is_visible());

        // 5.0 px diagonal (3-4-5 triangle >= 4.0 px) wakes immediately.
        assert!(cursor.on_cursor_moved((103.0, 204.0)));
        assert!(cursor.is_visible());
    }

    #[test]
    fn sh2_336_hide_without_anchor_relatches_cleanly_after_alt_tab_focus_regain() {
        let mut cursor = MenuCursorState::new();
        cursor.on_mouse_button_or_wheel();
        assert!(cursor.is_visible());

        // Alt-Tab focus loss clears the anchor so a distant post-Alt-Tab pointer coordinate
        // re-latches on the first focus-regain `CursorMoved` instead of flashing the cursor.
        cursor.hide(None);
        assert!(!cursor.is_visible());

        assert!(!cursor.on_cursor_moved((1500.0, 900.0)));
        assert!(!cursor.is_visible());

        // Small jitter around the new focus-regain position stays hidden.
        assert!(!cursor.on_cursor_moved((1502.0, 901.0)));
        assert!(!cursor.is_visible());

        // Intentional motion >= 4.0 px from the new anchor wakes cleanly.
        assert!(cursor.on_cursor_moved((1504.0, 900.0)));
        assert!(cursor.is_visible());
    }

    #[test]
    fn sh2_336_non_menu_contexts_do_not_accept_menu_cursor_motion() {
        // Title / Pause / In-game menus accept cursor motion.
        assert!(should_accept_menu_cursor_motion(
            false, false, false, false, false, false
        ));
        assert!(should_accept_menu_cursor_motion(
            true, true, false, false, false, false
        ));
        assert!(should_accept_menu_cursor_motion(
            true, false, true, false, false, false
        ));

        // 3D gameplay (no menu open), Dev Console, Bug Reporter, and Photo Mode do not.
        assert!(!should_accept_menu_cursor_motion(
            true, false, false, false, false, false
        ));
        assert!(!should_accept_menu_cursor_motion(
            false, false, false, true, false, false
        ));
        assert!(!should_accept_menu_cursor_motion(
            true, true, false, false, true, false
        ));
        assert!(!should_accept_menu_cursor_motion(
            true, false, false, false, false, true
        ));
    }

    #[test]
    fn sh2_336_mouse_button_or_wheel_wakes_immediately() {
        let mut cursor = MenuCursorState::new();
        cursor.hide(Some((50.0, 50.0)));
        assert!(!cursor.is_visible());

        cursor.on_mouse_button_or_wheel();
        assert!(cursor.is_visible());
    }
}
