//! Watch-target renewal (`vcAutoRenewalWatchTgtPosAndAngZ` `0x00198ba0`), angular renewal
//! (`vcRenewalCamMatAng` `0x0019c9d0`), and view-system matrix export (`vcSetDataToVwSystem` `0x0019d650`).

use glam::{Mat4, Vec3};
use sh2_assets::formats::cam::{RoadRecord, VC_RD_LIM_UP_FAR_VIEW_F};

use crate::types::camera::CameraWatchParam;

use super::super::{
    chase, fixed_angle, kinematics, noise, self_view, CameraMovementType, Ps2CameraController,
    PS2_DEFAULT_PROJECTION_Z,
};

/// Inputs to steps 8–10 of `vcExecCamera` (`vc_main.c:432-439`).
pub(super) struct WatchAndMatrixInput<'a> {
    pub rec: &'a RoadRecord,
    pub active_mv_type: CameraMovementType,
    pub cam_pos: Vec3,
    pub player_pos: Vec3,
    pub player_yaw: f32,
    pub neck_ang_x: f32,
    pub neck_ang_y: f32,
    pub chara_bottom_y: f32,
    pub chara_top_y: f32,
    pub chara_center_y: f32,
    pub chara_mv_spd: f32,
    pub far_watch_rate: f32,
    pub sv_eff_rate: f32,
    pub chara_in_screen_check: bool,
    pub warp_watch: bool,
    pub effective_projection: f32,
    pub scr_half_wx: f32,
    pub scr_half_wy: f32,
    pub watch_prm: CameraWatchParam,
    pub dt: f32,
}

impl Ps2CameraController {
    /// Evaluates steps 8–10 of `vcExecCamera` (`0x00195f90`, `vc_main.c:432-439`), returning
    /// `(look_target, up, fov_y)`.
    pub(super) fn evaluate_watch_and_matrix(
        &mut self,
        inp: &WatchAndMatrixInput<'_>,
    ) -> (Vec3, Vec3, f32) {
        let rec = inp.rec;
        let active_mv_type = inp.active_mv_type;
        let cam_pos = inp.cam_pos;
        let player_pos = inp.player_pos;
        let player_yaw = inp.player_yaw;

        // 8. Watch target & roll renewal (`vcAutoRenewalWatchTgtPosAndAngZ` `0x00198ba0`, `vc_main.c:432-437`)
        //    BEFORE `vcRenewalCamMatAng`.
        let nearest_item_pair = self
            .nearest_item
            .center_y
            .map(|cy| (self.nearest_item.dist_mm, cy));
        let mut watch_tgt = if active_mv_type == CameraMovementType::SelfView {
            self.raw_state.watch_tgt_ang_z = 0.0;
            self_view::make_far_watch_tgt_pos(&self_view::FarWatchInput {
                stage_id: self.stage_id,
                area_size_type: rec.area_size_type,
                on_boat: self.on_boat,
                cam_pos,
                chara_pos: player_pos,
                chara_yaw: player_yaw,
                chara_center_y: inp.chara_center_y,
                neck_ang_x: inp.neck_ang_x,
                neck_ang_y: inp.neck_ang_y,
                nearest_enemy: self.nearest_enemy,
                nearest_item: nearest_item_pair,
            })
        } else {
            // `vcMakeNormalWatchTgtPos` (`0x00198d80`, `vc_main.c:1939`) resets `watch_tgt_ang_z = 0.0`.
            self.raw_state.watch_tgt_ang_z = 0.0;
            let mut normal_tgt = if active_mv_type == CameraMovementType::FixedAngle {
                fixed_angle::vc_make_fix_ang_watch_tgt_pos(
                    rec,
                    cam_pos,
                    &self.raw_state.fix_cam_mng,
                )
            } else {
                chase::vc_make_normal_watch_tgt_pos(
                    rec,
                    cam_pos,
                    player_pos,
                    inp.chara_bottom_y,
                    player_yaw,
                    self.stage_id,
                    self.on_boat,
                )
            };
            if inp.far_watch_rate != 0.0 {
                let far_tgt = self_view::make_far_watch_tgt_pos(&self_view::FarWatchInput {
                    stage_id: self.stage_id,
                    area_size_type: rec.area_size_type,
                    on_boat: self.on_boat,
                    cam_pos,
                    chara_pos: player_pos,
                    chara_yaw: player_yaw,
                    chara_center_y: inp.chara_center_y,
                    neck_ang_x: inp.neck_ang_x,
                    neck_ang_y: inp.neck_ang_y,
                    nearest_enemy: self.nearest_enemy,
                    nearest_item: nearest_item_pair,
                });
                normal_tgt = normal_tgt.lerp(far_tgt, inp.far_watch_rate);
            }
            normal_tgt
        };

        if inp.sv_eff_rate > 0.0 {
            let (mixed_tgt, mixed_ang_z) = self_view::mix_self_view_effect_to_watch_tgt_pos(
                inp.sv_eff_rate,
                watch_tgt,
                self.raw_state.watch_tgt_ang_z,
                cam_pos,
                player_yaw,
                [inp.neck_ang_x, player_yaw + inp.neck_ang_y, 0.0],
                0,
                self.nearest_enemy.is_some(),
            );
            watch_tgt = mixed_tgt;
            self.raw_state.watch_tgt_ang_z = mixed_ang_z;
        }

        if watch_tgt.y > self.raw_state.watch_tgt_max_y {
            watch_tgt.y = self.raw_state.watch_tgt_max_y;
        }
        if (rec.flags & VC_RD_LIM_UP_FAR_VIEW_F) != 0
            && (rec.cam_mv_type == CameraMovementType::Chase
                || active_mv_type == CameraMovementType::SelfView)
        {
            watch_tgt = self_view::adjust_watch_y_limit_high_when_far_view(
                watch_tgt,
                cam_pos,
                inp.effective_projection,
                PS2_DEFAULT_PROJECTION_Z,
                self.stage_id,
            );
        }
        self.raw_state.watch_tgt_pos = [watch_tgt.x, watch_tgt.y, watch_tgt.z, 1.0];

        // 9. Base & offset angular renewal (`vcRenewalCamMatAng` `0x0019c9d0`, `vc_main.c:438`).
        let mut base_ang = Vec3::new(
            self.raw_state.base_cam_ang[0],
            self.raw_state.base_cam_ang[1],
            self.raw_state.base_cam_ang[2],
        );
        let mut ofs_ang = Vec3::new(
            self.raw_state.ofs_cam_ang[0],
            self.raw_state.ofs_cam_ang[1],
            self.raw_state.ofs_cam_ang[2],
        );
        let new_base_ang = if active_mv_type == CameraMovementType::Settle {
            chase::vc_make_new_base_cam_ang(
                rec,
                cam_pos,
                watch_tgt,
                base_ang,
                inp.chara_mv_spd,
                false,
                inp.warp_watch,
                inp.dt,
            )
        } else {
            Vec3::ZERO
        };
        self.raw_state.old_base_cam_ang = self.raw_state.base_cam_ang;
        if new_base_ang != base_ang {
            kinematics::vc_renewal_base_cam_ang_and_adjust_ofs_cam_ang(
                &mut base_ang,
                &mut ofs_ang,
                new_base_ang,
            );
        }
        self.raw_state.base_cam_ang = [base_ang.x, base_ang.y, base_ang.z, 0.0];

        let base_mat_t = kinematics::vw_rot_matrix_yxz(base_ang).transpose();
        let mut tgt_ofs_ang = kinematics::vc_make_ofs_cam_tgt_ang(
            base_mat_t,
            watch_tgt,
            cam_pos,
            self.raw_state.watch_tgt_ang_z,
        );

        // Character-in-screen framing (`vcSetFlagsByCamMvType` `0x00196aa0`: enabled only when
        // `far_watch_rate == 0.0` and `active_mv_type` is `Chase | Settle | LocusCircle`).
        if inp.chara_in_screen_check {
            let (btm_ofs, top_ofs) =
                kinematics::vc_make_ofs_cam_2_chara_bottom_and_top_ang_by_base_mat_t(
                    inp.chara_bottom_y + rec.trace_btm_hy,
                    inp.chara_top_y,
                    base_mat_t,
                    cam_pos,
                    player_pos,
                );
            kinematics::vc_adj_cam_ofs_ang_by_chara_in_screen(
                &mut tgt_ofs_ang,
                btm_ofs,
                top_ofs,
                inp.scr_half_wx,
                inp.scr_half_wy,
            );
        }

        let mut ofs_ang_spd = Vec3::new(
            self.raw_state.ofs_cam_ang_spd[0],
            self.raw_state.ofs_cam_ang_spd[1],
            self.raw_state.ofs_cam_ang_spd[2],
        );
        if inp.warp_watch {
            ofs_ang = tgt_ofs_ang;
            ofs_ang_spd = Vec3::ZERO;
        } else {
            kinematics::vc_adj_cam_ofs_ang_by_ofs_ang_spd(
                &mut ofs_ang,
                &mut ofs_ang_spd,
                tgt_ofs_ang,
                &inp.watch_prm,
                inp.dt,
            );
        }
        if active_mv_type == rec.cam_mv_type {
            kinematics::vc_correct_cam_mat_ang_forcibly(&mut ofs_ang, rec);
        }
        let (cam_rot_mat, final_ang) =
            kinematics::vc_make_cam_mat_and_cam_ang_by_base_ang_and_ofs_ang(base_ang, ofs_ang);
        ofs_ang = Vec3::new(
            kinematics::sh_angle_regulate(ofs_ang.x),
            kinematics::sh_angle_regulate(ofs_ang.y),
            kinematics::sh_angle_regulate(ofs_ang.z),
        );
        self.raw_state.ofs_cam_ang = [ofs_ang.x, ofs_ang.y, ofs_ang.z, 0.0];
        self.raw_state.ofs_cam_ang_spd = [ofs_ang_spd.x, ofs_ang_spd.y, ofs_ang_spd.z, 0.0];
        self.raw_state.cam_mat_ang = [final_ang.x, final_ang.y, final_ang.z, 0.0];
        self.raw_state.cam_mat.m = [
            [
                cam_rot_mat.x_axis.x,
                cam_rot_mat.x_axis.y,
                cam_rot_mat.x_axis.z,
                0.0,
            ],
            [
                cam_rot_mat.y_axis.x,
                cam_rot_mat.y_axis.y,
                cam_rot_mat.y_axis.z,
                0.0,
            ],
            [
                cam_rot_mat.z_axis.x,
                cam_rot_mat.z_axis.y,
                cam_rot_mat.z_axis.z,
                0.0,
            ],
            [cam_pos.x, cam_pos.y, cam_pos.z, 1.0],
        ];

        // 10. `vcSetDataToVwSystem` (`0x0019d650`, `vc_main.c:439`, `vc_main.c:3962-3999`):
        //     preserve `watch_tgt_ang_z` roll from `cam_mat` and multiply the 6-element
        //     Mode 3 (`SelfView`) handheld noise matrix onto `cam_mat`.
        let mut vw_mat = Mat4::from_mat3(cam_rot_mat);
        if active_mv_type == CameraMovementType::SelfView {
            self.self_view_timer_sec += inp.dt;
            vw_mat *= noise::build_self_view_noise_matrix(self.self_view_timer_sec);
        }
        let fwd = vw_mat.z_axis.truncate().normalize_or(Vec3::Z);
        let up = (-vw_mat.y_axis.truncate()).normalize_or(Vec3::new(0.0, -1.0, 0.0));
        // Non-degenerate ray length along `fwd` for `CameraSnapshot::target` (view matrix depends
        // only on `fwd`/`up` basis vectors from `vcSetDataToVwSystem` `0x0019d650`, not distance).
        let watch_dist = (watch_tgt - cam_pos).length().max(500.0);
        let look_target = cam_pos + fwd * watch_dist;
        let fov_y = kinematics::fov_y_from_ps2_projection_unclamped(inp.effective_projection);

        (look_target, up, fov_y)
    }
}
