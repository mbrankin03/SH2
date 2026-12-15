//! Authentic Silent Hill 2 2D (Camera-Relative Directional) Control parity (`Chacter/m3_play_2d.c`).
//!
//! # Ground Truth & Prototype vs. Retail PC Drift
//! - **Primary (`SLUS_202.28`, Jul 13, 2001 PS2 prototype):**
//!   - `PlayerChangeAngleToCameraY` (`0x00111370`): proportional yaw convergence `(diff / 3.0915928) * dt * 20.0`
//!     with zero-crossing overshoot snap and `shAngleRegulate`.
//!   - `lower_walk_2d_nata` (`0x001114c0`, `.rodata` `0x002a8ed0`): 24-frame Great Knife speed table.
//!   - `lower_lswalk_2d` (`0x00111df0`) / `lower_rswalk_2d` (`0x001120b0`): analog `stick_mag * 1.3` and
//!     Aim+Run cap `1.9499999 m/s` (`1.3 * 1.5`, vs `1.8000001 m/s` in 3D).
//!   - `lower_lsrun_2d` (`0x00112be0`) / `lower_rsrun_2d` (`0x00112d80`): analog `stick_mag * 3.8` with
//!     `0.9x` water wading multiplier (`DAT_003c7f44 == 1`).
//!   - `lower_guard_2d` (`0x00112f40`): pushback speed `1.75 m/s` (`0x3fe00000`) for frames `< 8`, then
//!     `PlayerSpeedDownToStand` (`10.0 m/s^2`).
//!   - `PlayerUpdateStatusLower2D` (`0x00113470`): double-buffered 2-slot camera yaw latch (`0x3c8360[0..2]`,
//!     slot index `DAT_003c8368`, latch flag `DAT_003c8369`) triggered by `vcRetCamMvSmoothF() == 0`,
//!     plus aiming quadrant classification (`DAT_003c8225`: `±2.3561945` Back, `±0.7853982` Walk/StrafeL/StrafeR).
//!   - `PlayerUpdatePosition2D` (`0x001153d0`): translates along `chara+0x34` (facing yaw) after
//!     `PlayerChangeAngleToCameraY` when not aiming, along `chara+0xb8` (camera-relative world angle)
//!     without rotating `chara+0x34` when aiming, and along `chara+0x34 + chara+0xb8` without
//!     `PlayerChangeAngleToCameraY` during locked states (`Fall`, `Damage`, `WallF`).
//! - **Secondary (`sh2pc.exe`, Retail PC Director's Cut):**
//!   - `FUN_00546b10` (`0x00546b10`): `PlayerChangeAngleToCameraY` (`0.3234578690569946 == 1.0 / 3.0915928`).
//!   - `FUN_00546bc0` (`0x00546bc0`): `lower_walk_2d_nata` raises the three slowest foot-plant frames
//!     (frames 3, 14, 15) from `0.045, 0.15, 0.045` (`SLUS_202.28`) to `0.25, 0.25, 0.15`.
//!   - `FUN_00547fa0` (`0x00547fa0`): `PlayerUpdateStatusLower2D` adds two retail refinements:
//!     1. Latches on `vcRetCamMvSmoothF() == 0` **or** active Search View (`PlayerSearchVIewButtonCheck()`),
//!        and avoids overwriting the active yaw slot while Search View is held without unlocking.
//!     2. Unlocks the latched pre-cut camera yaw on stick neutral **or** when the stick rotates by
//!        `>= 0.5235988 rad` (`PI / 6` = 30°) from its angle at latch (`_DAT_01d7f898`).
//!   - `FUN_00547cb0` (`0x00547cb0`): `lower_guard_2d` extends the active pushback window to `< 10` frames
//!     scaled by `dt * _DAT_01fb80ec` (vs fixed `1.75 m/s` for `< 8` frames in `SLUS_202.28`).

use std::f32::consts::{FRAC_PI_4, FRAC_PI_6};

use super::{wrap_angle, LocomotionInput, LocomotionState};

/// Proportional yaw-convergence scale in `PlayerChangeAngleToCameraY`: `20.0 / 3.0915928 rad/s` per radian.
///
/// Ground truth: `SLUS_202.28` `PlayerChangeAngleToCameraY` (`0x00111370`, `m3_play_2d.c:84`) and
/// `sh2pc.exe` `FUN_00546b10` (`0x00546b10`, `20.0 * 0.3234578690569946`).
pub const CAMERA_YAW_TURN_SCALE: f32 = 20.0 / 3.091_592_8;

/// Retail PC stick-rotation threshold (`0.5235988 rad` = `PI / 6` = 30°) that unlocks a latched
/// pre-cut camera yaw slot without requiring the stick to return to neutral.
///
/// Ground truth: `sh2pc.exe` `FUN_00547fa0` (`0x00547fa0`, `sh2pc_00540000.c:4865`).
/// Drift note: `SLUS_202.28` (`0x00113470`) only unlocked on stick neutral (`_DAT_003c835c == 0.0`).
pub const PC_STICK_UNLOCK_ANGLE_RAD: f32 = FRAC_PI_6;

/// 2D aiming backpedal quadrant cutoff (`3 * PI / 4` = `2.3561945 rad` = 135°).
///
/// Ground truth: `SLUS_202.28` `PlayerUpdateStatusLower2D` (`0x00113470`, `m3_play_2d.c:1326`) and
/// `sh2pc.exe` `FUN_00547fa0` (`0x00547fa0`, `sh2pc_00540000.c:4930`).
pub const AIM_QUADRANT_BACK_RAD: f32 = 2.356_194_5;

/// 2D aiming forward/strafe quadrant cutoff (`PI / 4` = `0.7853982 rad` = 45°).
///
/// Ground truth: `SLUS_202.28` `PlayerUpdateStatusLower2D` (`0x00113470`, `m3_play_2d.c:1329,1332`) and
/// `sh2pc.exe` `FUN_00547fa0` (`0x00547fa0`, `sh2pc_00540000.c:4933-4934`).
pub const AIM_QUADRANT_STRAFE_RAD: f32 = FRAC_PI_4;

/// 2D strafe-walk Aim+Run speed cap (`1.9499999 m/s` = `1.3 * 1.5`).
///
/// Ground truth: `SLUS_202.28` `lower_lswalk_2d` (`0x00111df0`, `m3_play_2d.c:546`),
/// `lower_rswalk_2d` (`0x001120b0`, `m3_play_2d.c:616`), and `sh2pc.exe` `0x00547250` /
/// `0x00547400` (`.rdata` `0x006ef484`).
pub const STRAFE_WALK_2D_AIM_RUN_CAP_MPS: f32 = 1.949_999_9;

/// 2D analog strafe-run water wading multiplier (`0.9x`) applied inside `lower_lsrun_2d` / `lower_rsrun_2d`
/// prior to the `0.65x` water scalar in `PlayerUpdatePosition2D`.
///
/// Ground truth: `SLUS_202.28` `lower_lsrun_2d` (`0x00112be0`, `m3_play_2d.c:869`),
/// `lower_rsrun_2d` (`0x00112d80`, `m3_play_2d.c:911`), and `sh2pc.exe` `0x00547ab0` /
/// `0x00547ba0` (`.rdata` `0x0069f3a8`).
pub const STRAFE_RUN_2D_ANALOG_WATER_MULTIPLIER: f32 = 0.9;

/// 2D guard knockback speed (`1.75 m/s`, IEEE-754 `0x3fe00000`) during active frames `< 8`.
///
/// Ground truth: `SLUS_202.28` `lower_guard_2d` (`0x00112f40`, `m3_play_2d.c:965-966`).
pub const GUARD_2D_PUSHBACK_SPEED_MPS: f32 = 1.75;

/// Exclusive upper frame bound (`< 8` at 30 Hz) for active pushback in `SLUS_202.28` `lower_guard_2d` (`0x00112f40`).
///
/// Drift note: Retail PC `sh2pc.exe` `FUN_00547cb0` (`0x00547cb0`) uses `< 10` frames with `dt * _DAT_01fb80ec`.
pub const GUARD_2D_PUSHBACK_END_FRAME: u16 = 8;

/// Retail PC Great Knife (`weapon == 8`) 24-frame 2D forward walk speed table (`m/s`).
///
/// Ground truth: `sh2pc.exe` `FUN_00546bc0` (`0x00546bc0`, `sh2pc_00540000.c:4721-4744`).
/// Drift note: `SLUS_202.28` `lower_walk_2d_nata` (`0x001114c0`, `.rodata` `0x002a8ed0`) had
/// `0.045, 0.15, 0.045` at frames 3, 14, 15 (matching `lower_walk_3d_nata` `0x002a9060`), which
/// retail PC raised to `0.25, 0.25, 0.15` to prevent near-stalls in 2D movement.
pub const GREAT_KNIFE_WALK_2D_SPEEDS: [f32; 24] = [
    0.9, 1.05, 0.45, 0.25, 0.3, 0.9, 1.05, 1.2, 1.425, 1.5, 1.425, 1.35, 0.975, 0.6, 0.25, 0.15,
    0.3, 0.6, 0.9, 0.975, 1.05, 1.2, 1.35, 1.05,
];

/// Minimum non-zero 2D stick magnitude matching `sh2pc.exe` `FUN_0052e4c0` (`0x0052e4c0`,
/// `sh2pc_00520000.c:7791,7957`: `DAT_01fb7f18 != 0 || DAT_01fb7f19 != 0` on `[-127, 127]` `i8`
/// axes after `FUN_00457db0` radial deadzone filtering).
///
/// Avoids stacking a second deadzone on top of `InputManager`'s radial deadzone (`SH2-338`).
pub const STICK_2D_ACTIVE_EPSILON: f32 = 1.0 / 127.0;

/// Analog full-tilt normalization divisor (`100.0 / 127.0`, `sh2pc.exe` `FUN_0052e4c0`
/// `0x0052e4c0`, `sh2pc_00520000.c:7791,7881-7896`).
///
/// Drift note: `sh2pc.exe` `FUN_0052e4c0` / `FUN_0052e0d0` (`sh2pc_00520000.c:7642-7657,7867-7896`)
/// divides X by `85.0` and Y by `100.0` before `sqrt(tx^2 + ty^2)`; dividing radial magnitude
/// isotropically by `100.0 / 127.0` gives uniform 360-degree walk sensitivity without elliptical skew.
pub const STICK_2D_FULL_TILT: f32 = 100.0 / 127.0;

/// 2D aiming movement quadrant (`DAT_003c8225` in `SLUS_202.28` `0x00113470` / `DAT_01fb7f25` in `sh2pc.exe` `0x00547fa0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum AimQuadrant2D {
    /// Not aiming (`DAT_003c8225 == 0`): normal 2D run/walk toward stick angle.
    #[default]
    None = 0,
    /// Relative angle in `[-PI/4, +PI/4)` (`DAT_003c8225 == 1`): forward walk.
    Forward = 1,
    /// Relative angle `>= +3*PI/4` or `< -3*PI/4` (`DAT_003c8225 == 2`): backward walk.
    Back = 2,
    /// Relative angle in `[+PI/4, +3*PI/4)` (`DAT_003c8225 == 3`): right strafe walk.
    StrafeRight = 3,
    /// Relative angle in `[-3*PI/4, -PI/4)` (`DAT_003c8225 == 4`): left strafe walk.
    StrafeLeft = 4,
}

/// Persistent double-buffered camera-cut yaw latch state for 2D controls.
///
/// Mirrors `SLUS_202.28` `PlayerUpdateStatusLower2D` (`0x00113470`: `0x3c8360[0..2]`, `DAT_003c8368`,
/// `DAT_003c8369`) and retail PC `sh2pc.exe` `FUN_00547fa0` (`0x00547fa0`: `DAT_01fb8060[0..2]`,
/// `DAT_01fb8068`, `DAT_01fb8069`, `_DAT_01d7f898`).
#[derive(Debug, Clone, Copy)]
pub struct Control2DState {
    /// Double-buffered camera yaw slots (`0x3c8360[0..2]` / `DAT_01fb8060[0..2]`, radians).
    pub cam_yaw_slots: [f32; 2],
    /// Active write slot index (`0` or `1`; `DAT_003c8368` / `DAT_01fb8068`).
    pub write_slot: usize,
    /// Whether the pre-cut camera yaw slot (`1 - write_slot`) is currently latched (`DAT_003c8369` / `DAT_01fb8069`).
    pub latched: bool,
    /// Stick angle recorded when the camera-cut latch engaged (`_DAT_01d7f898`, radians).
    pub stick_angle_at_latch: f32,
    /// Camera-relative world movement angle (`chara+0xb8` in `SLUS_202.28` / `chara+0xb4` in `sh2pc.exe`, radians).
    pub move_world_angle: f32,
    /// Active 2D aiming quadrant (`DAT_003c8225` / `DAT_01fb7f25`).
    pub aim_quadrant: AimQuadrant2D,
    /// Whether `cam_yaw_slots` has been seeded with an initial camera yaw.
    initialized: bool,
}

impl Default for Control2DState {
    fn default() -> Self {
        Self::new()
    }
}

/// Per-tick resolved 2D control intent passed into the locomotion state machine.
#[derive(Debug, Clone, Copy)]
pub struct Control2DResolved {
    /// Forward walk/run intent active.
    pub fwd: bool,
    /// Backward walk intent active (2D aiming `AimQuadrant2D::Back`).
    pub back: bool,
    /// Left strafe intent active (2D aiming `AimQuadrant2D::StrafeLeft`).
    pub strafe_left: bool,
    /// Right strafe intent active (2D aiming `AimQuadrant2D::StrafeRight`).
    pub strafe_right: bool,
    /// Normalized radial stick magnitude in `[0.0, 1.0]` (`_DAT_003c835c`).
    pub stick_mag: f32,
    /// Camera-relative world movement angle in radians (`chara+0xb8` / `chara+0xb4`).
    pub move_world_angle: f32,
    /// Resolved aiming quadrant (`DAT_003c8225` / `DAT_01fb7f25`).
    pub aim_quadrant: AimQuadrant2D,
}

impl Control2DState {
    /// Creates a fresh 2D control state with both yaw slots zeroed and unlatched.
    pub const fn new() -> Self {
        Self {
            cam_yaw_slots: [0.0, 0.0],
            write_slot: 0,
            latched: false,
            stick_angle_at_latch: 0.0,
            move_world_angle: 0.0,
            aim_quadrant: AimQuadrant2D::None,
            initialized: false,
        }
    }

    /// Returns the camera yaw currently used to resolve stick direction (the latched pre-cut slot
    /// `1 - write_slot` while latched, or the live `write_slot` otherwise).
    #[inline]
    pub fn active_read_yaw(&self) -> f32 {
        let read_slot = if self.latched {
            1 - self.write_slot
        } else {
            self.write_slot
        };
        self.cam_yaw_slots[read_slot]
    }

    /// Unlocks the camera-cut latch (used when switching to free-orbit modern cameras).
    #[inline]
    pub fn unlock(&mut self) {
        self.latched = false;
    }

    /// Evaluates one 2D control tick: updates the double-buffered camera yaw latch, resolves
    /// `move_world_angle` (`chara+0xb8`), and classifies `aim_quadrant` (`DAT_003c8225`).
    ///
    /// Ground truth: `SLUS_202.28` `PlayerUpdateStatusLower2D` (`0x00113470`, `m3_play_2d.c:1275-1338`)
    /// and `sh2pc.exe` `FUN_00547fa0` (`0x00547fa0`, `sh2pc_00540000.c:4856-4945`).
    pub fn resolve_tick(
        &mut self,
        input: &LocomotionInput,
        current_yaw: f32,
        current_state: LocomotionState,
    ) -> Control2DResolved {
        if !self.initialized {
            self.cam_yaw_slots = [input.camera_yaw, input.camera_yaw];
            self.initialized = true;
        }

        let mx = input.stick_x;
        let my = input.stick_y;
        let mag_raw = (mx * mx + my * my).sqrt();
        let stick_active = mag_raw >= STICK_2D_ACTIVE_EPSILON;
        let stick_mag = if stick_active {
            (mag_raw / STICK_2D_FULL_TILT).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let stick_angle = if stick_active { mx.atan2(my) } else { 0.0 };

        // 1. Double-buffered camera-cut latch (`0x00113470` lines 1277-1283 / `0x00547fa0` lines 4858-4879):
        //    - Flip write slot & engage latch on hard camera cut (`!camera_move_smooth`) or Search View.
        //    - Retail PC (`0x00547fa0` line 4865): unlock immediately if stick rotates >= 30 deg (0.5235988 rad).
        let mut unlocked_this_tick = false;
        if (!input.camera_move_smooth || input.search_view_active) && !self.latched {
            self.write_slot = 1 - self.write_slot;
            self.latched = true;
            self.stick_angle_at_latch = stick_angle;
        } else if self.latched && stick_active {
            let stick_delta = wrap_angle(stick_angle - self.stick_angle_at_latch).abs();
            if stick_delta >= PC_STICK_UNLOCK_ANGLE_RAD {
                self.latched = false;
                unlocked_this_tick = true;
            }
        }

        // Retail PC (`0x00547fa0` lines 4875-4879): do not overwrite active write slot during Search View
        // while the stick is held and still latched.
        if !input.search_view_active || !stick_active || unlocked_this_tick {
            self.cam_yaw_slots[self.write_slot] = input.camera_yaw;
        }

        // 2. Resolve `move_world_angle` (`chara+0xb8`) and `aim_quadrant` (`DAT_003c8225`).
        if is_2d_yaw_locked_state(current_state) {
            // `0x00113470` lines 1285-1288: WallF / Fall / Damage / QuickTurn lock yaw & world angle.
            self.move_world_angle = current_yaw;
            self.aim_quadrant = AimQuadrant2D::None;
            return Control2DResolved {
                fwd: false,
                back: false,
                strafe_left: false,
                strafe_right: false,
                stick_mag: 0.0,
                move_world_angle: self.move_world_angle,
                aim_quadrant: self.aim_quadrant,
            };
        }

        if !input.is_aiming {
            if !stick_active {
                self.move_world_angle = current_yaw;
                self.latched = false;
            } else {
                self.move_world_angle = wrap_angle(self.active_read_yaw() + stick_angle);
            }
            self.aim_quadrant = AimQuadrant2D::None;

            Control2DResolved {
                fwd: stick_active,
                back: false,
                strafe_left: false,
                strafe_right: false,
                stick_mag,
                move_world_angle: self.move_world_angle,
                aim_quadrant: self.aim_quadrant,
            }
        } else {
            if !stick_active {
                // Retail PC (`0x00547fa0` line 4914): preserve facing angle when neutral while aiming.
                self.move_world_angle = current_yaw;
                self.latched = false;
            } else {
                self.move_world_angle = wrap_angle(self.active_read_yaw() + stick_angle);
            }

            let quadrant = classify_aim_quadrant_2d(self.move_world_angle, current_yaw);
            self.aim_quadrant = quadrant;

            Control2DResolved {
                fwd: stick_active && quadrant == AimQuadrant2D::Forward,
                back: stick_active && quadrant == AimQuadrant2D::Back,
                strafe_left: stick_active && quadrant == AimQuadrant2D::StrafeLeft,
                strafe_right: stick_active && quadrant == AimQuadrant2D::StrafeRight,
                stick_mag,
                move_world_angle: self.move_world_angle,
                aim_quadrant: quadrant,
            }
        }
    }
}

/// Classifies the relative angle between desired camera-relative world movement angle (`chara+0xb8`)
/// and current character facing yaw (`chara+0x34`) into the 4 PS2/PC 2D aiming quadrants (`DAT_003c8225`).
///
/// Ground truth: `SLUS_202.28` `PlayerUpdateStatusLower2D` (`0x00113470`, `m3_play_2d.c:1325-1337`) and
/// `sh2pc.exe` `FUN_00547fa0` (`0x00547fa0`, `sh2pc_00540000.c:4928-4943`).
#[inline]
pub fn classify_aim_quadrant_2d(move_world_angle: f32, current_yaw: f32) -> AimQuadrant2D {
    let rel = wrap_angle(move_world_angle - current_yaw);
    if !(-AIM_QUADRANT_BACK_RAD..AIM_QUADRANT_BACK_RAD).contains(&rel) {
        AimQuadrant2D::Back
    } else if rel >= AIM_QUADRANT_STRAFE_RAD {
        AimQuadrant2D::StrafeRight
    } else if rel >= -AIM_QUADRANT_STRAFE_RAD {
        AimQuadrant2D::Forward
    } else {
        AimQuadrant2D::StrafeLeft
    }
}

/// Proportional yaw convergence toward `target_world_angle` (`chara+0xb8`) with zero-crossing snap.
///
/// Ground truth: `SLUS_202.28` `PlayerChangeAngleToCameraY` (`0x00111370`, `m3_play_2d.c:76-102`) and
/// `sh2pc.exe` `FUN_00546b10` (`0x00546b10`, `sh2pc_00540000.c:4674-4705`).
#[inline]
pub fn player_change_angle_to_camera_y(current_yaw: &mut f32, target_world_angle: f32, dt: f32) {
    let diff = wrap_angle(*current_yaw - target_world_angle);
    let step = diff * CAMERA_YAW_TURN_SCALE * dt;
    if diff >= 0.0 {
        if diff - step <= 0.0 {
            *current_yaw = target_world_angle;
        } else {
            *current_yaw -= step;
        }
    } else if diff - step >= 0.0 {
        *current_yaw = target_world_angle;
    } else {
        *current_yaw -= step;
    }
    *current_yaw = wrap_angle(*current_yaw);
}

/// Returns `true` for locomotion states that suppress `PlayerChangeAngleToCameraY` and preserve
/// their own yaw ownership (`WallF`, `Fall`, `QuickTurnLeft`, `QuickTurnRight`).
///
/// Ground truth: `SLUS_202.28` `PlayerUpdateStatusLower2D` (`0x00113470`, `m3_play_2d.c:1285-1291`)
/// and `PlayerUpdatePosition2D` (`0x001153d0`, `m3_play_2d.c:1949-1972`).
#[inline]
pub const fn is_2d_yaw_locked_state(state: LocomotionState) -> bool {
    matches!(
        state,
        LocomotionState::WallF
            | LocomotionState::Fall
            | LocomotionState::QuickTurnLeft
            | LocomotionState::QuickTurnRight
    )
}

/// Steps 2D guard knockback speed (`m/s`) for a given 30 Hz animation frame index.
///
/// Ground truth: `SLUS_202.28` `lower_guard_2d` (`0x00112f40`, `m3_play_2d.c:964-970`):
/// - `anim_frame < 8`: constant `1.75 m/s` (`0x3fe00000`).
/// - `anim_frame >= 8`: `PlayerSpeedDownToStand` (`10.0 m/s^2` deceleration to `0.0`).
#[inline]
pub fn step_guard_2d_speed(speed_mps: f32, anim_frame: u16, dt: f32) -> f32 {
    if anim_frame < GUARD_2D_PUSHBACK_END_FRAME {
        GUARD_2D_PUSHBACK_SPEED_MPS
    } else {
        (speed_mps - 10.0 * dt).max(0.0)
    }
}
