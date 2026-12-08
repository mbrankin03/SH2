//! Dynamic runtime SDL3 Gamepad backend (`libloading`) for Desktop (`SH2-279`).
//!
//! Loads `libSDL3.so.0` (Linux), `SDL3.dll` (Windows), or `libSDL3.dylib` (macOS) at runtime
//! without requiring `libsdl3-dev` or `cmake` at compile time. Initializes **only**
//! `SDL_INIT_GAMEPAD` (`0x0000_2000`) so it never interferes with `winit` windowing, while
//! unlocking SDL3's native **XInput**, **DirectInput**, **PlayStation HID (DS4/DualSense)**,
//! **Nintendo Switch**, and **SInput (`SDL_JOYSTICK_HIDAPI_SINPUT`)** drivers.

use std::ffi::{c_char, c_int, c_void, CStr};

use sh2_core::config::ButtonGlyphStyle;

/// Raw controller sample polled from a platform backend before PS2 binding translation.
#[derive(Debug, Clone, Default)]
pub struct RawBackendGamepadSample {
    /// True when an active controller is currently connected.
    pub connected: bool,
    /// Normalized PS2 DualShock 2 button bitmask (`shSysKeyNormalize` `0x001be820`):
    /// `0x0001=L3, 0x0002=R3, 0x0004=START, 0x0008=SELECT, 0x1000=TR, 0x2000=CI, 0x4000=CR,
    /// 0x8000=SQ, 0x10000=L1, 0x20000=R1, 0x40000=L2, 0x80000=R2`.
    pub ps2_buttons_mask: u32,
    /// D-pad directional bitmask using `sh2_core::events::PROG_KEY_{UP,DOWN,LEFT,RIGHT}`.
    pub dpad_mask: u32,
    /// Left analog stick X (`-1.0..=1.0`, `+right`).
    pub left_stick_x: f32,
    /// Left analog stick Y (`-1.0..=1.0`, `+up`).
    pub left_stick_y: f32,
    /// Right analog stick X (`-1.0..=1.0`, `+right`).
    pub right_stick_x: f32,
    /// Right analog stick Y (`-1.0..=1.0`, `+up`).
    pub right_stick_y: f32,
    /// Analog `L2` / Left Trigger pressure (`0.0..=1.0`).
    pub l2_pressure: f32,
    /// Analog `R2` / Right Trigger pressure (`0.0..=1.0`).
    pub r2_pressure: f32,
    /// Detected button glyph family for the active controller, if known.
    pub detected_glyph_style: Option<ButtonGlyphStyle>,
}

/// SDL3 `SDL_INIT_GAMEPAD` subsystem flag (`SDL_init.h`).
const SDL_INIT_GAMEPAD: u32 = 0x0000_2000;

/// SDL3 `SDL_GamepadButton` enum values (`SDL_gamepad.h`).
const SDL_GAMEPAD_BUTTON_SOUTH: c_int = 0;
const SDL_GAMEPAD_BUTTON_EAST: c_int = 1;
const SDL_GAMEPAD_BUTTON_WEST: c_int = 2;
const SDL_GAMEPAD_BUTTON_NORTH: c_int = 3;
const SDL_GAMEPAD_BUTTON_BACK: c_int = 4;
const SDL_GAMEPAD_BUTTON_START: c_int = 6;
const SDL_GAMEPAD_BUTTON_LEFT_STICK: c_int = 7;
const SDL_GAMEPAD_BUTTON_RIGHT_STICK: c_int = 8;
const SDL_GAMEPAD_BUTTON_LEFT_SHOULDER: c_int = 9;
const SDL_GAMEPAD_BUTTON_RIGHT_SHOULDER: c_int = 10;
const SDL_GAMEPAD_BUTTON_DPAD_UP: c_int = 11;
const SDL_GAMEPAD_BUTTON_DPAD_DOWN: c_int = 12;
const SDL_GAMEPAD_BUTTON_DPAD_LEFT: c_int = 13;
const SDL_GAMEPAD_BUTTON_DPAD_RIGHT: c_int = 14;

/// SDL3 `SDL_GamepadAxis` enum values (`SDL_gamepad.h`).
const SDL_GAMEPAD_AXIS_LEFTX: c_int = 0;
const SDL_GAMEPAD_AXIS_LEFTY: c_int = 1;
const SDL_GAMEPAD_AXIS_RIGHTX: c_int = 2;
const SDL_GAMEPAD_AXIS_RIGHTY: c_int = 3;
const SDL_GAMEPAD_AXIS_LEFT_TRIGGER: c_int = 4;
const SDL_GAMEPAD_AXIS_RIGHT_TRIGGER: c_int = 5;

/// SDL3 `SDL_GamepadType` enum values (`SDL_gamepad.h`).
const SDL_GAMEPAD_TYPE_XBOX360: c_int = 2;
const SDL_GAMEPAD_TYPE_XBOXONE: c_int = 3;
const SDL_GAMEPAD_TYPE_PS3: c_int = 4;
const SDL_GAMEPAD_TYPE_PS4: c_int = 5;
const SDL_GAMEPAD_TYPE_PS5: c_int = 6;
const SDL_GAMEPAD_TYPE_STEAM: c_int = 12;

/// Trigger axis threshold above which analog L2/R2 registers as digitally pressed.
const SDL_TRIGGER_DIGITAL_THRESHOLD: f32 = 0.25;

/// Converts an SDL3 signed 16-bit axis (`-32768..=32767`) to `[-1.0, 1.0]`.
#[inline]
#[must_use]
pub fn sdl_axis_i16_to_f32(raw: i16) -> f32 {
    if raw < 0 {
        (f32::from(raw) / 32768.0).clamp(-1.0, 1.0)
    } else {
        (f32::from(raw) / 32767.0).clamp(-1.0, 1.0)
    }
}

/// Converts an SDL3 signed 16-bit trigger axis (`0..=32767`) to `[0.0, 1.0]`.
#[inline]
#[must_use]
pub fn sdl_trigger_i16_to_f32(raw: i16) -> f32 {
    (f32::from(raw.max(0)) / 32767.0).clamp(0.0, 1.0)
}

/// Maps `SDL_GamepadType` (`SDL_gamepad.h`) to the matching [`ButtonGlyphStyle`].
#[inline]
#[must_use]
pub const fn sdl_gamepad_type_to_glyph_style(gp_type: c_int) -> Option<ButtonGlyphStyle> {
    match gp_type {
        SDL_GAMEPAD_TYPE_PS3 | SDL_GAMEPAD_TYPE_PS4 | SDL_GAMEPAD_TYPE_PS5 => {
            Some(ButtonGlyphStyle::PlayStation)
        }
        SDL_GAMEPAD_TYPE_XBOX360 | SDL_GAMEPAD_TYPE_XBOXONE => Some(ButtonGlyphStyle::Xbox),
        SDL_GAMEPAD_TYPE_STEAM => Some(ButtonGlyphStyle::HandheldThor),
        _ => None,
    }
}

struct Sdl3Api {
    _lib: libloading::Library,
    set_hint: unsafe extern "C" fn(*const c_char, *const c_char) -> bool,
    init_subsystem: unsafe extern "C" fn(u32) -> bool,
    quit_subsystem: unsafe extern "C" fn(u32),
    update_gamepads: unsafe extern "C" fn(),
    get_gamepads: unsafe extern "C" fn(*mut c_int) -> *mut u32,
    open_gamepad: unsafe extern "C" fn(u32) -> *mut c_void,
    close_gamepad: unsafe extern "C" fn(*mut c_void),
    gamepad_connected: unsafe extern "C" fn(*mut c_void) -> bool,
    get_gamepad_name: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    get_gamepad_type: unsafe extern "C" fn(*mut c_void) -> c_int,
    get_gamepad_button: unsafe extern "C" fn(*mut c_void, c_int) -> bool,
    get_gamepad_axis: unsafe extern "C" fn(*mut c_void, c_int) -> i16,
    rumble_gamepad: unsafe extern "C" fn(*mut c_void, u16, u16, u32) -> bool,
    sdl_free: unsafe extern "C" fn(*mut c_void),
}

/// Dynamic SDL3 gamepad session (XInput, DirectInput, PlayStation HID, Switch, and SInput).
pub struct Sdl3GamepadBackend {
    api: Sdl3Api,
    active_handle: *mut c_void,
    active_id: Option<u32>,
}

// `Sdl3GamepadBackend` is owned exclusively by `AppState` on the main thread.
unsafe impl Send for Sdl3GamepadBackend {}

impl Sdl3GamepadBackend {
    /// Attempts to load SDL3 dynamically and initialize only `SDL_INIT_GAMEPAD`.
    /// Returns `None` if `libSDL3` is not installed on the host machine.
    pub fn try_open() -> Option<Self> {
        #[cfg(target_os = "linux")]
        const CANDIDATES: &[&str] = &["libSDL3.so.0", "libSDL3.so"];
        #[cfg(target_os = "windows")]
        const CANDIDATES: &[&str] = &["SDL3.dll"];
        #[cfg(target_os = "macos")]
        const CANDIDATES: &[&str] = &["libSDL3.0.dylib", "libSDL3.dylib"];
        #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
        const CANDIDATES: &[&str] = &[];

        let lib = CANDIDATES
            .iter()
            .find_map(|name| unsafe { libloading::Library::new(name).ok() })?;

        let api = unsafe {
            let set_hint = *lib.get(b"SDL_SetHint\0").ok()?;
            let init_subsystem = *lib.get(b"SDL_InitSubSystem\0").ok()?;
            let quit_subsystem = *lib.get(b"SDL_QuitSubSystem\0").ok()?;
            let update_gamepads = *lib.get(b"SDL_UpdateGamepads\0").ok()?;
            let get_gamepads = *lib.get(b"SDL_GetGamepads\0").ok()?;
            let open_gamepad = *lib.get(b"SDL_OpenGamepad\0").ok()?;
            let close_gamepad = *lib.get(b"SDL_CloseGamepad\0").ok()?;
            let gamepad_connected = *lib.get(b"SDL_GamepadConnected\0").ok()?;
            let get_gamepad_name = *lib.get(b"SDL_GetGamepadName\0").ok()?;
            let get_gamepad_type = *lib.get(b"SDL_GetGamepadType\0").ok()?;
            let get_gamepad_button = *lib.get(b"SDL_GetGamepadButton\0").ok()?;
            let get_gamepad_axis = *lib.get(b"SDL_GetGamepadAxis\0").ok()?;
            let rumble_gamepad = *lib.get(b"SDL_RumbleGamepad\0").ok()?;
            let sdl_free = *lib.get(b"SDL_free\0").ok()?;
            Sdl3Api {
                _lib: lib,
                set_hint,
                init_subsystem,
                quit_subsystem,
                update_gamepads,
                get_gamepads,
                open_gamepad,
                close_gamepad,
                gamepad_connected,
                get_gamepad_name,
                get_gamepad_type,
                get_gamepad_button,
                get_gamepad_axis,
                rumble_gamepad,
                sdl_free,
            }
        };

        unsafe {
            // Enable SInput, PlayStation HID (DS4/DualSense), and background polling before init.
            let enable = c"1".as_ptr();
            (api.set_hint)(c"SDL_JOYSTICK_HIDAPI_SINPUT".as_ptr(), enable);
            (api.set_hint)(c"SDL_JOYSTICK_HIDAPI_PS4".as_ptr(), enable);
            (api.set_hint)(c"SDL_JOYSTICK_HIDAPI_PS5".as_ptr(), enable);
            (api.set_hint)(c"SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS".as_ptr(), enable);
            if !(api.init_subsystem)(SDL_INIT_GAMEPAD) {
                return None;
            }
        }

        tracing::info!(
            "[Gamepad] Initialized SDL3 Gamepad backend (XInput / DirectInput / PlayStation HID / Switch / SInput)"
        );
        Some(Self {
            api,
            active_handle: std::ptr::null_mut(),
            active_id: None,
        })
    }

    /// Triggers hardware rumble on the active SDL3 gamepad (`0.0..=1.0`, duration in ms).
    pub fn rumble(&mut self, low_freq: f32, high_freq: f32, duration_ms: u32) {
        if self.active_handle.is_null() {
            return;
        }
        let low = (low_freq.clamp(0.0, 1.0) * 65535.0).round() as u16;
        let high = (high_freq.clamp(0.0, 1.0) * 65535.0).round() as u16;
        unsafe {
            let _ = (self.api.rumble_gamepad)(self.active_handle, low, high, duration_ms);
        }
    }

    /// Pumps SDL3 gamepad state, handles hot-plug / disconnect, and returns a normalized sample.
    pub fn poll_raw(&mut self) -> RawBackendGamepadSample {
        unsafe {
            (self.api.update_gamepads)();

            if !self.active_handle.is_null() && !(self.api.gamepad_connected)(self.active_handle) {
                tracing::info!(
                    "[Gamepad] SDL3 controller disconnected (id={:?})",
                    self.active_id
                );
                (self.api.close_gamepad)(self.active_handle);
                self.active_handle = std::ptr::null_mut();
                self.active_id = None;
            }

            if self.active_handle.is_null() {
                let mut count: c_int = 0;
                let ids_ptr = (self.api.get_gamepads)(&mut count);
                if !ids_ptr.is_null() {
                    if count > 0 {
                        let first_id = *ids_ptr;
                        let handle = (self.api.open_gamepad)(first_id);
                        if !handle.is_null() {
                            let name_ptr = (self.api.get_gamepad_name)(handle);
                            let name = if name_ptr.is_null() {
                                "Unknown"
                            } else {
                                CStr::from_ptr(name_ptr).to_str().unwrap_or("Unknown")
                            };
                            let gp_type = (self.api.get_gamepad_type)(handle);
                            tracing::info!(
                                "[Gamepad] SDL3 connected: '{}' (id={}, type={})",
                                name,
                                first_id,
                                gp_type
                            );
                            self.active_handle = handle;
                            self.active_id = Some(first_id);
                        }
                    }
                    (self.api.sdl_free)(ids_ptr.cast());
                }
            }

            if self.active_handle.is_null() {
                return RawBackendGamepadSample::default();
            }

            let h = self.active_handle;
            let btn = |b: c_int| (self.api.get_gamepad_button)(h, b);

            let mut mask = 0u32;
            if btn(SDL_GAMEPAD_BUTTON_LEFT_STICK) {
                mask |= 0x0001; // L3
            }
            if btn(SDL_GAMEPAD_BUTTON_RIGHT_STICK) {
                mask |= 0x0002; // R3
            }
            if btn(SDL_GAMEPAD_BUTTON_START) {
                mask |= 0x0004; // START
            }
            if btn(SDL_GAMEPAD_BUTTON_BACK) {
                mask |= 0x0008; // SELECT
            }
            if btn(SDL_GAMEPAD_BUTTON_NORTH) {
                mask |= 0x1000; // Triangle
            }
            if btn(SDL_GAMEPAD_BUTTON_EAST) {
                mask |= 0x2000; // Circle
            }
            if btn(SDL_GAMEPAD_BUTTON_SOUTH) {
                mask |= 0x4000; // Cross
            }
            if btn(SDL_GAMEPAD_BUTTON_WEST) {
                mask |= 0x8000; // Square
            }
            if btn(SDL_GAMEPAD_BUTTON_LEFT_SHOULDER) {
                mask |= 0x10000; // L1
            }
            if btn(SDL_GAMEPAD_BUTTON_RIGHT_SHOULDER) {
                mask |= 0x20000; // R1
            }

            let l2_pressure = sdl_trigger_i16_to_f32((self.api.get_gamepad_axis)(
                h,
                SDL_GAMEPAD_AXIS_LEFT_TRIGGER,
            ));
            let r2_pressure = sdl_trigger_i16_to_f32((self.api.get_gamepad_axis)(
                h,
                SDL_GAMEPAD_AXIS_RIGHT_TRIGGER,
            ));
            if l2_pressure >= SDL_TRIGGER_DIGITAL_THRESHOLD {
                mask |= 0x40000; // L2
            }
            if r2_pressure >= SDL_TRIGGER_DIGITAL_THRESHOLD {
                mask |= 0x80000; // R2
            }

            let mut dpad = 0u32;
            if btn(SDL_GAMEPAD_BUTTON_DPAD_UP) {
                dpad |= sh2_core::events::PROG_KEY_UP;
            }
            if btn(SDL_GAMEPAD_BUTTON_DPAD_DOWN) {
                dpad |= sh2_core::events::PROG_KEY_DOWN;
            }
            if btn(SDL_GAMEPAD_BUTTON_DPAD_LEFT) {
                dpad |= sh2_core::events::PROG_KEY_LEFT;
            }
            if btn(SDL_GAMEPAD_BUTTON_DPAD_RIGHT) {
                dpad |= sh2_core::events::PROG_KEY_RIGHT;
            }

            // SDL3 stick Y is +down; negate to match `sh2-core` (+up).
            let lx = sdl_axis_i16_to_f32((self.api.get_gamepad_axis)(h, SDL_GAMEPAD_AXIS_LEFTX));
            let ly = -sdl_axis_i16_to_f32((self.api.get_gamepad_axis)(h, SDL_GAMEPAD_AXIS_LEFTY));
            let rx = sdl_axis_i16_to_f32((self.api.get_gamepad_axis)(h, SDL_GAMEPAD_AXIS_RIGHTX));
            let ry = -sdl_axis_i16_to_f32((self.api.get_gamepad_axis)(h, SDL_GAMEPAD_AXIS_RIGHTY));

            RawBackendGamepadSample {
                connected: true,
                ps2_buttons_mask: mask,
                dpad_mask: dpad,
                left_stick_x: lx,
                left_stick_y: ly,
                right_stick_x: rx,
                right_stick_y: ry,
                l2_pressure,
                r2_pressure,
                detected_glyph_style: sdl_gamepad_type_to_glyph_style((self.api.get_gamepad_type)(
                    h,
                )),
            }
        }
    }
}

impl Drop for Sdl3GamepadBackend {
    fn drop(&mut self) {
        unsafe {
            if !self.active_handle.is_null() {
                (self.api.close_gamepad)(self.active_handle);
                self.active_handle = std::ptr::null_mut();
            }
            (self.api.quit_subsystem)(SDL_INIT_GAMEPAD);
        }
    }
}
