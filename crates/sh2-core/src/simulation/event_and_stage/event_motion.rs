//! Demo-event state resets, title-menu resets, and scripted `PlayerEventMove` locomotion helpers
//! for [`SimulationCore`].

use glam::Vec3;
use std::time::Duration;

use crate::animation::{AnimationStateKind, LocomotionAnimationSync};
use crate::locomotion::{LocomotionOutput, LocomotionState};

use super::super::SimulationCore;

impl SimulationCore {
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
            self.active_floor_cld_material = sample.raw_material;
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
    /// message (`SLUS_202.28` `PlayableMain` `0x0020b3c0`, `SH2-233`).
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
}
