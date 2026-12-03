//! Observation Deck & Rosewater Park fog adjustments and `hei_lau` widescreen entry walk (`SH2-77`).

use glam::Vec3;
use sh2_assets::formats::demo::{CutsceneWidescreenMode, AUTHORED_4X3_ASPECT};

use super::{CS_OUT_LAURA_ON_WALL_DEMO_NO, CS_TOWN_WEST_MARIA_MEET_DEMO_NO};

// ---------------------------------------------------------------------------
// 4. Observation Deck & Rosewater Park Fog (`ObservationDeckFogFix` & `MeetingMariaCutsceneFog`)
// ---------------------------------------------------------------------------

/// Original `4:3` Observation Deck (`ob01` / `tenbou`) horizontal fog bound (`6500.0`).
pub const OBSERVATION_DECK_ORIG_MAX_POS_X: f32 = 6_500.0;

/// Ultrawide Observation Deck (`ob01` / `tenbou`) horizontal fog bound (`kObservationDeckMaxPosX = 24500.0f`
/// in `ObservationDeckFogFix.cpp:17`), spanning `16:9`, `21:9`, and `32:9` viewports.
pub const OBSERVATION_DECK_ULTRAWIDE_MAX_POS_X: f32 = 24_500.0;

/// Smooth alpha fade border width (`kFogBorderWidth = 300.0f` in `ObservationDeckFogFix.cpp:18`).
pub const OBSERVATION_DECK_FOG_BORDER_WIDTH: f32 = 300.0;

/// Expanded particle budget (`kFogParticleCountMax = 2000` in `ObservationDeckFogFix.cpp:19`).
pub const OBSERVATION_DECK_FOG_PARTICLE_MAX: usize = 2_000;

/// Original retail `MeetingMariaCutsceneFogCounterOne` (`968.0`) in `deai` (`demo_no = 22`).
pub const MEETING_MARIA_FOG_COUNTER_ONE_ORIG: f32 = 968.0;

/// Fixed widescreen `MeetingMariaCutsceneFogCounterOne` (`965.5`, `0x44716000` in `FogAdjustments.cpp:395`).
pub const MEETING_MARIA_FOG_COUNTER_ONE_FIXED: f32 = 965.5;

/// Original retail `MeetingMariaCutsceneFogCounterTwo` (`1463.0`) in `deai` (`demo_no = 22`).
pub const MEETING_MARIA_FOG_COUNTER_TWO_ORIG: f32 = 1_463.0;

/// Fixed widescreen `MeetingMariaCutsceneFogCounterTwo` (`1460.0`, `0x44B68000` in `FogAdjustments.cpp:408`).
pub const MEETING_MARIA_FOG_COUNTER_TWO_FIXED: f32 = 1_460.0;

/// Returns the Observation Deck (`ob01`) horizontal fog volume bounds `(min_x, max_x) = (-24500.0, 24500.0)`.
#[inline]
pub const fn observation_deck_fog_bounds_x() -> (f32, f32) {
    (
        -OBSERVATION_DECK_ULTRAWIDE_MAX_POS_X,
        OBSERVATION_DECK_ULTRAWIDE_MAX_POS_X,
    )
}

/// Wraps an Observation Deck fog particle X coordinate into `[-24500.0, 24500.0]`, matching
/// `WrapValue(pos.x, -kObservationDeckMaxPosX, kObservationDeckMaxPosX)` in `ObservationDeckFogFix.cpp:25..36`.
#[inline]
pub fn observation_deck_wrap_particle_x(pos_x: f32) -> f32 {
    let min = -OBSERVATION_DECK_ULTRAWIDE_MAX_POS_X;
    let max = OBSERVATION_DECK_ULTRAWIDE_MAX_POS_X;
    let width = max - min;
    if pos_x < min {
        max - (min - pos_x).rem_euclid(width)
    } else if pos_x > max {
        min + (pos_x - max).rem_euclid(width)
    } else {
        pos_x
    }
}

/// Computes the smooth border alpha fade factor `[0.0, 1.0]` for an Observation Deck fog particle
/// at `(pos_x, pos_z)` within `[-24500.0, 24500.0] x [min_z, max_z]`, matching `UpdateObservationDeckFogParticleFadeASM`
/// (`ObservationDeckFogFix.cpp:40..72`).
#[inline]
pub fn observation_deck_border_alpha_factor(pos_x: f32, pos_z: f32, min_z: f32, max_z: f32) -> f32 {
    let dist_x = (OBSERVATION_DECK_ULTRAWIDE_MAX_POS_X - pos_x.abs()).max(0.0);
    let dist_z = (pos_z - min_z).min(max_z - pos_z).max(0.0);
    let min_dist = dist_x.min(dist_z);
    if min_dist >= OBSERVATION_DECK_FOG_BORDER_WIDTH {
        1.0
    } else {
        (min_dist / OBSERVATION_DECK_FOG_BORDER_WIDTH).clamp(0.0, 1.0)
    }
}

/// Evaluates whether the Rosewater Park `MeetingMaria` (`demo_no == 22`, `mar_deai_e`) widescreen
/// fog layer triggers are active at `scene_frame`, using SH2:EE's widened frame thresholds
/// (`965.5` instead of `968.0`, and `1460.0` instead of `1463.0`).
#[inline]
pub fn evaluate_meeting_maria_fog_counters(demo_no: u16, scene_frame: f32) -> (bool, bool) {
    if demo_no != CS_TOWN_WEST_MARIA_MEET_DEMO_NO {
        return (false, false);
    }
    (
        scene_frame >= MEETING_MARIA_FOG_COUNTER_ONE_FIXED,
        scene_frame >= MEETING_MARIA_FOG_COUNTER_TWO_FIXED,
    )
}

// ---------------------------------------------------------------------------
// 5. Outdoors: Laura on the Wall (`hei_lau`, `demo_no = 20`) Widescreen Entry Walk
// ---------------------------------------------------------------------------

/// Scene frame (`172.0`) at which James (`hhl_jms_pos`) begins walking in from off-screen left
/// on widescreen (`16:9`) and ultrawide (`21:9` / `32:9`) viewports in `hei_lau` (`demo_no = 20`).
pub const HEI_LAU_JAMES_PREROLL_START_FRAME: f32 = 172.0;

/// Scene frame (`240.0`) at which the retail `hei_lau_a.dds` script starts moving James (`hhl_jms_pos`)
/// from his `4:3` off-screen parking spot `(21835.10, 1393.03, 46492.07)`.
pub const HEI_LAU_JAMES_AUTHORED_WALK_START_FRAME: f32 = 240.0;

/// Per-frame world velocity (`(-1.54, 0.0, 12.82)` mm/frame) of James (`hhl_jms_pos`) at frame `240.0`
/// in `hei_lau_a.dds`, used to extrapolate his pre-roll entry walk from `Z = 45620.3` (`x_cam / z_cam = -1.238`,
/// off-screen left on `16:9` and `21:9`) smoothly into `Z = 46492.07` at frame `240.0` with $C^1$ continuity.
pub const HEI_LAU_JAMES_WALK_VELOCITY_PER_FRAME: Vec3 = Vec3::new(-1.54, 0.0, 12.82);

/// Evaluated state for James's smooth widescreen entry walk in `hei_lau` (`demo_no == 20`, `SH2-77`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HeiLauWidescreenEntryState {
    /// Whether this override applies to the actor (`demo_no == 20` and `hhl_jms_pos` in smart-cull widescreen).
    pub active: bool,
    /// When `true` (`scene_frame < 172.0`), James is still off-screen left and should be culled.
    pub hidden_before_entry: bool,
    /// Extrapolated world position during the `172.0..240.0` pre-roll walk window.
    pub position_override: Option<Vec3>,
    /// Continuous walk-cycle `.anm` frame override (`240.0..257.0`) during the `172.0..240.0` pre-roll walk window.
    pub anm_frame_override: Option<f32>,
}

/// Evaluates James's (`hhl_jms_pos`) smooth pre-roll entry walk for `hei_lau` (`demo_no == 20`).
///
/// In retail `hei_lau_a.dds`, James is parked stationary at `(21835.10, 1393.03, 46492.07)` (`x_cam / z_cam = -0.844`)
/// for frames `0..239` and starts walking rightward at frame `240.0`. Because `-0.844` lies inside the
/// `16:9` (`-0.862`) and `21:9` (`-1.150`) left margin, simply un-culling him at frame `240.0` makes him pop
/// into thin air inside the frame. Instead, we hide him for `0..172` and walk him smoothly across the left
/// margin from `Z = 45620.3` (`172.0`) to `Z = 46492.07` (`240.0`) with a continuous walk cycle.
#[inline]
pub fn evaluate_hei_lau_widescreen_entry(
    demo_no: u16,
    actor_name: &str,
    scene_frame: f32,
    widescreen_mode: CutsceneWidescreenMode,
    viewport_aspect: f32,
    authored_pos: Vec3,
) -> HeiLauWidescreenEntryState {
    if demo_no != CS_OUT_LAURA_ON_WALL_DEMO_NO
        || !widescreen_mode.uses_smart_offscreen_culling()
        || viewport_aspect <= AUTHORED_4X3_ASPECT + 1e-3
    {
        return HeiLauWidescreenEntryState::default();
    }
    let clean = actor_name.trim_matches('\0').trim();
    if !clean.eq_ignore_ascii_case("hhl_jms_pos") {
        return HeiLauWidescreenEntryState::default();
    }

    if scene_frame < HEI_LAU_JAMES_PREROLL_START_FRAME {
        return HeiLauWidescreenEntryState {
            active: true,
            hidden_before_entry: true,
            position_override: None,
            anm_frame_override: None,
        };
    }

    if scene_frame < HEI_LAU_JAMES_AUTHORED_WALK_START_FRAME {
        let frames_before = (HEI_LAU_JAMES_AUTHORED_WALK_START_FRAME - scene_frame).max(0.0);
        let pos = authored_pos - HEI_LAU_JAMES_WALK_VELOCITY_PER_FRAME * frames_before;
        // Smooth triangle-wave oscillation across the walk step span [240.0 .. 257.0] that lands
        // at exactly 240.0 when `frames_before == 0.0` (`scene_frame == 240.0`):
        let cycle_phase = frames_before.rem_euclid(34.0);
        let walk_frame =
            HEI_LAU_JAMES_AUTHORED_WALK_START_FRAME + 17.0 - (cycle_phase - 17.0).abs();
        return HeiLauWidescreenEntryState {
            active: true,
            hidden_before_entry: false,
            position_override: Some(pos),
            anm_frame_override: Some(walk_frame),
        };
    }

    HeiLauWidescreenEntryState {
        active: true,
        hidden_before_entry: false,
        position_override: None,
        anm_frame_override: None,
    }
}
