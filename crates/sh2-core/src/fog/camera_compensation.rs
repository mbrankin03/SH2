//! Modern camera (OTS / First-Person) depth-fog distance compensation (`SH2-339`).
//!
//! # Ground Truth Citations (`SLUS_202.28` & `sh2pc.exe`)
//! - **PS2 Depth Fog Curve (`SLUS_202.28` `GFW/sh2_set_drawenv.c` `sh2gfw_Set_DepthFog` `0x00175df0`,
//!   `sh2gfw_Set_DepthFogFAFB` `0x00175e70`; `sh2pc.exe` `FUN_00458b80` `0x00458b80`)**:
//!   Silent Hill 2 computes camera-space hyperbolic depth fog `fog(z) = clamp(FA / z + FB, 0.0, 1.0)`
//!   where `FA = (far * near * (min - max)) / (far - near)` and `FB = (far * max - near * min) / (far - near)`.
//! - **PS2 Rail Baseline**: All retail `.fcl` / room fog bounds (`fog_near`, `fog_far`) were authored
//!   assuming Team Silent's fixed/rail camera (`view/vc_main.c`), which typically sits `~1600..2600`
//!   SH2 world mm behind James. Moving the camera forward into Over-the-Shoulder (`~430..655` mm) or
//!   First-Person (`~0..110` mm) shifts every world landmark closer to the camera by `delta_d = d_rail - d_active`,
//!   clearing fog dramatically unless `[fog_near, fog_far]` is shifted inward by the same `delta_d`.
//! - **Vanilla PS2 Isolation**: Strict `ClassicPs2Rail` (settled) and all cutscenes / scripted camera
//!   overrides MUST bypass compensation unconditionally (`delta_d_mm = 0.0`, `use_radial_distance = false`).

use glam::{Vec2, Vec3};

use super::constants::PS2_DAYTIME_DEFAULT_FOG_COLOR_F32;

/// Vertical offset from James's feet to his shoulder/head pivot in SH2 world mm (`+Y` downward),
/// matching [`crate::modern_camera::OtsCameraConfig::default`] (`-745.0` = `1.49 m` up).
pub const MODERN_CAMERA_HEAD_ANCHOR_Y_MM: f32 = -745.0;

/// Exponential damper time constant in seconds for smoothing the background PS2 Rail eye distance
/// (`d_rail`) while walking in OTS or First-Person (`SH2-339` modern camera UX parameter).
///
/// Prevents abrupt background `.cam` slot cuts from pulsing fog density while walking in OTS/FPS
/// (~63% settled in `0.5 s`, ~95% in `1.5 s`), while keeping `d_active` instantaneous so camera
/// mode crossfades ramp fog smoothly.
pub const MODERN_CAMERA_RAIL_DAMPER_TAU_SECS: f32 = 0.5;

/// Exponential damper time constant in seconds for ramping modern-camera depth-fog compensation
/// back in after a cutscene exits (`SH2-412` modern-camera UX smoothing; `tau = 0.4 / 3.0` reaches
/// ~95% settled at `0.4 s`, with no binary counterpart and strictly bypassed in `ClassicPs2Rail`
/// and cutscenes).
pub const MODERN_CAMERA_CUTSCENE_EXIT_TAU_SECS: f32 = 0.4 / 3.0;

/// Player teleport threshold in SH2 world mm (`5000.0` mm = `10 m`, matching `atmosphere.rs`
/// screen-fog teleport clamp) above which [`ModernCameraFogDamper`] snaps immediately to the new
/// room's PS2 Rail baseline instead of lagging across room transitions.
pub const MODERN_CAMERA_FOG_TELEPORT_SNAP_MM: f32 = 5_000.0;

/// Forward body/weapon clearance beyond `d_active` in SH2 world mm (`300.0` mm = `0.60 m` at
/// `500 units/m`) so James's torso, arms, and held weapon in Over-the-Shoulder remain strictly
/// closer than `adj_near` (`0%` fog).
pub const MODERN_CAMERA_JAMES_BODY_CLEARANCE_MM: f32 = 300.0;

/// Minimum `fog_near` protection floor in SH2 world mm (`450.0` mm = `0.90 m` at `500 units/m`)
/// for First-Person mode so James's outstretched hands and held weapons remain strictly at `0%` fog
/// well beyond `FIRST_PERSON_NEAR_CLIP_UNITS` (`8.0` mm).
pub const MODERN_CAMERA_FPS_HAND_CLEARANCE_MM: f32 = 450.0;

/// Minimum span `(adj_far - adj_near)` in SH2 world mm preserved by
/// [`compensate_fog_bounds_for_modern_camera`] so `sh2gfw_Set_DepthFog` (`0x00175df0`) never
/// divides by zero.
pub const MODERN_CAMERA_FOG_MIN_SPAN_MM: f32 = 5.0;

/// Per-frame modern-camera depth-fog compensation parameters consumed by `FogUniforms` (`SH2-339`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModernCameraFogCompensation {
    /// Non-negative forward camera shift `max(0.0, d_rail_smoothed - d_active)` in PS2 world mm.
    /// Strictly `0.0` in settled `ClassicPs2Rail`, cutscenes, external handoffs, or when disabled.
    pub delta_d_mm: f32,
    /// Minimum `fog_near` clamp in PS2 world mm protecting James's body (OTS) and hands/weapon (FPS).
    pub min_near_mm: f32,
    /// When `true`, GPU depth-fog shaders evaluate radial Euclidean distance
    /// `length(world_pos - cam_pos)` instead of planar `view_z`, preventing wide-FOV (e.g. `100 deg`
    /// FPS) peripheral fog clearing. Strictly `false` in settled `ClassicPs2Rail` and cutscenes.
    pub use_radial_distance: bool,
}

impl ModernCameraFogCompensation {
    /// Strict 1:1 Vanilla PS2 pass-through (zero shift, planar `view_z`).
    pub const NONE: Self = Self {
        delta_d_mm: 0.0,
        min_near_mm: 0.0,
        use_radial_distance: false,
    };
}

impl Default for ModernCameraFogCompensation {
    fn default() -> Self {
        Self::NONE
    }
}

/// Returns `true` when modern-camera depth-fog compensation must be bypassed because the room uses
/// pure-black or near-black darkness culling rather than daytime/misty atmospheric fog (`SH2-425`,
/// `SH2-437`).
///
/// # Ground Truth (`SLUS_202.28` & retail `sh2pc.exe`)
/// - In `SLUS_202.28` `SetupDrawEnvData` (`0x00251370`, `GFW/sh2_DrawEnvData.c:358-360, 386-390`)
///   and retail `sh2pc.exe` `FUN_0047b990` (`0x0047c0ac..0x0047c0c1` daytime default
///   `FOGCOL = (0x46, 0x46, 0x46)` = `70/255`, `0x0047bef7..0x0047bf05` nighttime default
///   `FOGCOL = (0, 0, 0)`), `0x46` (`70/255`, [`PS2_DAYTIME_DEFAULT_FOG_COLOR_F32`]) is Team
///   Silent's exact daytime mist floor.
/// - Auditing all 127 retail `DrawEnvData` records in `sh2pc.exe` (`0x007f41d0..0x008037e0`,
///   pointer table `0x008037e0`) reveals a clean 30-level empty gap between darkness-culling rooms
///   and misty rooms:
///   - **Darkness-culling (`max(R, G, B) <= 40 < 70`):** all pure-black rooms `(0, 0, 0)`
///     including `FOG_ROOM`s with `outdoor_layers_enabled == true` (`ps185`, `ps189`, `ps193`,
///     lower `ru73` below `cam_y = -16000.0` via `FUN_0050e530:9170-9175`, `qp05`, `ma29`), plus
///     near-black indoor rooms `AP[10]` `ap84` `(1, 1, 1)`, `MA[16]` `ma69` `(8, 8, 8)`,
///     `MA[10]`/`MA[13]` `(10, 10, 10)`, indoor `MA[*]` `(15, 15, 15)` (including `FOG_ROOM`s
///     `ma13`/`ma21`/`ma49`/`ma53`/`ma61`), `RU[6]`/`RU[14]` `(30, 30, 30)`, and `RU[7]`
///     `(40, 40, 40)`. (Prototype `SLUS_202.28` had only `AP[10]` and prototype `RU[10]` `(1,1,1)`
///     in `1..=69`; retail `sh2pc.exe` added `MA_DrawEnvData` and `RU[6,7,14]`.)
///   - **Daytime / misty (`max(R, G, B) >= 70 = 0x46`):** `CA[1]`/`CB[0]`/`CC[3]`/`CD[0]`/`OB[0]`/
///     `MA[19..=20]` `(70, 70, 70)`, `AP[9]` `ap72` `(80, 80, 80)`, sunset `CC[1..=2]` `(89, 76, 64)`,
///     `RU[12]` `ru53` & upper `RU[15]` `ru73` `(100, 100, 100)`, `CC[0]` `(125, 125, 125)`,
///     `CA[0]` `ca14` `(164, 164, 164)`, `RR[9]` `rr41` `(170, 170, 170)`, `RR[16]` `rr71`
///     `(200, 200, 200)`, plus all `PreDraw` dynamic fog overrides (`>= 89`).
///
/// Checking `max(r, g, b) < PS2_DAYTIME_DEFAULT_FOG_COLOR_F32` (independent of
/// `outdoor_layers_enabled`) restores exact retail `SelfView` unshifted darkness bounds across all
/// black-fog `FOG_ROOM`s and near-black indoor `MA`/`RU` rooms so FPS/OTS camera shift never
/// collapses flashlight visibility, while leaving every misty outdoor and foggy room unchanged.
#[inline]
#[must_use]
pub fn should_bypass_fog_compensation_for_dark_fog(fog_color_rgb: [f32; 3]) -> bool {
    let peak = fog_color_rgb[0].max(fog_color_rgb[1]).max(fog_color_rgb[2]);
    peak < PS2_DAYTIME_DEFAULT_FOG_COLOR_F32
}

/// Computes the horizontal (XZ-plane) distance in SH2 world mm between a camera eye and the
/// player's position (`SH2-357`).
///
/// Using horizontal XZ distance instead of 3D Euclidean distance prevents elevated overhead PS2
/// rail cameras (such as `ca13` cam #1, elevated `1143 mm` above James's head) from inflating
/// `d_rail` with vertical height and over-shifting `fog_near..fog_far` inward in OTS/FPS.
#[inline]
#[must_use]
pub fn horizontal_camera_distance_mm(eye_mm: Vec3, player_pos_mm: Vec3) -> f32 {
    let dist = Vec2::new(eye_mm.x - player_pos_mm.x, eye_mm.z - player_pos_mm.z).length();
    if dist.is_finite() {
        dist
    } else {
        0.0
    }
}

/// Derives the minimum protected `fog_near` bound in SH2 world mm from the live camera-to-head
/// distance `d_active_mm` so James's body in OTS and hands/weapon in FPS remain at `0%` fog.
#[inline]
#[must_use]
pub fn modern_camera_min_near_mm(d_active_mm: f32) -> f32 {
    let clamped_d = if d_active_mm.is_finite() {
        d_active_mm.max(0.0)
    } else {
        0.0
    };
    (clamped_d + MODERN_CAMERA_JAMES_BODY_CLEARANCE_MM).max(MODERN_CAMERA_FPS_HAND_CLEARANCE_MM)
}

/// Computes the non-negative depth-fog evaluation shift `actual_shift_mm` (`>= 0.0`) so modern
/// OTS/FPS cameras evaluate the unwarped PS2 `sh2gfw_Set_DepthFog` (`0x00175df0`) curve at
/// `dist_mm + actual_shift_mm` instead of linearly shifting `(fog_near, fog_far)` (`SH2-429`).
///
/// Linearly shifting `(fog_near, fog_far)` changes the `far / near` ratio and distorts the
/// hyperbolic `1 / z` curve (`FA / z + FB`), inflating foreground mist (e.g. `cb03` FPS `z=1000 mm`
/// jumped from `34.1%` to `64.9%` and `z=2000 mm` from `74.9%` to `91.5%`). Adding
/// `actual_shift_mm` to the evaluated distance preserves exact `0.00%` error vs. PS2 Rail at every
/// depth beyond `min_near` while keeping retail `(fog_near, fog_far)` intact.
///
/// - When `delta_d <= 0.0` (or non-finite), returns `0.0` bit-identically.
/// - Clamps `floor_near` to `min(min_near, fog_near)` so ultra-tight rooms (`fog_near < min_near`)
///   never shift outward.
#[inline]
#[must_use]
pub fn compute_modern_camera_fog_shift_mm(fog_near: f32, delta_d: f32, min_near: f32) -> f32 {
    if !delta_d.is_finite() || delta_d <= 0.0 || !fog_near.is_finite() {
        return 0.0;
    }
    let floor_near = if min_near.is_finite() {
        min_near.max(0.0).min(fog_near)
    } else {
        0.0
    };
    let adj_near = (fog_near - delta_d).max(floor_near);
    (fog_near - adj_near).max(0.0)
}

/// Pure helper shifting `(fog_near, fog_far)` inward by `delta_d` for modern OTS/FPS cameras
/// while enforcing `min_near` foreground protection and preserving exact PS2 span (`SH2-339`).
///
/// # Behavior
/// - When `delta_d <= 0.0` (or non-finite), returns `(fog_near, fog_far)` bit-identically.
/// - Clamps `adj_near` to `[min(min_near, fog_near), fog_near]` so ultra-tight dark indoor rooms
///   whose vanilla `fog_near` is already `< min_near` are never pushed *outward*.
/// - Shifts `fog_far` by the exact `actual_shift = compute_modern_camera_fog_shift_mm(...)`,
///   clamped to `adj_near + 5.0` mm (`MODERN_CAMERA_FOG_MIN_SPAN_MM`).
#[inline]
#[must_use]
pub fn compensate_fog_bounds_for_modern_camera(
    fog_near: f32,
    fog_far: f32,
    delta_d: f32,
    min_near: f32,
) -> (f32, f32) {
    if !fog_far.is_finite() {
        return (fog_near, fog_far);
    }
    let actual_shift = compute_modern_camera_fog_shift_mm(fog_near, delta_d, min_near);
    if actual_shift <= 0.0 {
        return (fog_near, fog_far);
    }
    let adj_near = fog_near - actual_shift;
    let adj_far = (fog_far - actual_shift).max(adj_near + MODERN_CAMERA_FOG_MIN_SPAN_MM);
    (adj_near, adj_far)
}

/// Evaluates the exact `SLUS_202.28` `sh2gfw_Set_DepthFog` (`0x00175df0`) / `sh2pc.exe`
/// `FUN_00458b80` (`0x00458b80`) hyperbolic depth-fog factor `clamp(FA / z + FB, 0.0, 1.0)`
/// for deterministic CPU verification and golden-vector parity tests (`SH2-339`).
#[inline]
#[must_use]
pub fn eval_ps2_hyperbolic_depth_fog(
    dist_mm: f32,
    fog_near_mm: f32,
    fog_far_mm: f32,
    fog_min: f32,
    fog_max: f32,
) -> f32 {
    let fmin = fog_min.min(fog_max);
    let fmax = fog_min.max(fog_max);
    let span = (fog_far_mm - fog_near_mm).max(1e-4);
    if fog_near_mm > 1e-4 && fog_far_mm > fog_near_mm + 1e-4 {
        let persp_fa = (fog_far_mm * fog_near_mm * (fmin - fmax)) / span;
        let persp_fb = (fog_far_mm * fmax - fog_near_mm * fmin) / span;
        (persp_fa / dist_mm.max(1e-4) + persp_fb).clamp(0.0, 1.0)
    } else {
        let linear_t = ((dist_mm - fog_near_mm) / span).clamp(0.0, 1.0);
        (fmin + (fmax - fmin) * linear_t).clamp(0.0, 1.0)
    }
}

/// First-order exponential damper tracking the background PS2 Rail eye-to-head distance (`d_rail`)
/// so `.cam` slot switches never pulse fog while walking in OTS/FPS (`SH2-339`).
#[derive(Debug, Clone)]
pub struct ModernCameraFogDamper {
    smoothed_rail_dist_mm: Option<f32>,
    last_room_id: String,
    last_player_pos: Option<Vec3>,
    tau_secs: f32,
    cutscene_exit_blend: f32,
}

impl Default for ModernCameraFogDamper {
    fn default() -> Self {
        Self::new(MODERN_CAMERA_RAIL_DAMPER_TAU_SECS)
    }
}

impl ModernCameraFogDamper {
    /// Creates a new rail-baseline damper with the given exponential time constant `tau_secs`.
    #[must_use]
    pub fn new(tau_secs: f32) -> Self {
        Self {
            smoothed_rail_dist_mm: None,
            last_room_id: String::new(),
            last_player_pos: None,
            tau_secs: tau_secs.max(1e-3),
            cutscene_exit_blend: 1.0,
        }
    }

    /// Resets the damper so the next [`Self::step`] snaps immediately to the live PS2 Rail distance.
    pub fn reset(&mut self) {
        self.smoothed_rail_dist_mm = None;
        self.last_player_pos = None;
        self.cutscene_exit_blend = 1.0;
    }

    /// Returns the current cutscene-exit fog compensation blend factor in `[0.0, 1.0]`.
    #[inline]
    #[must_use]
    pub fn cutscene_exit_blend(&self) -> f32 {
        self.cutscene_exit_blend
    }

    /// Updates the ~0.4 s exponential cutscene-exit ramp (`SH2-412`): holds `0.0` while any
    /// cutscene/external override is active, then ramps smoothly toward `1.0` after exit so
    /// OTS/FPS depth-fog compensation never snaps abruptly on the first post-cutscene frame.
    pub fn step_cutscene_exit_blend(&mut self, cutscene_active: bool, dt_secs: f32) -> f32 {
        if cutscene_active {
            self.cutscene_exit_blend = 0.0;
            return 0.0;
        }
        if self.cutscene_exit_blend < 1.0 && dt_secs > 0.0 {
            let alpha =
                1.0 - (-dt_secs.clamp(0.0, 0.25) / MODERN_CAMERA_CUTSCENE_EXIT_TAU_SECS).exp();
            self.cutscene_exit_blend += (1.0 - self.cutscene_exit_blend) * alpha;
            if self.cutscene_exit_blend > 0.999 {
                self.cutscene_exit_blend = 1.0;
            }
        }
        self.cutscene_exit_blend
    }

    /// Returns the currently smoothed PS2 Rail eye-to-head distance in mm, if initialized.
    #[inline]
    #[must_use]
    pub fn smoothed_rail_dist_mm(&self) -> Option<f32> {
        self.smoothed_rail_dist_mm
    }

    /// Steps the damper by `dt_secs` using the live PS2 Rail eye `rail_eye_mm` and player feet
    /// position `player_pos_mm`, returning the smoothed horizontal XZ `d_rail` in SH2 world mm
    /// (`SH2-357`).
    ///
    /// Snaps immediately on first sample, room change, or player teleport (`> 5000 mm`).
    pub fn step(
        &mut self,
        room_id: &str,
        player_pos_mm: Vec3,
        rail_eye_mm: Vec3,
        dt_secs: f32,
    ) -> f32 {
        let raw_rail_dist = horizontal_camera_distance_mm(rail_eye_mm, player_pos_mm);

        let room_changed = self.last_room_id != room_id;
        let teleported = self.last_player_pos.is_some_and(|prev| {
            (player_pos_mm - prev).length_squared()
                > MODERN_CAMERA_FOG_TELEPORT_SNAP_MM * MODERN_CAMERA_FOG_TELEPORT_SNAP_MM
        });

        let smoothed = match self.smoothed_rail_dist_mm {
            Some(prev) if !room_changed && !teleported && dt_secs > 0.0 => {
                let alpha = 1.0 - (-dt_secs.clamp(0.0, 0.25) / self.tau_secs).exp();
                prev + (raw_rail_dist - prev) * alpha
            }
            Some(prev) if !room_changed && !teleported => prev,
            _ => raw_rail_dist,
        };

        self.smoothed_rail_dist_mm = Some(smoothed);
        if room_changed {
            self.last_room_id.clear();
            self.last_room_id.push_str(room_id);
        }
        self.last_player_pos = Some(player_pos_mm);
        smoothed
    }
}
