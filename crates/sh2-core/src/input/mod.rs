//! Backend-agnostic gamepad and controller input subsystem.
//!
//! Provides support for:
//! - Tank controls (classic Silent Hill 2) vs 2D / 3D camera-relative directional controls.
//! - Deadzone calibration and analog walk/run thresholds.
//! - DualSense PS5 controller feature routing (speaker audio cues, voice-coil haptics/rumble).
//! - Clean merging of host keyboard/mouse axes with platform-polled gamepad snapshots (`SH2-93`, `SH2-145`).

mod types;
pub use types::*;

/// Backend-agnostic input manager that merges host keyboard/mouse/gamepad snapshots into [`GamepadInputState`].
pub struct InputManager {
    pub config: ControllerConfig,
    pub state: GamepadInputState,
    pending_light_toggle: bool,
    pending_map: bool,
    pending_inventory: bool,
    pending_camera_cycle: bool,
    pending_shoulder_swap: bool,
    pending_quick_turn: bool,
    pending_native_light_attack: bool,
    pending_native_heavy_attack: bool,
    pending_guard_pressed: bool,
    pending_action_triggered: bool,
    latched_combat_edges: CombatEdgeTriggers,
    pending_mouse_look: [f32; 2],
    pending_gyro_look: [f32; 2],
    host_active: bool,
    host_move: [f32; 2],
    host_look: [f32; 2],
    host_run: bool,
    host_ready: bool,
    host_gamepad_active: bool,
    host_gamepad: GamepadSnapshot,
    host_r2_pressure: f32,
    gamepad_ready: bool,
    /// Forces `state.is_running = false` across both keyboard and gamepad inputs
    /// (e.g. `SLUS_202.28` `Chacter/m3_play.c:554-559`: `DAT_003c8408 == 8` Great Knife disables running).
    run_disabled: bool,
}

impl InputManager {
    /// Create a new backend-agnostic input manager.
    pub fn new(config: ControllerConfig) -> Self {
        Self {
            config,
            state: GamepadInputState::default(),
            pending_light_toggle: false,
            pending_map: false,
            pending_inventory: false,
            pending_camera_cycle: false,
            pending_shoulder_swap: false,
            pending_quick_turn: false,
            pending_native_light_attack: false,
            pending_native_heavy_attack: false,
            pending_guard_pressed: false,
            pending_action_triggered: false,
            latched_combat_edges: CombatEdgeTriggers::default(),
            pending_mouse_look: [0.0; 2],
            pending_gyro_look: [0.0; 2],
            host_active: false,
            host_move: [0.0; 2],
            host_look: [0.0; 2],
            host_run: false,
            host_ready: false,
            host_gamepad_active: false,
            host_gamepad: GamepadSnapshot::default(),
            host_r2_pressure: 0.0,
            gamepad_ready: false,
            run_disabled: false,
        }
    }

    /// Enables or disables running across both keyboard and gamepad inputs
    /// (`SLUS_202.28` `Chacter/m3_play.c:554-559`: Great Knife `DAT_003c8408 == 8` forces `DAT_003c820d = 0`).
    pub fn set_run_disabled(&mut self, disabled: bool) {
        self.run_disabled = disabled;
        if disabled {
            self.state.is_running = false;
        }
    }

    /// Drains and clears all rising-edge combat triggers accumulated across 60 Hz `update()` ticks
    /// since the previous drain.
    pub fn take_combat_edge_triggers(&mut self) -> CombatEdgeTriggers {
        std::mem::take(&mut self.latched_combat_edges)
    }

    /// Queues a single-tick `R3` camera mode cycle trigger for the next 60 Hz `update()` (`SH2-93`).
    pub fn press_camera_mode_cycle(&mut self) {
        self.pending_camera_cycle = true;
    }

    /// Queues a single-tick `L3` OTS shoulder swap trigger for the next 60 Hz `update()` (`SH2-93`).
    pub fn press_shoulder_swap(&mut self) {
        self.pending_shoulder_swap = true;
    }

    /// Queues a single-tick 180-degree quick-turn trigger for the next 60 Hz `update()` (`SH2-93`).
    pub fn press_quick_turn(&mut self) {
        self.pending_quick_turn = true;
    }

    /// Clears any queued or active 180-degree quick-turn trigger while gameplay input is locked
    /// (`sh2pc.exe` `FUN_0048e800` `0x0048e800`, `DAT_01f7a958 != 0`, `SH2-521`).
    pub fn clear_pending_quick_turn(&mut self) {
        self.pending_quick_turn = false;
        self.state.quick_turn_pressed = false;
    }

    /// Supplies held desktop keyboard/mouse axes (`WASD`, `IJKL`, `Shift`, `R`/Right-Click) in normalized
    /// `[-1.0, 1.0]` units so 60 Hz ticks merge keyboard and gamepad state cleanly (`SH2-93`, `SH2-145`).
    pub fn set_host_keyboard_state(
        &mut self,
        move_x: f32,
        move_y: f32,
        look_x: f32,
        look_y: f32,
        run_held: bool,
        ready_held: bool,
    ) {
        self.host_active = true;
        self.host_move = [move_x.clamp(-1.0, 1.0), move_y.clamp(-1.0, 1.0)];
        self.host_look = [look_x.clamp(-1.0, 1.0), look_y.clamp(-1.0, 1.0)];
        self.host_run = run_held;
        self.host_ready = ready_held;
    }

    /// Resets held desktop keyboard/mouse axes (e.g. on pause menu open, focus loss, or room exit) (`SH2-93`).
    pub fn clear_host_keyboard_state(&mut self) {
        self.host_move = [0.0; 2];
        self.host_look = [0.0; 2];
        self.host_run = false;
        self.host_ready = false;
    }

    /// Accumulates mouse look yaw/pitch deltas (in radians) to be consumed on the next 60 Hz `update()` (`SH2-93`).
    pub fn accumulate_mouse_look(&mut self, delta_yaw_rad: f32, delta_pitch_rad: f32) {
        self.pending_mouse_look[0] += delta_yaw_rad;
        self.pending_mouse_look[1] += delta_pitch_rad;
    }

    /// Accumulates gyro look yaw/pitch deltas (in radians) to be consumed on the next 60 Hz `update()` (`SH2-87`/`SH2-93`).
    pub fn accumulate_gyro_look(&mut self, delta_yaw_rad: f32, delta_pitch_rad: f32) {
        self.pending_gyro_look[0] += delta_yaw_rad;
        self.pending_gyro_look[1] += delta_pitch_rad;
    }

    /// Pulses a zero-latency native split Light Attack / Quick Kick input for the next `update()` (`SH2-83`).
    pub fn press_native_light_attack(&mut self) {
        self.pending_native_light_attack = true;
    }

    /// Pulses a zero-latency native split Heavy Attack / Two-Footed Stomp input for the next `update()` (`SH2-83`).
    pub fn press_native_heavy_attack(&mut self) {
        self.pending_native_heavy_attack = true;
    }

    /// Sets simulated host `R2` analog trigger pressure (`0.0..=1.0`) for testing/keyboard-mouse (`SH2-83`).
    pub fn set_host_r2_pressure(&mut self, pressure: f32) {
        self.host_r2_pressure = pressure.clamp(0.0, 1.0);
    }

    /// Set control scheme (Tank vs Analog).
    pub fn set_control_scheme(&mut self, scheme: ControlScheme) {
        self.config.scheme = scheme;
    }

    /// Trigger a DualSense controller speaker audio cue.
    pub fn trigger_speaker_cue(&mut self, cue: ControllerSpeakerCue) {
        if self.config.dualsense_speaker_enabled {
            self.state.pending_speaker_cue = Some(cue);
        }
    }

    /// Trigger haptic rumble feedback.
    pub fn trigger_haptics(&mut self, haptic: HapticFeedback) {
        let mut scaled = haptic;
        scaled.heavy_rumble =
            (scaled.heavy_rumble * self.config.vibration_intensity).clamp(0.0, 1.0);
        scaled.light_rumble =
            (scaled.light_rumble * self.config.vibration_intensity).clamp(0.0, 1.0);
        scaled.heartbeat_pulse =
            (scaled.heartbeat_pulse * self.config.vibration_intensity).clamp(0.0, 1.0);
        self.state.active_haptic = scaled;
    }

    /// Supplies a backend-agnostic gamepad snapshot polled by the host platform layer (`SH2-145`).
    ///
    /// Edge-triggered button presses are latched until the next 60 Hz `update()` tick so they are
    /// never dropped on sub-tick frames or duplicated on multi-tick catch-up frames.
    pub fn set_host_gamepad_state(&mut self, snapshot: GamepadSnapshot) {
        if snapshot.light_toggle_pressed {
            self.pending_light_toggle = true;
        }
        if snapshot.map_pressed {
            self.pending_map = true;
        }
        if snapshot.inventory_pressed {
            self.pending_inventory = true;
        }
        if snapshot.quick_turn_pressed {
            self.pending_quick_turn = true;
        }
        if snapshot.camera_mode_cycle_pressed {
            self.pending_camera_cycle = true;
        }
        if snapshot.shoulder_swap_pressed {
            self.pending_shoulder_swap = true;
        }
        if snapshot.guard_pressed {
            self.pending_guard_pressed = true;
        }
        if snapshot.action_triggered {
            self.pending_action_triggered = true;
        }
        self.gamepad_ready = snapshot.ready_weapon_pressed;
        self.host_gamepad = snapshot;
        self.host_gamepad_active = true;
    }

    /// Update controller input states from queued host keyboard, mouse, gyro, and gamepad snapshots.
    pub fn update(&mut self) {
        // Reset single-frame pulse triggers and flush queued host mouse/gyro/gamepad inputs
        self.state.light_toggle_pressed = std::mem::take(&mut self.pending_light_toggle);
        self.state.map_pressed = std::mem::take(&mut self.pending_map);
        self.state.inventory_pressed = std::mem::take(&mut self.pending_inventory);
        self.state.quick_turn_pressed = std::mem::take(&mut self.pending_quick_turn);
        self.state.native_light_attack_pressed =
            std::mem::take(&mut self.pending_native_light_attack);
        self.state.native_heavy_attack_pressed =
            std::mem::take(&mut self.pending_native_heavy_attack);
        self.state.camera_mode_cycle_pressed = std::mem::take(&mut self.pending_camera_cycle);
        self.state.shoulder_swap_pressed = std::mem::take(&mut self.pending_shoulder_swap);
        self.state.guard_pressed = std::mem::take(&mut self.pending_guard_pressed);
        self.state.action_triggered = std::mem::take(&mut self.pending_action_triggered);
        self.latched_combat_edges.action_triggered |= self.state.action_triggered;
        self.latched_combat_edges.guard_pressed |= self.state.guard_pressed;
        self.latched_combat_edges.native_light_attack_pressed |=
            self.state.native_light_attack_pressed;
        self.latched_combat_edges.native_heavy_attack_pressed |=
            self.state.native_heavy_attack_pressed;
        self.state.mouse_look_delta_x = std::mem::take(&mut self.pending_mouse_look[0]);
        self.state.mouse_look_delta_y = std::mem::take(&mut self.pending_mouse_look[1]);
        self.state.gyro_look_delta_yaw = std::mem::take(&mut self.pending_gyro_look[0]);
        self.state.gyro_look_delta_pitch = std::mem::take(&mut self.pending_gyro_look[1]);
        self.state.pending_speaker_cue =
            if self.state.light_toggle_pressed && self.config.dualsense_speaker_enabled {
                Some(ControllerSpeakerCue::FlashlightClick)
            } else {
                None
            };

        // Decrement haptic timer
        if self.state.active_haptic.duration_ticks > 0 {
            self.state.active_haptic.duration_ticks -= 1;
            if self.state.active_haptic.duration_ticks == 0 {
                self.state.active_haptic = HapticFeedback::default();
            }
        }

        let mut pad_lx = 0.0_f32;
        let mut pad_ly = 0.0_f32;
        let mut pad_rx = 0.0_f32;
        let mut pad_ry = 0.0_f32;
        let mut pad_l2 = 0.0_f32;
        let mut pad_r2 = 0.0_f32;
        let mut pad_running = false;
        let mut has_gamepad_axes = false;

        if self.host_gamepad_active {
            self.state.action_pressed = self.host_gamepad.action_pressed;
            self.state.cancel_pressed = self.host_gamepad.cancel_pressed;
            self.state.strafe_left = self.host_gamepad.strafe_left;
            self.state.strafe_right = self.host_gamepad.strafe_right;
            self.state.guard_held = self.host_gamepad.guard_held;
            self.state.ready_weapon_pressed =
                self.gamepad_ready || (self.host_active && self.host_ready);

            if self.host_gamepad.connected {
                has_gamepad_axes = true;
                (pad_lx, pad_ly) = filter_radial_deadzone(
                    self.host_gamepad.raw_left_stick_x,
                    self.host_gamepad.raw_left_stick_y,
                    self.config.stick_deadzone,
                );
                (pad_rx, pad_ry) = filter_radial_deadzone(
                    self.host_gamepad.raw_right_stick_x,
                    self.host_gamepad.raw_right_stick_y,
                    self.config.stick_deadzone,
                );

                let stick_magnitude = (pad_lx * pad_lx + pad_ly * pad_ly).sqrt();
                pad_running = stick_magnitude >= self.config.run_threshold;
                pad_l2 = self.host_gamepad.l2_analog_pressure.clamp(0.0, 1.0);
                pad_r2 = self.host_gamepad.r2_analog_pressure.clamp(0.0, 1.0);
            }
        }

        self.state.l2_analog_pressure = pad_l2;
        self.state.r2_analog_pressure = pad_r2.max(self.host_r2_pressure);

        // `SLUS_202.28` `PlayerSearchVIewButtonCheck` (`0x00110e10`, `DAT_0122b390`):
        // `Normal` (0): Search View active while L2 (`search_view_pressed`) is held.
        // `Reverse` (1): Search View active while L2 (`search_view_pressed`) is released (`== 0`).
        let raw_search = self.host_gamepad_active && self.host_gamepad.search_view_pressed;
        self.state.search_view_active = match self.config.view_control {
            crate::config::ViewControlMode::Normal => raw_search,
            crate::config::ViewControlMode::Reverse => !raw_search,
        };

        if self.host_active || self.host_gamepad_active {
            let dpad_active = self.host_gamepad_active && self.host_gamepad.dpad_held_mask != 0;
            let kb_move_active =
                self.host_active && (self.host_move[0] != 0.0 || self.host_move[1] != 0.0);
            let analog_stick_active = has_gamepad_axes && (pad_lx != 0.0 || pad_ly != 0.0);
            // `sh2pc.exe` `FUN_0052e4c0` (`0x0052e4c0`, `sh2pc_00520000.c:7955-7962`, `DAT_01fb806a`):
            // analog mode (`is_digital_input = false`) only when all digital directional inputs are
            // idle and the analog stick is deflected; otherwise digital mode (`DAT_01fb806a == 0`).
            self.state.is_digital_input = dpad_active || kb_move_active || !analog_stick_active;
        }

        let run_btn = (self.host_active && self.host_run)
            || (self.host_gamepad_active && self.host_gamepad.guard_held);
        if self.host_active {
            self.state.left_stick_x = (pad_lx + self.host_move[0]).clamp(-1.0, 1.0);
            self.state.left_stick_y = (pad_ly + self.host_move[1]).clamp(-1.0, 1.0);
            self.state.right_stick_x = (pad_rx + self.host_look[0]).clamp(-1.0, 1.0);
            self.state.right_stick_y = (pad_ry + self.host_look[1]).clamp(-1.0, 1.0);
            // `SLUS_202.28` `PlayerCheckKeyInputDash` (`0x00106c60`, `DAT_0122b392`) & `sh2pc.exe`
            // `FUN_0052e4c0` (`0x0052e4c0`, `sh2pc_00520000.c:7968-7980`, `DAT_01dbc002`):
            // `Normal` (`0`) = run while Run/Square held; `Analog` (`1`) = stick magnitude >= threshold
            // (retail PC `110 / 127 ≈ 0.866`; configurable via `run_threshold`) or keyboard Run;
            // `Reverse` (`2`) = XOR 1 (auto-run, hold Run to walk).
            let effective_run = match self.config.walk_run_control {
                crate::config::WalkRunControlMode::Normal => run_btn,
                crate::config::WalkRunControlMode::Reverse => !run_btn,
                crate::config::WalkRunControlMode::Analog => {
                    let mag = (self.state.left_stick_x * self.state.left_stick_x
                        + self.state.left_stick_y * self.state.left_stick_y)
                        .sqrt();
                    mag >= self.config.run_threshold || self.host_run
                }
            };
            self.state.is_running = !self.run_disabled && effective_run;
            self.state.ready_weapon_pressed = self.gamepad_ready || self.host_ready;
        } else if has_gamepad_axes {
            self.state.left_stick_x = pad_lx;
            self.state.left_stick_y = pad_ly;
            self.state.right_stick_x = pad_rx;
            self.state.right_stick_y = pad_ry;
            let effective_run = match self.config.walk_run_control {
                crate::config::WalkRunControlMode::Normal => run_btn,
                crate::config::WalkRunControlMode::Reverse => !run_btn,
                crate::config::WalkRunControlMode::Analog => pad_running,
            };
            self.state.is_running = !self.run_disabled && effective_run;
        } else if self.run_disabled {
            self.state.is_running = false;
        }
    }
}

#[cfg(test)]
mod tests;
