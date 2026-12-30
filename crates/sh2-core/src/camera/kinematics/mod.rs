//! 1:1 velocity-bounded camera kinematics and angular renewal (`view/vw_calc.c` & `view/vc_main.c`).
//!
//! Ground truth verified against:
//! - PS2 prototype `SLUS_202.28` (`docs/decomp/slus/view/{vw_calc.c,vc_main.c,vc_newest.c}`)
//! - Retail PC `sh2pc.exe` (`docs/decomp/sh2pc/sh2pc_00510000.c` `FUN_0051c100` & `.rdata` `0x2c6a00..0x2c6b0f`)
//!
//! Prototype-vs-retail drift noted:
//! - `watch_mv_prm_on_boat`: `SLUS_202.28` (`0x00390540`) `[2.261947, 4.146903, 1.105841, 3.518584]`
//!   vs retail `sh2pc.exe` (`file 0x2c6a30`) `[0.879646, 2.827433, 1.105841, 3.534292]`.
//! - `cam_mv_prm_on_boat`: `SLUS_202.28` (`0x00390590`) `[1500.0, 450.0, 2400.0, 800.0]`
//!   vs retail `sh2pc.exe` (`file 0x2c6a80`) `[3600.0, 1200.0, 4500.0, 1500.0]`.
//! - `vcRenewalCamData`: `SLUS_202.28` (`0x0019c840`, `view/vc_main.c:3419-3424`, `div.s` by
//!   `500.0`) scales both XZ and Y by `/ 500.0` (`* 0.002`) before `vwRenewalXZVelocityToTargetPos`
//!   and `vwRetNewVelocityToTargetVal`. Retail `sh2pc.exe` (`0x0051c100`) omitted `* 0.002` on Y
//!   (causing vertical bounce on `ob01` Slot #1 reversals) and added per-axis zero-crossing clamp.
//!   We keep `SLUS_202.28` `/ 500.0` Y braking with `sh2pc.exe`'s zero-crossing clamp + velocity
//!   reset (`SH2-273`).

mod renewal;
use crate::types::camera::{CameraMoveParam, CameraWatchParam};
use glam::Vec3;
pub use renewal::{
    vc_adj_cam_ofs_ang_by_chara_in_screen, vc_adj_cam_ofs_ang_by_ofs_ang_spd,
    vc_correct_cam_mat_ang_forcibly, vc_get_use_watch_and_cam_mv_param,
    vc_make_cam_mat_and_cam_ang_by_base_ang_and_ofs_ang,
    vc_make_ofs_cam_2_chara_bottom_and_top_ang_by_base_mat_t, vc_make_ofs_cam_tgt_ang,
    vc_renewal_base_cam_ang_and_adjust_ofs_cam_ang, vc_renewal_cam_data, vc_ret_smooth_cam_mv_f,
    vw_angle_to_vector, vw_matrix_to_angle_yxz, vw_rot_matrix_yxz, vw_vector_to_angle,
};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Default PS2 projection screen Z distance in pixels (`SLUS_202.28` `vcSetProjectionValue` `0x0019db80`: `0x43e00000`).
pub const PS2_DEFAULT_PROJECTION_SCR_Z: f32 = 448.0;

/// PS2 effective horizontal screen span in pixels (`SLUS_202.28` `sh2gfw_set_ViewScreenM` `0x001741b0`:
/// `DAT_002ad7e0 (0.88) * 512.0 = 450.56`, stored at `_DAT_010e5914`).
pub const PS2_SCREEN_WIDTH_PX: f32 = 0.88 * 512.0;

/// PS2 effective vertical screen span in pixels (`SLUS_202.28` `sh2gfw_set_ViewScreenM` `0x001741b0`:
/// `DAT_002ad7e4 (1.0) * 448.0 = 448.0`, stored at `_DAT_010e5918`).
pub const PS2_SCREEN_HEIGHT_PX: f32 = 448.0;

/// Retail PC (`sh2pc.exe`) perspective half-height numerator in pixels
/// (`sh2pc.exe` `FUN_0045b2a0` `0x0045b2a0`, `sh2pc_00450000.c:8022-8023`:
/// `fVar8 = atan2(0x43800000 /* 256.0f */, DAT_01f5ee98 /* scr_z */);`
/// `D3DXMatrixPerspectiveFovLH(..., fVar8 + fVar8, aspect, near, far)`).
///
/// Prototype-vs-retail note: `SLUS_202.28` `vbCalcViewScreenMatrix` (`0x00195230`) passed
/// `ay = 448.0 / 484.0` (`242.0 / scr_z` -> `56.76°` at `scr_z = 448.0`), while retail PC
/// `sh2pc.exe` / SH2:EE uses `256.0 / scr_z` (`59.49°` at `scr_z = 448.0`).
pub const PC_PROJECTION_HALF_HEIGHT_PX: f32 = 256.0;

/// `watch_mv_prm_user` (`SLUS_202.28` `0x00390510`, identical in `sh2pc.exe` `file 0x2c6a00`),
/// units in rad/s² and rad/s.
pub const WATCH_MV_PRM_USER: CameraWatchParam = CameraWatchParam {
    ang_accel_x: 7.539_823,
    ang_accel_y: 13.823_008,
    max_ang_spd_x: 1.382_301,
    max_ang_spd_y: 4.398_23,
};

/// `watch_mv_prm_nrml` (`SLUS_202.28` `0x00390520`, identical in `sh2pc.exe` `file 0x2c6a10`),
/// units in rad/s² and rad/s.
pub const WATCH_MV_PRM_NRML: CameraWatchParam = CameraWatchParam {
    ang_accel_x: 6.031_858,
    ang_accel_y: 11.058_406,
    max_ang_spd_x: 1.105_841,
    max_ang_spd_y: 3.518_584,
};

/// `watch_mv_prm_outdoor` (`SLUS_202.28` `0x00390530`, identical in `sh2pc.exe` `file 0x2c6a20`),
/// units in rad/s² and rad/s.
pub const WATCH_MV_PRM_OUTDOOR: CameraWatchParam = CameraWatchParam {
    ang_accel_x: 8.482_3,
    ang_accel_y: 15.550_882,
    max_ang_spd_x: 1.555_088,
    max_ang_spd_y: 4.948_009,
};

/// `watch_mv_prm_on_boat` (retail `sh2pc.exe` `file 0x2c6a30`; `SLUS_202.28` `0x00390540` had
/// `[2.261947, 4.146903, 1.105841, 3.518584]`), units in rad/s² and rad/s.
pub const WATCH_MV_PRM_ON_BOAT: CameraWatchParam = CameraWatchParam {
    ang_accel_x: 0.879_646,
    ang_accel_y: 2.827_433,
    max_ang_spd_x: 1.105_841,
    max_ang_spd_y: 3.534_292,
};

/// `self_view_watch_mv_prm` (`SLUS_202.28` `0x00390550`, identical in `sh2pc.exe` `file 0x2c6a40`),
/// units in rad/s² and rad/s.
pub const SELF_VIEW_WATCH_MV_PRM: CameraWatchParam = CameraWatchParam {
    ang_accel_x: 10.555_752,
    ang_accel_y: 19.352_21,
    max_ang_spd_x: 2.764_601,
    max_ang_spd_y: 8.796_459,
};

/// `cam_mv_prm_user` (`SLUS_202.28` `0x00390560`, identical in `sh2pc.exe` `file 0x2c6a50`),
/// units in PS2 mm/s² and mm/s.
pub const CAM_MV_PRM_USER: CameraMoveParam = CameraMoveParam {
    accel_xz: 5000.0,
    accel_y: 1500.0,
    max_spd_xz: 3000.0,
    max_spd_y: 1000.0,
};

/// `cam_mv_prm_nrml` (`SLUS_202.28` `0x00390570`, identical in `sh2pc.exe` `file 0x2c6a60`),
/// units in PS2 mm/s² and mm/s.
pub const CAM_MV_PRM_NRML: CameraMoveParam = CameraMoveParam {
    accel_xz: 4000.0,
    accel_y: 1500.0,
    max_spd_xz: 2400.0,
    max_spd_y: 1000.0,
};

/// `cam_mv_prm_outdoor` (`SLUS_202.28` `0x00390580`, identical in `sh2pc.exe` `file 0x2c6a70`),
/// units in PS2 mm/s² and mm/s.
pub const CAM_MV_PRM_OUTDOOR: CameraMoveParam = CameraMoveParam {
    accel_xz: 5625.0,
    accel_y: 1687.5,
    max_spd_xz: 3375.0,
    max_spd_y: 1125.0,
};

/// `cam_mv_prm_on_boat` (retail `sh2pc.exe` `file 0x2c6a80`; `SLUS_202.28` `0x00390590` had
/// `[1500.0, 450.0, 2400.0, 800.0]`), units in PS2 mm/s² and mm/s.
pub const CAM_MV_PRM_ON_BOAT: CameraMoveParam = CameraMoveParam {
    accel_xz: 3600.0,
    accel_y: 1200.0,
    max_spd_xz: 4500.0,
    max_spd_y: 1500.0,
};

/// Roll angular acceleration and speed cap (`0x4020d97c` = `2.5132742` rad/s² and rad/s,
/// `SLUS_202.28` `vcAdjCamOfsAngByOfsAngSpd` `0x0019d440`).
pub const ROLL_ANG_ACCEL_AND_MAX_SPD: f32 = 2.513_274_2;

/// Roll angular braking gain (`0x4196cbe4` = `18.849556` = `6 * PI`,
/// `SLUS_202.28` `vcAdjCamOfsAngByOfsAngSpd` `0x0019d440`).
pub const ROLL_ANG_LIM_GAIN: f32 = 18.849_556;

/// Sentinel yaw limit value indicating unrestricted yaw (`-17.451548` / `+17.451548` rad ≈ ±1000°,
/// `SLUS_202.28` `vcCorrectCamMatAngForcibly` `0x002527d0`).
pub const UNRESTRICTED_YAW_LIMIT_RAD: f32 = 17.451_548;

/// Scaled XZ arrival deadband passed by `vcRenewalCamData` (`SLUS_202.28` `0x0019c840`,
/// `view/vc_main.c:3420`: `0x3dcccccd` = `0.1f`; retail `sh2pc.exe` `FUN_0051c100` `0x0051c100`,
/// `sh2pc_00510000.c:8921`: `(float10)0.1`).
pub const VC_RENEWAL_CAM_DIST_OFS_SCALED: f32 = 0.1;

/// World-mm divisor applied to camera XZ (and `SLUS_202.28` Y) coordinates before
/// `vwRenewalXZVelocityToTargetPos` (`SLUS_202.28` `vcRenewalCamData` `0x0019c840`,
/// `view/vc_main.c:3422-3423` for Y-axis `/ 500.0`, MIPS asm `0x0019c8d4..0x0019c908` for XZ;
/// retail `sh2pc.exe` `FUN_0051c100` `0x0051c100`, `sh2pc_00510000.c:8895-8896`: `* 0.002`).
pub const VC_RENEWAL_CAM_POS_SCALE_MM: f32 = 500.0;

/// Proportional XZ braking gain multiplier (`accel_xz * 0.4`) passed by `vcRenewalCamData`
/// (`SLUS_202.28` `0x0019c840`, `view/vc_main.c:3420`; retail `sh2pc.exe` `FUN_0051c100`
/// `0x0051c100`, `sh2pc_00510000.c:8921`).
pub const VC_RENEWAL_CAM_LIM_GAIN_FACTOR: f32 = 0.4;

/// Lateral velocity damping deceleration (`0x45bb8000` = `6000.0` mm/s²) passed by
/// `vcRenewalCamData` (`SLUS_202.28` `0x0019c840`, `view/vc_main.c:3420`; retail `sh2pc.exe`
/// `FUN_0051c100` `0x0051c100`, `sh2pc_00510000.c:8880`).
pub const VC_RENEWAL_CAM_SIDE_DEC: f32 = 6000.0;

/// Returns half of one IEEE-754 `f32` ULP at `|v|`, or `0.0` when `v` is non-finite, zero,
/// or `|v|.next_up()` overflows to infinity (e.g., `f32::MAX`).
///
/// Shared by [`vc_renewal_xz_stall_radius_mm`] and headless trace replay (`sh2-debug`) so
/// single-tick `f32` fixed-point rounding bounds have a single source of truth.
#[must_use]
pub fn f32_half_ulp(v: f32) -> f32 {
    let abs = v.abs();
    if !abs.is_finite() || abs == 0.0 {
        return 0.0;
    }
    let next = abs.next_up();
    if !next.is_finite() {
        return 0.0;
    }
    0.5 * (next - abs)
}

/// Returns the maximum XZ offset (PS2 world mm) from `cam_tgt_pos` at which `vcRenewalCamData`
/// (`SLUS_202.28` `0x0019c840` / `sh2pc.exe` `FUN_0051c100` `0x0051c100`) produces zero motion on a
/// single `dt`-second tick from rest:
/// - Base arrival deadband: `VC_RENEWAL_CAM_DIST_OFS_SCALED * VC_RENEWAL_CAM_POS_SCALE_MM` (`50.0` mm).
/// - Conservative isotropic single-tick IEEE-754 `f32` fixed-point margin using
///   `max(|eye.x|, |eye.z|)`: when `(dist_xz / 500.0 - 0.1) * (accel_xz * 0.4) * dt` is at most
///   `0.5 * ulp(max(|eye.x|, |eye.z|))`, adding the velocity step rounds back to `eye`.
///   At `ob01` (`eye.x = 19399.375`, `CAM_MV_PRM_OUTDOOR.accel_xz = 5625.0`, `dt = 1/60`),
///   `half_ulp = 2^-10 = 0.0009765625` mm yields `50.013020` mm in `f32` (retail stops at
///   `+50.011719` mm).
/// - Returns `0.0` if `eye_mm.x` or `eye_mm.z` is non-finite (never mask `NaN`/`inf`), and returns
///   the exact base `50.0` mm deadband if `accel_xz * 0.4 * dt` is zero, negative, non-finite, or
///   subnormal (or if the ULP margin overflows `f32`).
#[must_use]
pub fn vc_renewal_xz_stall_radius_mm(eye_mm: Vec3, accel_xz: f32, dt: f32) -> f32 {
    if !eye_mm.x.is_finite() || !eye_mm.z.is_finite() {
        return 0.0;
    }
    let deadband_mm = VC_RENEWAL_CAM_DIST_OFS_SCALED * VC_RENEWAL_CAM_POS_SCALE_MM;
    let lim_gain = accel_xz * VC_RENEWAL_CAM_LIM_GAIN_FACTOR;
    let denom = lim_gain * dt;
    if !denom.is_finite() || denom <= f32::MIN_POSITIVE {
        return deadband_mm;
    }
    let half_ulp = f32_half_ulp(eye_mm.x.abs().max(eye_mm.z.abs()));
    let ulp_stall_mm = (VC_RENEWAL_CAM_POS_SCALE_MM * half_ulp) / denom;
    if ulp_stall_mm.is_finite() {
        deadband_mm + ulp_stall_mm
    } else {
        deadband_mm
    }
}

/// Normalizes `angle` (radians) into `[-PI, PI)` (`SLUS_202.28` `shAngleRegulate` `0x0016e970`).
#[inline]
pub fn sh_angle_regulate(mut angle: f32) -> f32 {
    if !angle.is_finite() {
        return 0.0;
    }
    while angle < -PI {
        angle += TAU;
    }
    while angle >= PI {
        angle -= TAU;
    }
    angle
}

/// Converts projection focal distance `scr_z` into vertical FOV in radians without
/// artificial clamps (`2 * atan2(256.0, scr_z)`).
///
/// Matches retail `sh2pc.exe` `FUN_0045b2a0` (`0x0045b2a0`, `sh2pc_00450000.c:8022-8023`):
/// `fVar8 = FUN_00401a20(0x43800000 /* 256.0f */, scr_z)` -> `fov_y = fVar8 + fVar8`
/// (`59.49°` at `scr_z = 448.0`), falling back to `448.0` only when `scr_z <= 0.0`
/// (`SLUS_202.28` `vcSetProjectionValue` `0x0019db80`).
#[inline]
pub fn fov_y_from_ps2_projection_unclamped(scr_z: f32) -> f32 {
    let safe_z = if scr_z > 0.0 {
        scr_z
    } else {
        PS2_DEFAULT_PROJECTION_SCR_Z
    };
    2.0 * PC_PROJECTION_HALF_HEIGHT_PX.atan2(safe_z)
}

/// Computes `(scr_half_ang_wx, scr_half_ang_wy)` in radians (`SLUS_202.28` `vcPreSetDataInVC_WORK`
/// `0x00196be0` & `vcChangeProjectionValue` `0x0019dc50`).
///
/// Formula: `shAtan2(scr_z, scr_dim) / 2.0` = `scr_dim.atan2(scr_z) * 0.5`.
#[inline]
pub fn compute_screen_half_angles(scr_z: f32) -> (f32, f32) {
    let safe_z = if scr_z > 0.0 {
        scr_z
    } else {
        PS2_DEFAULT_PROJECTION_SCR_Z
    };
    let half_wx = PS2_SCREEN_WIDTH_PX.atan2(safe_z) * 0.5;
    let half_wy = PS2_SCREEN_HEIGHT_PX.atan2(safe_z) * 0.5;
    (half_wx, half_wy)
}

/// Piecewise-linear integer table interpolation (`SLUS_202.28` `vwOresenHokan` `0x0019ed10`).
pub fn vw_oresen_hokan(table: &[i32], value: i32, min_val: i32, max_val: i32) -> i32 {
    if table.is_empty() {
        return 0;
    }
    let last_idx = (table.len() - 1) as i32;
    if last_idx <= 0 || value < min_val {
        return table[0];
    }
    if value >= max_val {
        return table[last_idx as usize];
    }
    let step = (max_val - min_val) / last_idx;
    if step <= 0 {
        return table[0];
    }
    let offset = value - min_val;
    let seg = offset / step;
    if seg >= last_idx {
        return table[last_idx as usize];
    }
    if seg < 0 {
        return table[0];
    }
    let rem = offset % step;
    let idx = seg as usize;
    (rem * table[idx + 1] + table[idx] * (step - rem)) / step
}

/// Caps the component of `vel` along `ang_y` to `lim_len` (`SLUS_202.28` `vwLimitOverLimVector` `0x0019e840`).
pub fn vw_limit_over_lim_vector(lim_len: f32, ang_y: f32, vel: &mut Vec3) {
    let (s, c) = ang_y.sin_cos();
    let over = (vel.z * c + vel.x * s) - lim_len;
    if over > 0.0 {
        vel.x -= over * s;
        vel.z -= over * c;
    }
}

/// Dampens the lateral (perpendicular to `ang_y`) component of `vel` (`SLUS_202.28`
/// `vwDecreaseSideOfVector` `0x0019e8e0`).
pub fn vw_decrease_side_of_vector(dec_val: f32, lim_side: f32, ang_y: f32, vel: &mut Vec3) {
    let side_ang = ang_y + FRAC_PI_2;
    let (s, c) = side_ang.sin_cos();
    let cur_side = vel.x * s + vel.z * c;
    let clamped = cur_side.clamp(-lim_side, lim_side);
    let new_side = if clamped > dec_val {
        clamped - dec_val
    } else if clamped < -dec_val {
        clamped + dec_val
    } else {
        0.0
    };
    let delta = new_side - cur_side;
    vel.x += delta * s;
    vel.z += delta * c;
}

/// Velocity-bounded XZ acceleration toward `tgt_pos` (`SLUS_202.28` `vwRenewalXZVelocityToTargetPos`
/// `0x0019e640`).
///
/// Units: `cur_pos` and `tgt_pos` in caller-scaled units (in `vcRenewalCamData`, both `SLUS_202.28`
/// `0x0019c8d4..0x0019c908` and retail `sh2pc.exe` `0x0051c100` pass `pos / 500.0`, turning
/// `dist_ofs = 0.1` into a `50.0` mm deadband and yielding an `800.0` mm braking onset for
/// `CAM_MV_PRM_NRML`); `vel` in mm/s; `accel`, `side_dec` in mm/s²; `max_spd` in mm/s; `dt` in seconds.
#[allow(clippy::too_many_arguments)]
pub fn vw_renewal_xz_velocity_to_target_pos(
    dist_ofs: f32,
    accel: f32,
    max_spd: f32,
    lim_gain: f32,
    side_dec: f32,
    vel: &mut Vec3,
    cur_pos: Vec3,
    tgt_pos: Vec3,
    dt: f32,
) {
    let dx = tgt_pos.x - cur_pos.x;
    let dz = tgt_pos.z - cur_pos.z;
    let to_tgt_ang = dx.atan2(dz);
    let (s, c) = to_tgt_ang.sin_cos();

    vel.x += accel * dt * s;
    vel.z += accel * dt * c;

    let spd = vel.x.hypot(vel.z);
    if spd > max_spd && spd > 0.0 {
        let vel_ang = vel.x.atan2(vel.z);
        let (vs, vc) = vel_ang.sin_cos();
        let excess = spd - max_spd;
        vel.x -= excess * vs;
        vel.z -= excess * vc;
    }

    let dist = dx.hypot(dz);
    let lim_len = (lim_gain * (dist - dist_ofs)).max(0.0);
    vw_limit_over_lim_vector(lim_len, to_tgt_ang, vel);
    vw_decrease_side_of_vector(side_dec * dt, lim_len * 0.5, to_tgt_ang, vel);
}

/// Velocity-bounded 1D scalar kinematics (`SLUS_202.28` `vwRetNewVelocityToTargetVal` `0x0019ea30`).
pub fn vw_ret_new_velocity_to_target_val(
    now_spd: f32,
    now_val: f32,
    tgt_val: f32,
    accel: f32,
    max_spd: f32,
    lim_gain: f32,
    dt: f32,
) -> f32 {
    let diff = tgt_val - now_val;
    let next_spd = if diff >= 0.0 {
        now_spd + accel * dt
    } else {
        now_spd - accel * dt
    };
    let clamped = next_spd.clamp(-max_spd, max_spd);
    let lim = lim_gain * diff.abs();
    if diff >= 0.0 {
        clamped.min(lim)
    } else {
        clamped.max(-lim)
    }
}

/// Velocity-bounded angular speed toward `tgt_ang` (`SLUS_202.28` `vwRetNewAngSpdToTargetAng` `0x0019eb40`).
///
/// Wraps angular difference via `shAngleRegulate` and normalizes by `PI` before delegating to
/// `vwRetNewVelocityToTargetVal`.
pub fn vw_ret_new_ang_spd_to_target_ang(
    now_spd: f32,
    now_ang: f32,
    tgt_ang: f32,
    accel: f32,
    max_spd: f32,
    lim_gain: f32,
    dt: f32,
) -> f32 {
    let diff = sh_angle_regulate(tgt_ang - now_ang);
    vw_ret_new_velocity_to_target_val(now_spd, 0.0, diff / PI, accel, max_spd, lim_gain, dt)
}
