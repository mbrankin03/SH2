//! Simulation engine orchestrating fixed 60 Hz ticks, timing constants, camera, scenario, and input.

use glam::Vec3;
use std::time::Duration;

use crate::animation::{
    AnimationStateKind, BlendMode, CharacterAnimationController, CharacterLocomotionClips,
    JamesStageClips, LocomotionAnimationSync, PlayerEventAnimState, MODE4_POSE_BLEND_DURATION_SECS,
};
use crate::camera::Ps2CameraController;
use crate::clock::EngineClock;
use crate::collision::{CollisionConfig, CollisionWorld, SurfaceMaterial};
use crate::events::StageTransitionCommand;
use crate::input::{HapticFeedback, InputManager};
use crate::locomotion::{
    LocomotionOutput, LocomotionState, PlayerEventMoveController, PlayerLocomotionController,
};
use crate::modern_camera::{GameplayCameraMode, ModernCameraRig};
use crate::room_loader::{resolve_room_id_for_stage_or_override, stage_room_descriptor};
use crate::scenario::{ScenarioKind, ScenarioState};
use crate::timing::{
    lerp_angle_shortest, FlashlightSweepState, RowboatController, TimingConstants,
};

/// James exhausted / heavy breathing SE ID (`SLUS_202.28` `PlayerCheckSoundUpper` `0x00284fd0`
/// `Chacter/m3_play_efect.c:627-629`, `sh2pc.exe` `FUN_0054a1d0` `sh2pc_00540000.c:6296-6298`).
pub const SE_JAMES_TIRED_BREATH: u32 = 0x2B09;

/// Playback volume for [`SE_JAMES_TIRED_BREATH`] (`0.3` in `SLUS_202.28` `m3_play_efect.c:790`
/// and `sh2pc.exe` `sh2pc_00540000.c:6474`).
pub const JAMES_TIRED_BREATH_VOLUME: f32 = 0.3;

/// Relative animation frame threshold within `TIRED_1` (`>= 1`) at which [`SE_JAMES_TIRED_BREATH`]
/// fires once per loop wrap (`SLUS_202.28` `m3_play_efect.c:789,956-975`, `sh2pc.exe` `6503,6648-6664`).
pub const JAMES_TIRED_BREATH_TRIGGER_FRAME: i32 = 1;

/// Unified Silent Hill 2 simulation core.
pub struct SimulationCore {
    /// Fixed-step decoupled simulation clock.
    pub clock: EngineClock,
    /// Authentic PS2 camera controller.
    pub camera: Ps2CameraController,
    /// Toggleable Over-the-Shoulder 3D & First-Person camera orchestrator (`SH2-93`).
    pub modern_camera: ModernCameraRig,
    /// Active look sensitivity multiplier applied to OTS and First-Person cameras (`SH2-93`).
    pub stick_sensitivity: f32,
    /// Active scenario state (James / Maria).
    pub scenario: ScenarioState,
    /// Previous 60 Hz tick player world position for sub-frame rendering interpolation.
    pub prev_player_position: Vec3,
    /// Previous 60 Hz tick player yaw angle in radians for sub-frame rendering interpolation.
    pub prev_player_yaw: f32,
    /// Deterministic 60 Hz pocket flashlight sweep and toggle state.
    pub flashlight_sweep: FlashlightSweepState,
    /// Deterministic 60 Hz Toluca Lake rowboat state.
    pub rowboat: RowboatController,
    /// Controller and gamepad manager.
    pub input: InputManager,
    /// Collision detection and response environment.
    pub collision: CollisionWorld,
    /// Collision kinematics tuning parameters.
    pub collision_config: CollisionConfig,
    /// Authentic 1:1 PS2/PC player locomotion and turning controller.
    pub locomotion: PlayerLocomotionController,
    /// Authentic 1:1 PS2/PC `PlayerEventMove` (`0x00283d10` / `0x0053b3c0`) scripted auto-turn
    /// and walk-back controller used by progression-blocking stage programs.
    pub event_move: PlayerEventMoveController,
    /// Character skeletal animation controller.
    pub animation: CharacterAnimationController,
    /// Active character locomotion clips.
    pub locomotion_clips: CharacterLocomotionClips,
    /// 60 FPS timing constants.
    pub timing: TimingConstants,
    /// Cumulative simulation ticks elapsed.
    pub tick_counter: u64,
    /// Last tick's locomotion output.
    pub last_locomotion: LocomotionOutput,
    /// Active surface material sampled from the `.cld` floor triangle beneath the player's feet (`SH2-61`).
    pub active_floor_material: SurfaceMaterial,
    /// Whether at least one footstep was triggered during the most recent `update()` call (across any 60 Hz sub-ticks).
    pub footstep_triggered_since_last_poll: bool,
    /// Separate footstep trigger consumed by `BloodEffectSystem` (`BloodStick00`) so audio SFX never steals it.
    pub blood_footstep_triggered: bool,
    /// Whether James exhausted breathing (`SE_JAMES_TIRED_BREATH` `0x2B09`, vol `0.3`) triggered
    /// during the most recent `update()` call (`PlayerCheckSoundUpper` `0x00284fd0` / `FUN_0054a1d0`).
    pub tired_breath_triggered_since_last_poll: bool,
    /// Edge-trigger latch (`DAT_003c836c` / `DAT_01fb806c`) ensuring `0x2B09` fires once per `TIRED_1` loop.
    tired_breath_latch: bool,
    /// When true, locomotion state changes do not overwrite the active animation clip.
    pub animation_locked: bool,
    /// Active scripted player event animation override (`PlayerEventAnimeSet` `0x00283950`,
    /// `EventExecItem` `0x001aa260` / `EvSubItemGetAndAnim` `0x001ac470`).
    pub event_anim: PlayerEventAnimState,
}

impl Default for SimulationCore {
    fn default() -> Self {
        Self::new(ScenarioKind::LetterFromSilentHeaven)
    }
}

impl SimulationCore {
    /// Create a new simulation core configured for 60 Hz fixed logic rate.
    pub fn new(scenario_kind: ScenarioKind) -> Self {
        let scenario = ScenarioState::new(scenario_kind);
        let init_pos = scenario.player_position;
        let init_yaw = scenario.player_yaw;
        let mut camera = Ps2CameraController::new();
        camera.load_room_cam(&scenario.current_room, true);
        camera.reset_to_player(init_pos, init_yaw);
        let mut modern_camera = ModernCameraRig::new();
        modern_camera.reset_to_player(
            scenario.character,
            init_pos,
            init_yaw,
            &camera.curr_snapshot,
        );

        let locomotion_clips = match scenario.character {
            crate::scenario::PlayableCharacter::James => CharacterLocomotionClips::JAMES,
            crate::scenario::PlayableCharacter::Maria => CharacterLocomotionClips::MARIA,
        };

        Self {
            clock: EngineClock::new(60),
            camera,
            modern_camera,
            stick_sensitivity: 1.0,
            scenario,
            prev_player_position: init_pos,
            prev_player_yaw: init_yaw,
            flashlight_sweep: FlashlightSweepState::new(init_pos, init_yaw),
            rowboat: RowboatController::new(init_pos, init_yaw),
            input: InputManager::new(Default::default()),
            collision: CollisionWorld::new(),
            collision_config: CollisionConfig::default(),
            locomotion: PlayerLocomotionController::new(),
            event_move: PlayerEventMoveController::new(),
            animation: CharacterAnimationController::new(
                AnimationStateKind::Idle,
                locomotion_clips.idle,
            ),
            locomotion_clips,
            timing: TimingConstants::default(),
            tick_counter: 0,
            last_locomotion: LocomotionOutput {
                delta_position: Vec3::ZERO,
                turn_speed_rad_per_sec: 0.0,
                state: LocomotionState::Stand,
                linear_speed: 0.0,
                footstep_triggered: false,
                footstep_volume: 0.5,
            },
            active_floor_material: SurfaceMaterial::Concrete,
            footstep_triggered_since_last_poll: false,
            blood_footstep_triggered: false,
            tired_breath_triggered_since_last_poll: false,
            tired_breath_latch: false,
            animation_locked: false,
            event_anim: PlayerEventAnimState::None,
        }
    }

    /// Set or update the active character's locomotion clip configuration.
    pub fn set_locomotion_clips(&mut self, clips: CharacterLocomotionClips) {
        self.locomotion_clips = clips;
        self.animation
            .transition_to(AnimationStateKind::Idle, clips.idle);
    }

    /// Change or restart game scenario.
    pub fn select_scenario(&mut self, scenario_kind: ScenarioKind) {
        self.scenario = ScenarioState::new(scenario_kind);
        self.snap_player_transform(self.scenario.player_position, self.scenario.player_yaw);
        self.camera.load_room_cam(&self.scenario.current_room, true);
        self.camera
            .reset_to_player(self.scenario.player_position, self.scenario.player_yaw);
        self.modern_camera.reset_to_player(
            self.scenario.character,
            self.scenario.player_position,
            self.scenario.player_yaw,
            &self.camera.curr_snapshot,
        );
    }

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
        self.camera.reset_to_player(spawn_pos, spawn_yaw);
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
        self.camera.reset_to_player(spawn_pos, spawn_yaw);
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
    }

    /// Resets playable character locomotion velocity, state, and skeletal animation to `Idle`
    /// (`sh2pc.exe` `0x005395a0` called on cutscene exit at `0x005a078a`, `0x0059f4da`, `0x0059f5fa`).
    pub fn reset_locomotion_to_idle(&mut self) {
        self.locomotion.speed_mps = 0.0;
        self.locomotion.state = LocomotionState::Stand;
        self.locomotion.direction_offset = 0.0;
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

    /// Starts a 1:1 PS2/PC `PlayerEventMove` (`0x00283d10` / `0x0053b3c0`) auto-turn and walk-back
    /// sequence toward `target_pos` (in PS2 mm), zeroing normal locomotion velocity so James pivots
    /// cleanly from rest (`PlayerEventAnimeSet(0x65)`) instead of carrying prior sprint momentum.
    pub fn start_event_move(&mut self, target_pos: Vec3) {
        self.locomotion.speed_mps = 0.0;
        self.locomotion.state = LocomotionState::Stand;
        self.locomotion.direction_offset = 0.0;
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
        let out = self.event_move.step_with_anim_ready(
            self.scenario.player_position,
            &mut self.scenario.player_yaw,
            false,
            Vec3::new(0.0, -1.0, 0.0),
            dt,
            false,
        );

        let desired_pos = self.scenario.player_position + out.delta_position;
        self.scenario.player_position = self.collision.resolve_character_movement(
            self.scenario.player_position,
            desired_pos,
            &self.collision_config,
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

        self.locomotion.state = out.state;
        self.locomotion.speed_mps = self.event_move.speed_mps();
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
            self.camera.tick(
                self.scenario.player_position,
                self.scenario.player_yaw,
                0.0,
                0.0,
            );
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
        self.locomotion.speed_mps = 0.0;
        self.locomotion.state = LocomotionState::Stand;
        self.locomotion.direction_offset = 0.0;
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
    /// - `0x0065` ([`JamesStageClips::ITEM_PICKUP_STAND_ANIM_ID`]) or any other ID: plays
    ///   the character's standing idle clip (`JamesBasicClips::IDLE`).
    pub fn start_event_anim(&mut self, anim_id: u16) {
        self.locomotion.speed_mps = 0.0;
        self.locomotion.state = LocomotionState::Stand;
        self.locomotion.direction_offset = 0.0;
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
                anim_id: JamesStageClips::ITEM_PICKUP_CROUCH_ANIM_ID,
                ..
            } => self.animation.is_clip_finished(),
            _ => true,
        }
    }

    /// Returns the stage `.anm` overlay relative path required by the active scripted event
    /// animation (`Some("data/chr/jms/jms_stg_town_east.anm")` during `0x4e21` crouch pickup;
    /// `None` otherwise), matching `PlayerGetStageAnime` (`SLUS_202.28` `0x00109f30`).
    #[must_use]
    pub fn active_event_anim_overlay_path(&self) -> Option<&'static str> {
        match self.event_anim {
            PlayerEventAnimState::Playing {
                anim_id: JamesStageClips::ITEM_PICKUP_CROUCH_ANIM_ID,
                ..
            } => Some(JamesStageClips::STAGE_COMMON_ANM_REL_PATH),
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

    /// Advance real delta time and consume all ready 60 Hz simulation ticks.
    ///
    /// Returns the number of fixed ticks processed.
    pub fn update(&mut self, delta_time: Duration) -> u32 {
        self.clock.advance(delta_time);
        let mut ticks_processed = 0;

        while self.clock.step() {
            self.tick();
            ticks_processed += 1;
        }

        ticks_processed
    }

    /// Execute a single fixed 60 Hz simulation tick.
    pub fn tick(&mut self) {
        self.tick_counter += 1;
        self.prev_player_position = self.scenario.player_position;
        self.prev_player_yaw = self.scenario.player_yaw;

        // 1. Poll and update gamepad state
        self.input.update();

        // 2. Handle flashlight toggle (`LightSpotOnOffCheck` @ `SLUS_202.28` `0x001aad70`)
        if self.input.state.light_toggle_pressed {
            let _ = self.scenario.toggle_flashlight();
        }

        // 3. Update character position and turning via authentic PS2 locomotion controller + SH2-93 camera bridge
        let dt = 1.0 / 60.0;
        let (locomotion_in, is_tank) = self.prepare_locomotion_for_camera();

        let out =
            self.locomotion
                .update(&locomotion_in, &mut self.scenario.player_yaw, dt, is_tank);

        // Apply locomotion delta with collision wall pushback and floor sampling
        let desired_pos = self.scenario.player_position + out.delta_position;
        self.scenario.player_position = self.collision.resolve_character_movement(
            self.scenario.player_position,
            desired_pos,
            &self.collision_config,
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
        if out.footstep_triggered {
            self.footstep_triggered_since_last_poll = true;
            self.blood_footstep_triggered = true;
        }
        let delta_mm = (self.scenario.player_position - self.prev_player_position).length();
        let is_running = matches!(
            out.state,
            LocomotionState::Run1
                | LocomotionState::Run2
                | LocomotionState::Run3
                | LocomotionState::StrafeLeftRun
                | LocomotionState::StrafeRightRun
        );
        self.scenario
            .playing_info
            .record_move_distance(delta_mm, is_running);
        if self.scenario.current_stage == 38 {
            self.scenario.playing_info.boat_clear_time += dt;
        }
        self.last_locomotion = out;

        // 3b. Synchronize character animation playback rate and gait phase with locomotion output (SH2-26 / 0x531a00)
        if !self.animation_locked {
            let cmd = LocomotionAnimationSync::resolve(
                self.animation.state(),
                &out,
                &self.locomotion_clips,
            );
            self.animation.apply_locomotion_command(cmd);
        } else {
            self.animation.set_playback_rate_scale(1.0);
        }

        // Fixed tick dt is 1/60s (approx 16.666 ms)
        self.animation.update(Duration::from_nanos(16_666_667));

        // 3b-ii. James exhausted heavy breathing (`PlayerCheckSoundUpper` `0x00284fd0` /
        // `sh2pc.exe` `FUN_0054a1d0`: SE `0x2B09` at volume `0.3` once per `TIRED_1` loop wrap
        // when relative frame >= `1`).
        if self.animation.state() == AnimationStateKind::Tired {
            let rel_frame = self.animation.relative_frame_offset().floor() as i32;
            if rel_frame < JAMES_TIRED_BREATH_TRIGGER_FRAME {
                self.tired_breath_latch = false;
            } else if !self.tired_breath_latch {
                self.tired_breath_triggered_since_last_poll = true;
                self.tired_breath_latch = true;
            }
        } else {
            self.tired_breath_latch = false;
        }

        // 3c. Step pocket flashlight sweep at 60 Hz
        self.flashlight_sweep.tick(
            self.scenario.player_position,
            self.scenario.player_yaw,
            false,
            &self.timing,
        );

        // 4. Update authentic PS2 camera with raycast wall clamping (clCheckHitEyes)
        let active_cam_mode = self.modern_camera.active_mode;
        let ps2_rx = if active_cam_mode == GameplayCameraMode::ClassicPs2Rail {
            self.input.state.right_stick_x
        } else {
            0.0
        };
        let ps2_ry = if active_cam_mode == GameplayCameraMode::ClassicPs2Rail {
            self.input.state.right_stick_y
        } else {
            0.0
        };
        self.camera.tick(
            self.scenario.player_position,
            self.scenario.player_yaw,
            ps2_rx,
            ps2_ry,
        );

        // `SLUS_202.28` `vcMoveAndSetCamera` (`0x0019df50`) and all `vc*` camera functions make
        // zero `cl*` / `clCheckHitEyes` collision calls — authored `.cam` `lim_rd` rail volumes
        // already guarantee valid camera placement (clamping an authored rail against `.cld`
        // walls yanks alcove/doorway shots like `er01.cam` Record #1 onto James's body). Only
        // apply `.cld` ray clamping to the synthetic fallback chase camera when no `.cam` file
        // is loaded.
        if self.camera.cam_file.is_none() {
            let eye_target = self.scenario.player_position + Vec3::new(0.0, -1200.0, 0.0);
            let filter = crate::collision::RaycastFilter::default();
            self.camera.curr_snapshot.eye =
                self.collision
                    .clamp_camera(eye_target, self.camera.curr_snapshot.eye, &filter);
        }

        // 4b. Step Over-the-Shoulder 3D / First-Person rig, .cld spring-arm, and look-coupled aiming (`SH2-93`)
        self.step_modern_camera_after_ps2_rail(&out);

        // 5. DualSense health heartbeat haptics
        if self.scenario.health <= 25.0 {
            // Pulsate heartbeat through DualSense voice-coil haptics every 40 ticks (~0.66s)
            if self.tick_counter.is_multiple_of(40) {
                self.input.trigger_haptics(HapticFeedback {
                    heavy_rumble: 0.2,
                    light_rumble: 0.0,
                    heartbeat_pulse: 1.0,
                    duration_ticks: 12,
                });
            }
        }
    }

    /// Sub-frame alpha factor (0.0 .. 1.0) for smooth rendering interpolation.
    #[inline]
    pub fn interpolation_alpha(&self) -> f32 {
        self.clock.alpha()
    }

    /// Evaluates the sub-frame interpolated player `(position, yaw)` between the previous and
    /// current 60 Hz simulation ticks for 120–240 Hz+ rendering.
    #[inline]
    pub fn interpolated_player_pose(&self, alpha: f32) -> (Vec3, f32) {
        let t = alpha.clamp(0.0, 1.0);
        let pos = self
            .prev_player_position
            .lerp(self.scenario.player_position, t);
        let yaw = lerp_angle_shortest(self.prev_player_yaw, self.scenario.player_yaw, t);
        (pos, yaw)
    }

    /// Evaluates the sub-frame Slerp-interpolated pocket flashlight `(origin, unit_direction)`.
    #[inline]
    pub fn interpolated_flashlight_ray(&self, alpha: f32) -> (Vec3, Vec3) {
        self.flashlight_sweep.interpolated_ray(alpha)
    }

    /// Evaluates deterministic fog flow time in seconds from elapsed 60 Hz ticks and sub-frame `alpha`.
    #[inline]
    pub fn deterministic_fog_time(&self, alpha: f32) -> f32 {
        self.timing.deterministic_fog_time(self.tick_counter, alpha)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simulation_core_dual_scenarios() {
        let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
        assert_eq!(
            sim.scenario.character,
            crate::scenario::PlayableCharacter::James
        );

        // Advance 1/30 second -> 2 ticks at 60 Hz
        let ticks = sim.update(Duration::from_millis(34));
        assert!(ticks >= 2);
        assert_eq!(sim.tick_counter, ticks as u64);

        // Switch to Maria's Born from a Wish
        sim.select_scenario(ScenarioKind::BornFromAWish);
        assert_eq!(
            sim.scenario.character,
            crate::scenario::PlayableCharacter::Maria
        );
        assert_eq!(sim.scenario.current_stage, 53);
    }

    #[test]
    fn test_sh2_26_simulation_locomotion_animation_sync() {
        let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);

        // 1. Half analog stick tilt walking (`stick_y = 0.595` -> after 0x52e110 deadzone filter `/ 0.79`, ~0.75 tilt)
        sim.input.state.left_stick_y = 0.395; // ~0.5 tilt after `/ 0.79`
        sim.tick();
        assert_eq!(sim.animation.state(), AnimationStateKind::Walk);
        let half_rate = sim.animation.effective_fps();

        // 2. Full analog stick tilt walking (`stick_y = 1.0` -> `1.0` tilt, `750.0` units/s)
        // PS2 fixed-point walk speed: 512 + 896 * ty (960 @ ty=0.5 -> 14.0625 fps; 1408 @ ty=1.0 -> 20.625 fps)
        sim.input.state.left_stick_y = 1.0;
        sim.tick();
        assert_eq!(sim.animation.state(), AnimationStateKind::Walk);
        let full_rate = sim.animation.effective_fps();
        assert!((half_rate - 14.0625).abs() < 1e-2);
        assert!((full_rate - 20.625).abs() < 1e-3);

        // Step 15 ticks in Walk to build up non-zero stride phase
        for _ in 0..15 {
            sim.tick();
        }
        let walk_rel_phase = sim.animation.relative_frame_offset();
        assert!(walk_rel_phase > 2.0);

        // 3. Engage Run (`is_running = true`) -> transitions to Run 1 with Mode 10 gait phase sync
        sim.input.state.is_running = true;
        sim.tick();
        assert_eq!(sim.animation.state(), AnimationStateKind::Run);
        assert!(sim.animation.is_gait_phase_synced_blend());
        assert!((sim.animation.effective_fps() - 22.5).abs() < 1e-3);
        // Relative frame offset advances smoothly from `walk_rel_phase` rather than resetting to 0.0
        assert!(sim.animation.relative_frame_offset() > walk_rel_phase);

        // 4. Accelerate through Run 1 -> Run 2 (26.25 fps) -> Run 3 (30.0 fps)
        for _ in 0..90 {
            sim.tick();
        }
        assert!(matches!(
            sim.animation.state(),
            AnimationStateKind::Run2 | AnimationStateKind::Run3
        ));
        if sim.animation.state() == AnimationStateKind::Run3 {
            assert!((sim.animation.effective_fps() - 30.0).abs() < 1e-3);
        }
    }

    #[test]
    fn test_sh2_50_automated_room_cam_switching_and_door_transitions() {
        use sh2_assets::formats::cam::CamSourceKind;

        let resolver = sh2_assets::AssetPathResolver::resolve();
        if !resolver.data_dir.join("bg/er/er01.cam").exists() {
            return;
        }

        // 1. Initial spawn in James's scenario (`er01`) automatically loads `sh2e/bg/er/er01.cam`
        let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
        assert_eq!(sim.scenario.current_room, "er01");
        assert_eq!(sim.camera.active_room_id.as_deref(), Some("er01"));
        assert!(sim.camera.cam_file.is_some());
        if resolver
            .sh2e_dir
            .as_ref()
            .is_some_and(|d| d.join("bg/er/er01.cam").exists())
        {
            assert_eq!(
                sim.camera.active_cam_source,
                Some(CamSourceKind::Sh2eeOverride)
            );
        }

        // 2. Door transition into Observation Deck (`ob01` via `EventExecMove` stage transition)
        let ob_req = StageTransitionCommand {
            dest_stage: 3, // Observation Deck (`ob01`)
            stage_change_mode: 0,
            is_connected_stage: true,
            observation_mode: false,
            dest_pos: [-18000.0, 0.0, 20000.0],
            dest_rot_y: 1.57,
        };
        assert!(sim.apply_stage_transition(&ob_req, None, true));
        assert_eq!(sim.scenario.current_stage, 3);
        assert_eq!(sim.scenario.current_room, "ob01");
        assert_eq!(sim.camera.active_room_id.as_deref(), Some("ob01"));
        assert_eq!(
            sim.camera.curr_snapshot.eye, sim.camera.prev_snapshot.eye,
            "camera.reset_to_player() must snap prev_snapshot == curr_snapshot on room transition"
        );

        // 3. Direct room transition within an area (`ap01` -> `rr21` -> Maria `ma61`)
        assert!(sim.transition_to_room("ap01", Vec3::new(0.0, 0.0, 0.0), 0.0, true));
        assert_eq!(sim.camera.active_room_id.as_deref(), Some("ap01"));

        assert!(sim.transition_to_room("rr21", Vec3::new(-100850.0, 0.0, -59400.0), 2.0, true));
        assert_eq!(sim.camera.active_room_id.as_deref(), Some("rr21"));
        assert_eq!(
            sim.camera.active_cam_source,
            Some(CamSourceKind::VanillaRetail)
        );
        assert_eq!(sim.camera.curr_snapshot.eye, sim.camera.prev_snapshot.eye);

        // 4. Maria's Born From a Wish Baldwin Mansion (`bg2/ma/ma61.cam` with SH2:EE override)
        assert!(sim.transition_to_room("ma61", Vec3::new(0.0, 0.0, 0.0), 0.0, true));
        assert_eq!(sim.camera.active_room_id.as_deref(), Some("ma61"));
        if resolver
            .sh2e_dir
            .as_ref()
            .is_some_and(|d| d.join("bg2/ma/ma61.cam").exists())
        {
            assert_eq!(
                sim.camera.active_cam_source,
                Some(CamSourceKind::Sh2eeOverride)
            );
        }
    }

    #[test]
    fn test_sh2_222_james_tired_breath_triggers_once_per_loop_wrap() {
        let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
        // Lock animation into `Tired` (`TIRED_1`: frames 281..=300, 20 frames @ 15 fps = 1.333 s / 80 ticks).
        sim.animation_locked = true;
        sim.animation
            .transition_to(AnimationStateKind::Tired, sim.locomotion_clips.tired);

        // Run 240 ticks (4.0 seconds = 3 full 1.333s loops of `TIRED_1`).
        let mut breath_count = 0usize;
        for _ in 0..240 {
            sim.tick();
            if sim.tired_breath_triggered_since_last_poll {
                sim.tired_breath_triggered_since_last_poll = false;
                breath_count += 1;
            }
        }
        assert_eq!(
            breath_count, 3,
            "SE 0x2B09 must fire exactly once per TIRED_1 loop wrap (at rel_frame >= 1)"
        );
    }
}
