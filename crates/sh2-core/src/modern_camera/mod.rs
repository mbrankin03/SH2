//! Toggleable Over-the-Shoulder (OTS) 3D & First-Person (FPS) camera subsystem (`SH2-93`).
//!
//! Operates alongside the untouched `Ps2CameraController` (`camera.rs`), providing:
//! - [`GameplayCameraMode`]: `ClassicPs2Rail`, `OverTheShoulder`, and `FirstPerson`.
//! - [`OtsCameraRig`] (`ots.rs`): Damped right/left-shoulder 3D orbit with look-coupled flashlight & weapon aiming.
//! - [`FirstPersonCameraRig`] (`first_person.rs`): Head-bone (`SH2-8`/`SH2-12`) eye anchoring, clamped pitch,
//!   configurable FOV (`55..=100 deg`), tuned near-clip (`8.0` units), subtle toggleable sway, and [`PlayerMeshVisibility`].
//! - [`SpringArmConfig`] (`spring_arm.rs`): `.cld` wall/ceiling/floor raycast boom & eye bounds containment.
//! - [`ExternalCameraHandoff`] (`handoff.rs`): Smooth `R3` cross-mode blending and `.dds` cutscene / 2D cutaway handoffs.

pub mod first_person;
#[cfg(test)]
mod first_person_tests;
pub mod frame;
pub mod handoff;
pub mod head_rig;
pub mod ots;
mod rig_step;
pub mod sim_bridge;
pub mod spring_arm;
#[cfg(test)]
mod tests;

use glam::Vec3;

use crate::camera::CameraSnapshot;
use crate::config::ControlOptions;
use crate::scenario::PlayableCharacter;

pub use first_person::{
    FirstPersonCameraRig, FirstPersonConfig, HeadBobMode, PlayerMeshVisibility,
    FIRST_PERSON_MAX_CONVERGENCE_DISTANCE, FIRST_PERSON_NEAR_CLIP_UNITS, STANDARD_NEAR_CLIP_UNITS,
};
pub use frame::{ModernCameraFrame, ModernCameraTickInput, QuickTurnPhase};
pub use handoff::{
    blend_snapshots, smoothstep01, snapshot_from_cutscene, CameraCyclePreset,
    ExternalCameraHandoff, GameplayCameraMode, ModeTransitionState,
};
pub use head_rig::{CharacterHeadRigSpec, NECK_OPENING_CLEAR_MARGIN_UNITS, NECK_TILT_SHARE};
pub use ots::{
    beam_quat_from_direction, OtsAimPhase, OtsCameraConfig, OtsCameraRig, OtsReticleState,
    OtsShoulderSide, ReticleMode,
};
pub use spring_arm::{
    constrain_eye_in_room, point_to_wall_distance_xz, sample_local_ceiling_y, solve_ots_spring_arm,
    sweep_ray_against_cld, OtsBoomQuery, SpringArmConfig, SpringArmState,
};

/// Unified stateful controller orchestrating `ClassicPs2Rail`, `OverTheShoulder`, and `FirstPerson` (`SH2-93`).
#[derive(Debug, Clone)]
pub struct ModernCameraRig {
    /// Selected gameplay camera mode (`ClassicPs2Rail`, `OverTheShoulder`, or `FirstPerson`).
    pub active_mode: GameplayCameraMode,
    /// Most recent `ControlOptions::default_camera_mode` applied via [`Self::apply_control_options`].
    /// Prevents unrelated option commits from resetting a live `R3`-toggled `active_mode` (`SH2-309`).
    last_applied_default_mode: Option<GameplayCameraMode>,
    /// `R3` live camera cycle subset preset.
    pub cycle_preset: CameraCyclePreset,
    /// Cross-mode smoothstep blend state.
    pub transition: ModeTransitionState,
    /// Scripted `.dds` cutscene & 2D puzzle cutaway handoff state machine.
    pub handoff: ExternalCameraHandoff,
    /// When `handoff` is [`ExternalCameraHandoff::ScriptedEventLocked`] due to a soft `.cam`
    /// `RoadType::Event`/`Effect` handoff (rather than a hard `ScriptCameraController` lock),
    /// stores the active road record index so `V`/`R3` can override it (`SH2-451`).
    pub soft_event_road_index: Option<usize>,
    /// Soft `.cam` event/effect road index overridden by the user via `V`/`R3`; cleared as soon
    /// as the player leaves that road (`SH2-451`).
    pub overridden_event_road_index: Option<usize>,
    /// Over-the-Shoulder 3D camera rig.
    pub ots: OtsCameraRig,
    /// Head-bone First-Person camera rig.
    pub first_person: FirstPersonCameraRig,
    /// Native-upgrade First-Person aiming (`ControlOptions::enable_modern_fps_aiming`, `SH2-312`).
    pub enable_modern_fps_aiming: bool,
    /// Native-upgrade First-Person head tracking during locked event anims
    /// (`ControlOptions::first_person_track_event_anim_head`, `SH2-312`).
    pub first_person_track_event_anim_head: bool,
    /// Previous-frame `R2` held state for rising-edge fire detection in modern FPS aiming (`SH2-312`).
    pub(crate) prev_fps_r2_held: bool,
    /// `.cld` spring-arm and room bounds collision tuning.
    pub spring_config: SpringArmConfig,
    /// Cross-mode transition duration in 60 Hz ticks (`18` = `0.30 s`).
    pub mode_blend_ticks: u16,
    /// Cutscene / cutaway handoff blend duration in 60 Hz ticks (`20` = `0.33 s`).
    pub handoff_blend_ticks: u16,
    /// Bug-room dying-flashlight battery intensity (`sh2pc.exe` `FUN_0050aa60` `0x0050aa60`:
    /// drains linearly from `7.0` down to `< 0.002` at `bug_room_flashlight_rate` per 60 Hz tick).
    pub bug_room_battery_intensity: f32,
    /// True on the tick the Bug Room battery hits `< 0.002` and triggers `sh2gfw_ForceOff_JmsSPOT`.
    pub bug_room_forced_off: bool,
    /// Previous 60 Hz tick output frame for 120–240 Hz sub-frame interpolation.
    pub prev_frame: ModernCameraFrame,
    /// Current 60 Hz tick output frame.
    pub curr_frame: ModernCameraFrame,
}

impl Default for ModernCameraRig {
    fn default() -> Self {
        Self::new()
    }
}

impl ModernCameraRig {
    /// Creates a new modern camera orchestrator defaulting to `ClassicPs2Rail`.
    pub fn new() -> Self {
        let initial = ModernCameraFrame::default();
        Self {
            active_mode: GameplayCameraMode::ClassicPs2Rail,
            last_applied_default_mode: None,
            cycle_preset: CameraCyclePreset::AllThree,
            transition: ModeTransitionState::Settled,
            handoff: ExternalCameraHandoff::GameplayActive,
            soft_event_road_index: None,
            overridden_event_road_index: None,
            ots: OtsCameraRig::default(),
            first_person: FirstPersonCameraRig::default(),
            enable_modern_fps_aiming: false,
            first_person_track_event_anim_head: false,
            prev_fps_r2_held: false,
            spring_config: SpringArmConfig::default(),
            mode_blend_ticks: 18,
            handoff_blend_ticks: 20,
            bug_room_battery_intensity:
                crate::timing::FlashlightSweepState::BUG_ROOM_BATTERY_MAX_INTENSITY,
            bug_room_forced_off: false,
            prev_frame: initial,
            curr_frame: initial,
        }
    }

    /// Synchronizes camera mode, `R3` preset, shoulder side, reticle, FPS FOV, and sway from [`ControlOptions`].
    pub fn apply_control_options(
        &mut self,
        opts: &ControlOptions,
        rail_snapshot: &CameraSnapshot,
        character: PlayableCharacter,
        player_pos: Vec3,
        player_yaw: f32,
    ) {
        self.cycle_preset = opts.camera_cycle_preset;
        self.ots.shoulder_side = opts.ots_shoulder;
        self.ots.reticle_mode = opts.ots_reticle;
        self.first_person.reticle_mode = opts.ots_reticle;
        self.first_person.config.fov_y_degrees =
            (opts.first_person_fov_deg as f32).clamp(55.0, 100.0);
        self.first_person.head_bob_mode = HeadBobMode::from_enabled(opts.first_person_head_bob);
        self.enable_modern_fps_aiming = opts.enable_modern_fps_aiming;
        self.first_person_track_event_anim_head = opts.first_person_track_event_anim_head;
        let default_changed = self.last_applied_default_mode != Some(opts.default_camera_mode);
        self.last_applied_default_mode = Some(opts.default_camera_mode);
        let target_mode = if opts.camera_cycle_preset == CameraCyclePreset::ClassicOnly
            && self.active_mode != GameplayCameraMode::ClassicPs2Rail
        {
            Some(GameplayCameraMode::ClassicPs2Rail)
        } else if default_changed && opts.default_camera_mode != self.active_mode {
            Some(opts.default_camera_mode)
        } else {
            None
        };
        if let Some(mode) = target_mode {
            self.set_mode_smooth(mode, rail_snapshot, character, player_pos, player_yaw);
        }
    }

    /// Smoothly transitions to `target_mode`, seeding OTS/FPS look yaw from the outgoing pose.
    pub fn set_mode_smooth(
        &mut self,
        target_mode: GameplayCameraMode,
        rail_snapshot: &CameraSnapshot,
        character: PlayableCharacter,
        player_pos: Vec3,
        player_yaw: f32,
    ) {
        if target_mode == self.active_mode {
            return;
        }
        let outgoing = if self.active_mode == GameplayCameraMode::ClassicPs2Rail
            && matches!(self.transition, ModeTransitionState::Settled)
        {
            *rail_snapshot
        } else {
            self.curr_frame.snapshot
        };
        let from_near = self.curr_frame.near_clip;

        match target_mode {
            GameplayCameraMode::OverTheShoulder => {
                self.ots.reset_to_player(player_pos, player_yaw);
            }
            GameplayCameraMode::FirstPerson => {
                let seed_yaw = if self.active_mode == GameplayCameraMode::OverTheShoulder {
                    self.ots.orbit_yaw
                } else {
                    player_yaw
                };
                self.first_person
                    .reset_to_player(character, player_pos, seed_yaw);
            }
            GameplayCameraMode::ClassicPs2Rail => {}
        }

        self.active_mode = target_mode;
        self.transition = ModeTransitionState::Crossfading {
            from_snapshot: outgoing,
            from_near_clip: from_near,
            elapsed_ticks: 0,
            duration_ticks: self.mode_blend_ticks.max(1),
        };
    }

    /// Cycles the gameplay camera mode via `R3` / `V`.
    ///
    /// Hard locks (`CutsceneLocked`, `BlendingIntoCutscene`, `CutawayPuzzleLocked`, and
    /// `ScriptCameraController` `ScriptedEventLocked`) block cycling. Soft `.cam`
    /// `RoadType::Event`/`Effect` handoffs (`soft_event_road_index.is_some()`) yield to `R3`/`V`,
    /// recording the overridden road index until the player exits that road (`SH2-451`).
    pub fn cycle_mode_r3(
        &mut self,
        rail_snapshot: &CameraSnapshot,
        character: PlayableCharacter,
        player_pos: Vec3,
        player_yaw: f32,
    ) -> GameplayCameraMode {
        if self.handoff.locks_camera_controls() {
            let soft_road = match self.handoff {
                ExternalCameraHandoff::ScriptedEventLocked { .. } => self.soft_event_road_index,
                _ => None,
            };
            if let Some(road_index) = soft_road {
                self.overridden_event_road_index = Some(road_index);
                self.soft_event_road_index = None;
                self.handoff = ExternalCameraHandoff::GameplayActive;
            } else {
                return self.active_mode;
            }
        }
        let next = self.active_mode.cycle_with_preset(self.cycle_preset);
        self.set_mode_smooth(next, rail_snapshot, character, player_pos, player_yaw);
        self.active_mode
    }

    /// Immediately snaps all camera rigs to `(player_pos, player_yaw)` (used on stage/room cuts).
    pub fn reset_to_player(
        &mut self,
        character: PlayableCharacter,
        player_pos: Vec3,
        player_yaw: f32,
        rail_snapshot: &CameraSnapshot,
    ) {
        self.ots.reset_to_player(player_pos, player_yaw);
        self.first_person
            .reset_to_player(character, player_pos, player_yaw);
        self.transition = ModeTransitionState::Settled;
        self.handoff = ExternalCameraHandoff::GameplayActive;
        self.soft_event_road_index = None;
        self.overridden_event_road_index = None;
        let (sy, cy) = player_yaw.sin_cos();
        let fwd = Vec3::new(sy, 0.0, cy);
        let snap = match self.active_mode {
            GameplayCameraMode::ClassicPs2Rail => *rail_snapshot,
            GameplayCameraMode::OverTheShoulder => CameraSnapshot {
                eye: player_pos + Vec3::new(0.0, self.ots.config.shoulder_height_y, 0.0)
                    - fwd * self.ots.config.hip_boom_distance,
                target: player_pos
                    + Vec3::new(0.0, self.ots.config.shoulder_height_y, 0.0)
                    + fwd * 1000.0,
                up: Vec3::new(0.0, -1.0, 0.0),
                fov_y: self.ots.config.hip_fov_y_radians,
            },
            GameplayCameraMode::FirstPerson => CameraSnapshot {
                eye: self.first_person.smoothed_eye,
                target: self.first_person.smoothed_eye + fwd * 1000.0,
                up: Vec3::new(0.0, -1.0, 0.0),
                fov_y: self.first_person.config.fov_y_degrees.to_radians(),
            },
        };
        let frame = ModernCameraFrame {
            active_mode: self.active_mode,
            snapshot: snap,
            near_clip: if self.active_mode == GameplayCameraMode::FirstPerson {
                self.first_person.config.near_clip_units
            } else {
                STANDARD_NEAR_CLIP_UNITS
            },
            player_visibility: if self.active_mode == GameplayCameraMode::FirstPerson {
                PlayerMeshVisibility::HideHeadOnly
            } else {
                PlayerMeshVisibility::FullBody
            },
            reticle: OtsReticleState::Hidden,
            aim_origin: player_pos
                + Vec3::new(0.0, crate::combat::FALLBACK_WEAPON_CHEST_Y_OFFSET_MM, 0.0),
            aim_dir: fwd,
            aim_convergence_point: None,
            flashlight_origin: crate::timing::FlashlightSweepState::compute_pocket_origin(
                player_pos, player_yaw,
            ),
            flashlight_dir: fwd,
        };
        self.prev_frame = frame;
        self.curr_frame = frame;
    }
}
