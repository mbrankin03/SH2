//! Camera controller state, configuration, room `.cam` loading, and subframe interpolation.

mod cam_loading;

use crate::types::camera::CameraState;
use glam::{Mat4, Vec3};
use sh2_assets::formats::cam::{CamFile, CamSourceKind};

use super::{
    fixed_angle, kinematics, locus_door, road_bank, road_priority, CameraMovementType,
    PS2_DEFAULT_PROJECTION_Z,
};

/// Gameplay projection focal-distance ramp state mirroring `_vcProjectionParam`
/// (`SLUS_202.28` `0x010e5a90`, `vcSetProjectionValue` `0x0019db80` &
/// `vcChangeProjectionValue` `0x0019dc50`, `vc_main.c:4101-4160`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectionRampState {
    /// Active screen projection distance `scr_z` (`_VbScreenInfo`, default `448.0`).
    pub current_scr_z: f32,
    /// Starting `scr_z` when the current ramp was scheduled (`_DAT_010e5a94`).
    pub start_scr_z: f32,
    /// Target `scr_z` (`_vcProjectionParam`).
    pub target_scr_z: f32,
    /// Per-tick delta (`_DAT_010e5a98 = (target - start) / frames`).
    pub step_per_tick: f32,
    /// Ramp mode (`_DAT_010e5a9c`: `0` = idle, `1` = linear ramp, `2` = instant snap).
    pub mode: u8,
}

impl Default for ProjectionRampState {
    fn default() -> Self {
        Self {
            current_scr_z: PS2_DEFAULT_PROJECTION_Z,
            start_scr_z: PS2_DEFAULT_PROJECTION_Z,
            target_scr_z: PS2_DEFAULT_PROJECTION_Z,
            step_per_tick: 0.0,
            mode: 0,
        }
    }
}

impl ProjectionRampState {
    /// Schedules a projection change (`SLUS_202.28` `vcSetProjectionValue` `0x0019db80`).
    pub fn schedule(&mut self, scr_z: f32, frames: u16) {
        let target = if scr_z == 0.0 {
            PS2_DEFAULT_PROJECTION_Z
        } else {
            scr_z
        };
        self.target_scr_z = target;
        self.start_scr_z = self.current_scr_z;
        if frames < 2 {
            self.step_per_tick = 0.0;
            self.mode = 2;
        } else {
            self.step_per_tick = (target - self.current_scr_z) / f32::from(frames);
            self.mode = 1;
        }
    }

    /// Steps the active projection ramp by one tick (`SLUS_202.28` `vcChangeProjectionValue` `0x0019dc50`).
    pub fn step(&mut self) -> f32 {
        match self.mode {
            2 => {
                self.mode = 0;
                self.current_scr_z = self.target_scr_z;
            }
            1 => {
                self.current_scr_z += self.step_per_tick;
                if self.start_scr_z < self.target_scr_z {
                    if self.current_scr_z > self.target_scr_z {
                        self.mode = 0;
                        self.current_scr_z = self.target_scr_z;
                    }
                } else if self.current_scr_z < self.target_scr_z {
                    self.mode = 0;
                    self.current_scr_z = self.target_scr_z;
                }
            }
            _ => {}
        }
        self.current_scr_z
    }
}

/// Snapshot of camera transforms for sub-frame alpha interpolation between 60 Hz ticks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraSnapshot {
    /// World position (Y pointing down as in original PS2 engine).
    pub eye: Vec3,
    /// Look-at target position.
    pub target: Vec3,
    /// Camera up vector.
    pub up: Vec3,
    /// Field of view in radians.
    pub fov_y: f32,
}

impl Default for CameraSnapshot {
    fn default() -> Self {
        Self {
            eye: Vec3::new(0.0, -1700.0, -3000.0),
            target: Vec3::new(0.0, -1700.0, 0.0),
            up: Vec3::new(0.0, -1.0, 0.0),
            fov_y: kinematics::fov_y_from_ps2_projection_unclamped(
                kinematics::PS2_DEFAULT_PROJECTION_SCR_Z,
            ),
        }
    }
}

/// Camera controller maintaining the authentic PS2 camera state and interpolation.
pub struct Ps2CameraController {
    /// Internal low-level camera state matching runtime `_VC_WORK`.
    pub raw_state: CameraState,
    /// Active movement type.
    pub mv_type: CameraMovementType,
    /// Currently active road record index in `cam_file`, if any.
    pub active_road_index: Option<usize>,
    /// Loaded `.cam` trigger volume definition file for the active room (or merged outdoor global + tile bank).
    pub cam_file: Option<CamFile>,
    /// Multi-slot resident outdoor `.cam` bank keeping `<area>GB.cam` alongside active tile `.cam`s (`SH2-184`).
    pub road_bank: road_bank::OutdoorCamBank,
    /// Canonical lowercase room identifier of the currently loaded `.cam` file (e.g. `"er01"`, `"ob01"`, `"rr21"`).
    pub active_room_id: Option<String>,
    /// Source pack (`Sh2eeOverride` vs `VanillaRetail`) of the currently loaded `.cam` file (`SH2-50`).
    pub active_cam_source: Option<CamSourceKind>,
    /// Previous tick snapshot for interpolation.
    pub prev_snapshot: CameraSnapshot,
    /// Current tick snapshot.
    pub curr_snapshot: CameraSnapshot,
    /// Search camera neck yaw angle in radians (`PlayerGetNeckAngleY`, `_DAT_012027f4`).
    pub search_yaw_offset: f32,
    /// Search camera neck pitch angle in radians (`PlayerGetNeckAngleX`, `_DAT_012027f0`).
    pub search_pitch_offset: f32,
    /// Target camera eye position (synced with `raw_state.cam_pos`).
    pub ideal_eye: Vec3,
    /// Target camera look-at position (synced with watch target along `cam_mat_ang`).
    pub ideal_target: Vec3,
    /// Dynamic viewport aspect-ratio rail clearance and intra-room warp transition configuration (`SH2-53`).
    pub aspect_rail_config: crate::widescreen_rail::AspectRailConfig,
    /// Active doorway transit session (`_VC_THROUGH_DOOR_CAM_PARAM`, `SLUS_202.28` `0x00196e00`, `sh2pc.exe` `0x0051b0c0`).
    pub through_door_session: locus_door::ThroughDoorSession,
    /// Nearest world item within `5000.0` mm (`vcSetNearestItemDataInVC_WORK`, `0x001971a0`).
    pub nearest_item: road_priority::NearestItemData,
    /// Optional nearest enemy `(xz_dist_mm, center_y_mm)` for `vcRetSelfViewEffectRate` & `vcMakeFarWatchTgtPos`.
    pub nearest_enemy: Option<(f32, f32)>,
    /// Elapsed Mode 3 (`SELF_VIEW`) breathing noise timer in seconds (`_vcSelfViewTimer`, `0x0019d8e0`).
    pub self_view_timer_sec: f32,
    /// Active stage global coordinate ID (`Stage_Data::glb_crd` at `_stage + 0x24`, `1..=16`; e.g.,
    /// `1` = `ca*` Forest/East South Vale, `2` = `cb*` West South Vale, `3` = `cc*` Town Night,
    /// `4` = `cd*` Toluca Lake, `5` = `ob01` Observation Deck, `6` = `er*` Restroom, `9` = `ap*`)
    /// used by `vcAdjTgtMvVecYByCurNearRoad`, `vcMakeFarWatchTgtPos`, `vcAdjustWatchYLimitHighWhenFarView`,
    /// `vcGetUseWatchAndCamMvParam`, and `vcRetPrioStgEvnt`.
    pub stage_id: i32,
    /// `true` when James is rowing the Toluca Lake boat (`_sh2jms->flags & 0x20000`).
    pub on_boat: bool,
    /// `true` while the L2 / Search View button is held (`PlayerSearchVIewButtonCheck`, `VC_WORK.flags & 0x200`).
    pub search_button_pressed: bool,
    /// Player crouch / event camera blend rate `[0.0, 1.0]` (`_VC_CAMERA_INTINFO::ev_cam_rate` at
    /// `SLUS_202.28` `0x010f06d8` / `sh2pc.exe` `0x01f8db68`, read by `vcMoveAndSetCamera`
    /// `0x0019df50` & `FUN_005193a0` `0x005193a0`).
    pub crouch_rate: f32,
    /// Optional evaluated world-space 4×4 transform of James's head bone (`HERO_HEAD_BONE_INDEX = 8`,
    /// `SLUS_202.28` `vcPreSetCharaDataForCamera` `0x0026f780` `0x012027b0` / `sh2pc.exe`
    /// `FUN_00521d10` `0x00521d10` `DAT_01f80ce0`), driving `vcMakeHeroHeadPos` (`0x0019e320`).
    /// When `None`, falls back to `player_pos.y - CHARA_FALLBACK_HEAD_HEIGHT_MM` (`-950.0` mm).
    pub hero_head_bone_world: Option<Mat4>,
    /// Active gameplay projection focal-distance ramp (`vcSetProjectionValue` `0x0019db80` / `vcChangeProjectionValue` `0x0019dc50`).
    pub projection_ramp: ProjectionRampState,
    /// Whether the most recent camera tick moved smoothly (`vcRetSmoothCamMvF` `0x00196360`).
    pub last_move_smooth: bool,
    /// Whether the most recent camera tick performed an instant warp cut
    /// (`vcSetCurNearRoadInVC_WORK` `0x00197af0` `VC_RD_WARP_IN_F`/`VC_RD_WARP_OUT_F`,
    /// `vcWarpForFixAngCam` `0x00252980`, or `vcSetFirstCamWork` `0x00195ad0`, `SH2-309`).
    pub last_tick_warp_cut: bool,
}

impl Default for Ps2CameraController {
    fn default() -> Self {
        Self::new()
    }
}

impl Ps2CameraController {
    /// Create a new camera controller initialized to PS2 default framing.
    pub fn new() -> Self {
        let initial = CameraSnapshot::default();
        let raw_state = CameraState {
            old_cam_excl_area_r: -1.0,
            watch_tgt_max_y: 50_000.0,
            ..Default::default()
        };
        Self {
            raw_state,
            mv_type: CameraMovementType::Chase,
            active_road_index: None,
            cam_file: None,
            road_bank: road_bank::OutdoorCamBank::default(),
            active_room_id: None,
            active_cam_source: None,
            prev_snapshot: initial,
            curr_snapshot: initial,
            search_yaw_offset: 0.0,
            search_pitch_offset: 0.0,
            ideal_eye: initial.eye,
            ideal_target: initial.target,
            aspect_rail_config: crate::widescreen_rail::AspectRailConfig::default(),
            through_door_session: locus_door::ThroughDoorSession::default(),
            nearest_item: road_priority::NearestItemData::default(),
            nearest_enemy: None,
            self_view_timer_sec: 0.0,
            stage_id: 0,
            on_boat: false,
            search_button_pressed: false,
            crouch_rate: 0.0,
            hero_head_bone_world: None,
            projection_ramp: ProjectionRampState::default(),
            last_move_smooth: true,
            last_tick_warp_cut: false,
        }
    }

    /// Sets the active stage global coordinate ID (`Stage_Data::glb_crd` at `_stage + 0x24`, `1..=16`).
    #[inline]
    pub fn set_stage_glb_crd(&mut self, glb_crd: i32) {
        self.stage_id = glb_crd;
    }

    /// Returns the active stage global coordinate ID (`Stage_Data::glb_crd` at `_stage + 0x24`).
    #[inline]
    #[must_use]
    pub const fn stage_glb_crd(&self) -> i32 {
        self.stage_id
    }

    /// Starts a Mode 5 (`THROUGH_DOOR`) doorway transition session (`vcSetTHROUGH_DOOR_CAM_PARAM_in_VC_WORK`, `0x00196e00`).
    pub fn activate_through_door(&mut self, player_pos: Vec3, player_yaw: f32, is_outdoor: bool) {
        self.through_door_session
            .activate(player_pos, player_yaw, is_outdoor);
    }

    /// Ends an active Mode 5 (`THROUGH_DOOR`) doorway transition session (`0x00196e6c`).
    pub fn deactivate_through_door(&mut self) {
        self.through_door_session.deactivate();
    }

    /// Scans up to 20 nearby world items within `5000.0` mm (`vcSetNearestItemDataInVC_WORK`, `0x001971a0`).
    pub fn update_nearest_item(
        &mut self,
        player_pos: Vec3,
        player_status_flags: u32,
        candidates: &[road_priority::CameraItemCandidate],
    ) {
        self.nearest_item =
            road_priority::find_nearest_item_data(player_pos, player_status_flags, candidates);
    }

    /// Configure dynamic viewport aspect-ratio rail clearance (PS2 world mm) and intra-room
    /// `VC_RD_WARP_OUT_F` / `VC_RD_WARP_IN_F` smoothing policy (`SH2-53`).
    pub fn set_aspect_rail_config(&mut self, config: crate::widescreen_rail::AspectRailConfig) {
        self.aspect_rail_config = config;
    }

    /// Enable dynamic widescreen rail wall clearance for `viewport_aspect` (`W / H`, dimensionless),
    /// scaling `vcAdjustXzInLimAreaUsingMIN_IN_ROAD_DIST` (`0x0019b700`) margins when `aspect > 4.0 / 3.0` (`SH2-53`).
    pub fn enable_dynamic_widescreen_clearance(&mut self, viewport_aspect: f32) {
        let policy = self.aspect_rail_config.transition_policy;
        self.aspect_rail_config =
            crate::widescreen_rail::AspectRailConfig::dynamic_widescreen(viewport_aspect)
                .with_transition_policy(policy);
    }

    /// Set the intra-room `.cam` volume warp transition policy (`SH2-53`, preserving instant cuts on `reset_to_player`).
    pub fn set_intra_room_transition_policy(
        &mut self,
        policy: crate::widescreen_rail::IntraRoomTransitionPolicy,
    ) {
        self.aspect_rail_config.transition_policy = policy;
    }

    /// Clamps `pos` (PS2 world mm, Y-down) within a `_VC_ROAD_AREA` rail using PS2
    /// `vcAdjustXzInLimAreaUsingMIN_IN_ROAD_DIST` (`0x0019b700`) and `vcGetMinInRoadDist` (`0x001a6bd0`)
    /// in authentic 4:3 CRT mode (`400.0` mm indoor, `500.0` mm outdoor).
    pub fn clamp_to_road_rail(
        rail: &sh2_assets::formats::cam::RoadArea,
        pos: Vec3,
        is_outdoor: bool,
    ) -> Vec3 {
        crate::widescreen_rail::clamp_to_road_rail_with_config(
            rail,
            pos,
            is_outdoor,
            &crate::widescreen_rail::AspectRailConfig::authentic_ps2_4x3(),
        )
    }

    /// Clamps `pos` (PS2 world mm, Y-down) within a `_VC_ROAD_AREA` rail using dynamic viewport
    /// aspect-ratio wall clearance (`SH2-53`, `vcAdjustXzInLimAreaUsingMIN_IN_ROAD_DIST` `0x0019b700`).
    pub fn clamp_to_road_rail_with_config(
        rail: &sh2_assets::formats::cam::RoadArea,
        pos: Vec3,
        is_outdoor: bool,
        config: &crate::widescreen_rail::AspectRailConfig,
    ) -> Vec3 {
        crate::widescreen_rail::clamp_to_road_rail_with_config(rail, pos, is_outdoor, config)
    }

    /// Returns `true` while a Mode 5 (`THROUGH_DOOR`) doorway camera transition is active
    /// (`vcSetTHROUGH_DOOR_CAM_PARAM_in_VC_WORK`, `SLUS_202.28` `0x00196e00`).
    #[inline]
    #[must_use]
    pub const fn is_through_door_active(&self) -> bool {
        !matches!(
            self.through_door_session.phase,
            locus_door::ThroughDoorPhase::Inactive
        )
    }

    /// Returns `Some(did_warp_cut_this_tick)` when the currently active `.cam` road record is an
    /// authored event/cinematic cut that takes soft priority over modern OTS/FPS cameras
    /// (`vcRetRoadUsePriority`, `SLUS_202.28` `0x00197a10` `view/vc_main.c:1278-1318` /
    /// `sh2pc.exe` `FUN_0051a500` `0x0051a500` `sh2pc_00510000.c:7679-7703`):
    /// - `RoadType::Event` (`2`, priority `6`), excluding playable `Chase` arenas without
    ///   `VC_RD_LIM_UP_FAR_VIEW_F` (`0x0010`) (e.g. `ap88.cam[2]`, `cc10..24`), or
    /// - `RoadType::Effect` (`1`, priority `5`) with `VC_RD_WARP_IN_F` (`0x0002`), excluding
    ///   playable `Chase` arenas without `VC_RD_LIM_UP_FAR_VIEW_F` (e.g. `ru73.cam[5]`,
    ///   `cb46.cam[3]`), while retaining `ap30.cam[4]` (`flags = 0x0016`,
    ///   `VC_RD_LIM_UP_FAR_VIEW_F` set, `SH2-309`).
    ///
    /// The returned `bool` reflects [`Self::last_tick_warp_cut`] (whether an actual warp cut
    /// occurred on the current tick in `vcSetCurNearRoadInVC_WORK` `0x00197af0`), NOT the static
    /// `VC_RD_WARP_IN_F` bit, so non-cut frames inside a moving event/effect rail preserve
    /// `prev_frame` for smooth 120–240 Hz sub-frame interpolation (`SH2-309`).
    pub fn active_event_road_handoff(&self) -> Option<bool> {
        self.active_event_road_handoff_with_index()
            .map(|(_, is_warp)| is_warp)
    }

    /// Returns `Some((road_index, did_warp_cut_this_tick))` for soft `.cam` `RoadType::Event` /
    /// warp `RoadType::Effect` handoffs so [`crate::modern_camera::ModernCameraRig`] can track
    /// user `V`/`R3` overrides per road index (`SH2-451`).
    pub fn active_event_road_handoff_with_index(&self) -> Option<(usize, bool)> {
        let idx = self.active_road_index?;
        let rec = self.cam_file.as_ref()?.records.get(idx)?;
        let has_warp_in_flag = (rec.flags & sh2_assets::formats::cam::VC_RD_WARP_IN_F) != 0;
        let has_lim_up_far_view =
            (rec.flags & sh2_assets::formats::cam::VC_RD_LIM_UP_FAR_VIEW_F) != 0;
        // Normal playable `Chase` boss/street rails (e.g. `ap88.cam[2]`, `ru73.cam[5]`, `cc10..24`)
        // omit `VC_RD_LIM_UP_FAR_VIEW_F` and must not force-lock modern OTS/FPS cameras (`SH2-451`).
        // Authored showcase rails such as `ap30.cam[4]` (`flags = 0x0016`) keep soft handoff (`SH2-309`).
        if rec.cam_mv_type == CameraMovementType::Chase && !has_lim_up_far_view {
            return None;
        }
        match rec.rd_type {
            sh2_assets::formats::cam::RoadType::Event => Some((idx, self.last_tick_warp_cut)),
            sh2_assets::formats::cam::RoadType::Effect if has_warp_in_flag => {
                Some((idx, self.last_tick_warp_cut))
            }
            _ => None,
        }
    }

    /// Triggers `vcWarpForFixAngCam` (`0x00252980`) when the active road is `FixedAngle` (Mode 2)
    /// and the character faces ≥ 135° away from the fixed angle (`kind_id == 1`).
    ///
    /// Returns `true` if the camera flipped 180° and requires a warp snap on the next tick.
    pub fn trigger_fixed_angle_search_warp(&mut self, player_yaw: f32) -> bool {
        let Some(rec) = self
            .active_road_index
            .and_then(|idx| self.cam_file.as_ref()?.records.get(idx))
        else {
            return false;
        };
        if rec.cam_mv_type != CameraMovementType::FixedAngle {
            return false;
        }
        fixed_angle::vc_warp_for_fix_ang_cam(rec, player_yaw, &mut self.raw_state.fix_cam_mng)
    }

    /// Compute sub-frame interpolated view matrix between previous and current simulation ticks.
    ///
    /// `alpha` is the clock accumulator progress between ticks (0.0 .. 1.0).
    pub fn interpolated_view_matrix(&self, alpha: f32) -> Mat4 {
        let eye = self.prev_snapshot.eye.lerp(self.curr_snapshot.eye, alpha);
        let target = self
            .prev_snapshot
            .target
            .lerp(self.curr_snapshot.target, alpha);
        let up = self
            .prev_snapshot
            .up
            .lerp(self.curr_snapshot.up, alpha)
            .normalize_or(Vec3::new(0.0, -1.0, 0.0));

        Mat4::look_at_rh(eye, target, up)
    }

    /// Compute sub-frame interpolated PS2 `VbWvsMatrix` (`+X` right, `+Y` down, `+Z` forward;
    /// `SLUS_202.28` `view/vb_main.c` `0x010e59d0` / `sh2pc.exe` `0x01f80e00`) for
    /// `SeCallPosDirection` (`0x00192990` / `0x00515e60`) and `RadioNoise` (`0x001ab300`).
    pub fn interpolated_ps2_wvs_matrix(&self, alpha: f32) -> Mat4 {
        let eye = self.prev_snapshot.eye.lerp(self.curr_snapshot.eye, alpha);
        let target = self
            .prev_snapshot
            .target
            .lerp(self.curr_snapshot.target, alpha);
        let up = self
            .prev_snapshot
            .up
            .lerp(self.curr_snapshot.up, alpha)
            .normalize_or(Vec3::new(0.0, -1.0, 0.0));

        ps2_wvs_matrix_from_look_at(eye, target, up)
    }

    /// Interpolated field-of-view in radians.
    pub fn interpolated_fov(&self, alpha: f32) -> f32 {
        self.prev_snapshot.fov_y + (self.curr_snapshot.fov_y - self.prev_snapshot.fov_y) * alpha
    }

    /// Returns the exact single-tick `vcRenewalCamData` (`SLUS_202.28` `0x0019c840` / `sh2pc.exe`
    /// `FUN_0051c100` `0x0051c100`) XZ stall radius (PS2 world mm) at `eye_mm` for the currently
    /// active road record and stage profile (`CAM_MV_PRM_*`).
    #[must_use]
    pub fn vc_renewal_xz_stall_radius_mm(&self, eye_mm: Vec3) -> f32 {
        let is_outdoor = self
            .active_road_index
            .and_then(|idx| self.cam_file.as_ref()?.records.get(idx))
            .is_some_and(|rec| {
                crate::widescreen_rail::is_outdoor_room_or_record(
                    self.active_room_id.as_deref(),
                    rec.area_size_type,
                )
            });
        let (_, cam_prm) = kinematics::vc_get_use_watch_and_cam_mv_param(
            0.0,
            0.0,
            is_outdoor,
            self.stage_id,
            self.on_boat,
            0.0,
            None,
            None,
        );
        kinematics::vc_renewal_xz_stall_radius_mm(eye_mm, cam_prm.accel_xz, super::SIM_DT_SECS)
    }

    /// Seeds the initial camera eye position (PS2 world mm) from Frame 0 of a mid-room retail
    /// trace when the recorded eye lies within `vcRenewalCamData`'s XZ arrival deadband
    /// (`SLUS_202.28` `0x0019c840` / `sh2pc.exe` `FUN_0051c100` `0x0051c100`: `dist_ofs / 0.002 =
    /// 50.0` mm plus single-tick IEEE-754 `f32` ULP stall margin).
    ///
    /// Leaves `raw_state.cam_tgt_pos` at the freshly computed ideal eye (matching retail `_VC_WORK`,
    /// where `cam_tgt_pos` has no deadband), zeroes `raw_state.cam_velo`, and shifts `FixedAngle`
    /// watch target (`vcMakeNormalWatchTgtPos` `0x00198d80`) by `eye_mm - old_eye`.
    /// Intended strictly for headless trace replay; never called during normal gameplay.
    pub fn seed_trace_initial_eye(&mut self, eye_mm: Vec3) {
        let old_eye = self.curr_snapshot.eye;
        let delta = eye_mm - old_eye;
        self.raw_state.cam_pos = [eye_mm.x, eye_mm.y, eye_mm.z, 1.0];
        self.raw_state.cam_mat.m[3] = [eye_mm.x, eye_mm.y, eye_mm.z, 1.0];
        self.raw_state.cam_velo = [0.0; 4];
        self.ideal_eye = eye_mm;
        self.prev_snapshot.eye = eye_mm;
        self.curr_snapshot.eye = eye_mm;
        if self.mv_type == CameraMovementType::FixedAngle {
            self.raw_state.watch_tgt_pos[0] += delta.x;
            self.raw_state.watch_tgt_pos[1] += delta.y;
            self.raw_state.watch_tgt_pos[2] += delta.z;
            self.ideal_target += delta;
            self.prev_snapshot.target += delta;
            self.curr_snapshot.target += delta;
        }
    }
}

/// Builds a PS2 `VbWvsMatrix` (`+X` right, `+Y` down, `+Z` forward; `SLUS_202.28` `view/vb_main.c`
/// `0x010e59d0` / `sh2pc.exe` `0x01f80e00`) from an SH2 `+Y`-down `(eye, target, up)` camera pose.
///
/// Unlike [`Mat4::look_at_rh`] (which places the forward axis on `-Z`), `SeCallPosDirection`
/// (`0x00192990` / `0x00515e60`) expects `+Z` forward so sounds straight ahead yield `nz = +1.0`
/// and pan to `0°` rather than `±140°`.
pub fn ps2_wvs_matrix_from_look_at(eye: Vec3, target: Vec3, up: Vec3) -> Mat4 {
    let forward = target - eye;
    if !forward.is_finite() || forward.length_squared() <= 1e-8 {
        return Mat4::from_translation(-eye);
    }
    let f = forward.normalize();
    let r = f.cross(up).normalize_or(Vec3::X);
    let d = f.cross(r);
    Mat4::from_cols(
        glam::Vec4::new(r.x, d.x, f.x, 0.0),
        glam::Vec4::new(r.y, d.y, f.y, 0.0),
        glam::Vec4::new(r.z, d.z, f.z, 0.0),
        glam::Vec4::new(-r.dot(eye), -d.dot(eye), -f.dot(eye), 1.0),
    )
}
