//! Core controller configuration, snapshot, and input state types.

/// Control movement scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ControlScheme {
    /// Classic Silent Hill 2 directional tank controls (Up = walk forward, Down = backward, Left/Right = turn).
    #[default]
    Tank,
    /// Modern 2D/3D camera-relative analog direction.
    AnalogDirectional,
}

/// Vibration and haptic rumble command for gamepads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HapticFeedback {
    /// Low frequency heavy motor rumble (0.0 to 1.0) - e.g. heavy impacts, monster footsteps.
    pub heavy_rumble: f32,
    /// High frequency light motor rumble (0.0 to 1.0) - e.g. bullet shots, chain rattle.
    pub light_rumble: f32,
    /// DualSense voice-coil audio heartbeat pulse intensity (0.0 to 1.0) on low health.
    pub heartbeat_pulse: f32,
    /// Duration of haptic effect in simulation ticks (1 tick = 1/60s).
    pub duration_ticks: u16,
}

impl Default for HapticFeedback {
    fn default() -> Self {
        Self {
            heavy_rumble: 0.0,
            light_rumble: 0.0,
            heartbeat_pulse: 0.0,
            duration_ticks: 0,
        }
    }
}

/// DualSense speaker sound event triggers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControllerSpeakerCue {
    /// None active.
    None,
    /// Pocket radio static crackle (varying intensity when monsters are nearby).
    RadioStatic { intensity: u8 },
    /// Flashlight physical switch click.
    FlashlightClick,
    /// Key, memo, or puzzle item pickup chime.
    ItemPickupChime,
    /// Empty gun dry-fire hammer click.
    DryFireClick,
}

/// Controller configuration settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ControllerConfig {
    /// Movement control scheme (Tank vs Analog).
    pub scheme: ControlScheme,
    /// Left analog stick deadzone threshold (0.0 to 1.0).
    pub stick_deadzone: f32,
    /// Threshold magnitude on analog stick past which walking becomes running (default 0.75).
    pub run_threshold: f32,
    /// Master rumble vibration intensity (0.0 to 1.0).
    pub vibration_intensity: f32,
    /// Enable routing of radio/flashlight audio cues to DualSense controller speaker.
    pub dualsense_speaker_enabled: bool,
    /// Enable voice-coil tactile feedback.
    pub dualsense_haptics_enabled: bool,
    /// Walk/Run button semantics (`SLUS_202.28` `Chacter/m3_play.c` `PlayerCheckKeyInputDash`
    /// `0x00106c60`, `DAT_0122b392`: `Normal` = hold Run, `Reverse` = run default / hold Walk).
    pub walk_run_control: crate::config::WalkRunControlMode,
    /// Search-view / camera look inversion (`SLUS_202.28` `Chacter/m3_play.c`
    /// `PlayerSearchVIewButtonCheck` `0x00110e10`, `DAT_0122b390`).
    pub view_control: crate::config::ViewControlMode,
    /// Tank backward turning polarity (`SLUS_202.28` `Chacter/m3_play_3d.c` `lower_back_3d`
    /// `0x00116c70`, `DAT_0122b391`).
    pub retreat_turn: crate::config::RetreatTurnMode,
}

impl Default for ControllerConfig {
    fn default() -> Self {
        Self {
            scheme: ControlScheme::Tank,
            stick_deadzone: 0.15,
            run_threshold: 0.75,
            vibration_intensity: 1.0,
            dualsense_speaker_enabled: true,
            dualsense_haptics_enabled: true,
            walk_run_control: crate::config::WalkRunControlMode::Normal,
            view_control: crate::config::ViewControlMode::Normal,
            retreat_turn: crate::config::RetreatTurnMode::Normal,
        }
    }
}

/// Unified gamepad input state processed for game simulation.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GamepadInputState {
    /// Left stick X axis (-1.0 to 1.0).
    pub left_stick_x: f32,
    /// Left stick Y axis (-1.0 to 1.0, positive = forward/up).
    pub left_stick_y: f32,
    /// Right stick X axis (-1.0 to 1.0, for PS2 search view panning).
    pub right_stick_x: f32,
    /// Right stick Y axis (-1.0 to 1.0, for PS2 search view pitch).
    pub right_stick_y: f32,
    /// Run button held or stick magnitude exceeding run threshold.
    pub is_running: bool,
    /// `true` when movement originates from digital D-pad or keyboard keys rather than an analog
    /// stick (`SLUS_202.28` `DAT_003c836a == 0` / `sh2pc.exe` `FUN_0052e4c0` `0x0052e4c0`,
    /// `sh2pc_00520000.c:7955-7962` `DAT_01fb806a == 0`), enabling `lower_walk_3d`'s `2.5 m/s²`
    /// digital walk-start ramp instead of instantaneous analog stick speed.
    pub is_digital_input: bool,
    /// Action / Inspect / Attack button rising-edge trigger this tick (`PlayerCheckKeyInputTrgAttack`,
    /// `SLUS_202.28` `0x001068d0` — single-tick pulse, not held).
    pub action_triggered: bool,
    /// Action / Inspect / Attack button currently held (`PlayerCheckKeyInputPrsAttack`,
    /// `SLUS_202.28` `0x00106840`).
    pub action_pressed: bool,
    /// Cancel / Walk modifier button held.
    pub cancel_pressed: bool,
    /// Ready weapon / Aim button held (R2 / R1).
    pub ready_weapon_pressed: bool,
    /// Flashlight toggle button pressed this tick.
    pub light_toggle_pressed: bool,
    /// Map button pressed this tick.
    pub map_pressed: bool,
    /// Inventory button pressed this tick.
    pub inventory_pressed: bool,
    /// Quick turn (180 degrees) button pressed this tick.
    pub quick_turn_pressed: bool,
    /// Strafe left button held.
    pub strafe_left: bool,
    /// Strafe right button held.
    pub strafe_right: bool,
    /// Camera mode live-cycle button (`R3` / Right Thumb) pressed this tick (`SH2-93`).
    pub camera_mode_cycle_pressed: bool,
    /// Over-the-Shoulder left/right shoulder swap button (`L3` / Left Thumb) pressed this tick (`SH2-93`).
    pub shoulder_swap_pressed: bool,
    /// Accumulated mouse horizontal yaw look delta in radians for this 60 Hz tick (`SH2-93`).
    pub mouse_look_delta_x: f32,
    /// Accumulated mouse vertical pitch look delta in radians for this 60 Hz tick (`SH2-93`).
    pub mouse_look_delta_y: f32,
    /// Accumulated gyro motion-sensor horizontal yaw delta in radians for this 60 Hz tick (`SH2-87`/`SH2-93`).
    pub gyro_look_delta_yaw: f32,
    /// Accumulated gyro motion-sensor vertical pitch delta in radians for this 60 Hz tick (`SH2-87`/`SH2-93`).
    pub gyro_look_delta_pitch: f32,
    /// Analog `L2` / Left Trigger 2 pressure (`0.0..=1.0`, `SH2-279`).
    pub l2_analog_pressure: f32,
    /// Analog `R2` / Right Trigger 2 pressure (`0.0..=1.0`) for pressure-sensitive combat (`SH2-83`).
    pub r2_analog_pressure: f32,
    /// Zero-latency native split Light Attack / Quick Kick pulse (`SH2-83`).
    pub native_light_attack_pressed: bool,
    /// Zero-latency native split Heavy Attack / Two-Footed Stomp pulse (`SH2-83`).
    pub native_heavy_attack_pressed: bool,
    /// Run / Guard button rising-edge trigger this tick (`_DAT_0116db3c` `shPadTrigger` in
    /// `PlayerChectGuardSuccess` `0x001101d0` / `DAT_00932ca4` in `sh2pc.exe` `0x00534210`).
    pub guard_pressed: bool,
    /// Run / Guard button currently held (`_DAT_0116db3c` `shPadPress` in
    /// `PlayerChectGuardSuccess` `0x001101d0` / `DAT_00932ca4` in `sh2pc.exe` `0x00534210`).
    pub guard_held: bool,
    /// Effective Search View active state evaluated via `SLUS_202.28` `Chacter/m3_play.c`
    /// `PlayerSearchVIewButtonCheck` (`0x00110e10`, `DAT_0122b390`): `Normal` = held (`L2`),
    /// `Reverse` = active when `L2` is released (`SH2-253`).
    pub search_view_active: bool,
    /// Active controller speaker cue.
    pub pending_speaker_cue: Option<ControllerSpeakerCue>,
    /// Active haptic feedback command.
    pub active_haptic: HapticFeedback,
}

/// Backend-agnostic raw gamepad snapshot produced by the host platform layer (`sh2-app`)
/// and consumed by [`super::InputManager`] during 60 Hz simulation ticks (`SH2-145`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GamepadSnapshot {
    /// Whether an active gamepad is connected and providing axis readings.
    pub connected: bool,
    /// Raw left stick X axis (`-1.0..=1.0`, before deadzone filtering).
    pub raw_left_stick_x: f32,
    /// Raw left stick Y axis (`-1.0..=1.0`, before deadzone filtering).
    pub raw_left_stick_y: f32,
    /// Raw right stick X axis (`-1.0..=1.0`, before deadzone filtering).
    pub raw_right_stick_x: f32,
    /// Raw right stick Y axis (`-1.0..=1.0`, before deadzone filtering).
    pub raw_right_stick_y: f32,
    /// Analog `L2` / Left Trigger 2 pressure (`0.0..=1.0`, `SH2-279`).
    pub l2_analog_pressure: f32,
    /// Analog `R2` / Right Trigger 2 pressure (`0.0..=1.0`, `SH2-83`).
    pub r2_analog_pressure: f32,
    /// Action / Inspect / Confirm / Attack button rising-edge press (`South`, `SLUS_202.28`
    /// `PlayerCheckKeyInputTrgAttack` `0x001068d0` and `PlayerEventButtonCheck` `0x00283760`
    /// in `Chacter/m3_play_event.c`, called from `EventCheck` `0x001a7ed0` in `Event/event.c`).
    pub action_triggered: bool,
    /// Action / Inspect / Attack button currently held (`South`, `PlayerCheckKeyInputPrsAttack` `0x00106840`).
    pub action_pressed: bool,
    /// Cancel / Walk modifier button currently held (`East`).
    pub cancel_pressed: bool,
    /// Cancel button rising-edge press (`East`).
    pub cancel_triggered: bool,
    /// Ready weapon / Aim button currently held (`RightTrigger2`).
    pub ready_weapon_pressed: bool,
    /// Strafe left button currently held (`LeftTrigger`).
    pub strafe_left: bool,
    /// Strafe right button currently held (`RightTrigger`).
    pub strafe_right: bool,
    /// Flashlight toggle edge-triggered press (`North`).
    pub light_toggle_pressed: bool,
    /// Map button edge-triggered press (`Select`).
    pub map_pressed: bool,
    /// Inventory button edge-triggered press (`Start`).
    pub inventory_pressed: bool,
    /// Quick turn (180 degrees) edge-triggered press (`DPadDown`).
    pub quick_turn_pressed: bool,
    /// Camera mode live-cycle edge-triggered press (`RightThumb`).
    pub camera_mode_cycle_pressed: bool,
    /// Over-the-Shoulder left/right shoulder swap edge-triggered press (`LeftThumb`).
    pub shoulder_swap_pressed: bool,
    /// Run / Guard button edge-triggered press (`West`, PS2 Type 2 Square `0x8000` / `_DAT_0116db3c`).
    pub guard_pressed: bool,
    /// Run / Guard button currently held (`West`, PS2 Type 2 Square `0x8000` / `_DAT_0116db3c`).
    pub guard_held: bool,
    /// Search View button currently held (`LeftTrigger2`, PS2 Type 1/2 L2 `0x40000` / `DAT_003c8213`).
    pub search_view_pressed: bool,
    /// D-pad directional held bitmask using [`crate::events::PROG_KEY_UP`]/`DOWN`/`LEFT`/`RIGHT` (`SH2-254`).
    pub dpad_held_mask: u32,
    /// D-pad directional rising-edge bitmask using [`crate::events::PROG_KEY_UP`]/`DOWN`/`LEFT`/`RIGHT` (`SH2-254`).
    pub dpad_triggered_mask: u32,
    /// Pause Menu rising-edge press (`SLUS_202.28` `shPadInit` `0x001c5320` `_DAT_0116db50 = 0x0008`
    /// `SELECT`, `gamemain.c:462-464`, `SH2-279`).
    pub pause_pressed: bool,
    /// Cutscene / FMV skip rising-edge press (`SLUS_202.28` `shPadInit` `0x001c5320`
    /// `_DAT_0116db18 = 0x0004` `START`, `acts[2]`, `SH2-279`).
    pub skip_pressed: bool,
    /// Raw `START` (`0x0004`) rising-edge press (Title confirm / Pause resume `gamemain.c:632`, `SH2-279`).
    pub start_triggered: bool,
    /// Left shoulder (`L1` `0x10000`) rising-edge press for Options tab switching (`SH2-279`).
    pub l1_triggered: bool,
    /// Right shoulder (`R1` `0x20000`) rising-edge press for Options tab switching (`SH2-279`).
    pub r1_triggered: bool,
    /// Normalized PS2 pad bitmask (`0x0001..0x80000`) of buttons newly pressed this frame
    /// for live button remapping in Options `ControllerConfig` (`config_main` `0x00213a50`, `SH2-279`).
    pub raw_ps2_bit_triggered: u32,
}

/// Applies circular (radial) 2D stick deadzone filtering preserving exact polar angle `atan2(y, x)`
/// and clamped radial magnitude `min(r, 1.0)` with zero cardinal/axial snapping.
///
/// Ground truth: `sh2pc.exe` `FUN_00457db0` (`0x00457db0`, `sh2pc_00450000.c:5226-5267`), which
/// computes `r = sqrt(x^2 + y^2) / 32768.0`, zeroes both axes when `r <= deadzone`, clamps
/// `r = min(r, 1.0)`, and reconstructs `(cos(theta) * r, sin(theta) * r)` directly from
/// `theta = atan2(y, x)` without linear rescaling.
///
/// Drift note: `sh2pc.exe` `0x00457db0` hardcodes a `0.4` (`40%`) radial deadzone; our port
/// exposes `stick_deadzone` (default `0.15`, user-configurable `0%..50%` in Options) and guards
/// against non-finite (`NaN`/`Inf`) inputs.
#[inline]
pub fn filter_radial_deadzone(x: f32, y: f32, deadzone: f32) -> (f32, f32) {
    if !x.is_finite() || !y.is_finite() {
        return (0.0, 0.0);
    }
    let r = (x * x + y * y).sqrt();
    let dz = if deadzone.is_finite() {
        deadzone.clamp(0.0, 0.99)
    } else {
        0.0
    };
    if !r.is_finite() || r <= dz {
        return (0.0, 0.0);
    }
    let scale = r.min(1.0) / r;
    (x * scale, y * scale)
}

/// Latched rising-edge combat triggers accumulated across all 60 Hz ticks processed since the
/// last combat consumer drain (prevents `ticks_processed >= 2` catch-up frames from dropping
/// single-tick gamepad combat presses).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CombatEdgeTriggers {
    /// Action / Attack button rising-edge trigger (`action_triggered`).
    pub action_triggered: bool,
    /// Run / Guard button rising-edge trigger (`guard_pressed`).
    pub guard_pressed: bool,
    /// Native zero-latency Light Attack rising-edge trigger (`native_light_attack_pressed`).
    pub native_light_attack_pressed: bool,
    /// Native zero-latency Heavy Attack rising-edge trigger (`native_heavy_attack_pressed`).
    pub native_heavy_attack_pressed: bool,
}
