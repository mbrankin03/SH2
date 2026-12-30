//! Authentic PS2 / retail PC scripted camera quake/shake state (`FUN_0051d020` / `FUN_0051d030` /
//! `FUN_0051e920`).
//!
//! Verified 1:1 against retail `sh2pc.exe`:
//! - `FUN_0051d020` (`0x0051d020`, `sh2pc_00510000.c:9439-9443`): sets global shake level
//!   `DAT_01f81210` (`0` = off, `1` = Labyrinth elevator descent, `3` = arrival jolt).
//! - `FUN_0051d030` (`0x0051d030`, `sh2pc_00510000.c:9448-9459`):
//!   `0.5 * (sin(phase * freq1) + sin(phase * freq2)) * amp`.
//! - `FUN_0051e920` (`0x0051e920`, `sh2pc_00510000.c:10428-10435`): advances `_DAT_01f8daa8` by
//!   `dt * 30.0` while `DAT_01f81210 != 0` and adds dual-sine pitch (`param_3[0]`) and yaw
//!   (`param_3[1]`) angular offsets scaled by `DAT_01f81210`.

use glam::{Quat, Vec3};

use super::CameraSnapshot;

/// 30 Hz phase tick rate for `_DAT_01f8daa8` (`sh2pc.exe` `FUN_0051e920` `0x0051e9a4`).
pub const QUAKE_TICK_RATE_HZ: f32 = 30.0;

/// Pitch shake amplitude per level in radians (`0x3b2b92a7` = `0.002617994 rad` = `0.15 deg`,
/// `sh2pc.exe` `FUN_0051e920` `0x0051e9ae`).
pub const QUAKE_PITCH_AMP_RAD: f32 = f32::from_bits(0x3b2b_92a7);

/// Pitch shake primary frequency in rad/30Hz-tick (`0x3fea9280` = `1.8325958 rad` = `105 deg`,
/// `sh2pc.exe` `FUN_0051e920` `0x0051e9b3`).
pub const QUAKE_PITCH_FREQ1_RAD_PER_TICK: f32 = f32::from_bits(0x3fea_9280);

/// Pitch shake secondary frequency in rad/30Hz-tick (`0x3f860a92` = `1.0471976 rad` = `60 deg`,
/// `sh2pc.exe` `FUN_0051e920` `0x0051e9b8`).
pub const QUAKE_PITCH_FREQ2_RAD_PER_TICK: f32 = f32::from_bits(0x3f86_0a92);

/// Yaw shake amplitude per level in radians (`0x3ad67750` = `0.001636246 rad` = `0.09375 deg`,
/// `sh2pc.exe` `FUN_0051e920` `0x0051e9e0`).
pub const QUAKE_YAW_AMP_RAD: f32 = f32::from_bits(0x3ad6_7750);

/// Yaw shake primary frequency in rad/30Hz-tick (`0x3f060a92` = `0.5235988 rad` = `30 deg`,
/// `sh2pc.exe` `FUN_0051e920` `0x0051e9e5`).
pub const QUAKE_YAW_FREQ1_RAD_PER_TICK: f32 = f32::from_bits(0x3f06_0a92);

/// Yaw shake secondary frequency in rad/30Hz-tick (`0xbf860a92` = `-1.0471976 rad` = `-60 deg`,
/// `sh2pc.exe` `FUN_0051e920` `0x0051e9ea`).
pub const QUAKE_YAW_FREQ2_RAD_PER_TICK: f32 = f32::from_bits(0xbf86_0a92);

/// Dual-sine quake oscillator matching `sh2pc.exe` `FUN_0051d030` (`0x0051d030`).
#[inline]
#[must_use]
pub fn eval_quake_wave(phase_ticks: f32, amp: f32, freq1: f32, freq2: f32) -> f32 {
    0.5 * ((phase_ticks * freq1).sin() + (phase_ticks * freq2).sin()) * amp
}

/// Scripted camera shake state (`DAT_01f81210` + `_DAT_01f8daa8` in `sh2pc.exe` `FUN_0051d020` /
/// `FUN_0051e920`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CameraQuakeState {
    /// Active integer shake intensity level (`DAT_01f81210`; `0` = inactive).
    pub mode: i32,
    /// Accumulated 30 Hz phase ticks (`_DAT_01f8daa8`).
    pub phase_ticks: f32,
}

impl CameraQuakeState {
    /// Sets the active shake level (`sh2pc.exe` `FUN_0051d020` `0x0051d020`).
    #[inline]
    pub fn set_mode(&mut self, mode: i32) {
        self.mode = mode;
    }

    /// Returns `true` when camera shake is active (`DAT_01f81210 != 0`).
    #[inline]
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.mode != 0
    }

    /// Advances the 30 Hz phase accumulator while active (`sh2pc.exe` `FUN_0051e920` `0x0051e99c`).
    #[inline]
    pub fn tick(&mut self, dt_secs: f32) {
        if self.mode != 0 {
            self.phase_ticks += dt_secs * QUAKE_TICK_RATE_HZ;
        }
    }

    /// Evaluates the current `(pitch_rad, yaw_rad)` angular offsets in radians
    /// (`sh2pc.exe` `FUN_0051e920` `0x0051e9ae..0x0051ea0e`).
    #[inline]
    #[must_use]
    pub fn eval_offsets_rad(&self) -> (f32, f32) {
        if self.mode == 0 {
            return (0.0, 0.0);
        }
        let scale = self.mode as f32;
        let pitch = eval_quake_wave(
            self.phase_ticks,
            QUAKE_PITCH_AMP_RAD,
            QUAKE_PITCH_FREQ1_RAD_PER_TICK,
            QUAKE_PITCH_FREQ2_RAD_PER_TICK,
        ) * scale;
        let yaw = eval_quake_wave(
            self.phase_ticks,
            QUAKE_YAW_AMP_RAD,
            QUAKE_YAW_FREQ1_RAD_PER_TICK,
            QUAKE_YAW_FREQ2_RAD_PER_TICK,
        ) * scale;
        (pitch, yaw)
    }

    /// Applies the active pitch/yaw shake rotation to a [`CameraSnapshot`] around its eye.
    /// Returns `snap` unchanged when `mode == 0`.
    #[inline]
    #[must_use]
    pub fn apply_to_snapshot(&self, mut snap: CameraSnapshot) -> CameraSnapshot {
        if self.mode == 0 {
            return snap;
        }
        let (pitch_rad, yaw_rad) = self.eval_offsets_rad();
        let dir = snap.target - snap.eye;
        let len = dir.length();
        if !len.is_finite() || len <= 1e-4 {
            return snap;
        }
        let forward = dir / len;
        let up = snap.up.normalize_or(Vec3::NEG_Y);
        let right = forward.cross(up).normalize_or_zero();
        let yaw_rot = Quat::from_axis_angle(up, yaw_rad);
        let pitch_rot = if right.length_squared() > 1e-6 {
            Quat::from_axis_angle(right, pitch_rad)
        } else {
            Quat::IDENTITY
        };
        let rotated = (yaw_rot * pitch_rot) * dir;
        snap.target = snap.eye + rotated;
        snap
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::stagemdl::{
        StageModelManager, StageModelTickInput, FLAG_LABYRINTH_ELEVATOR_CLOSE,
        FLAG_LABYRINTH_ELEVATOR_CLOSED_READY, FLAG_LABYRINTH_ELEVATOR_OPEN,
        LABYRINTH_ELEVATOR_ARRIVAL_RUMBLE, LABYRINTH_ELEVATOR_GATE_RUMBLE,
        LABYRINTH_ELEVATOR_SHAKE_ARRIVAL, LABYRINTH_ELEVATOR_SHAKE_DESCENT,
    };
    use crate::events::EventFlags;

    #[test]
    fn quake_mode_zero_is_identity_and_mode_scales_linearly() {
        let mut q = CameraQuakeState::default();
        let snap = CameraSnapshot {
            eye: Vec3::new(0.0, -1000.0, 0.0),
            target: Vec3::new(0.0, -1000.0, 2000.0),
            up: Vec3::NEG_Y,
            fov_y: 0.78,
        };
        assert_eq!(q.apply_to_snapshot(snap), snap);
        q.tick(1.0 / 30.0);
        assert_eq!(q.phase_ticks, 0.0);

        q.set_mode(1);
        q.tick(1.0 / 30.0);
        assert!((q.phase_ticks - 1.0).abs() < 1e-6);
        let (p1, y1) = q.eval_offsets_rad();
        let exp_p1 = 0.5
            * (QUAKE_PITCH_FREQ1_RAD_PER_TICK.sin() + QUAKE_PITCH_FREQ2_RAD_PER_TICK.sin())
            * QUAKE_PITCH_AMP_RAD;
        let exp_y1 = 0.5
            * (QUAKE_YAW_FREQ1_RAD_PER_TICK.sin() + QUAKE_YAW_FREQ2_RAD_PER_TICK.sin())
            * QUAKE_YAW_AMP_RAD;
        assert!((p1 - exp_p1).abs() < 1e-7);
        assert!((y1 - exp_y1).abs() < 1e-7);

        q.set_mode(3);
        let (p3, y3) = q.eval_offsets_rad();
        assert!((p3 - 3.0 * p1).abs() < 1e-7);
        assert!((y3 - 3.0 * y1).abs() < 1e-7);
        let shaken = q.apply_to_snapshot(snap);
        assert_eq!(shaken.eye, snap.eye);
        assert!((shaken.target - snap.target).length() > 1.0);
    }

    #[test]
    fn ps66_elevator_emits_ps2_camera_shake_and_rumble() {
        let mut mgr = StageModelManager::new();
        let mut flags = EventFlags::new();
        flags.set(FLAG_LABYRINTH_ELEVATOR_CLOSE, true);

        // 1. Gate closing emits 0.5 rumble (`FUN_004f4dc0(&DAT_008f0c90, 0, 0.5f)`).
        let out = mgr.tick(&StageModelTickInput {
            stage_id: 34,
            dt_secs: 1.0 / 60.0,
            flags: &flags,
            enable_sh2ee_fixes: true,
            sixty_fps_mode: true,
            room_id: Some(66),
            camera_pos_mm: None,
            player_pos_mm: None,
            retract_doorway_piston: false,
        });
        let gate_haptic = out.haptic_rumble.expect("gate closing must emit rumble");
        assert!((gate_haptic.heavy_rumble - LABYRINTH_ELEVATOR_GATE_RUMBLE).abs() < 1e-6);

        // 2. Descent emits camera shake mode 1 (`FUN_0051d020(1)`) and rumble.
        flags.set(FLAG_LABYRINTH_ELEVATOR_CLOSED_READY, true);
        let mut saw_descent_shake = false;
        let mut saw_arrival_rumble = false;
        for _ in 0..8000 {
            let step = mgr.tick(&StageModelTickInput {
                stage_id: 34,
                dt_secs: 1.0 / 60.0,
                flags: &flags,
                enable_sh2ee_fixes: true,
                sixty_fps_mode: true,
                room_id: Some(66),
                camera_pos_mm: None,
                player_pos_mm: None,
                retract_doorway_piston: false,
            });
            for f in &step.set_flags {
                flags.set(*f, true);
            }
            if step.set_camera_shake_mode == Some(LABYRINTH_ELEVATOR_SHAKE_DESCENT) {
                saw_descent_shake = true;
                assert!(step.haptic_rumble.is_some());
            }
            if let Some(h) = step.haptic_rumble {
                if (h.heavy_rumble - LABYRINTH_ELEVATOR_ARRIVAL_RUMBLE).abs() < 1e-6 {
                    saw_arrival_rumble = true;
                }
            }
            if flags.get(FLAG_LABYRINTH_ELEVATOR_OPEN) {
                break;
            }
        }
        assert!(saw_descent_shake, "descent must set camera shake mode 1");
        assert!(saw_arrival_rumble, "arrival must emit 1.0 rumble thump");

        // 3. Arrival open sequence sets camera shake mode 3, then clears to 0 after 0.5 s.
        let arrival_step = mgr.tick(&StageModelTickInput {
            stage_id: 34,
            dt_secs: 1.0 / 60.0,
            flags: &flags,
            enable_sh2ee_fixes: true,
            sixty_fps_mode: true,
            room_id: Some(66),
            camera_pos_mm: None,
            player_pos_mm: None,
            retract_doorway_piston: false,
        });
        assert_eq!(
            arrival_step.set_camera_shake_mode,
            Some(LABYRINTH_ELEVATOR_SHAKE_ARRIVAL)
        );
        let mut cleared = false;
        for _ in 0..40 {
            let step = mgr.tick(&StageModelTickInput {
                stage_id: 34,
                dt_secs: 1.0 / 60.0,
                flags: &flags,
                enable_sh2ee_fixes: true,
                sixty_fps_mode: true,
                room_id: Some(66),
                camera_pos_mm: None,
                player_pos_mm: None,
                retract_doorway_piston: false,
            });
            if step.set_camera_shake_mode == Some(0) {
                cleared = true;
                break;
            }
        }
        assert!(cleared, "arrival camera shake must clear to 0 after 0.5 s");
    }
}
