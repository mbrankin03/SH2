//! Stage transitions, room camera switching, and scripted event movement / animation helpers for [`SimulationCore`].

use glam::Vec3;
use std::time::Duration;

use crate::animation::{
    AnimationStateKind, BlendMode, JamesStageClips, LocomotionAnimationSync, PlayerEventAnimState,
    MODE4_POSE_BLEND_DURATION_SECS,
};
use crate::events::StageTransitionCommand;
use crate::locomotion::{LocomotionOutput, LocomotionState};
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

    /// Enters or exits PS2/PC demo-event mode (`SLUS_202.28` `SCNowDemoEventSwitch` `0x0011e730`,
    /// `Chacter/m3_sc.c:1035-1045`; `sh2pc.exe` `FUN_00538990` `0x00538990` + `FUN_0053b4a0`
    /// `0x0053b4a0`).
    ///
    /// While `active` is `true` (and on `true -> false` exit), zeroes James's fatigue counter
    /// (`_DAT_003c83f0` / `DAT_01fb80f4`), idle timer (`_DAT_003c83d4` / `DAT_01fb80d8`), and
    /// pending exhaustion-breath / footstep latches, and exits `LocomotionState::Tired` -> `Stand`
    /// so `SE_JAMES_TIRED_BREATH` (`0x2B09`) cannot loop during cutscenes or FMVs.
    pub fn set_demo_event_active(&mut self, active: bool) {
        let was_active = self.demo_event_active;
        self.demo_event_active = active;
        if active || was_active {
            self.locomotion.stamina_frames = 0.0;
            self.locomotion.still_duration = 0.0;
            self.tired_breath_triggered_since_last_poll = false;
            self.tired_breath_latch = false;
            self.footstep_triggered_since_last_poll = false;
            self.blood_footstep_triggered = false;
            if self.locomotion.state == LocomotionState::Tired {
                self.locomotion.reset_to_stand();
                self.last_locomotion.state = LocomotionState::Stand;
                self.last_locomotion.linear_speed = 0.0;
            }
            if !self.animation_locked && self.animation.state() == AnimationStateKind::Tired {
                self.animation
                    .transition_to(AnimationStateKind::Idle, self.locomotion_clips.idle);
            }
        }
    }

    /// Resets playable character locomotion velocity, state, and skeletal animation to `Idle`
    /// (`sh2pc.exe` `0x005395a0` + `FUN_0053b4a0` `0x0053b4a0` called on cutscene exit at
    /// `0x005a078a`, `0x0059f4da`, `0x0059f5fa`).
    pub fn reset_locomotion_to_idle(&mut self) {
        self.locomotion.reset_to_stand();
        self.locomotion.unlock_2d_camera_latch();
        self.locomotion.stamina_frames = 0.0;
        self.locomotion.still_duration = 0.0;
        self.tired_breath_triggered_since_last_poll = false;
        self.tired_breath_latch = false;
        self.last_locomotion = LocomotionOutput {
            delta_position: Vec3::ZERO,
            turn_speed_rad_per_sec: 0.0,
            state: LocomotionState::Stand,
            linear_speed: 0.0,
            footstep_triggered: false,
            footstep_volume: 0.5,
        };
        if !self.animation_locked {
            self.animation
                .transition_to(AnimationStateKind::Idle, self.locomotion_clips.idle);
        }
    }

    /// Resets transient gameplay locomotion, audio-trigger latches, input state, and dead-player
    /// telemetry when returning to the Title / Main Menu (`SLUS_202.28` `GameMain` `case 0xc`
    /// `GameoverMain` -> `_Sh2sys = 2` in `gamemain.c:559-573`, `SH2-277`).
    pub fn reset_for_title_menu(&mut self) {
        self.footstep_triggered_since_last_poll = false;
        self.blood_footstep_triggered = false;
        self.tired_breath_triggered_since_last_poll = false;
        self.tired_breath_latch = false;
        self.flashlight_toggled_since_last_poll = None;
        self.animation_locked = false;
        self.demo_event_active = false;
        self.cam_event_road_locked = false;
        self.hurt_movement_locked = false;
        self.hurt_recoil = None;
        self.event_move = crate::locomotion::PlayerEventMoveController::default();
        self.clear_event_anim();
        self.reset_locomotion_to_idle();
        self.input.clear_host_keyboard_state();
        self.input
            .set_host_gamepad_state(crate::input::GamepadSnapshot::default());
        self.input.update();
        let _ = self.input.take_combat_edge_triggers();
        self.input.state = crate::input::GamepadInputState::default();
        self.scenario.health =
            if self.scenario.max_health.is_finite() && self.scenario.max_health > 0.0 {
                self.scenario.max_health
            } else {
                100.0
            };
        self.clock = crate::clock::EngineClock::new(60);
    }

    /// Starts a 1:1 PS2/PC `PlayerEventMove` (`0x00283d10` / `0x0053b3c0`) auto-turn and walk-back
    /// sequence toward `target_pos` (in PS2 mm), zeroing normal locomotion velocity so James pivots
    /// cleanly from rest (`PlayerEventAnimeSet(0x65)`) instead of carrying prior sprint momentum.
    pub fn start_event_move(&mut self, target_pos: Vec3) {
        self.locomotion.reset_to_stand();
        self.event_move.start(target_pos);
    }

    /// Advances an active `PlayerEventMove` (`0x00283d10` / `0x0053b3c0`) by `dt_sec` seconds,
    /// updating James's yaw, position (with `.cld` collision & floor sampling), locomotion
    /// animation (`0x65` Stand / `0x68` Walk / `0x6b` Run), footsteps, flashlight sweep, and
    /// camera. Returns `true` once `PlayerEventMoveIsEnd` (`0x00283ed0` / `0x0053b6d0`) completes.
    pub fn step_event_move(&mut self, dt_sec: f32) -> bool {
        if !self.event_move.is_active() {
            return true;
        }
        let dt = dt_sec.max(0.0);
        self.event_move.enable_double_footstep_fix = self.locomotion.enable_double_footstep_fix;
        let out = self.event_move.step_with_anim_ready(
            self.scenario.player_position,
            &mut self.scenario.player_yaw,
            false,
            Vec3::new(0.0, -1.0, 0.0),
            dt,
            false,
        );

        let desired_pos = self.scenario.player_position + out.delta_position;
        self.scenario.player_position = self.collision.resolve_character_movement_with_timer(
            self.scenario.player_position,
            desired_pos,
            &self.collision_config,
            &mut self.player_column.post_flag_timer,
        );
        if let Some(sample) = self.collision.sample_floor_surface(
            self.scenario.player_position.x,
            self.scenario.player_position.z,
            self.scenario.player_position.y,
            self.collision_config.max_step_up,
            crate::collision::PLAYER_HEIGHT_RAY_DOWN_NORMAL,
        ) {
            self.active_floor_material = sample.surface;
        }

        // Keep `prev_player_*` synced while `allow_gameplay_sim == false` (when the fixed-step
        // clock is paused) so `interpolated_player_pose(alpha)` renders the exact current pose
        // smoothly on every frame without stale-alpha jitter.
        self.prev_player_position = self.scenario.player_position;
        self.prev_player_yaw = self.scenario.player_yaw;

        self.locomotion
            .sync_external_state(out.state, self.event_move.speed_mps());
        self.last_locomotion = out;

        if out.footstep_triggered {
            self.footstep_triggered_since_last_poll = true;
            self.blood_footstep_triggered = true;
        }

        if !self.animation_locked {
            let cmd = LocomotionAnimationSync::resolve(
                self.animation.state(),
                &out,
                &self.locomotion_clips,
            );
            self.animation.apply_locomotion_command(cmd);
        }
        if dt > 0.0 {
            self.animation.update(Duration::from_secs_f32(dt));
            self.flashlight_sweep.tick(
                self.scenario.player_position,
                self.scenario.player_yaw,
                false,
                &self.timing,
            );
            self.sync_camera_crouch_and_head_bone();
            self.tick_ps2_camera_with_stage_context(0.0, 0.0);
            if self.camera.cam_file.is_none() {
                let eye_target = self.scenario.player_position + Vec3::new(0.0, -1200.0, 0.0);
                let filter = crate::collision::RaycastFilter::default();
                self.camera.curr_snapshot.eye =
                    self.collision
                        .clamp_camera(eye_target, self.camera.curr_snapshot.eye, &filter);
            }
            self.step_modern_camera_after_ps2_rail(&out);
        }

        // `SLUS_202.28` `PlayerEventMoveIsEnd` (`0x00283ed0`, `Chacter/m3_play_event.c:311-315`):
        // only complete `PlayerEventMove` once `state == Stand`, speed reaches zero, AND the
        // `Walk -> Idle` crossfade has finished (`l_anime_flg_on(2) == 0`), preventing James from
        // freezing mid-stride when the event program advances into a locked message beat (`SH2-233`).
        let anim_at_idle_rest = self.animation_locked
            || (self.animation.state() == AnimationStateKind::Idle
                && !self.animation.is_transitioning());
        if self.event_move.is_stopped_in_stand() && anim_at_idle_rest {
            self.event_move.cancel();
        }

        !self.event_move.is_active()
    }

    /// Halts player locomotion to `Stand` and keeps James's `Idle` animation (and any outgoing
    /// `Walk/Run -> Idle` crossfade) advancing while gameplay input is locked during a stage event
    /// message (`SLUS_202.28` `PlayableMain` `0x0020b3c0` / `sh2pc.exe` `0x00538920`, `SH2-233`).
    pub fn tick_locked_event_idle(&mut self, dt_sec: f32) {
        self.locomotion.reset_to_stand();
        self.last_locomotion = LocomotionOutput {
            delta_position: Vec3::ZERO,
            turn_speed_rad_per_sec: 0.0,
            state: LocomotionState::Stand,
            linear_speed: 0.0,
            footstep_triggered: false,
            footstep_volume: 0.5,
        };
        self.prev_player_position = self.scenario.player_position;
        self.prev_player_yaw = self.scenario.player_yaw;
        if !self.animation_locked && self.animation.state() != AnimationStateKind::Idle {
            self.animation.transition_to_with_mode(
                AnimationStateKind::Idle,
                self.locomotion_clips.idle,
                crate::animation::BlendMode::PoseCrossfade {
                    duration_secs: crate::animation::MODE4_POSE_BLEND_DURATION_SECS,
                },
            );
        }
        let dt = dt_sec.max(0.0);
        if dt > 0.0 {
            self.animation.update(Duration::from_secs_f32(dt));
        }
    }

    /// Starts a scripted player event animation (`PlayerEventAnimeSet` `SLUS_202.28` `0x00283950`
    /// in `EventExecItem` `0x001aa260` and `EvSubItemGetAndAnim` `0x001ac470`).
    ///
    /// - `0x4e21` ([`JamesStageClips::ITEM_PICKUP_CROUCH_ANIM_ID`]): plays
    ///   [`JamesStageClips::ITEM_PICKUP_CROUCH`] (frames `0..=19` @ `15.0 fps`, non-looping)
    ///   from [`JamesStageClips::STAGE_COMMON_ANM_REL_PATH`] with an immediate cut so
    ///   crossfading never samples mismatched frames across `.anm` files.
    /// - `0x4e22` ([`JamesStageClips::APART_E2F_SCREAM_REACT_ANIM_ID`], `EvProgAnyoneCry`
    ///   `sh2pc.exe` `0x0059b1f0` at `0x0059b22a`): plays
    ///   [`JamesStageClips::APART_E2F_SCREAM_REACT`] (frames `20..=87` @ `30.0 fps`, non-looping,
    ///   `sh2pc.exe` `0x008e15dc`) from [`JamesStageClips::APART_E2F_ANM_REL_PATH`] with an
    ///   immediate cut.
    /// - `0x0065` ([`JamesStageClips::ITEM_PICKUP_STAND_ANIM_ID`]) or any other ID: plays
    ///   the character's standing idle clip (`JamesBasicClips::IDLE`).
    pub fn start_event_anim(&mut self, anim_id: u16) {
        self.locomotion.reset_to_stand();
        self.event_anim = PlayerEventAnimState::Playing {
            anim_id,
            paused: false,
        };
        self.animation_locked = true;
        if anim_id == JamesStageClips::ITEM_PICKUP_CROUCH_ANIM_ID {
            self.animation.force_transition_to_with_mode(
                AnimationStateKind::EventAction,
                JamesStageClips::ITEM_PICKUP_CROUCH,
                BlendMode::Cut,
            );
        } else if anim_id == JamesStageClips::APART_E2F_SCREAM_REACT_ANIM_ID {
            self.animation.force_transition_to_with_mode(
                AnimationStateKind::EventAction,
                JamesStageClips::APART_E2F_SCREAM_REACT,
                BlendMode::Cut,
            );
        } else {
            self.animation.transition_to_with_mode(
                AnimationStateKind::Idle,
                self.locomotion_clips.idle,
                BlendMode::PoseCrossfade {
                    duration_secs: MODE4_POSE_BLEND_DURATION_SECS,
                },
            );
        }
    }

    /// Pauses the active scripted player event animation (`shCharacterAnimePause(_sh2jms)` in
    /// `EventExecItem` `0x001aa260` case `4` and `EvSubItemGetAndAnim` `0x001ac470` step `9`),
    /// freezing James crouched at [`JamesStageClips::ITEM_PICKUP_CROUCH_SUCCESS_FRAME_PC`] while
    /// the item-acquired message is displayed.
    pub fn pause_event_anim(&mut self) {
        if let PlayerEventAnimState::Playing { ref mut paused, .. } = self.event_anim {
            *paused = true;
            self.animation.set_playback_rate_scale(0.0);
        }
    }

    /// Resumes a paused scripted player event animation (`shCharacterAnimeRestart()` in
    /// `EventExecItem` `0x001aa260` case `2` and `EvSubItemGetAndAnim` `0x001ac470` step `3`)
    /// so James stands back up from frame `9` to frame `19`.
    pub fn restart_event_anim(&mut self) {
        if let PlayerEventAnimState::Playing { ref mut paused, .. } = self.event_anim {
            *paused = false;
            self.animation.set_playback_rate_scale(1.0);
        }
    }

    /// Advances the active scripted player event animation by `dt_sec` seconds when unpaused.
    ///
    /// Called by `run_active_gameplay` even while `*player_locked == true` (when `allow_gameplay_sim`
    /// is `false` and `SimulationCore::update` is paused) so James smoothly crouches and stands
    /// back up during `EventExecItem`.
    pub fn step_event_anim(&mut self, dt_sec: f32) {
        if let PlayerEventAnimState::Playing { paused: false, .. } = self.event_anim {
            if dt_sec > 0.0 {
                self.animation.set_playback_rate_scale(1.0);
                self.animation.update(Duration::from_secs_f32(dt_sec));
            }
        }
    }

    /// Evaluates `PlayerEventAnimeSuccessFrame` (`SLUS_202.28` `0x002838c0`, `Chacter/m3_play_event.c:120-136`):
    /// returns `true` when playing `0x4e21` (`ITEM_PICKUP_CROUCH`) and the current relative frame
    /// has reached retail PC `b11 = 9` ([`JamesStageClips::ITEM_PICKUP_CROUCH_SUCCESS_FRAME_PC`]).
    #[must_use]
    pub fn is_event_anim_at_success_frame(&self) -> bool {
        matches!(
            self.event_anim,
            PlayerEventAnimState::Playing {
                anim_id: JamesStageClips::ITEM_PICKUP_CROUCH_ANIM_ID,
                ..
            }
        ) && (self.animation.relative_frame_offset().floor() as u32)
            >= JamesStageClips::ITEM_PICKUP_CROUCH_SUCCESS_FRAME_PC
    }

    /// Evaluates `shCharacterAnimeIsEnd(_sh2jms)` (`EventExecItem` `0x001aa260` case `5` and
    /// `EvSubItemGetAndAnim` `0x001ac470` step `8`): returns `true` once the non-looping crouch
    /// pickup clip (`0x4e21`) has finished playing through frame `19` (or when no crouch pickup
    /// override is active).
    #[must_use]
    pub fn is_event_anim_finished(&self) -> bool {
        match self.event_anim {
            PlayerEventAnimState::Playing {
                anim_id:
                    JamesStageClips::ITEM_PICKUP_CROUCH_ANIM_ID
                    | JamesStageClips::APART_E2F_SCREAM_REACT_ANIM_ID,
                ..
            } => self.animation.is_clip_finished(),
            _ => true,
        }
    }

    /// Returns the stage `.anm` overlay relative path required by the active scripted event
    /// animation (`Some("data/chr/jms/jms_stg_town_east.anm")` during `0x4e21` crouch pickup,
    /// `Some("data/chr/jms/jms_stg_apart_e2f.anm")` during `0x4e22` Wood Side 2F scream reaction;
    /// `None` otherwise), matching `PlayerGetStageAnime` (`SLUS_202.28` `0x00109f30`).
    #[must_use]
    pub fn active_event_anim_overlay_path(&self) -> Option<&'static str> {
        match self.event_anim {
            PlayerEventAnimState::Playing {
                anim_id: JamesStageClips::ITEM_PICKUP_CROUCH_ANIM_ID,
                ..
            } => Some(JamesStageClips::STAGE_COMMON_ANM_REL_PATH),
            PlayerEventAnimState::Playing {
                anim_id: JamesStageClips::APART_E2F_SCREAM_REACT_ANIM_ID,
                ..
            } => Some(JamesStageClips::APART_E2F_ANM_REL_PATH),
            _ => None,
        }
    }

    /// Clears any active scripted player event animation override, unlocks animation control,
    /// and returns James cleanly to his standing idle clip (`SCNowPlayableEventSwitch(_sh2jms, 0)`).
    pub fn clear_event_anim(&mut self) {
        if self.event_anim != PlayerEventAnimState::None {
            let was_stage_overlay = self.active_event_anim_overlay_path().is_some();
            self.event_anim = PlayerEventAnimState::None;
            self.animation_locked = false;
            self.animation.set_playback_rate_scale(1.0);
            let mode = if was_stage_overlay {
                BlendMode::Cut
            } else {
                BlendMode::PoseCrossfade {
                    duration_secs: MODE4_POSE_BLEND_DURATION_SECS,
                }
            };
            self.animation.force_transition_to_with_mode(
                AnimationStateKind::Idle,
                self.locomotion_clips.idle,
                mode,
            );
        }
    }
}
