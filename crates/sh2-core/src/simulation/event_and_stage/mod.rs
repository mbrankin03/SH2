//! Stage transitions, room camera switching, and scripted event movement / animation helpers for [`SimulationCore`].

mod event_anim;
mod event_motion;

use glam::Vec3;

use crate::events::StageTransitionCommand;
use crate::room_loader::{resolve_room_id_for_stage_or_override, stage_room_descriptor};

use super::SimulationCore;

impl SimulationCore {
    /// Transitions the simulation into `room_or_rel_path` (e.g. `"er01"`, `"ob01"`, `"rr21"`, `"ap01"`, `"ma61"`),
    /// automatically resolving and ingesting the room's `.cam` trigger volume file (prioritizing SH2:EE
    /// overrides when `prefer_sh2ee` is `true`), snapping the player transform, and calling
    /// `camera.reset_to_player(spawn_pos, spawn_yaw)` (`SH2-50`).
    ///
    /// Returns `true` if a valid `.cam` file was found and loaded for the destination room.
    pub fn transition_to_room(
        &mut self,
        room_or_rel_path: &str,
        spawn_pos: Vec3,
        spawn_yaw: f32,
        prefer_sh2ee: bool,
    ) -> bool {
        self.scenario.set_current_room(room_or_rel_path);
        self.snap_player_transform(spawn_pos, spawn_yaw);
        let loaded = self
            .camera
            .load_room_cam(&self.scenario.current_room, prefer_sh2ee);
        if let Some(glb_crd) =
            crate::campaign::room_name::room_id_glb_crd(&self.scenario.current_room)
        {
            self.camera.set_stage_glb_crd(glb_crd);
        } else {
            let fallback = crate::campaign::room_name::stage_glb_crd(self.scenario.current_stage);
            if fallback != 0 {
                self.camera.set_stage_glb_crd(fallback);
            }
        }
        self.camera.reset_to_player(spawn_pos, spawn_yaw);
        self.cam_event_road_locked = false;
        self.modern_camera.reset_to_player(
            self.scenario.character,
            spawn_pos,
            spawn_yaw,
            &self.camera.curr_snapshot,
        );
        loaded
    }

    /// Transitions to a retail `stage_id` (`1..=58`), updating `ScenarioState`, resolving the
    /// stage's default (or overridden) `.cam` file, snapping the player transform, and calling
    /// `camera.reset_to_player(spawn_pos, spawn_yaw)` (`SH2-50`).
    pub fn transition_stage_with_camera(
        &mut self,
        stage_id: u16,
        stage_name: &'static str,
        room_override: Option<&str>,
        spawn_pos: Vec3,
        spawn_yaw: f32,
        prefer_sh2ee: bool,
    ) -> bool {
        self.scenario
            .transition_stage(stage_id, stage_name, spawn_pos, spawn_yaw);
        if let Some(room_id) = resolve_room_id_for_stage_or_override(stage_id, room_override) {
            self.scenario.current_room = room_id;
        }
        self.snap_player_transform(spawn_pos, spawn_yaw);
        let loaded = self
            .camera
            .load_room_cam(&self.scenario.current_room, prefer_sh2ee);
        let glb_crd = crate::campaign::room_name::stage_glb_crd(stage_id);
        if glb_crd != 0 {
            self.camera.set_stage_glb_crd(glb_crd);
        }
        self.camera.reset_to_player(spawn_pos, spawn_yaw);
        self.cam_event_road_locked = false;
        self.modern_camera.reset_to_player(
            self.scenario.character,
            spawn_pos,
            spawn_yaw,
            &self.camera.curr_snapshot,
        );
        loaded
    }

    /// Seamlessly updates the active outdoor tile room ID (`ca11 -> ca12`, `cb54 -> cb55`, etc.)
    /// while keeping `<area>GB.cam` resident alongside the active tile `.cam` rails without
    /// resetting camera pose, smoothing, `active_road_index`, player transform, or stage state
    /// (`LoadBg/loadbg_cam.c` `loadBgCAM_ReplaceG` `0x00271d20` / `loadBgCAM_Replace` `0x00271e10` /
    /// `loadBgCAM_vcReset` `0x00271f90`, `SH2-183` / `SH2-184`).
    pub fn switch_outdoor_tile_room(&mut self, tile_room_id: &str, prefer_sh2ee: bool) -> bool {
        self.scenario.set_current_room(tile_room_id);
        self.camera
            .switch_outdoor_tile_cam(&self.scenario.current_room, prefer_sh2ee)
    }

    /// Synchronizes the outdoor camera road bank with `plan` (`priority_gb_cam` + `desired_blocks`)
    /// without resetting camera pose, smoothing, or `active_road_index` (`SH2-184`).
    pub fn sync_outdoor_camera_plan(
        &mut self,
        plan: &crate::world::TileStreamingPlan,
        prefer_sh2ee: bool,
    ) -> bool {
        self.camera
            .sync_outdoor_cam_plan(plan, &self.scenario.current_room, prefer_sh2ee)
    }

    /// Applies an `EventExecMove` door/stage transition command (`StageTransitionCommand`),
    /// updating the active stage and room `.cam` file, snapping player coordinates, and
    /// immediately resetting the camera to the destination player pose (`SH2-50`).
    pub fn apply_stage_transition(
        &mut self,
        cmd: &StageTransitionCommand,
        dest_room_override: Option<&str>,
        prefer_sh2ee: bool,
    ) -> bool {
        let spawn_pos = Vec3::from_array(cmd.dest_pos);
        let spawn_yaw = cmd.dest_rot_y;
        let target_stage = if cmd.dest_stage != 0 {
            cmd.dest_stage as u16
        } else {
            self.scenario.current_stage
        };
        let stage_name = stage_room_descriptor(target_stage)
            .map(|d| d.stage_name)
            .unwrap_or(self.scenario.stage_name);

        if cmd.dest_stage != 0 || dest_room_override.is_some() {
            self.transition_stage_with_camera(
                target_stage,
                stage_name,
                dest_room_override,
                spawn_pos,
                spawn_yaw,
                prefer_sh2ee,
            )
        } else {
            // Intra-room coordinate warp or door cut within the currently loaded room `.cam`
            self.snap_player_transform(spawn_pos, spawn_yaw);
            self.camera.reset_to_player(spawn_pos, spawn_yaw);
            self.cam_event_road_locked = false;
            self.modern_camera.reset_to_player(
                self.scenario.character,
                spawn_pos,
                spawn_yaw,
                &self.camera.curr_snapshot,
            );
            self.camera.cam_file.is_some()
        }
    }

    /// Immediately teleports the player to `position` and `yaw`, resetting previous-tick
    /// snapshots and flashlight sweep state so sub-frame interpolation does not smear across room cuts.
    pub fn snap_player_transform(&mut self, position: Vec3, yaw: f32) {
        self.event_move.cancel();
        self.clear_event_anim();
        self.scenario.player_position = position;
        self.scenario.player_yaw = yaw;
        self.prev_player_position = position;
        self.prev_player_yaw = yaw;
        self.tired_breath_triggered_since_last_poll = false;
        self.tired_breath_latch = false;
        self.flashlight_sweep.reset(position, yaw);
        // `SLUS_202.28` `SCFreefallSwitch` (`0x0011e870`) / `sh2pc.exe` `0x00538ab0` only arms
        // `post_flag_timer` on freefall (`floor_y > pos.y + 100.0`), not on hard teleports/warps;
        // clear any stale timer from before the cut.
        self.player_column.post_flag_timer = 0;
    }
}
