//! QD-OLED Burn-In Protection & Care Mode state machine (`native-upgrade`, `SH2-97`).
//!
//! Provides deterministic, GPU-independent state for:
//! - **Dynamic HUD Auto-Dim / Fade:** lowers static HUD opacity from `100%` to `25%` after
//!   [`DEFAULT_OLED_DIM_DELAY_SECS`] seconds without HUD state changes, snapping back to `100%`
//!   immediately upon any change.
//! - **Subtle Pixel Orbiting:** slowly translates fixed 2D HUD overlays by `±2 px` along a
//!   coprime-period Lissajous path (`60s × 97s`) so static sub-pixel wear distributes evenly.
//! - **4:3 Pillarbar Wear Guard:** optional ultra-subtle dark neutral fill for `4:3` pillarboxes
//!   to mitigate differential center-vs-margin aging on 16:9 / 21:9 QD-OLED panels.
//!
//! Strictly disabled (`false`) in `Ps2Authentic` mode so 1:1 Vanilla PS2 output is untouched.

use std::f32::consts::TAU;

/// Idle duration in seconds before static HUD elements begin dimming (`native-upgrade`, `SH2-97`).
pub const DEFAULT_OLED_DIM_DELAY_SECS: f32 = 15.0;

/// Duration in seconds for the smooth opacity ramp from `1.0` down to [`DEFAULT_OLED_MIN_OPACITY`].
pub const DEFAULT_OLED_DIM_FADE_SECS: f32 = 3.0;

/// Minimum static HUD opacity (`25%`) during OLED Care idle dimming (`SH2-97`).
pub const DEFAULT_OLED_MIN_OPACITY: f32 = 0.25;

/// Peak HUD pixel-orbit amplitude in physical pixels (`±2.0 px`, `SH2-97`).
pub const DEFAULT_OLED_ORBIT_AMPLITUDE_PX: f32 = 2.0;

/// Horizontal pixel-orbit sine period in seconds (`60.0 s`, coprime with Y period).
pub const DEFAULT_OLED_ORBIT_PERIOD_X_SECS: f32 = 60.0;

/// Vertical pixel-orbit sine period in seconds (`97.0 s`, coprime with X period).
pub const DEFAULT_OLED_ORBIT_PERIOD_Y_SECS: f32 = 97.0;

/// Ultra-subtle dark fog-tinted neutral RGB fill for `4:3` OLED pillarbar wear mitigation.
/// Kept at `~3.5%` linear/sRGB luminance to prevent differential panel aging without breaking
/// Silent Hill 2's dark horror framing.
pub const OLED_PILLARBAR_GUARD_RGB: [f32; 3] = [0.035, 0.036, 0.040];

/// Deterministic QD-OLED Care Mode runtime controller (`SH2-97`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OledCareState {
    /// Whether QD-OLED Care Mode is currently active.
    pub enabled: bool,
    /// Whether the 4:3 pillarbar wear-mitigation guard is active.
    pub pillarbar_guard: bool,
    /// Continuous monotonic clock in seconds used for slow sinusoidal pixel orbiting.
    pub elapsed_secs: f32,
    /// Seconds elapsed since the last observed HUD fingerprint / state change.
    pub hud_idle_secs: f32,
    /// Last observed HUD fingerprint used to detect state changes automatically.
    last_hud_fingerprint: Option<u64>,
}

impl Default for OledCareState {
    fn default() -> Self {
        Self {
            enabled: false,
            pillarbar_guard: false,
            elapsed_secs: 0.0,
            hud_idle_secs: 0.0,
            last_hud_fingerprint: None,
        }
    }
}

impl OledCareState {
    /// Creates a new [`OledCareState`] with Care Mode disabled by default.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            enabled: false,
            pillarbar_guard: false,
            elapsed_secs: 0.0,
            hud_idle_secs: 0.0,
            last_hud_fingerprint: None,
        }
    }

    /// Advances the OLED Care timers by `dt_sec` and resets idle dimming whenever
    /// `hud_fingerprint` changes.
    pub fn tick(
        &mut self,
        dt_sec: f32,
        enabled: bool,
        pillarbar_guard: bool,
        hud_fingerprint: u64,
    ) {
        self.enabled = enabled;
        self.pillarbar_guard = enabled && pillarbar_guard;
        if !enabled {
            self.hud_idle_secs = 0.0;
            self.last_hud_fingerprint = Some(hud_fingerprint);
            return;
        }
        let dt = if dt_sec.is_finite() && dt_sec > 0.0 {
            dt_sec.min(1.0)
        } else {
            0.0
        };
        self.elapsed_secs = (self.elapsed_secs + dt)
            % (DEFAULT_OLED_ORBIT_PERIOD_X_SECS * DEFAULT_OLED_ORBIT_PERIOD_Y_SECS);
        if self.last_hud_fingerprint != Some(hud_fingerprint) {
            self.last_hud_fingerprint = Some(hud_fingerprint);
            self.hud_idle_secs = 0.0;
        } else {
            self.hud_idle_secs = (self.hud_idle_secs + dt).min(3600.0);
        }
    }

    /// Manually notifies the controller of user/HUD activity, restoring full HUD opacity.
    pub fn notify_activity(&mut self) {
        self.hud_idle_secs = 0.0;
    }

    /// Returns the current static HUD opacity multiplier in `[0.25, 1.0]`.
    /// Always `1.0` when OLED Care Mode is disabled.
    #[must_use]
    pub fn hud_opacity(&self) -> f32 {
        if !self.enabled || self.hud_idle_secs <= DEFAULT_OLED_DIM_DELAY_SECS {
            return 1.0;
        }
        let fade_t = ((self.hud_idle_secs - DEFAULT_OLED_DIM_DELAY_SECS)
            / DEFAULT_OLED_DIM_FADE_SECS)
            .clamp(0.0, 1.0);
        1.0 + (DEFAULT_OLED_MIN_OPACITY - 1.0) * fade_t
    }

    /// Returns the subtle `(dx, dy)` pixel orbit shift in `[-2.0, +2.0]` physical pixels.
    /// Always `(0.0, 0.0)` when OLED Care Mode is disabled.
    #[must_use]
    pub fn hud_orbit_offset_px(&self) -> (f32, f32) {
        if !self.enabled {
            return (0.0, 0.0);
        }
        let phase_x = (self.elapsed_secs / DEFAULT_OLED_ORBIT_PERIOD_X_SECS) * TAU;
        let phase_y = (self.elapsed_secs / DEFAULT_OLED_ORBIT_PERIOD_Y_SECS) * TAU;
        (
            phase_x.sin() * DEFAULT_OLED_ORBIT_AMPLITUDE_PX,
            phase_y.sin() * DEFAULT_OLED_ORBIT_AMPLITUDE_PX,
        )
    }

    /// Returns the `4:3` pillarbar clear RGB (`[0.0, 0.0, 0.0]` when guard is disabled).
    #[must_use]
    pub const fn pillarbar_clear_rgb(&self) -> [f32; 3] {
        if self.pillarbar_guard {
            OLED_PILLARBAR_GUARD_RGB
        } else {
            [0.0, 0.0, 0.0]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oled_care_disabled_is_identity_no_op() {
        let mut care = OledCareState::new();
        care.tick(30.0, false, true, 0x1234);
        assert_eq!(care.hud_opacity(), 1.0);
        assert_eq!(care.hud_orbit_offset_px(), (0.0, 0.0));
        assert_eq!(care.pillarbar_clear_rgb(), [0.0, 0.0, 0.0]);
    }

    #[test]
    fn oled_care_auto_dims_after_idle_and_restores_on_change() {
        let mut care = OledCareState::new();
        care.tick(0.5, true, false, 42);
        assert_eq!(care.hud_opacity(), 1.0);

        // Advance 15.0s idle -> still 1.0 at exact threshold
        for _ in 0..15 {
            care.tick(1.0, true, false, 42);
        }
        assert!((care.hud_opacity() - 1.0).abs() < 1e-5);

        // Advance 1.5s into 3.0s fade -> halfway between 1.0 and 0.25 (= 0.625)
        care.tick(1.0, true, false, 42);
        care.tick(0.5, true, false, 42);
        assert!((care.hud_opacity() - 0.625).abs() < 1e-4);

        // Advance past end of fade -> clamped at 0.25
        for _ in 0..5 {
            care.tick(1.0, true, false, 42);
        }
        assert!((care.hud_opacity() - DEFAULT_OLED_MIN_OPACITY).abs() < 1e-5);

        // Fingerprint changes -> instant restore to 1.0
        care.tick(0.016, true, false, 99);
        assert_eq!(care.hud_opacity(), 1.0);
    }

    #[test]
    fn oled_care_pixel_orbit_stays_within_two_pixels_and_pillarbar_guard_toggles() {
        let mut care = OledCareState::new();
        let mut max_abs_x = 0.0f32;
        let mut max_abs_y = 0.0f32;
        for _ in 0..200 {
            care.tick(1.0, true, true, 7);
            let (dx, dy) = care.hud_orbit_offset_px();
            assert!(dx.abs() <= DEFAULT_OLED_ORBIT_AMPLITUDE_PX + 1e-5);
            assert!(dy.abs() <= DEFAULT_OLED_ORBIT_AMPLITUDE_PX + 1e-5);
            max_abs_x = max_abs_x.max(dx.abs());
            max_abs_y = max_abs_y.max(dy.abs());
        }
        assert!(max_abs_x > 1.9);
        assert!(max_abs_y > 1.9);
        assert_eq!(care.pillarbar_clear_rgb(), OLED_PILLARBAR_GUARD_RGB);
    }
}
