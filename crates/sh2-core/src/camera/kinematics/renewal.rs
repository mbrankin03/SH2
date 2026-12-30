//! Camera kinematic renewal, angular offset clamping, and YXZ matrix transforms (`view/vc_main.c` & `view/vw_calc.c`).

use crate::types::camera::{CameraMoveParam, CameraWatchParam};
use glam::{Mat3, Vec3};
use sh2_assets::formats::cam::{
    CamMovementParams, CamMovementType, RoadRecord, VC_RD_CAM_LIKE_SETTLE_F,
};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_6};

use super::{
    sh_angle_regulate, vw_renewal_xz_velocity_to_target_pos, vw_ret_new_ang_spd_to_target_ang,
    vw_ret_new_velocity_to_target_val, CAM_MV_PRM_NRML, CAM_MV_PRM_ON_BOAT, CAM_MV_PRM_OUTDOOR,
    ROLL_ANG_ACCEL_AND_MAX_SPD, ROLL_ANG_LIM_GAIN, SELF_VIEW_WATCH_MV_PRM,
    UNRESTRICTED_YAW_LIMIT_RAD, VC_RENEWAL_CAM_DIST_OFS_SCALED, VC_RENEWAL_CAM_LIM_GAIN_FACTOR,
    VC_RENEWAL_CAM_POS_SCALE_MM, VC_RENEWAL_CAM_SIDE_DEC, WATCH_MV_PRM_NRML, WATCH_MV_PRM_ON_BOAT,
    WATCH_MV_PRM_OUTDOOR,
};

/// Resolves active watch and camera movement parameter profiles (`SLUS_202.28`
/// `vcGetUseWatchAndCamMvParam` `0x0019c4b0`, `vc_main.c:3333-3399`).
///
/// Treats `stage_id == 5` (`Stage_Data::glb_crd == 5`, Observation Deck `ob01`) as outdoor
/// alongside `BgIsOut() != 0` (`vc_main.c:3342, 3357, 3377`: `(BgIsOut() == 0) && (*(int *)(_stage + 0x24) != 5)`).
#[allow(clippy::too_many_arguments)]
pub fn vc_get_use_watch_and_cam_mv_param(
    self_view_rate: f32,
    far_watch_rate: f32,
    is_outdoor: bool,
    stage_id: i32,
    is_on_boat: bool,
    chara_mv_spd: f32,
    user_watch_override: Option<CameraWatchParam>,
    user_cam_override: Option<CameraMoveParam>,
) -> (CameraWatchParam, CameraMoveParam) {
    let effective_outdoor = is_outdoor || stage_id == 5;
    let watch_prm = if let Some(user_w) = user_watch_override {
        user_w
    } else {
        let base = if !effective_outdoor {
            WATCH_MV_PRM_NRML
        } else if !is_on_boat {
            WATCH_MV_PRM_OUTDOOR
        } else {
            WATCH_MV_PRM_ON_BOAT
        };
        let mut w = CameraWatchParam {
            ang_accel_x: base.ang_accel_x
                + self_view_rate * (SELF_VIEW_WATCH_MV_PRM.ang_accel_x - base.ang_accel_x),
            ang_accel_y: base.ang_accel_y
                + self_view_rate * (SELF_VIEW_WATCH_MV_PRM.ang_accel_y - base.ang_accel_y),
            max_ang_spd_x: base.max_ang_spd_x
                + self_view_rate * (SELF_VIEW_WATCH_MV_PRM.max_ang_spd_x - base.max_ang_spd_x),
            max_ang_spd_y: base.max_ang_spd_y
                + self_view_rate * (SELF_VIEW_WATCH_MV_PRM.max_ang_spd_y - base.max_ang_spd_y),
        };
        if !effective_outdoor {
            w.ang_accel_x += base.ang_accel_x * far_watch_rate * 0.5;
            w.ang_accel_y += base.ang_accel_y * far_watch_rate * 0.5;
            w.max_ang_spd_x += base.max_ang_spd_x * far_watch_rate * 0.5;
            w.max_ang_spd_y += base.max_ang_spd_y * far_watch_rate * 0.5;
        }
        // Both `SLUS_202.28` `vcGetUseWatchAndCamMvParam` (`0x0019c4b0`, `vc_main.c:3363-3370`)
        // and retail `sh2pc.exe` `FUN_0051bf00` (`0x0051bf00`, `sh2pc_00510000.c:8781-8790`)
        // clamp `vcWork.chara_mv_spd` (`+0x1d0` / `+0x18c`, populated in PS2 world `mm/s` by
        // `vcPreSetCharaDataForCamera` `0x0026f780` `vc_play.c:34-35` and `sh2pc.exe`
        // `sh2pc_00520000.c:958-961`) directly to `[0.0, 2.0]` rad/s^2.
        w.ang_accel_y += chara_mv_spd.clamp(0.0, 2.0);
        w
    };

    let cam_prm = if let Some(user_c) = user_cam_override {
        user_c
    } else {
        let (base, scale) = if !effective_outdoor {
            (CAM_MV_PRM_NRML, far_watch_rate + 1.0)
        } else if !is_on_boat {
            (CAM_MV_PRM_OUTDOOR, 1.0)
        } else {
            (CAM_MV_PRM_ON_BOAT, 1.0)
        };
        CameraMoveParam {
            accel_xz: base.accel_xz * scale,
            accel_y: base.accel_y * scale,
            max_spd_xz: base.max_spd_xz * scale,
            max_spd_y: base.max_spd_y * scale,
        }
    };

    (watch_prm, cam_prm)
}

/// Integrates camera position toward `cam_tgt_pos` using velocity-bounded XZ/Y kinematics
/// (`SLUS_202.28` `vcRenewalCamData` `0x0019c840`, `view/vc_main.c:3404-3450`; retail
/// `sh2pc.exe` `FUN_0051c100` `0x0051c100`, `sh2pc_00510000.c:8822-8988`).
///
/// Prototype-vs-retail drift (`SH2-260`, `SH2-273`): `SLUS_202.28` (`0x0019c840`,
/// `vc_main.c:3421-3424`) scales both XZ and Y by `/ 500.0` (`* 0.002`) before calling
/// `vwRetNewVelocityToTargetVal`, yielding smooth proportional braking inside `333 mm`
/// (`lim = accel_y * |dy| / 500.0`, while still reaching full `max_spd_y` for `|dy| >= 333 mm`
/// on steep stairwells like `ps09`). Retail `sh2pc.exe` (`0x0051c3d6`) omitted `* 0.002` on Y,
/// which leaves `lim` 500x too large and causes vertical overshoot/bounce on `ob01` Slot #1
/// (`mv_y_type = 2`) direction reversals. We use `SLUS_202.28` `/ 500.0` Y braking alongside
/// `sh2pc.exe`'s per-axis zero-crossing clamp (with velocity zeroing on snap) for bounce-free
/// 1:1 PS2 tracking.
pub fn vc_renewal_cam_data(
    cam_pos: &mut Vec3,
    cam_tgt_pos: Vec3,
    cam_velo: &mut Vec3,
    cam_mv_ang_y: &mut f32,
    prm: &CameraMoveParam,
    warp: bool,
    dt: f32,
) {
    if warp {
        *cam_mv_ang_y = (cam_tgt_pos.x - cam_pos.x).atan2(cam_tgt_pos.z - cam_pos.z);
        *cam_pos = cam_tgt_pos;
        *cam_velo = Vec3::ZERO;
        return;
    }

    let prev_delta = cam_tgt_pos - *cam_pos;
    // `SLUS_202.28` `vcRenewalCamData` (`0x0019c840`, `vc_main.c:3419-3424`):
    // scale both XZ and Y by `/ 500.0` (`* 0.002`) for `vwRenewalXZVelocityToTargetPos` and
    // `vwRetNewVelocityToTargetVal`.
    let scaled_cur = *cam_pos / VC_RENEWAL_CAM_POS_SCALE_MM;
    let scaled_tgt = cam_tgt_pos / VC_RENEWAL_CAM_POS_SCALE_MM;
    vw_renewal_xz_velocity_to_target_pos(
        VC_RENEWAL_CAM_DIST_OFS_SCALED,
        prm.accel_xz,
        prm.max_spd_xz,
        prm.accel_xz * VC_RENEWAL_CAM_LIM_GAIN_FACTOR,
        VC_RENEWAL_CAM_SIDE_DEC,
        cam_velo,
        scaled_cur,
        scaled_tgt,
        dt,
    );
    cam_velo.y = vw_ret_new_velocity_to_target_val(
        cam_velo.y,
        scaled_cur.y,
        scaled_tgt.y,
        prm.accel_y,
        prm.max_spd_y,
        prm.accel_y,
        dt,
    );
    *cam_mv_ang_y = cam_velo.x.atan2(cam_velo.z);
    *cam_pos += *cam_velo * dt;

    // Retail `sh2pc.exe` (`0x0051c100`) per-axis zero-crossing clamp to prevent overshoot.
    let next_delta = cam_tgt_pos - *cam_pos;
    if (next_delta.x < 0.0 && prev_delta.x >= 0.0) || (next_delta.x >= 0.0 && prev_delta.x < 0.0) {
        cam_pos.x = cam_tgt_pos.x;
        cam_velo.x = 0.0;
    }
    if (next_delta.y < 0.0 && prev_delta.y >= 0.0) || (next_delta.y >= 0.0 && prev_delta.y < 0.0) {
        cam_pos.y = cam_tgt_pos.y;
        cam_velo.y = 0.0;
    }
    if (next_delta.z < 0.0 && prev_delta.z >= 0.0) || (next_delta.z >= 0.0 && prev_delta.z < 0.0) {
        cam_pos.z = cam_tgt_pos.z;
        cam_velo.z = 0.0;
    }
}

/// Integrates offset camera Euler angles `(pitch_x, yaw_y, roll_z)` toward `tgt_ofs_ang`
/// (`SLUS_202.28` `vcAdjCamOfsAngByOfsAngSpd` `0x0019d440`).
pub fn vc_adj_cam_ofs_ang_by_ofs_ang_spd(
    ofs_ang: &mut Vec3,
    ofs_ang_spd: &mut Vec3,
    tgt_ofs_ang: Vec3,
    prm: &CameraWatchParam,
    dt: f32,
) {
    ofs_ang_spd.x = vw_ret_new_ang_spd_to_target_ang(
        ofs_ang_spd.x,
        ofs_ang.x,
        tgt_ofs_ang.x,
        prm.ang_accel_x,
        prm.max_ang_spd_x,
        prm.ang_accel_x * 8.0,
        dt,
    );
    ofs_ang_spd.y = vw_ret_new_ang_spd_to_target_ang(
        ofs_ang_spd.y,
        ofs_ang.y,
        tgt_ofs_ang.y,
        prm.ang_accel_y,
        prm.max_ang_spd_y,
        prm.ang_accel_y * 3.0,
        dt,
    );
    ofs_ang_spd.z = vw_ret_new_ang_spd_to_target_ang(
        ofs_ang_spd.z,
        ofs_ang.z,
        tgt_ofs_ang.z,
        ROLL_ANG_ACCEL_AND_MAX_SPD,
        ROLL_ANG_ACCEL_AND_MAX_SPD,
        ROLL_ANG_LIM_GAIN,
        dt,
    );
    *ofs_ang += *ofs_ang_spd * dt;
}

/// Adjusts offset camera pitch (`ofs_ang.x`) and yaw (`ofs_ang.y`) so the character's bottom and
/// top bounds remain inside the screen frustum (`SLUS_202.28` `vcAdjCamOfsAngByCharaInScreen` `0x0019d240`).
///
/// Includes both horizontal `scr_half_ang_wx` framing (yaw) and vertical `scr_half_ang_wy` framing
/// (pitch clamped to `±FRAC_PI_6` = ±30°).
pub fn vc_adj_cam_ofs_ang_by_chara_in_screen(
    ofs_ang: &mut Vec3,
    btm_ang: Vec3,
    top_ang: Vec3,
    scr_half_ang_wx: f32,
    scr_half_ang_wy: f32,
) {
    let dyaw = sh_angle_regulate(top_ang.y - ofs_ang.y);
    let dpitch_btm = sh_angle_regulate(btm_ang.x - ofs_ang.x);
    let dpitch_top = sh_angle_regulate(top_ang.x - ofs_ang.x);

    let adj_y = if dyaw > scr_half_ang_wx {
        sh_angle_regulate(dyaw - scr_half_ang_wx)
    } else if dyaw < -scr_half_ang_wx {
        sh_angle_regulate(dyaw + scr_half_ang_wx)
    } else {
        0.0
    };

    let mut adj_x = if dpitch_btm < -scr_half_ang_wy {
        dpitch_btm + scr_half_ang_wy
    } else {
        0.0
    };
    if dpitch_top - adj_x > scr_half_ang_wy {
        adj_x += (dpitch_top - adj_x) - scr_half_ang_wy;
    }
    adj_x = adj_x.clamp(-FRAC_PI_6, FRAC_PI_6);

    ofs_ang.y += adj_y;
    ofs_ang.x += adj_x;
}

/// Forcibly clamps camera yaw within `[lr_lim_ang_y, rr_lim_ang_y]` for `Settle` or
/// `VC_RD_CAM_LIKE_SETTLE_F` `Chase` roads (`SLUS_202.28` `vcCorrectCamMatAngForcibly` `0x002527d0`).
pub fn vc_correct_cam_mat_ang_forcibly(ang: &mut Vec3, rec: &RoadRecord) {
    let settle_or_like_settle = rec.cam_mv_type == CamMovementType::Settle
        || (rec.cam_mv_type == CamMovementType::Chase
            && (rec.flags & VC_RD_CAM_LIKE_SETTLE_F) != 0);
    if !settle_or_like_settle {
        return;
    }
    let (lr_lim, rr_lim) = match rec.params {
        CamMovementParams::Chase(ref chs) => (chs.lr_lim_ang_y, chs.rr_lim_ang_y),
        CamMovementParams::Settle(ref stl) => (stl.lr_lim_ang_y, stl.rr_lim_ang_y),
        _ => (-UNRESTRICTED_YAW_LIMIT_RAD, UNRESTRICTED_YAW_LIMIT_RAD),
    };
    if lr_lim == -UNRESTRICTED_YAW_LIMIT_RAD && rr_lim == UNRESTRICTED_YAW_LIMIT_RAD {
        return;
    }
    let ofs_lr = sh_angle_regulate(ang.y - lr_lim);
    let ofs_rr = sh_angle_regulate(ang.y - rr_lim);
    if ofs_lr < 0.0 || ofs_rr > 0.0 {
        if ofs_lr.abs() < ofs_rr.abs() {
            ang.y = sh_angle_regulate(lr_lim);
        } else {
            ang.y = sh_angle_regulate(rr_lim);
        }
    } else {
        ang.y = sh_angle_regulate(ang.y);
    }
}

/// Builds the PS2 YXZ rotation matrix `Ry(ang.y) * Rx(ang.x) * Rz(ang.z)`
/// (`SLUS_202.28` `vwRotMatrixYXZ` `0x0019edf0`).
#[inline]
pub fn vw_rot_matrix_yxz(ang: Vec3) -> Mat3 {
    Mat3::from_rotation_y(ang.y) * Mat3::from_rotation_x(ang.x) * Mat3::from_rotation_z(ang.z)
}

/// Extracts PS2 YXZ Euler angles `(pitch_x, yaw_y, roll_z)` in radians from a rotation matrix
/// (`SLUS_202.28` `vwMatrixToAngleYXZ` `0x0019ee60`).
pub fn vw_matrix_to_angle_yxz(mat: Mat3) -> Vec3 {
    // Column 2 is forward `M * (0, 0, 1) = (cos(x)*sin(y), -sin(x), cos(x)*cos(y))`.
    let col0 = mat.x_axis;
    let col1 = mat.y_axis;
    let col2 = mat.z_axis;

    let pitch_x = (-col2.y).atan2(col2.x.hypot(col2.z));
    let (yaw_y, roll_z) = if (pitch_x - FRAC_PI_2).abs() <= 1e-6 {
        (col1.x.atan2(col1.z), 0.0)
    } else if (pitch_x + FRAC_PI_2).abs() <= 1e-6 {
        ((-col1.x).atan2(-col1.z), 0.0)
    } else {
        (col2.x.atan2(col2.z), col0.y.atan2(col1.y))
    };
    Vec3::new(pitch_x, yaw_y, roll_z)
}

/// Updates `base_cam_ang` to `new_base_ang` while re-expressing `ofs_cam_ang` so world camera
/// orientation `R_YXZ(base) * R_YXZ(ofs)` remains continuous (`SLUS_202.28`
/// `vcRenewalBaseCamAngAndAdjustOfsCamAng` `0x0019cfa0`).
pub fn vc_renewal_base_cam_ang_and_adjust_ofs_cam_ang(
    base_cam_ang: &mut Vec3,
    ofs_cam_ang: &mut Vec3,
    new_base_ang: Vec3,
) {
    let old_base_mat = vw_rot_matrix_yxz(*base_cam_ang);
    let new_base_mat_t = vw_rot_matrix_yxz(new_base_ang).transpose();
    let ofs_mat = vw_rot_matrix_yxz(*ofs_cam_ang);
    let new_ofs_mat = (new_base_mat_t * old_base_mat) * ofs_mat;
    *ofs_cam_ang = vw_matrix_to_angle_yxz(new_ofs_mat);
    *base_cam_ang = new_base_ang;
}

/// Computes the target offset Euler angles `(pitch_x, yaw_y, watch_tgt_ang_z)` in the transposed
/// base camera frame `base_mat_t` (`SLUS_202.28` `vcMakeOfsCamTgtAng` `0x0019d0f0`).
#[inline]
pub fn vc_make_ofs_cam_tgt_ang(
    base_mat_t: Mat3,
    watch_tgt_pos: Vec3,
    cam_pos: Vec3,
    watch_tgt_ang_z: f32,
) -> Vec3 {
    let local_vec = base_mat_t * (watch_tgt_pos - cam_pos);
    let mut ang = vw_vector_to_angle(local_vec);
    ang.z = watch_tgt_ang_z;
    ang
}

/// Computes character bottom and top target angles in the transposed base camera frame
/// `base_mat_t` (`SLUS_202.28` `vcMakeOfsCam2CharaBottomAndTopAngByBaseMatT` `0x0019d160`).
#[inline]
pub fn vc_make_ofs_cam_2_chara_bottom_and_top_ang_by_base_mat_t(
    chara_btm_y: f32,
    chara_top_y: f32,
    base_mat_t: Mat3,
    cam_pos: Vec3,
    chara_pos: Vec3,
) -> (Vec3, Vec3) {
    let btm_world = Vec3::new(
        chara_pos.x - cam_pos.x,
        chara_btm_y - cam_pos.y,
        chara_pos.z - cam_pos.z,
    );
    let top_world = Vec3::new(
        chara_pos.x - cam_pos.x,
        chara_top_y - cam_pos.y,
        chara_pos.z - cam_pos.z,
    );
    (
        vw_vector_to_angle(base_mat_t * btm_world),
        vw_vector_to_angle(base_mat_t * top_world),
    )
}

/// Composes final camera rotation matrix `R_YXZ(base_ang) * R_YXZ(ofs_ang)` and extracts its
/// YXZ Euler angles (`SLUS_202.28` `vcMakeCamMatAndCamAngByBaseAngAndOfsAng` `0x0019d560`).
#[inline]
pub fn vc_make_cam_mat_and_cam_ang_by_base_ang_and_ofs_ang(
    base_ang: Vec3,
    ofs_ang: Vec3,
) -> (Mat3, Vec3) {
    let cam_mat = vw_rot_matrix_yxz(base_ang) * vw_rot_matrix_yxz(ofs_ang);
    let cam_ang = vw_matrix_to_angle_yxz(cam_mat);
    (cam_mat, cam_ang)
}

/// Converts a world-space direction vector into PS2 `(pitch_x, yaw_y, 0.0)` angles in radians
/// (`SLUS_202.28` `vwVectorToAngle` `0x0019ec70`).
#[inline]
pub fn vw_vector_to_angle(v: Vec3) -> Vec3 {
    let r_xz = v.x.hypot(v.z);
    let pitch_x = (-v.y).atan2(r_xz);
    let yaw_y = v.x.atan2(v.z);
    Vec3::new(pitch_x, yaw_y, 0.0)
}

/// Converts PS2 `(pitch_x, yaw_y)` angles and `length` into a world-space vector
/// (`SLUS_202.28` `vwAngleToVector` `0x0019ebd0`).
#[inline]
pub fn vw_angle_to_vector(length: f32, ang: Vec3) -> Vec3 {
    let horiz = length * ang.x.cos();
    Vec3::new(
        horiz * ang.y.sin(),
        -length * ang.x.sin(),
        horiz * ang.y.cos(),
    )
}

/// Determines whether camera motion between the previous and current frame was smooth
/// (`SLUS_202.28` `vcRetSmoothCamMvF` `0x00196360`).
///
/// Returns `false` (cut/jump) when per-frame position delta exceeds `100.0` mm, pitch delta
/// exceeds `0.34906584` rad (`20°`), or pitch-cosine-weighted yaw delta exceeds `0.5235988` rad (`30°`).
pub fn vc_ret_smooth_cam_mv_f(
    prev_pos: Vec3,
    cur_pos: Vec3,
    prev_ang: Vec3,
    cur_ang: Vec3,
    delta_frames: f32,
) -> bool {
    let df = delta_frames.clamp(1.0, 4.0).trunc().max(1.0);
    let pos_per_frame = (cur_pos - prev_pos).length() / df;
    if pos_per_frame > 100.0 {
        return false;
    }
    let pitch_per_frame = (cur_ang.x - prev_ang.x).abs() / df;
    if pitch_per_frame > 0.349_065_84 {
        return false;
    }
    let dyaw = sh_angle_regulate(cur_ang.y - prev_ang.y).abs();
    let yaw_per_frame = (dyaw / df) * cur_ang.x.cos();
    yaw_per_frame <= FRAC_PI_6
}
