//! Cutscene camera snapshot (`VbSetCameraMatrix`) and per-frame camera/actor/atmosphere synchronization.

use glam::{Mat4, Vec3};
use sh2_assets::formats::demo::DEMO_MAX_CHARS;

use super::super::anim_info::demo_skip_last_fov_scale_for_demo_no;
use super::super::atmosphere::{
    resolve_cutscene_room_id, AtmosphereEvalInput, AtmosphereGradingEvaluation,
    ScreenTransitionState,
};
use super::super::culling::{is_actor_despawned_to_origin, should_cull_parked_offscreen_actor};
use super::super::piston_kinematics::ClosetDoorReplacementState;
use super::super::special_fx::{SpecialFxEvalInput, SpecialFxEvaluation};
use super::super::stage_fixes::{
    evaluate_hei_lau_widescreen_entry, evaluate_meeting_maria_fog_counters, ClosetCutsceneFixState,
};
use super::super::widescreen::{authored_4x3_fov_radians, compute_widescreen_vertical_fov_radians};
use super::DramaDemoPlayer;

/// Evaluated camera state for a single cutscene frame (`VbSetCameraMatrix` / `vwViewPointInfo` in `Event/demoview.c`).
#[derive(Debug, Clone, Copy)]
pub struct CutsceneCameraSnapshot {
    /// World-space camera eye position.
    pub eye: Vec3,
    /// World-space camera look-at interest target.
    pub interest: Vec3,
    /// Camera roll angle in radians around the forward view axis.
    pub roll_radians: f32,
    /// Raw `.dds` projection plane distance (`plane`).
    pub plane: f32,
    /// Vertical field-of-view in radians (`2 * atan(224.0 / scr_z)`).
    pub fov_y_radians: f32,
    /// Whether this frame is a hard camera cut (`Key 0x10`).
    pub is_hard_cut: bool,
}

impl CutsceneCameraSnapshot {
    /// Builds the right-handed view matrix transforming PS2 world space (Y-down) into view space,
    /// incorporating `roll_radians` around the view axis (`VbSetCameraMatrix`).
    pub fn view_matrix(&self) -> Mat4 {
        let forward = (self.interest - self.eye).normalize_or_zero();
        let fwd = if forward.length_squared() > 1e-6 {
            forward
        } else {
            Vec3::Z
        };
        // In PS2 world space Y is negative-up (`(0, -1, 0)` is world up).
        let base_up = Vec3::new(0.0, -1.0, 0.0);
        let rot_roll = Mat4::from_axis_angle(fwd, self.roll_radians);
        let rolled_up = rot_roll.transform_vector3(base_up).normalize_or_zero();
        let up = if rolled_up.length_squared() > 1e-6 {
            rolled_up
        } else {
            base_up
        };
        Mat4::look_at_rh(self.eye, self.eye + fwd * 1000.0, up)
    }
}

impl DramaDemoPlayer {
    /// Returns the active per-demo FOV scale multiplier: [`demo_skip_last_fov_scale_for_demo_no`]
    /// (`sh2pc.exe` `FUN_004a09f0`, `0x0088fa40`) after [`Self::skip`], or
    /// [`DramaDemoPlayInfo::fov_scale`] (`FUN_004a13c0`, `0x0088fa44..0x0088fa4c`) during playback.
    #[inline]
    fn active_fov_scale(&self) -> f32 {
        if self.skipped_to_last {
            demo_skip_last_fov_scale_for_demo_no(self.info.demo_no)
        } else {
            self.info.fov_scale()
        }
    }

    pub(super) fn sync_camera_and_actors(&mut self) {
        let fov_scale = self.active_fov_scale();
        let fov_y = compute_widescreen_vertical_fov_radians(
            self.current_state.camera_plane,
            fov_scale,
            self.viewport_aspect,
            self.widescreen_mode,
        );
        self.camera = CutsceneCameraSnapshot {
            eye: Vec3::from_array(self.current_state.camera_pos),
            interest: Vec3::from_array(self.current_state.camera_interest),
            roll_radians: self.current_state.camera_roll,
            plane: self.current_state.camera_plane,
            fov_y_radians: fov_y,
            // Preserve frame-0 hard-cut (`DramaDemoInit` `SLUS_202.28` `0x001b1130`) so
            // `ExternalCameraHandoff::sync_cutscene` snaps immediately into `CutsceneLocked`
            // instead of blending for ~0.5-1s from the gameplay camera (`SH2-150`).
            is_hard_cut: self.evaluator.is_cut || self.scene_frame <= 0.0,
        };

        // Evaluate scene-specific widescreen/ultrawide fixes (`SH2-77`)
        self.closet_fix = ClosetCutsceneFixState::evaluate(
            self.info.demo_no,
            self.scene_frame,
            self.current_state.camera_pos[0],
            self.viewport_aspect,
        );
        self.piston_fix
            .update(self.info.demo_no, self.current_state.camera_pos[0]);
        if self.piston_fix.active && !self.piston_fix.doorway_piston_culled {
            for rec in &self.evaluator.script.records[..self.evaluator.next_record_idx] {
                for &op in &rec.camera_ops {
                    if let sh2_assets::formats::demo::DemoCameraOp::Position {
                        values,
                        is_raw: true,
                    } = op
                    {
                        self.piston_fix
                            .update(self.info.demo_no, values[0] + self.info.offset_x);
                    }
                }
            }
        }
        self.maria_fog_counters =
            evaluate_meeting_maria_fog_counters(self.info.demo_no, self.scene_frame);

        let resolved_room_id = resolve_cutscene_room_id(self.info.demo_no, self.info.stage_name);
        self.atmosphere = AtmosphereGradingEvaluation::evaluate(AtmosphereEvalInput {
            room_id: resolved_room_id,
            demo_no: self.info.demo_no,
            scene_frame: self.scene_frame,
            camera_pos_x: self.current_state.camera_pos[0],
            james_pos_y: self.current_state.char_positions[0][1],
            viewport_aspect: self.viewport_aspect,
            event_index: 1,
            transition_state: ScreenTransitionState::Normal,
        });
        self.special_fx = SpecialFxEvaluation::evaluate(SpecialFxEvalInput {
            room_id: resolved_room_id,
            demo_no: self.info.demo_no,
            scene_frame: self.scene_frame,
            camera_pos_x: self.current_state.camera_pos[0],
            viewport_height: self.viewport_height,
            viewport_aspect: self.viewport_aspect,
            enemies_remaining: 1,
            flesh_lips_death_substate: None,
        });
        self.sync_closet_door();

        self.sync_actors_from_state();
    }

    pub(super) fn sync_closet_door(&mut self) {
        if self.enable_sh2ee_world_fixes {
            let resolved_room_id =
                resolve_cutscene_room_id(self.info.demo_no, self.info.stage_name);
            self.closet_door = ClosetDoorReplacementState::evaluate(
                resolved_room_id,
                self.info.demo_no,
                self.scene_frame,
                self.enable_sh2ee_world_fixes,
            );
        } else {
            // Strict Vanilla PS2/PC parity: render only native `b_doo_pos` (`b_doo.mdl`) and never
            // trigger SH2:EE `sankaku_toujyou_2.wav` (`PlayWavSound.cpp:334`, `SH2-474`).
            self.closet_door = ClosetDoorReplacementState::default();
        }
    }

    fn sync_actors_from_state(&mut self) {
        let trig_count = self.evaluator.anim_trigger_count;
        let subclip_idx = trig_count.saturating_sub(1);
        let local_frame =
            (self.scene_frame - (self.evaluator.last_anim_trigger_frame as f32)).max(0.0);
        let (fov_y_4x3, fov_x_4x3) =
            authored_4x3_fov_radians(self.current_state.camera_plane, self.active_fov_scale());
        let offset_vec = Vec3::new(self.info.offset_x, 0.0, self.info.offset_z);

        for actor in &mut self.actors {
            let idx = actor.slot_index;
            if idx < DEMO_MAX_CHARS {
                let raw_last = Vec3::from_array(self.evaluator.last.char_positions[idx]);
                let raw_next = Vec3::from_array(self.evaluator.next.char_positions[idx]);
                let despawned_to_origin =
                    is_actor_despawned_to_origin(&actor.actor_name, raw_last, raw_next);
                let script_vis = self.current_state.char_visible[idx] && !despawned_to_origin;
                let pos = Vec3::from_array(self.current_state.char_positions[idx]);
                let last_pos = raw_last + offset_vec;
                let next_pos = raw_next + offset_vec;

                let hei_lau_entry = evaluate_hei_lau_widescreen_entry(
                    self.info.demo_no,
                    &actor.actor_name,
                    self.scene_frame,
                    self.widescreen_mode,
                    self.viewport_aspect,
                    pos,
                );

                let hidden_by_scene_fix = self.closet_fix.should_hide_actor(&actor.actor_name)
                    || hei_lau_entry.hidden_before_entry;
                let enters_in_current_shot = self
                    .shot_visibility
                    .actor_enters_4x3_in_shot(self.scene_frame, idx);
                let culled_by_frustum = if (hei_lau_entry.active
                    && !hei_lau_entry.hidden_before_entry)
                    || enters_in_current_shot
                {
                    // Keep actors visible when either `hei_lau` pre-roll entry is active OR
                    // the actor enters the authored `4:3` frustum within the same continuous
                    // camera shot (preventing pan-sweep pop-in/pop-out in `16:9`+, `SH2-427`).
                    false
                } else {
                    should_cull_parked_offscreen_actor(
                        self.widescreen_mode,
                        self.viewport_aspect,
                        script_vis,
                        self.camera.eye,
                        self.camera.interest,
                        self.camera.roll_radians,
                        fov_y_4x3,
                        fov_x_4x3,
                        pos,
                        last_pos,
                        next_pos,
                        actor.bounding_sphere,
                    )
                };

                actor.script_visible = script_vis;
                actor.culled_offscreen_4x3 =
                    script_vis && (hidden_by_scene_fix || culled_by_frustum);
                actor.visible = script_vis && !actor.culled_offscreen_4x3;
                actor.position = hei_lau_entry.position_override.unwrap_or(pos);
                actor.yaw_radians = std::f32::consts::PI;
                actor.subclip_index = subclip_idx;
                actor.anm_frame_override = hei_lau_entry.anm_frame_override;
                actor.local_anm_frame = hei_lau_entry.anm_frame_override.unwrap_or(local_frame);
                if let Some(info) = actor.anim_info {
                    actor.current_aid = (info.start_aid + (subclip_idx as u16)).min(info.end_aid);
                }
            }
        }
    }
}
