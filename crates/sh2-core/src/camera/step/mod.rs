//! Authentic PS2 `vcExecCamera` (`0x00195f90`, `vc_main.c:415-441`) road-record evaluation pipeline.

mod watch_and_matrix;

use glam::Vec3;
use sh2_assets::formats::cam::{RoadRecord, VC_RD_NO_FRONT_FLIP_F};

use super::{
    chase, exclusion, fixed_angle, kinematics, locus_door, self_view, CameraMovementType,
    Ps2CameraController, CHARA_FALLBACK_HEAD_HEIGHT_MM, NEAREST_ENEMY_MAX_DIST_MM,
};
use watch_and_matrix::WatchAndMatrixInput;

/// `VC_WORK.flags` bit `0x100` raised when `vcCameraInternalInfo.ev_cam_rate > 0.0`
/// (`SLUS_202.28` `vcMoveAndSetCamera` `0x0019df50` `view/vc_util.c:224-229` /
/// `sh2pc.exe` `FUN_005193a0` `0x005193a0` `sh2pc_00510000.c:7104-7109`), suppressing
/// `FarWatch` search view while crouching/event-blending (`vcRetFarWatchRate` `0x00196700`).
const VC_FLAG_EV_CAM_RATE_ACTIVE: u32 = 0x100;

/// `SelfView` (Mode 3) per-tick horizontal target-move cap in PS2 world mm
/// (`SLUS_202.28` `vcAutoRenewalCamTgtPos` `0x00199f80`, `vc_main.c:2411`: `0x43fa0000` = `500.0`).
const SELF_VIEW_MAX_TGT_MV_XZ_LEN_MM: f32 = 500.0;

impl Ps2CameraController {
    /// Evaluates one step of the authentic PS2 `vcExecCamera` (`0x00195f90`, `vc_main.c:415-441`)
    /// pipeline for `rec`, returning `(eye, look_target, up, fov_y, active_mv_type, warp_cut)`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn step_road_record(
        &mut self,
        rec: &RoadRecord,
        player_pos: Vec3,
        player_yaw: f32,
        neck_ang_x: f32,
        neck_ang_y: f32,
        override_mv_type: Option<CameraMovementType>,
        through_door_ideal_eye: Option<Vec3>,
        road_changed: bool,
        mut warp: bool,
        dt: f32,
    ) -> (Vec3, Vec3, Vec3, f32, CameraMovementType, bool) {
        let active_mv_type = override_mv_type.unwrap_or(rec.cam_mv_type);
        // `SLUS_202.28` `vcMoveAndSetCamera` (`0x0019df50`, `view/vc_util.c:224-229`) /
        // `sh2pc.exe` `FUN_005193a0` (`0x005193a0`, `sh2pc_00510000.c:7104-7109`):
        // mirror `ev_cam_rate > 0.0` into `vcWork.flags` bit `0x100`.
        if self.crouch_rate > 0.0 {
            self.raw_state.flags |= VC_FLAG_EV_CAM_RATE_ACTIVE;
        } else {
            self.raw_state.flags &= !VC_FLAG_EV_CAM_RATE_ACTIVE;
        }
        let (chara_bottom_y, mut chara_top_y, chara_center_y) =
            chase::compute_chara_y_bounds(player_pos.y, self.crouch_rate);
        let is_outdoor = crate::widescreen_rail::is_outdoor_room_or_record(
            self.active_room_id.as_deref(),
            rec.area_size_type,
        );
        // `SLUS_202.28` `vcPreSetDataInVC_WORK` (`0x00196be0`, `vc_main.c:771`):
        // `(BgIsOut() == 0) && (*(int *)(_stage + 0x24) != 5)` is indoor.
        let ideal_cam_pos_h =
            chase::compute_ideal_cam_pos_h(chara_top_y, is_outdoor || self.stage_id == 5);

        // Update character telemetry in `_VC_WORK` (`vcSetSubjChara` `0x00195f00`,
        // `vcPreSetCharaDataForCamera` `0x0026f780` `vc_play.c:34-35`, `sh2pc.exe` `sh2pc_00520000.c:958-961`:
        // `chara_mv_spd = hypot(dx, dz) * 500.0 * fps` in PS2 world mm/s).
        let prev_chara_pos = Vec3::new(
            self.raw_state.chara_pos[0],
            self.raw_state.chara_pos[1],
            self.raw_state.chara_pos[2],
        );
        let prev_chara_yaw = self.raw_state.chara_eye_ang_y;
        let (chara_mv_spd, chara_ang_spd_y) = if warp || dt <= 0.0 {
            (0.0, 0.0)
        } else {
            let dpos = player_pos - prev_chara_pos;
            let spd = dpos.x.hypot(dpos.z) / dt;
            let ang_spd = kinematics::sh_angle_regulate(player_yaw - prev_chara_yaw) / dt;
            (spd, ang_spd)
        };
        let head_pos = self
            .hero_head_bone_world
            .map(super::vc_make_hero_head_pos)
            .unwrap_or_else(|| {
                Vec3::new(
                    player_pos.x,
                    player_pos.y - CHARA_FALLBACK_HEAD_HEIGHT_MM,
                    player_pos.z,
                )
            });
        self.raw_state.chara_pos = [player_pos.x, player_pos.y, player_pos.z, 1.0];
        self.raw_state.chara_bottom_y = chara_bottom_y;
        self.raw_state.chara_top_y = chara_top_y;
        self.raw_state.chara_center_y = chara_center_y;
        self.raw_state.chara_grnd_y = player_pos.y;
        self.raw_state.chara_head_pos = [head_pos.x, head_pos.y, head_pos.z, 1.0];
        self.raw_state.chara_mv_spd = chara_mv_spd;
        self.raw_state.chara_ang_spd_y = chara_ang_spd_y;
        self.raw_state.chara_eye_ang_y = player_yaw;
        self.raw_state.ideal_cam_pos_h = ideal_cam_pos_h;

        let cur_cam_pos = Vec3::new(
            self.raw_state.cam_pos[0],
            self.raw_state.cam_pos[1],
            self.raw_state.cam_pos[2],
        );
        let nearest_enemy_dist = self
            .nearest_enemy
            .map(|(d, _)| d)
            .unwrap_or(NEAREST_ENEMY_MAX_DIST_MM);

        // 1. Evaluate `vcRetFarWatchRate` (`0x00196700`, `vc_main.c:416`) &
        //    `vcRetSelfViewEffectRate` (`0x001968f0`, `vc_main.c:417`) FIRST.
        let far_watch = self_view::ret_far_watch_rate(
            self.search_button_pressed,
            active_mv_type,
            self.raw_state.flags,
            rec.flags,
            is_outdoor,
            self.through_door_session.rail_sta_to_chara_dist,
            Vec3::from_array(self.through_door_session.param.rail_sta_pos),
            player_pos,
            player_yaw,
        );
        if far_watch.trigger_fix_ang_warp
            && fixed_angle::vc_warp_for_fix_ang_cam(
                rec,
                player_yaw,
                &mut self.raw_state.fix_cam_mng,
            )
        {
            // `vcWarpForFixAngCam` (`0x00252980`) raises `0x1c` (`WARP_CAM | WARP_WATCH | WARP_CAM_TGT`).
            warp = true;
        }
        let sv_eff_rate = self_view::ret_self_view_effect_rate(
            active_mv_type,
            cur_cam_pos,
            head_pos,
            nearest_enemy_dist,
        );

        // 2. `vcSetFlagsByCamMvType` (`0x00196aa0`, `vc_main.c:418-423`).
        let chara_in_screen_check = far_watch.rate == 0.0
            && matches!(
                active_mv_type,
                CameraMovementType::Chase
                    | CameraMovementType::Settle
                    | CameraMovementType::LocusCircle
            );
        let warp_cam = warp || active_mv_type == CameraMovementType::SelfView;
        let warp_tgt = warp_cam || far_watch.rate != 0.0;
        let warp_watch = warp;

        // 3. `vcGetUseWatchAndCamMvParam` (`0x0019c4b0`, `vc_main.c:424`).
        let (watch_prm, cam_prm) = kinematics::vc_get_use_watch_and_cam_mv_param(
            sv_eff_rate,
            far_watch.rate,
            is_outdoor,
            self.stage_id,
            self.on_boat,
            chara_mv_spd,
            None,
            None,
        );

        // On a non-warp `FixedAngle -> Chase` transition (e.g. `cc50.cam` `[4]` -> `[1]` exiting
        // Heaven's Night alley across `X = -98750`), `cam_chara2ideal_ang_y` and
        // `old_cam_excl_area_r` went stale while `FixedAngle` was active. Seed
        // `cam_chara2ideal_ang_y` from the current camera azimuth `(cur_cam_pos - player_pos)` and
        // reset `old_cam_excl_area_r = -1.0` so `vcCamTgtMvVecIsFlipedFromCharaFront`
        // (`SLUS_202.28` `0x0019be70`) does not snap-flip (`SH2-260`).
        if road_changed
            && !warp_tgt
            && self.mv_type == CameraMovementType::FixedAngle
            && active_mv_type == CameraMovementType::Chase
        {
            let cam_from_chara = cur_cam_pos - player_pos;
            if cam_from_chara.x * cam_from_chara.x + cam_from_chara.z * cam_from_chara.z > 1e-4 {
                self.raw_state.cam_chara2ideal_ang_y = cam_from_chara.x.atan2(cam_from_chara.z);
            }
            self.raw_state.old_cam_excl_area_r = -1.0;
        }

        // 4. Ideal camera position (`vcAutoRenewalCamTgtPos` `0x00199f80`, `vc_main.c:425-427`).
        let mut locus_proj_override: Option<f32> = None;
        let ideal_pos = match active_mv_type {
            CameraMovementType::LocusCircle => {
                let (locus_eye, locus_proj) =
                    locus_door::evaluate_locus_circle_record(rec, player_pos);
                if (locus_proj - rec.projection).abs() > f32::EPSILON {
                    locus_proj_override = Some(locus_proj);
                }
                locus_eye
            }
            CameraMovementType::SelfView => self_view::make_ideal_cam_pos_by_head_pos(
                if warp_watch {
                    self_view::VC_FLAG_WARP_WATCH
                } else {
                    0
                },
                player_pos,
                chara_center_y,
                head_pos,
                player_yaw,
            ),
            CameraMovementType::ThroughDoor => through_door_ideal_eye
                .unwrap_or_else(|| locus_door::evaluate_through_door_record(rec, player_yaw)),
            CameraMovementType::FixedAngle => {
                let pos = fixed_angle::vc_make_ideal_cam_pos_for_fix_ang_cam(
                    rec,
                    player_pos,
                    player_yaw,
                    cur_cam_pos,
                    &mut chara_top_y,
                    &mut self.raw_state.fix_cam_mng,
                    road_changed,
                    is_outdoor,
                    &self.aspect_rail_config,
                );
                self.raw_state.chara_top_y = chara_top_y;
                pos
            }
            CameraMovementType::Chase | CameraMovementType::Settle => {
                chase::vc_make_ideal_cam_pos_use_vc_road_data(
                    rec,
                    player_pos,
                    player_yaw,
                    chara_ang_spd_y,
                    cur_cam_pos,
                    ideal_cam_pos_h,
                    &mut self.raw_state.cam_chara2ideal_ang_y,
                    is_outdoor,
                    &self.aspect_rail_config,
                )
            }
        };

        // 5. Camera target renewal (`vcAutoRenewalCamTgtPos` `0x00199f80`).
        let mut cam_tgt_pos = if warp_tgt {
            self.raw_state.old_cam_excl_area_r = -1.0;
            ideal_pos
        } else {
            Vec3::new(
                self.raw_state.cam_tgt_pos[0],
                self.raw_state.cam_tgt_pos[1],
                self.raw_state.cam_tgt_pos[2],
            )
        };

        let mv_vec = if active_mv_type == CameraMovementType::SelfView {
            chase::vc_make_basic_cam_tgt_mv_vec(
                SELF_VIEW_MAX_TGT_MV_XZ_LEN_MM,
                ideal_pos,
                cam_tgt_pos,
                dt,
                warp_tgt,
            )
        } else {
            let max_xz = chase::vc_ret_max_tgt_mv_xz_len(
                chara_mv_spd,
                chara_ang_spd_y,
                cam_prm.max_spd_xz,
                is_outdoor || self.stage_id == 5,
                self.on_boat,
                dt,
            );
            let mut v =
                chase::vc_make_basic_cam_tgt_mv_vec(max_xz, ideal_pos, cam_tgt_pos, dt, warp_tgt);
            if matches!(
                active_mv_type,
                CameraMovementType::Chase | CameraMovementType::LocusCircle
            ) && (rec.flags & VC_RD_NO_FRONT_FLIP_F) == 0
            {
                exclusion::vc_cam_tgt_mv_vec_is_fliped_from_chara_front(
                    max_xz,
                    &mut v,
                    cam_tgt_pos,
                    player_pos,
                    player_yaw,
                    &mut self.raw_state.old_cam_excl_area_r,
                    &rec.lim_rd,
                    rec.area_size_type,
                    is_outdoor,
                    &self.aspect_rail_config,
                    dt,
                );
            }
            if active_mv_type != CameraMovementType::ThroughDoor {
                chase::vc_adj_tgt_mv_vec_y_by_cur_near_road(
                    &mut v,
                    rec,
                    cam_tgt_pos,
                    player_pos,
                    chara_top_y,
                    ideal_cam_pos_h,
                    is_outdoor,
                    self.stage_id,
                );
            }
            v
        };
        self.raw_state.cam_tgt_mv_ang_y = mv_vec.x.atan2(mv_vec.z);
        if dt <= 0.0 && !warp_tgt {
            self.raw_state.cam_tgt_velo[0] = 0.0;
            self.raw_state.cam_tgt_velo[2] = 0.0;
            self.raw_state.cam_tgt_spd = 0.0;
        } else {
            cam_tgt_pos += mv_vec;
            if dt > 0.0 {
                let tgt_vel = mv_vec / dt;
                self.raw_state.cam_tgt_velo = [tgt_vel.x, tgt_vel.y, tgt_vel.z, 0.0];
                self.raw_state.cam_tgt_spd = tgt_vel.x.hypot(tgt_vel.z);
            } else {
                self.raw_state.cam_tgt_velo = [0.0; 4];
                self.raw_state.cam_tgt_spd = 0.0;
            }
        }
        self.raw_state.cam_tgt_pos = [cam_tgt_pos.x, cam_tgt_pos.y, cam_tgt_pos.z, 1.0];

        // 6. Velocity-bounded eye integration (`vcRenewalCamData` `0x0019c840`, `vc_main.c:428`).
        let mut cam_pos = cur_cam_pos;
        let mut cam_velo = Vec3::new(
            self.raw_state.cam_velo[0],
            self.raw_state.cam_velo[1],
            self.raw_state.cam_velo[2],
        );
        let mut cam_mv_ang_y = self.raw_state.cam_mv_ang[0];
        kinematics::vc_renewal_cam_data(
            &mut cam_pos,
            cam_tgt_pos,
            &mut cam_velo,
            &mut cam_mv_ang_y,
            &cam_prm,
            warp_cam,
            dt,
        );
        self.raw_state.cam_pos = [cam_pos.x, cam_pos.y, cam_pos.z, 1.0];
        self.raw_state.cam_velo = [cam_velo.x, cam_velo.y, cam_velo.z, 0.0];
        self.raw_state.cam_mv_ang[0] = cam_mv_ang_y;

        // 7. Projection focal-distance ramp (`vcChangeProjectionValue` `0x0019dc50`, `vc_main.c:429-431`).
        let effective_projection = if let Some(locus_proj) = locus_proj_override {
            self.projection_ramp.current_scr_z = locus_proj;
            self.projection_ramp.mode = 0;
            locus_proj
        } else {
            self.projection_ramp.step()
        };
        let (scr_half_wx, scr_half_wy) =
            kinematics::compute_screen_half_angles(effective_projection);
        self.raw_state.scr_half_ang_wx = scr_half_wx;
        self.raw_state.scr_half_ang_wy = scr_half_wy;

        // 8–10. Watch target renewal, angular renewal, and view-system matrix export.
        let (look_target, up, fov_y) = self.evaluate_watch_and_matrix(&WatchAndMatrixInput {
            rec,
            active_mv_type,
            cam_pos,
            player_pos,
            player_yaw,
            neck_ang_x,
            neck_ang_y,
            chara_bottom_y,
            chara_top_y,
            chara_center_y,
            chara_mv_spd,
            far_watch_rate: far_watch.rate,
            sv_eff_rate,
            chara_in_screen_check,
            warp_watch,
            effective_projection,
            scr_half_wx,
            scr_half_wy,
            watch_prm,
            dt,
        });

        (cam_pos, look_target, up, fov_y, active_mv_type, warp)
    }
}
