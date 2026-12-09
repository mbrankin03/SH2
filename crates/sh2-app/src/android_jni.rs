//! Android JNI gamepad bridge and thread-safe event queue (`SH2-7`, `SH2-279`).
//!
//! Android `MainActivity` (`org.sh2.port.MainActivity`) forwards `dispatchKeyEvent` and
//! `dispatchGenericMotionEvent` callbacks from the UI thread into [`AndroidGamepadEventQueue`].
//! The render/simulation loop drains queued events into
//! [`crate::gamepad::android_backend::AndroidGamepadState`] each frame inside
//! [`crate::gamepad::GilrsGamepadPoller::poll`].
//!
//! The queue and forwarding logic compile on all targets so desktop CI exercises full JNI
//! payload-to-`GamepadSnapshot` parity without requiring the Android NDK.

use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

use crate::gamepad::android_backend::{
    android_keycode_to_dpad_bit, android_keycode_to_ps2_bit, AndroidGamepadState,
};

/// Maximum queued Android controller events before oldest entries are evicted (prevents
/// unbounded growth if the UI thread emits motion frames while the render loop is suspended).
pub const ANDROID_GAMEPAD_QUEUE_CAPACITY: usize = 256;

/// Queued Android controller input delivered from `MainActivity` JNI callbacks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AndroidGamepadEvent {
    /// Hardware controller button or D-pad `KeyEvent` (`AKEYCODE_BUTTON_*` / `AKEYCODE_DPAD_*`).
    Key {
        /// Android `KeyEvent` keycode (`android/keycodes.h`).
        keycode: i32,
        /// `true` on `ACTION_DOWN`, `false` on `ACTION_UP`.
        pressed: bool,
    },
    /// Analog stick, hat D-pad, and analog trigger `MotionEvent` frame.
    MotionAxes {
        /// Left stick X (`AXIS_X`, `-1.0..=1.0`, `+right`).
        axis_x: f32,
        /// Left stick Y (`AXIS_Y`, `-1.0..=1.0`, `+down` per Android convention).
        axis_y: f32,
        /// Right stick X (`AXIS_Z` / `AXIS_RX`, `-1.0..=1.0`, `+right`).
        axis_z: f32,
        /// Right stick Y (`AXIS_RZ` / `AXIS_RY`, `-1.0..=1.0`, `+down` per Android convention).
        axis_rz: f32,
        /// Hat D-pad X (`AXIS_HAT_X`, `-1.0..=1.0`).
        hat_x: f32,
        /// Hat D-pad Y (`AXIS_HAT_Y`, `-1.0..=1.0`).
        hat_y: f32,
        /// Left trigger (`AXIS_LTRIGGER` / `AXIS_BRAKE`, `0.0..=1.0`).
        l_trigger: f32,
        /// Right trigger (`AXIS_RTRIGGER` / `AXIS_GAS`, `0.0..=1.0`).
        r_trigger: f32,
    },
    /// Clears all held buttons and analog axes (e.g. `onPause` / focus loss).
    ClearHeld,
}

/// Thread-safe bounded FIFO queue decoupling Android UI-thread JNI callbacks from the
/// render/simulation thread's [`AndroidGamepadState`].
#[derive(Debug, Default)]
pub struct AndroidGamepadEventQueue {
    events: Mutex<VecDeque<AndroidGamepadEvent>>,
}

impl AndroidGamepadEventQueue {
    /// Creates an empty [`AndroidGamepadEventQueue`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            events: Mutex::new(VecDeque::with_capacity(32)),
        }
    }

    fn push_bounded(&self, event: AndroidGamepadEvent) {
        let mut guard = self
            .events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.len() >= ANDROID_GAMEPAD_QUEUE_CAPACITY {
            guard.pop_front();
        }
        guard.push_back(event);
    }

    /// Enqueues an Android `KeyEvent` if `keycode` maps to a recognized gamepad button or D-pad.
    ///
    /// Returns `true` when recognized (so Kotlin `dispatchKeyEvent` should consume the event),
    /// or `false` for system keys (Volume, Back, Power) so Android handles them normally.
    pub fn push_key(&self, keycode: i32, pressed: bool) -> bool {
        if android_keycode_to_ps2_bit(keycode) == 0 && android_keycode_to_dpad_bit(keycode) == 0 {
            return false;
        }
        self.push_bounded(AndroidGamepadEvent::Key { keycode, pressed });
        true
    }

    /// Enqueues an Android `MotionEvent` joystick axis frame.
    #[allow(clippy::too_many_arguments)]
    pub fn push_motion_axes(
        &self,
        axis_x: f32,
        axis_y: f32,
        axis_z: f32,
        axis_rz: f32,
        hat_x: f32,
        hat_y: f32,
        l_trigger: f32,
        r_trigger: f32,
    ) {
        self.push_bounded(AndroidGamepadEvent::MotionAxes {
            axis_x,
            axis_y,
            axis_z,
            axis_rz,
            hat_x,
            hat_y,
            l_trigger,
            r_trigger,
        });
    }

    /// Enqueues a held-state reset (invoked on Android `onPause` or window focus loss).
    pub fn push_clear_held(&self) {
        self.push_bounded(AndroidGamepadEvent::ClearHeld);
    }

    /// Drains all queued events in FIFO order into `state`, returning the number of events applied.
    pub fn drain_into(&self, state: &mut AndroidGamepadState) -> usize {
        let mut guard = self
            .events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let count = guard.len();
        while let Some(event) = guard.pop_front() {
            match event {
                AndroidGamepadEvent::Key { keycode, pressed } => {
                    state.on_key_event(keycode, pressed);
                }
                AndroidGamepadEvent::MotionAxes {
                    axis_x,
                    axis_y,
                    axis_z,
                    axis_rz,
                    hat_x,
                    hat_y,
                    l_trigger,
                    r_trigger,
                } => {
                    state.on_motion_axes(
                        axis_x, axis_y, axis_z, axis_rz, hat_x, hat_y, l_trigger, r_trigger,
                    );
                }
                AndroidGamepadEvent::ClearHeld => {
                    state.clear_held();
                }
            }
        }
        count
    }

    /// Returns the number of events currently waiting in the queue.
    #[must_use]
    pub fn len(&self) -> usize {
        self.events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len()
    }

    /// Returns `true` if no events are currently queued.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

static GLOBAL_ANDROID_GAMEPAD_QUEUE: OnceLock<AndroidGamepadEventQueue> = OnceLock::new();

/// Returns the process-wide [`AndroidGamepadEventQueue`] shared between Android JNI callbacks
/// and [`crate::gamepad::GilrsGamepadPoller`].
#[must_use]
pub fn global_gamepad_queue() -> &'static AndroidGamepadEventQueue {
    GLOBAL_ANDROID_GAMEPAD_QUEUE.get_or_init(AndroidGamepadEventQueue::new)
}

/// Enqueues a controller `KeyEvent` into the global Android gamepad queue.
///
/// Returns `true` if `keycode` was recognized as a gamepad input.
pub fn enqueue_android_key_event(keycode: i32, pressed: bool) -> bool {
    global_gamepad_queue().push_key(keycode, pressed)
}

/// Enqueues a controller `MotionEvent` axis frame into the global Android gamepad queue.
#[allow(clippy::too_many_arguments)]
pub fn enqueue_android_motion_axes(
    axis_x: f32,
    axis_y: f32,
    axis_z: f32,
    axis_rz: f32,
    hat_x: f32,
    hat_y: f32,
    l_trigger: f32,
    r_trigger: f32,
) {
    global_gamepad_queue().push_motion_axes(
        axis_x, axis_y, axis_z, axis_rz, hat_x, hat_y, l_trigger, r_trigger,
    );
}

/// Enqueues a held-input reset into the global Android gamepad queue.
pub fn enqueue_android_clear_held() {
    global_gamepad_queue().push_clear_held();
}

/// Drains all queued Android JNI controller events into `state`.
pub fn drain_android_gamepad_events(state: &mut AndroidGamepadState) -> usize {
    global_gamepad_queue().drain_into(state)
}

/// JNI callback invoked by `org.sh2.port.MainActivity.nativeOnKeyEvent(Int, Boolean): Boolean`.
///
/// Returns `1` (`JNI_TRUE`) if `keycode` was handled as a gamepad input, `0` (`JNI_FALSE`)
/// otherwise so Android preserves default handling for system keys (Volume/Power).
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_org_sh2_port_MainActivity_nativeOnKeyEvent(
    _env: *mut std::ffi::c_void,
    _thiz: *mut std::ffi::c_void,
    keycode: i32,
    pressed: u8,
) -> u8 {
    u8::from(enqueue_android_key_event(keycode, pressed != 0))
}

/// JNI callback invoked by
/// `org.sh2.port.MainActivity.nativeOnMotionEvent(Float, Float, Float, Float, Float, Float, Float, Float)`.
#[cfg(target_os = "android")]
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_org_sh2_port_MainActivity_nativeOnMotionEvent(
    _env: *mut std::ffi::c_void,
    _thiz: *mut std::ffi::c_void,
    axis_x: f32,
    axis_y: f32,
    axis_z: f32,
    axis_rz: f32,
    hat_x: f32,
    hat_y: f32,
    l_trigger: f32,
    r_trigger: f32,
) {
    enqueue_android_motion_axes(
        axis_x, axis_y, axis_z, axis_rz, hat_x, hat_y, l_trigger, r_trigger,
    );
}

/// JNI callback invoked by `org.sh2.port.MainActivity.nativeClearGamepadState()`.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_org_sh2_port_MainActivity_nativeClearGamepadState(
    _env: *mut std::ffi::c_void,
    _thiz: *mut std::ffi::c_void,
) {
    enqueue_android_clear_held();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamepad::android_backend::{
        AKEYCODE_BUTTON_A, AKEYCODE_BUTTON_START, AKEYCODE_DPAD_UP,
    };
    use crate::gamepad::{translate_raw_sample, HeldGamepadButtons};
    use sh2_core::config::{ControllerPreset, Ps2ControllerBindings};

    #[test]
    fn key_events_enqueue_only_recognized_gamepad_codes() {
        let queue = AndroidGamepadEventQueue::new();
        // Volume Up (`KEYCODE_VOLUME_UP = 24`) must NOT be consumed by the gamepad bridge.
        assert!(!queue.push_key(24, true));
        assert!(queue.is_empty());

        // Recognized face button & D-pad keycodes are accepted and drained into AndroidGamepadState.
        assert!(queue.push_key(AKEYCODE_BUTTON_A, true));
        assert!(queue.push_key(AKEYCODE_DPAD_UP, true));
        assert!(queue.push_key(AKEYCODE_BUTTON_START, true));
        assert_eq!(queue.len(), 3);

        let mut state = AndroidGamepadState::default();
        assert_eq!(queue.drain_into(&mut state), 3);
        assert!(queue.is_empty());

        let sample = state.sample();
        assert!(sample.connected);
        assert_eq!(sample.ps2_buttons_mask & 0x4000, 0x4000); // Cross / A
        assert_eq!(sample.ps2_buttons_mask & 0x0004, 0x0004); // START
        assert_eq!(
            sample.dpad_mask & sh2_core::events::PROG_KEY_UP,
            sh2_core::events::PROG_KEY_UP
        );

        let mut held = HeldGamepadButtons::default();
        let bindings = Ps2ControllerBindings::from_preset(ControllerPreset::Type2);
        let snap = translate_raw_sample(&mut held, &sample, &bindings);
        assert!(snap.connected);
        assert!(snap.action_pressed);
        assert!(snap.action_triggered);
        assert!(snap.start_triggered);
    }

    #[test]
    fn motion_axes_and_clear_held_flow_through_queue() {
        let queue = AndroidGamepadEventQueue::new();
        queue.push_motion_axes(0.75, -0.5, -0.25, 0.5, 1.0, 0.0, 0.8, 0.6);

        let mut state = AndroidGamepadState::default();
        assert_eq!(queue.drain_into(&mut state), 1);

        let sample = state.sample();
        assert!(sample.connected);
        assert!((sample.left_stick_x - 0.75).abs() < 1e-6);
        assert!((sample.left_stick_y - 0.5).abs() < 1e-6); // negated from Android +down
        assert!((sample.right_stick_x + 0.25).abs() < 1e-6);
        assert!((sample.right_stick_y + 0.5).abs() < 1e-6); // negated from Android +down
        assert_eq!(
            sample.dpad_mask & sh2_core::events::PROG_KEY_RIGHT,
            sh2_core::events::PROG_KEY_RIGHT
        );
        assert_eq!(sample.ps2_buttons_mask & 0xC0000, 0xC0000); // L2 + R2 digital thresholds

        queue.push_clear_held();
        assert_eq!(queue.drain_into(&mut state), 1);
        let cleared = state.sample();
        assert_eq!(cleared.ps2_buttons_mask, 0);
        assert_eq!(cleared.dpad_mask, 0);
        assert_eq!(cleared.left_stick_x, 0.0);
        assert_eq!(cleared.l2_pressure, 0.0);
    }

    #[test]
    fn queue_evicts_oldest_events_at_capacity_bound() {
        let queue = AndroidGamepadEventQueue::new();
        for i in 0..(ANDROID_GAMEPAD_QUEUE_CAPACITY + 16) {
            queue.push_motion_axes(i as f32 * 0.001, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        }
        assert_eq!(queue.len(), ANDROID_GAMEPAD_QUEUE_CAPACITY);

        let mut state = AndroidGamepadState::default();
        assert_eq!(queue.drain_into(&mut state), ANDROID_GAMEPAD_QUEUE_CAPACITY);
        // Latest motion frame was preserved.
        let expected_x = ((ANDROID_GAMEPAD_QUEUE_CAPACITY + 15) as f32 * 0.001).clamp(-1.0, 1.0);
        assert!((state.sample().left_stick_x - expected_x).abs() < 1e-5);
    }
}
