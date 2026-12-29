//! Per-tick evaluation, cutscene/cutaway handoff synchronization, and sub-frame interpolation
//! for [`ModernCameraRig`] (`SH2-93`, `SH2-312`).

use glam::{Mat4, Vec3};

use crate::camera::CameraSnapshot;
use crate::collision::CollisionWorld;
use crate::cutaway::CutawayOverlayEngine;
use crate::cutscene::DramaDemoPlayer;
use crate::timing::TimingConstants;

use super::{
    snapshot_from_cutscene, ExternalCameraHandoff, FirstPersonCameraRig, GameplayCameraMode,
    ModernCameraFrame, ModernCameraRig, ModernCameraTickInput, OtsReticleState,
    PlayerMeshVisibility, STANDARD_NEAR_CLIP_UNITS,
};

/// Fallback chest-height Y offset in SH2 world mm (`+Y` down; single verified source of truth
/// [`crate::combat::FALLBACK_WEAPON_CHEST_Y_OFFSET_MM`] = `-693.52` from `hhh_jms.mdl` bone 3,
/// `SLUS_202.28` `shGetJamesLightPos_Calc_Chest` `0x0010f0f0`) used to estimate the FPS muzzle
/// origin inside [`ModernCameraRig::tick`] when no evaluated weapon bone pose is supplied.
const FALLBACK_MUZZLE_CHEST_Y_OFFSET_MM: f32 = crate::combat::FALLBACK_WEAPON_CHEST_Y_OFFSET_MM;

/// Fallback forward muzzle reach in SH2 world mm (`200.0` mm, single verified source of truth
/// [`crate::combat::FALLBACK_WEAPON_FORWARD_OFFSET_MM`] = `JAMES_MOVE_RADIUS + PLAYER_BASE_FORWARD_OFFSET`,
/// `SLUS_202.28` `PlayerSetColumn_SetTarget` `0x00107d40`).
const FALLBACK_MUZZLE_FORWARD_REACH_MM: f32 = crate::combat::FALLBACK_WEAPON_FORWARD_OFFSET_MM;

impl ModernCameraRig {
    /// Updates scripted `.dds` cutscene camera handoff (`SH2-63`) and restores `active_mode` on completion.
    pub fn sync_cutscene(&mut self, demo_player: Option<&DramaDemoPlayer>) {
        self.handoff.sync_cutscene(
            demo_player,
            self.curr_frame.snapshot,
            self.handoff_blend_ticks,
        );
        if matches!(
            self.handoff,
            ExternalCameraHandoff::BlendingIntoCutscene { .. }
                | ExternalCameraHandoff::CutsceneLocked { .. }
        ) {
            self.soft_event_road_index = None;
        }
        if let ExternalCameraHandoff::CutsceneLocked { current } = self.handoff {
            let snap = snapshot_from_cutscene(&current);
            self.curr_frame.snapshot = snap;
            self.curr_frame.near_clip = STANDARD_NEAR_CLIP_UNITS;
            self.curr_frame.player_visibility = PlayerMeshVisibility::FullBody;
            self.curr_frame.reticle = OtsReticleState::Hidden;
            if current.is_hard_cut {
                self.prev_frame = self.curr_frame;
            }
        }
    }

    /// Updates scripted stage / `.mes` event camera handoff (`vcSetEventCamParamRefView`
    /// `SLUS_202.28` `0x0019db10` / `sh2pc.exe` `0x0051d280`, `SH2-212`) so non-`.dds` scripted
    /// cutscenes unconditionally override `OverTheShoulder` and `FirstPerson` and cleanly restore
    /// `active_mode` on `vcReturnPreAutoCamWork` (`0x00195ea0` / `0x0051d520`).
    pub fn sync_scripted_event(
        &mut self,
        active_shot: Option<(CameraSnapshot, bool)>,
        hard_restore: bool,
    ) {
        self.soft_event_road_index = None;
        self.sync_scripted_event_inner(active_shot, hard_restore);
    }

    /// Engages a soft `.cam` `RoadType::Event`/`Effect` handoff tracked by `road_index` so
    /// `V`/`R3` can override it until the player exits that road (`SH2-451`).
    pub(crate) fn sync_soft_cam_road_handoff(
        &mut self,
        road_index: usize,
        shot: (CameraSnapshot, bool),
        defer_frame_write: bool,
    ) {
        self.soft_event_road_index = Some(road_index);
        if defer_frame_write {
            self.sync_scripted_event_for_tick(Some(shot), false);
        } else {
            self.sync_scripted_event_inner(Some(shot), false);
        }
    }

    fn sync_scripted_event_inner(
        &mut self,
        active_shot: Option<(CameraSnapshot, bool)>,
        hard_restore: bool,
    ) {
        let was_scripted = matches!(
            self.handoff,
            ExternalCameraHandoff::ScriptedEventLocked { .. }
        );
        let blend_ticks = if hard_restore {
            0
        } else {
            self.handoff_blend_ticks
        };
        self.handoff.sync_scripted_event(active_shot, blend_ticks);
        if let ExternalCameraHandoff::ScriptedEventLocked {
            current,
            is_hard_cut,
        } = self.handoff
        {
            self.curr_frame.snapshot = current;
            self.curr_frame.near_clip = STANDARD_NEAR_CLIP_UNITS;
            self.curr_frame.player_visibility = PlayerMeshVisibility::FullBody;
            self.curr_frame.reticle = OtsReticleState::Hidden;
            if is_hard_cut || !was_scripted {
                self.prev_frame = self.curr_frame;
            }
        }
    }

    /// Updates `self.handoff` for a scripted/event camera immediately before [`Self::tick`]
    /// without overwriting `self.curr_frame` so [`Self::tick`] preserves the previous tick's
    /// snapshot in `self.prev_frame` for 120–240 Hz sub-frame interpolation (`SH2-309`).
    pub(crate) fn sync_scripted_event_for_tick(
        &mut self,
        active_shot: Option<(CameraSnapshot, bool)>,
        hard_restore: bool,
    ) {
        if active_shot.is_none() {
            self.soft_event_road_index = None;
        }
        let was_scripted = matches!(
            self.handoff,
            ExternalCameraHandoff::ScriptedEventLocked { .. }
        );
        let blend_ticks = if hard_restore {
            0
        } else {
            self.handoff_blend_ticks
        };
        let adjusted = active_shot.map(|(snap, is_hard_cut)| (snap, is_hard_cut || !was_scripted));
        self.handoff.sync_scripted_event(adjusted, blend_ticks);
    }

    /// Updates 2D puzzle/memo cutaway handoff (`SH2-15`) and smoothly blends back on overlay close.
    pub fn sync_cutaway(&mut self, cutaway: &CutawayOverlayEngine) {
        self.handoff
            .sync_cutaway(cutaway, self.curr_frame.snapshot, self.handoff_blend_ticks);
    }

    /// Evaluates one deterministic 60 Hz tick across the active camera mode, `.cld` collision, and handoffs.
    pub fn tick(
        &mut self,
        input: &ModernCameraTickInput,
        rail_snapshot: &CameraSnapshot,
        collision: &CollisionWorld,
        timing: &TimingConstants,
    ) -> ModernCameraFrame {
        self.prev_frame = self.curr_frame;
        let locked = self.handoff.locks_camera_controls();
        let gated = if locked {
            ModernCameraTickInput {
                right_stick_x: 0.0,
                right_stick_y: 0.0,
                extra_yaw_delta_rad: 0.0,
                extra_pitch_delta_rad: 0.0,
                ready_weapon: false,
                quick_turn_pressed: false,
                shoulder_swap_pressed: false,
                ..*input
            }
        } else {
            *input
        };

        let (mut base_snap, mut near_clip, aim_origin, aim_dir, aim_convergence_point, mut reticle) =
            match self.active_mode {
                GameplayCameraMode::ClassicPs2Rail => {
                    let (sy, cy) = input.player_yaw.sin_cos();
                    let fwd = Vec3::new(sy, 0.0, cy);
                    // `45.0` mm forward estimate is shared with `ots.rs:383` (`native-upgrade`
                    // camera rig anchor; `shGetJamesLightPos_Calc_Chest` `0x0010f0f0` bind-pose
                    // pocket Z is `+46.44` mm per `timing.rs:133`).
                    let chest = input.player_pos
                        + Vec3::new(sy * 45.0, FALLBACK_MUZZLE_CHEST_Y_OFFSET_MM, cy * 45.0);
                    (
                        *rail_snapshot,
                        STANDARD_NEAR_CLIP_UNITS,
                        chest,
                        fwd,
                        None,
                        OtsReticleState::Hidden,
                    )
                }
                GameplayCameraMode::OverTheShoulder => {
                    let (snap, orig, dir, ret) =
                        self.ots.tick(&gated, collision, &self.spring_config);
                    (snap, STANDARD_NEAR_CLIP_UNITS, orig, dir, None, ret)
                }
                GameplayCameraMode::FirstPerson => {
                    let (snap, orig, fwd, ret) =
                        self.first_person
                            .tick(&gated, collision, &self.spring_config);
                    let (resolved_dir, conv_pt) = if self.enable_modern_fps_aiming {
                        let pt = FirstPersonCameraRig::compute_center_ray_convergence_point(
                            orig, fwd, collision,
                        );
                        let muzzle_est = input.player_pos
                            + Vec3::new(0.0, FALLBACK_MUZZLE_CHEST_Y_OFFSET_MM, 0.0)
                            + fwd * FALLBACK_MUZZLE_FORWARD_REACH_MM;
                        let dir =
                            FirstPersonCameraRig::converged_muzzle_direction(muzzle_est, pt, fwd);
                        (dir, Some(pt))
                    } else {
                        (fwd, None)
                    };
                    (
                        snap,
                        self.first_person.config.near_clip_units,
                        orig,
                        resolved_dir,
                        conv_pt,
                        ret,
                    )
                }
            };

        self.transition.step(&mut base_snap, &mut near_clip);

        let (final_snap, suppress_hud_and_near, snap_prev_cut) = self.handoff.step(base_snap);
        if suppress_hud_and_near {
            reticle = OtsReticleState::Hidden;
            if matches!(
                self.handoff,
                ExternalCameraHandoff::BlendingIntoCutscene { .. }
                    | ExternalCameraHandoff::CutsceneLocked { .. }
                    | ExternalCameraHandoff::ScriptedEventLocked { .. }
            ) {
                near_clip = STANDARD_NEAR_CLIP_UNITS;
            }
        }

        let player_visibility = if matches!(
            self.handoff,
            ExternalCameraHandoff::BlendingIntoCutscene { .. }
                | ExternalCameraHandoff::CutsceneLocked { .. }
                | ExternalCameraHandoff::ScriptedEventLocked { .. }
        ) {
            PlayerMeshVisibility::FullBody
        } else if self.active_mode == GameplayCameraMode::FirstPerson
            && final_snap.eye.distance(self.first_person.smoothed_eye) < 180.0
        {
            PlayerMeshVisibility::HideHeadOnly
        } else {
            PlayerMeshVisibility::FullBody
        };

        // Exact `SLUS_202.28` `shGetJamesLightPos_Calc_Chest` (`0x0010f0f0`, `Chacter/m3_play.c:4584-4628`)
        // & `shGetJamesLightPosOriginal` (`0x0010f0c0`): the chest-pocket flashlight always points
        // along James's body/chest facing direction (`player_yaw`), never backward through him along
        // an OTS camera orbit vector (`SH2-359`). In First-Person mode `player_yaw` is locked to
        // `first_person.look_yaw`, so camera `aim_dir` matches James's facing direction + pitch.
        let beam_dir = match self.active_mode {
            GameplayCameraMode::FirstPerson => aim_dir,
            GameplayCameraMode::ClassicPs2Rail | GameplayCameraMode::OverTheShoulder => {
                let (sy, cy) = input.player_yaw.sin_cos();
                Vec3::new(sy, 0.0, cy)
            }
        };
        if input.in_bug_room {
            // Exact `sh2pc.exe` `FUN_0050aa60` (`0x0050aa60:7073-7082`): linear battery intensity
            // drain (`7.0 -> < 0.002`) without altering beam pitch.
            self.bug_room_battery_intensity -= timing.bug_room_flashlight_rate;
            if self.bug_room_battery_intensity
                < crate::timing::FlashlightSweepState::BUG_ROOM_BATTERY_CUTOFF_INTENSITY
            {
                self.bug_room_battery_intensity =
                    crate::timing::FlashlightSweepState::BUG_ROOM_BATTERY_MAX_INTENSITY;
                self.bug_room_forced_off = true;
            } else {
                self.bug_room_forced_off = false;
            }
        } else {
            self.bug_room_battery_intensity =
                crate::timing::FlashlightSweepState::BUG_ROOM_BATTERY_MAX_INTENSITY;
            self.bug_room_forced_off = false;
        }
        let chest_pocket = crate::timing::FlashlightSweepState::compute_pocket_origin(
            input.player_pos,
            input.player_yaw,
        );
        // Only blend the flashlight emitter toward the FPS eye once the camera has arrived inside
        // James's head (`HideHeadOnly`); while transitioning from behind (`FullBody`), keep it at
        // the front chest pocket so the beam never shines onto James's back.
        let flashlight_origin = match (self.active_mode, player_visibility) {
            (GameplayCameraMode::FirstPerson, PlayerMeshVisibility::HideHeadOnly) => {
                final_snap.eye.lerp(chest_pocket, 0.35)
            }
            _ => chest_pocket,
        };

        let frame = ModernCameraFrame {
            active_mode: self.active_mode,
            snapshot: final_snap,
            near_clip,
            player_visibility,
            reticle,
            aim_origin,
            aim_dir,
            aim_convergence_point,
            flashlight_origin,
            flashlight_dir: beam_dir,
        };
        self.curr_frame = frame;
        if snap_prev_cut {
            self.prev_frame = frame;
        }
        frame
    }

    /// Sub-frame `alpha` (`0.0..=1.0`) interpolated [`CameraSnapshot`] for 120–240 Hz+ rendering.
    #[inline]
    pub fn interpolated_snapshot(&self, alpha: f32) -> CameraSnapshot {
        self.curr_frame
            .interpolate_snapshot_from(&self.prev_frame, alpha)
    }

    /// Sub-frame `alpha` (`0.0..=1.0`) right-handed view matrix (`Mat4::look_at_rh`).
    #[inline]
    pub fn interpolated_view_matrix(&self, alpha: f32) -> Mat4 {
        self.curr_frame
            .interpolate_view_from(&self.prev_frame, alpha)
    }

    /// Sub-frame `alpha` (`0.0..=1.0`) vertical field-of-view in radians.
    #[inline]
    pub fn interpolated_fov(&self, alpha: f32) -> f32 {
        let t = alpha.clamp(0.0, 1.0);
        self.prev_frame.snapshot.fov_y
            + (self.curr_frame.snapshot.fov_y - self.prev_frame.snapshot.fov_y) * t
    }

    /// Sub-frame `alpha` (`0.0..=1.0`) perspective near-clip plane in SH2 world units.
    #[inline]
    pub fn interpolated_near_clip(&self, alpha: f32) -> f32 {
        let t = alpha.clamp(0.0, 1.0);
        self.prev_frame.near_clip + (self.curr_frame.near_clip - self.prev_frame.near_clip) * t
    }
}
