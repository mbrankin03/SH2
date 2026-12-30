//! Simulation engine orchestrating fixed 60 Hz ticks, timing constants, camera, scenario, and input.

mod camera_sync;
mod event_and_stage;
#[cfg(test)]
mod tests;
mod tick;

use glam::Vec3;

use crate::animation::{
    AnimationStateKind, CharacterAnimationController, CharacterLocomotionClips,
    PlayerEventAnimState,
};
use crate::camera::Ps2CameraController;
use crate::clock::EngineClock;
use crate::collision::{CollisionConfig, CollisionWorld, SurfaceMaterial};
use crate::input::InputManager;
use crate::locomotion::{
    LocomotionOutput, LocomotionState, PlayerEventMoveController, PlayerLocomotionController,
};
use crate::modern_camera::ModernCameraRig;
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
    /// Scripted camera shake state (`sh2pc.exe` `FUN_0051d020` / `FUN_0051e920`, `DAT_01f81210`).
    pub camera_quake: crate::camera::CameraQuakeState,
    /// Toggleable Over-the-Shoulder 3D & First-Person camera orchestrator (`SH2-93`).
    pub modern_camera: ModernCameraRig,
    /// Exponential damper tracking background PS2 Rail eye distance for modern-camera fog parity (`SH2-339`).
    pub modern_camera_fog_damper: crate::fog::ModernCameraFogDamper,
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
    /// Persistent dual-cylinder player collision column (`PlayerSetColumn_SetTarget` /
    /// `CloseToTarget` `0x00107d40` / `0x00108010`, gated by `clPermitColumnExpansion`).
    pub player_column: crate::collision::PlayerColumnState,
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
    /// Unit floor surface normal sampled from `.cld` beneath the player's feet (`SLUS_202.28`
    /// `clCheckHitEyesOnlyFloor` `Chacter/m3_play.c:884-894` `_DAT_003c8140`), fed into
    /// `PlayerUpdatePosition3D` (`0x0011c340`, `Chacter/m3_play_3d.c:3039-3042`) for `cos(nx)^2`
    /// and `cos(nz)^2` slope slowdown (`SH2-260`).
    pub active_floor_normal: Vec3,
    /// Whether at least one footstep was triggered during the most recent `update()` call (across any 60 Hz sub-ticks).
    pub footstep_triggered_since_last_poll: bool,
    /// Separate footstep trigger consumed by `BloodEffectSystem` (`BloodStick00`) so audio SFX never steals it.
    pub blood_footstep_triggered: bool,
    /// Whether James exhausted breathing (`SE_JAMES_TIRED_BREATH` `0x2B09`, vol `0.3`) triggered
    /// during the most recent `update()` call (`PlayerCheckSoundUpper` `0x00284fd0` / `FUN_0054a1d0`).
    pub tired_breath_triggered_since_last_poll: bool,
    /// `Some(is_on)` when the pocket flashlight was toggled via gamepad `light_toggle_pressed`
    /// during the most recent `update()` call (`EventMain` `0x001a7810:264-268`,
    /// `LightSpotOnOffSet` `0x001aadd0`), consumed by `sh2-app` to play the click SFX.
    pub flashlight_toggled_since_last_poll: Option<bool>,
    /// Edge-trigger latch (`DAT_003c836c` / `DAT_01fb806c`) ensuring `0x2B09` fires once per `TIRED_1` loop.
    tired_breath_latch: bool,
    /// When true, locomotion state changes do not overwrite the active animation clip.
    pub animation_locked: bool,
    /// Active demo/cutscene mode flag (`sc->flag & 0x2000`, set by `SCNowDemoEventSwitch`
    /// `0x0011e730` in `Chacter/m3_sc.c` / `sh2pc.exe` `FUN_00538990` `0x00538990`).
    ///
    /// When `true`, `PlayerFunction` (`0x0010ede0`, `Chacter/m3_play.c:4272-4305`) bypasses
    /// gameplay input, locomotion, animation, and `PlayerCheckSound` (`0x00286000`) while
    /// zeroing fatigue (`_DAT_003c83f0` / `DAT_01fb80f4`) and idle timer (`_DAT_003c83d4` /
    /// `DAT_01fb80d8`).
    pub demo_event_active: bool,
    /// Active scripted player event animation override (`PlayerEventAnimeSet` `0x00283950`,
    /// `EventExecItem` `0x001aa260` / `EvSubItemGetAndAnim` `0x001ac470`).
    pub event_anim: PlayerEventAnimState,
    /// `true` while `ModernCameraRig` is locked into `ScriptedEventLocked` by an active `.cam`
    /// `RoadType::Event` or warp `RoadType::Effect` volume (`vcRetRoadUsePriority` `0x00197a10` /
    /// `0x0051a500`, `SH2-260`).
    pub(crate) cam_event_road_locked: bool,
    /// Latest evaluated model-space bone-8 transform (`HERO_HEAD_BONE_INDEX = 8`) fed from
    /// [`Self::set_player_skeleton_pose`], composed with live `(player_position, player_yaw)` each
    /// tick to drive `vcMakeHeroHeadPos` (`SLUS_202.28` `0x0019e320`).
    pub(crate) hero_head_bone_model: Option<glam::Mat4>,
    /// Smoothed Search View right-stick neck angles (`PlayerCheckNeckAngle` `0x00108e10` ->
    /// `vcPreSetCharaDataForCamera` `0x0026f780`) driving `vcMakeFarWatchTgtPos` (`0x00199760`).
    pub search_neck_look: crate::animation::HeadLookTracker,
    /// Set by the runtime when `CombatController::mode != CombatMode::Free` (`Raise`/`Ready`/
    /// `Swing`/`Shot`/`Rebound`/`Lower`/`Hurt`/`Stomp`) so Search View camera and James head-look
    /// suppress in exact lockstep (`PlayerCheckNeckAngle` `0x00108e10`, `m3_play.c:1502-1581`).
    pub combat_search_view_suppressed: bool,
    /// When `true`, `tick()` locks player stick locomotion and turning (`lower_st == 0x19`
    /// in `SLUS_202.28` `Chacter/m3_play_2d.c:1278,1949` / `sh2pc.exe` `FUN_005594b0` `0x005594b0`),
    /// preventing input jitter against hazards such as `ru21` flames while in `Hurt`/`Dying`/`Dead`.
    pub hurt_movement_locked: bool,
    /// Active smooth recoil velocity state stepped at 60 Hz during [`Self::hurt_movement_locked`].
    pub hurt_recoil: Option<crate::combat::HurtRecoilState>,
    /// Reusable zero-allocation scratch buffer for [`Self::sync_camera_enemies_from_ai`].
    pub(crate) camera_enemy_scratch: Vec<crate::event_camera::EnemyCameraTarget>,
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
        camera.load_room_cam(&scenario.current_room, false);
        if crate::campaign::room_name::room_id_glb_crd(&scenario.current_room).is_none() {
            let init_glb_crd = crate::campaign::room_name::stage_glb_crd(scenario.current_stage);
            if init_glb_crd != 0 {
                camera.set_stage_glb_crd(init_glb_crd);
            }
        }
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

        let is_maria = scenario.character == crate::scenario::PlayableCharacter::Maria;
        let player_column = crate::collision::PlayerColumnState::new(init_pos, is_maria);
        Self {
            clock: EngineClock::new(60),
            camera,
            camera_quake: crate::camera::CameraQuakeState::default(),
            modern_camera,
            modern_camera_fog_damper: crate::fog::ModernCameraFogDamper::default(),
            stick_sensitivity: 1.0,
            scenario,
            prev_player_position: init_pos,
            prev_player_yaw: init_yaw,
            flashlight_sweep: FlashlightSweepState::new(init_pos, init_yaw),
            rowboat: RowboatController::new(init_pos, init_yaw),
            input: InputManager::new(Default::default()),
            collision: CollisionWorld::new(),
            collision_config: CollisionConfig::default(),
            player_column,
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
            active_floor_normal: Vec3::new(0.0, -1.0, 0.0),
            footstep_triggered_since_last_poll: false,
            blood_footstep_triggered: false,
            tired_breath_triggered_since_last_poll: false,
            flashlight_toggled_since_last_poll: None,
            tired_breath_latch: false,
            animation_locked: false,
            demo_event_active: false,
            event_anim: PlayerEventAnimState::None,
            cam_event_road_locked: false,
            hero_head_bone_model: None,
            search_neck_look: crate::animation::HeadLookTracker::default(),
            combat_search_view_suppressed: false,
            hurt_movement_locked: false,
            hurt_recoil: None,
            camera_enemy_scratch: Vec::with_capacity(crate::event_camera::VC_MAX_CAMERA_TARGETS),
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
        self.camera
            .load_room_cam(&self.scenario.current_room, false);
        if crate::campaign::room_name::room_id_glb_crd(&self.scenario.current_room).is_none() {
            let glb_crd = crate::campaign::room_name::stage_glb_crd(self.scenario.current_stage);
            if glb_crd != 0 {
                self.camera.set_stage_glb_crd(glb_crd);
            }
        }
        self.camera
            .reset_to_player(self.scenario.player_position, self.scenario.player_yaw);
        self.modern_camera.reset_to_player(
            self.scenario.character,
            self.scenario.player_position,
            self.scenario.player_yaw,
            &self.camera.curr_snapshot,
        );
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

    /// Steps [`Self::player_column`] using `clPermitColumnExpansion` (`SLUS_202.28` `0x0013a750`
    /// / `sh2pc.exe` `0x005252a0`) for the current `RoomNameJms()` room index and syncs
    /// [`Self::collision_config`]'s radius to the converged `move_col.radius`.
    pub fn step_player_column_for_combat(
        &mut self,
        mode: crate::combat::CombatMode,
        weapon: crate::combat::WeaponGrip,
        extra_override_to_base: bool,
    ) {
        self.player_column.is_maria =
            self.scenario.character == crate::scenario::PlayableCharacter::Maria;
        let glb_crd = crate::campaign::room_name::room_id_glb_crd(&self.scenario.current_room)
            .unwrap_or_else(|| {
                crate::campaign::room_name::stage_glb_crd(self.scenario.current_stage)
            });
        let pos = self.scenario.player_position;
        let room_id = crate::campaign::room_name::room_name(pos.x, pos.z, glb_crd) as usize;
        let action = crate::collision::PlayerColumnAction::from_combat_state(mode, weapon);
        self.player_column.step_for_room(
            pos,
            self.scenario.player_yaw,
            action,
            room_id,
            extra_override_to_base,
        );
        if self.player_column.move_col.active {
            self.collision_config.radius = self.player_column.move_col.radius;
        }
    }
}

#[cfg(test)]
mod sh2_287_column_wiring_tests {
    use super::*;
    use crate::combat::{CombatMode, WeaponGrip};

    #[test]
    fn simulation_core_steps_player_column_gated_by_room_expansion() {
        let mut sim = SimulationCore::default();
        // Restroom (`er01`, `glb_crd = 6`, cell `0x1d0`) -> `RoomNameJms == 1` (`clPermColExpFlg[1] == 0`):
        // aiming Hunting Rifle (weapon_id 3, 325mm target) stays clamped at base 175.0 mm.
        sim.scenario.current_room = "er01".to_string();
        sim.scenario.player_position = Vec3::new(-19500.0, 0.0, 19500.0);
        for _ in 0..40 {
            sim.step_player_column_for_combat(CombatMode::Ready, WeaponGrip::HuntingRifle, false);
        }
        assert!(
            (sim.collision_config.radius - crate::collision::JAMES_MOVE_RADIUS).abs() < 1e-4,
            "er01 should clamp column to 175.0 mm, got {}",
            sim.collision_config.radius
        );

        // Observation Deck (`ob01`, `glb_crd = 5`) -> `RoomNameJms == 2` (`clPermColExpFlg[2] == 1`):
        // aiming Hunting Rifle expands `collision_config.radius` to 325.0 mm.
        sim.scenario.current_room = "ob01".to_string();
        sim.scenario.player_position = Vec3::new(0.0, 0.0, 0.0);
        for _ in 0..40 {
            sim.step_player_column_for_combat(CombatMode::Ready, WeaponGrip::HuntingRifle, false);
        }
        assert!(
            (sim.collision_config.radius - 325.0).abs() < 1e-4,
            "ob01 should expand column to 325.0 mm, got {}",
            sim.collision_config.radius
        );
    }
}
