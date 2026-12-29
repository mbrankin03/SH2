//! Cutscene, scripted-event, cutaway, mouse-look, and room-reset handoffs for [`SimulationCore`] (`SH2-93`).

use glam::Vec3;

use crate::camera::CameraSnapshot;
use crate::cutaway::CutawayOverlayEngine;
use crate::cutscene::DramaDemoPlayer;
use crate::simulation::SimulationCore;

use super::super::ExternalCameraHandoff;
use super::MOUSE_LOOK_RAD_PER_DOT;

impl SimulationCore {
    /// Synchronizes scripted `.dds` cutscene camera blending/lock (`SH2-63` / `SH2-93`).
    pub fn sync_cutscene_handoff(&mut self, demo_player: Option<&DramaDemoPlayer>) {
        self.modern_camera.sync_cutscene(demo_player);
    }

    /// Synchronizes scripted stage / `.mes` event camera overrides (`vcSetEventCamParamRefView`
    /// `0x0019db10` / `0x0051d280`, `vcReturnPreAutoCamWork` `0x00195ea0` / `0x0051d520`,
    /// `SH2-212`).
    ///
    /// On release (`active_shot == None`), re-seeds `OverTheShoulder` and `FirstPerson` to the
    /// player's current post-cutscene `(position, yaw)` before restoring gameplay control so the
    /// active modern camera cleanly resumes without snapping to a stale pre-cutscene look angle.
    pub fn sync_scripted_event_camera(
        &mut self,
        active_shot: Option<(CameraSnapshot, bool)>,
        hard_restore: bool,
    ) {
        let exiting_scripted = active_shot.is_none()
            && matches!(
                self.modern_camera.handoff,
                ExternalCameraHandoff::ScriptedEventLocked { .. }
            );
        if exiting_scripted {
            let pos = self.scenario.player_position;
            let yaw = self.scenario.player_yaw;
            if hard_restore {
                self.camera.reset_to_player(pos, yaw);
                self.camera.prev_snapshot = self.camera.curr_snapshot;
                self.modern_camera.reset_to_player(
                    self.scenario.character,
                    pos,
                    yaw,
                    &self.camera.curr_snapshot,
                );
                return;
            }
            self.modern_camera.ots.reset_to_player(pos, yaw);
            self.modern_camera
                .first_person
                .reset_to_player(self.scenario.character, pos, yaw);
        }
        self.modern_camera
            .sync_scripted_event(active_shot, hard_restore);
    }

    /// Synchronizes `ModernCameraRig` with authored `.cam` `RoadType::Event` (priority `6`) and
    /// `RoadType::Effect` + `VC_RD_WARP_IN_F` (priority `5`) volumes (`vcRetRoadUsePriority`
    /// `SLUS_202.28` `0x00197a10` / `sh2pc.exe` `FUN_0051a500` `0x0051a500`, `SH2-260`).
    ///
    /// Never clobbers an external `ScriptCameraController` lock (`!self.cam_event_road_locked`
    /// while already `ScriptedEventLocked`). On exit from the `.cam` event volume, re-seeds
    /// `OverTheShoulder` and `FirstPerson` cleanly without resetting `Ps2CameraController`.
    pub fn sync_cam_event_road_handoff(&mut self) {
        self.sync_cam_event_road_handoff_impl(false);
    }

    /// Pre-tick variant of [`Self::sync_cam_event_road_handoff`] called inside
    /// `step_modern_camera_after_ps2_rail` immediately before `ModernCameraRig::tick` so
    /// `prev_frame` is preserved across non-cut ticks for smooth 120–240 Hz interpolation
    /// (`SH2-309`).
    pub(crate) fn sync_cam_event_road_handoff_for_tick(&mut self) {
        self.sync_cam_event_road_handoff_impl(true);
    }

    fn sync_cam_event_road_handoff_impl(&mut self, defer_frame_write: bool) {
        if let Some((road_idx, is_warp)) = self.camera.active_event_road_handoff_with_index() {
            if self
                .modern_camera
                .overridden_event_road_index
                .is_some_and(|ov| ov != road_idx)
            {
                self.modern_camera.overridden_event_road_index = None;
            }
            if self.modern_camera.overridden_event_road_index == Some(road_idx) {
                self.cam_event_road_locked = false;
                return;
            }
            let owned_by_other_script = !self.cam_event_road_locked
                && matches!(
                    self.modern_camera.handoff,
                    ExternalCameraHandoff::ScriptedEventLocked { .. }
                );
            if !owned_by_other_script {
                self.cam_event_road_locked = true;
                self.modern_camera.sync_soft_cam_road_handoff(
                    road_idx,
                    (self.camera.curr_snapshot, is_warp),
                    defer_frame_write,
                );
            }
        } else {
            self.modern_camera.overridden_event_road_index = None;
            if self.cam_event_road_locked {
                self.cam_event_road_locked = false;
                if defer_frame_write {
                    let pos = self.scenario.player_position;
                    let yaw = self.scenario.player_yaw;
                    self.modern_camera.ots.reset_to_player(pos, yaw);
                    self.modern_camera.first_person.reset_to_player(
                        self.scenario.character,
                        pos,
                        yaw,
                    );
                    self.modern_camera.sync_scripted_event_for_tick(None, false);
                } else {
                    self.sync_scripted_event_camera(None, false);
                }
            }
        }
    }

    /// Synchronizes 2D interactive puzzle/memo cutaway camera lock (`SH2-15` / `SH2-93`).
    pub fn sync_cutaway_handoff(&mut self, cutaway: &CutawayOverlayEngine) {
        self.modern_camera.sync_cutaway(cutaway);
    }

    /// Converts raw desktop mouse motion `(dx_dots, dy_dots)` into sensitivity-scaled yaw/pitch radians
    /// when an active modern camera (`OverTheShoulder` or `FirstPerson`) is unlocked (`SH2-93`).
    pub fn accumulate_mouse_motion_dots(&mut self, dx_dots: f32, dy_dots: f32) {
        if !self.modern_camera.active_mode.is_modern()
            || self.modern_camera.handoff.locks_camera_controls()
        {
            return;
        }
        let aim_scale = if self.input.state.ready_weapon_pressed {
            0.68
        } else {
            1.0
        };
        let rad_per_dot =
            MOUSE_LOOK_RAD_PER_DOT * self.stick_sensitivity.clamp(0.2, 4.0) * aim_scale;
        self.input
            .accumulate_mouse_look(dx_dots * rad_per_dot, dy_dots * rad_per_dot);
    }

    /// Grounds `scenario.player_position.y` onto the freshly loaded `.cld` floor and re-snaps
    /// both PS2 and Modern cameras immediately after async room `.cld` installation, matching
    /// `SLUS_202.28` `connectRoomInit` (`0x0020be10`, `connect.c:49,60,69-70`: `map_DATA_LOAD` ->
    /// `PlayerInitOnConnect` -> `vcInitCamera` / `loadBgCAM_vcReset`).
    ///
    /// Prevents multi-floor stairwell rooms (e.g. `ap10` 2F at `Y = -1610 mm`) from initializing
    /// on a lower-floor `.cam` record before `.cld` floor snapping and panning upward on tick 1.
    pub fn ground_player_and_reset_cameras_on_room_load(&mut self) {
        let mut pos = self.scenario.player_position;
        let yaw = self.scenario.player_yaw;
        let cfg = crate::collision::CollisionConfig::default();
        if let Some(floor_y) = self.collision.sample_floor_height(
            pos.x,
            pos.z,
            pos.y,
            cfg.max_step_up,
            crate::collision::PLAYER_HEIGHT_RAY_DOWN_NORMAL,
        ) {
            pos.y = floor_y;
            self.snap_player_transform(pos, yaw);
        }
        self.reset_cameras_to_player(pos, yaw);
    }

    /// Resets both `Ps2CameraController` and `ModernCameraRig` immediately to `(pos, yaw)` on room cuts
    /// or debug teleports (`SH2-93`).
    pub fn reset_cameras_to_player(&mut self, pos: Vec3, yaw: f32) {
        self.camera.reset_to_player(pos, yaw);
        self.modern_camera.reset_to_player(
            self.scenario.character,
            pos,
            yaw,
            &self.camera.curr_snapshot,
        );
    }

    /// Snaps the player to `(pos, yaw)` at the end of a `.dds` cutscene while grounding
    /// root-bone vertical `.dds` offsets (e.g., `first_toilet.dds` `hhh_jms_pos` `Y = -543.2`)
    /// onto the `.cld` floor and smoothly blending `ModernCameraRig` out of the final cutscene
    /// shot back into `active_mode` (`SH2-63` / `SH2-65` / `SH2-93`).
    pub fn handoff_player_after_cutscene(&mut self, pos: Vec3, yaw: f32) {
        let floor_y = self
            .collision
            .sample_floor_height(pos.x, pos.z, pos.y, 1500.0, 1500.0)
            .or_else(|| self.collision.floors.first().map(|tri| tri.v[0][1]))
            .unwrap_or(pos.y);
        let grounded_pos = Vec3::new(pos.x, floor_y, pos.z);
        self.snap_player_transform(grounded_pos, yaw);
        self.camera.reset_to_player(grounded_pos, yaw);
        self.modern_camera.ots.reset_to_player(grounded_pos, yaw);
        self.modern_camera
            .first_person
            .reset_to_player(self.scenario.character, grounded_pos, yaw);
        self.modern_camera.sync_cutscene(None);
    }
}
