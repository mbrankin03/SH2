//! Speed-playtest developer assists (`SH2-380`): Skeleton Key, Simulation Speed / Fast-Forward,
//! Cutscene Scrubber / Jump-to-End, God Mode, and 1-Hit Kill.
//!
//! Pure data and math helpers in `sh2-debug` (`AGENTS.md` §1) with zero rendering/windowing
//! dependencies. Every active query requires an explicit `dev_enabled` flag (wired from
//! `DebugOptions::enable_dev_console || --dev`) and unconditionally returns strict Vanilla 1:1
//! defaults when `!dev_enabled` (`AGENTS.md` §3.4).

/// Discrete validated simulation speed multiplier presets (`1x`, `2x`, `3x`, `4x`).
pub const DEV_ASSIST_SPEED_LEVELS: [f32; 4] = [1.0, 2.0, 3.0, 4.0];

/// Temporary multiplier applied while the `--dev` Fast-Forward hotkey (`\`) is held.
pub const DEV_FAST_FORWARD_MULTIPLIER: f32 = 4.0;

/// Maximum scaled frame delta in seconds (`0.20s` = at most 12 fixed 60 Hz sub-steps per frame)
/// so `.cld` collision and physics remain stable even at `4.0x` speed during frame hiccups.
pub const DEV_MAX_SCALED_FRAME_DT_SECS: f32 = 0.20;

/// Lead time in seconds before the end of an active `DramaDemo` when executing `cutscene_end`
/// (jumps to the final ~2 seconds so ending poses and post-cutscene handoffs can be verified).
pub const DEV_CUTSCENE_END_LEAD_SECS: f32 = 2.0;

/// Native `.dds` cutscene playback rate in frames per second (`CUTSCENE_NATIVE_FPS = 30.0`).
pub const DEV_CUTSCENE_NATIVE_FPS: f32 = 30.0;

/// Live `--dev` speed-playtest assist toggles owned by `AppState` (`SH2-380`).
///
/// All fields default to strict Vanilla 1:1 PS2 behavior. Every accessor takes `dev_enabled`
/// so normal play without `--dev` / `enable_dev_console` is guaranteed 100% untouched.
#[derive(Debug, Clone, PartialEq)]
pub struct DevPlaytestAssists {
    /// Bypasses locked progression door checks while active (`skeleton` command).
    pub skeleton_key: bool,
    /// Validated discrete simulation speed multiplier (`1.0`, `2.0`, `3.0`, or `4.0`).
    pub sim_speed_multiplier: f32,
    /// Temporary `4.0x` hold multiplier while the fast-forward hotkey (`\`) is held.
    pub fast_forward_held: bool,
    /// Prevents player HP reduction / death during combat and hazards (`god` command / `F6`).
    pub god_mode: bool,
    /// Deals lethal damage on any enemy hit (`ohk` / `onehit` command).
    pub one_hit_kill: bool,
}

impl Default for DevPlaytestAssists {
    fn default() -> Self {
        Self {
            skeleton_key: false,
            sim_speed_multiplier: 1.0,
            fast_forward_held: false,
            god_mode: false,
            one_hit_kill: false,
        }
    }
}

impl DevPlaytestAssists {
    /// Snaps any requested speed multiplier into the validated discrete set `{1.0, 2.0, 3.0, 4.0}`.
    ///
    /// Non-finite or non-positive values snap safely back to `1.0`.
    #[must_use]
    pub fn sanitize_speed_multiplier(mult: f32) -> f32 {
        if !mult.is_finite() || mult <= 1.5 {
            1.0
        } else if mult <= 2.5 {
            2.0
        } else if mult <= 3.5 {
            3.0
        } else {
            4.0
        }
    }

    /// Sets [`Self::sim_speed_multiplier`] to the nearest validated preset in `{1.0, 2.0, 3.0, 4.0}`
    /// and returns the applied multiplier.
    pub fn set_sim_speed_multiplier(&mut self, mult: f32) -> f32 {
        let sanitized = Self::sanitize_speed_multiplier(mult);
        self.sim_speed_multiplier = sanitized;
        sanitized
    }

    /// Cycles [`Self::sim_speed_multiplier`] through `1.0x -> 2.0x -> 3.0x -> 4.0x -> 1.0x`.
    pub fn cycle_sim_speed_multiplier(&mut self) -> f32 {
        let current = Self::sanitize_speed_multiplier(self.sim_speed_multiplier);
        let next = if current < 1.5 {
            2.0
        } else if current < 2.5 {
            3.0
        } else if current < 3.5 {
            4.0
        } else {
            1.0
        };
        self.sim_speed_multiplier = next;
        next
    }

    /// Returns the effective simulation time scale for this frame.
    ///
    /// **Vanilla Baseline Guarantee:** ALWAYS returns `1.0` when `!dev_enabled`.
    #[must_use]
    pub fn effective_time_scale(&self, dev_enabled: bool) -> f32 {
        if !dev_enabled {
            return 1.0;
        }
        if self.fast_forward_held {
            return DEV_FAST_FORWARD_MULTIPLIER;
        }
        Self::sanitize_speed_multiplier(self.sim_speed_multiplier)
    }

    /// Returns `true` only when `dev_enabled` is true AND Skeleton Key is active.
    #[must_use]
    pub const fn skeleton_key_active(&self, dev_enabled: bool) -> bool {
        dev_enabled && self.skeleton_key
    }

    /// Returns `true` only when `dev_enabled` is true AND God Mode is active.
    #[must_use]
    pub const fn god_mode_active(&self, dev_enabled: bool) -> bool {
        dev_enabled && self.god_mode
    }

    /// Returns `true` only when `dev_enabled` is true AND 1-Hit Kill is active.
    #[must_use]
    pub const fn one_hit_kill_active(&self, dev_enabled: bool) -> bool {
        dev_enabled && self.one_hit_kill
    }

    /// Returns `true` if `dev_enabled` is true and at least one playtest assist is active.
    #[must_use]
    pub fn is_active(&self, dev_enabled: bool) -> bool {
        if !dev_enabled {
            return false;
        }
        self.skeleton_key
            || self.fast_forward_held
            || (Self::sanitize_speed_multiplier(self.sim_speed_multiplier) - 1.0).abs() > 0.01
            || self.god_mode
            || self.one_hit_kill
    }

    /// Resets every playtest assist back to strict Vanilla 1:1 defaults.
    pub fn reset_to_vanilla(&mut self) {
        self.skeleton_key = false;
        self.sim_speed_multiplier = 1.0;
        self.fast_forward_held = false;
        self.god_mode = false;
        self.one_hit_kill = false;
    }

    /// Returns concise uppercase ASCII badges for currently active assists (for Dev Console /
    /// Playtest HUD display). Always returns an empty list when `!dev_enabled`.
    #[must_use]
    pub fn active_badges(&self, dev_enabled: bool) -> Vec<String> {
        if !dev_enabled {
            return Vec::new();
        }
        let mut badges = Vec::with_capacity(4);
        if self.skeleton_key {
            badges.push("SKEL".to_string());
        }
        let scale = self.effective_time_scale(true);
        if self.fast_forward_held {
            badges.push(format!("FF:{scale:.0}x"));
        } else if scale > 1.01 {
            badges.push(format!("SPD:{scale:.0}x"));
        }
        if self.god_mode {
            badges.push("GOD".to_string());
        }
        if self.one_hit_kill {
            badges.push("OHK".to_string());
        }
        badges
    }
}

/// Scales a raw frame delta (`raw_dt_sec`) by `time_scale` with safe clamping to
/// [`DEV_MAX_SCALED_FRAME_DT_SECS`] so fixed-timestep physics and `.cld` collision stay stable.
///
/// When `time_scale <= 1.0` (including all Vanilla PS2 gameplay), returns `raw_dt_sec.max(0.0)`
/// unchanged.
#[must_use]
pub fn scale_frame_dt_secs(raw_dt_sec: f32, time_scale: f32) -> f32 {
    if !raw_dt_sec.is_finite() || raw_dt_sec <= 0.0 {
        return 0.0;
    }
    if !time_scale.is_finite() || time_scale <= 1.0 {
        return raw_dt_sec;
    }
    (raw_dt_sec * time_scale).min(DEV_MAX_SCALED_FRAME_DT_SECS)
}

/// Computes the target 30 Hz `.dds` cutscene frame for `cutscene_end` (~2 seconds before
/// `max_frame`), clamped safely to `0.0..=max_frame`.
#[must_use]
pub fn compute_cutscene_end_frame(max_frame: f32) -> f32 {
    if !max_frame.is_finite() || max_frame <= 0.0 {
        return 0.0;
    }
    let lead_frames = DEV_CUTSCENE_END_LEAD_SECS * DEV_CUTSCENE_NATIVE_FPS;
    (max_frame - lead_frames).clamp(0.0, max_frame)
}

/// Computes the target 30 Hz `.dds` cutscene frame for `cutscene_seek <pct>`, clamping `pct`
/// safely to `0.0..=100.0`.
#[must_use]
pub fn compute_cutscene_seek_frame(max_frame: f32, pct: f32) -> f32 {
    if !max_frame.is_finite() || max_frame <= 0.0 || !pct.is_finite() {
        return 0.0;
    }
    let clamped_pct = pct.clamp(0.0, 100.0);
    (max_frame * (clamped_pct / 100.0)).clamp(0.0, max_frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_time_scale_is_strictly_one_when_dev_disabled() {
        let assists = DevPlaytestAssists {
            skeleton_key: true,
            sim_speed_multiplier: 4.0,
            fast_forward_held: true,
            god_mode: true,
            one_hit_kill: true,
        };
        assert_eq!(assists.effective_time_scale(false), 1.0);
        assert!(!assists.is_active(false));
        assert!(!assists.skeleton_key_active(false));
        assert!(!assists.god_mode_active(false));
        assert!(!assists.one_hit_kill_active(false));
        assert!(assists.active_badges(false).is_empty());
    }

    #[test]
    fn speed_multiplier_validates_and_cycles_1_2_3_4_1() {
        let mut assists = DevPlaytestAssists::default();
        assert_eq!(assists.effective_time_scale(true), 1.0);
        assert_eq!(assists.cycle_sim_speed_multiplier(), 2.0);
        assert_eq!(assists.cycle_sim_speed_multiplier(), 3.0);
        assert_eq!(assists.cycle_sim_speed_multiplier(), 4.0);
        assert_eq!(assists.cycle_sim_speed_multiplier(), 1.0);

        assert_eq!(assists.set_sim_speed_multiplier(f32::NAN), 1.0);
        assert_eq!(assists.set_sim_speed_multiplier(-5.0), 1.0);
        assert_eq!(assists.set_sim_speed_multiplier(2.4), 2.0);
        assert_eq!(assists.set_sim_speed_multiplier(3.1), 3.0);
        assert_eq!(assists.set_sim_speed_multiplier(99.0), 4.0);
    }

    #[test]
    fn fast_forward_hold_overrides_sim_speed_when_dev_enabled() {
        let mut assists = DevPlaytestAssists {
            sim_speed_multiplier: 2.0,
            fast_forward_held: true,
            ..Default::default()
        };
        assert_eq!(assists.effective_time_scale(true), 4.0);
        assert_eq!(assists.active_badges(true), vec!["FF:4x".to_string()]);
        assists.fast_forward_held = false;
        assert_eq!(assists.effective_time_scale(true), 2.0);
        assert_eq!(assists.active_badges(true), vec!["SPD:2x".to_string()]);
    }

    #[test]
    fn scale_frame_dt_clamps_scaled_steps_and_preserves_vanilla() {
        assert!((scale_frame_dt_secs(1.0 / 60.0, 1.0) - 1.0 / 60.0).abs() < 1e-6);
        assert!((scale_frame_dt_secs(1.0 / 60.0, 4.0) - 4.0 / 60.0).abs() < 1e-6);
        assert_eq!(scale_frame_dt_secs(0.1, 4.0), DEV_MAX_SCALED_FRAME_DT_SECS);
        assert_eq!(scale_frame_dt_secs(f32::NAN, 4.0), 0.0);
    }

    #[test]
    fn cutscene_seek_and_end_frame_clamp_safely() {
        // 90s cutscene = 2700 frames at 30 Hz -> end jump lands at 2640.0 (2s before end).
        assert_eq!(compute_cutscene_end_frame(2700.0), 2640.0);
        // Short 1s cutscene (30 frames) clamps to 0.0 instead of negative.
        assert_eq!(compute_cutscene_end_frame(30.0), 0.0);
        assert_eq!(compute_cutscene_end_frame(-10.0), 0.0);

        assert_eq!(compute_cutscene_seek_frame(1000.0, 0.0), 0.0);
        assert_eq!(compute_cutscene_seek_frame(1000.0, 50.0), 500.0);
        assert_eq!(compute_cutscene_seek_frame(1000.0, 100.0), 1000.0);
        assert_eq!(compute_cutscene_seek_frame(1000.0, 150.0), 1000.0);
        assert_eq!(compute_cutscene_seek_frame(1000.0, -25.0), 0.0);
        assert_eq!(compute_cutscene_seek_frame(1000.0, f32::NAN), 0.0);
    }
}
