//! Opt-in seamless indoor doorway streaming, eligibility policy, and cross-fade state (`SH2-515`).
//!
//! Ground-truth references verified before implementation:
//! - `SLUS_202.28` `EventPositionSet` (`0x001a9570`, `Event/event.c:1020-1058`) and retail PC
//!   `sh2pc.exe` `0x0048b610` (clamps `y > EVENT_IGNORE_HEIGHT_Y` to `0.0`).
//! - `SLUS_202.28` `EventResultMovePosition` (`0x001a9730`, `Event/event.c:1061-1129`) and retail PC
//!   `sh2pc.exe` `0x0048b780`: establishes SH2 right-handed Y-down yaw convention where
//!   `forward(yaw) = [sin(yaw), 0.0, cos(yaw)]` (`0 = +Z`, `+PI/2 = +X`, `PI = -Z`, `-PI/2 = -X`).
//! - `SLUS_202.28` `EventExecMove` (`0x001aa670`, `Event/event.c:1486-1575`) and retail PC
//!   `sh2pc.exe` `FUN_0048dd70` (`0x0048df82`, `sh2pc_00480000.c:8609-8615`): stops `ev_open_se`
//!   before playing `ev_close_se` at destination-side `se_pos`.
//! - `SLUS_202.28` `ScreenEffectFadeStart` (`0x0020dfc0`, `Effect/screen_effect.c:38-40,60-63`)
//!   and retail PC `sh2pc.exe` `FUN_004eeab0` (`sh2pc_004e0000.c:661-663`,
//!   `sh2pc_00480000.c:9052`): default transition fade **duration** is `1.2` seconds (`_DAT_011b67cc = param_1`,
//!   compared directly against accumulated `dt` — note the pre-existing `PS2_DEFAULT_FADE_SPEED`
//!   constant name in `campaign/state.rs:15` misnames this `1.2` s duration as a rate).
//! - Retail PC `sh2pc.exe` `FUN_0047d260` (`0x0047d260`, `sh2pc_00470000.c:10036-10074`):
//!   per-room transform matrix translation override (`ps67..=ps69` elevator scroll at
//!   `0x0058341e..0x0058344a`).
//!
//! Retail asset constraints (`SH2-515` ground-truth audit):
//! - All 172 primary indoor rooms across `ap`, `hp`, `ps`, `ru`, `rr` sit on an isolated ~40 m
//!   virtual grid with zero overlap (minimum nearest-neighbor gap `11,150 mm`). Only 4 overlaps
//!   exist and all involve companion `.map` files without `.cld`: `ap104 <-> ap62`,
//!   `ps66 <-> ps67`, `ru13 <-> ru65`, and `ru73 <-> ru74`.
//! - `.fcl` files do **not** exist for `ap`, `hp`, or `ru` (only `psGB.fcl`, `rrGB.fcl`, and
//!   `bg2/ma/maGB.fcl` exist indoors). Therefore indoor doorway cross-fading interpolates
//!   [`crate::fog::RoomFogEvaluation`] / `FogUniforms` and [`crate::lighting::DrawEnvData`],
//!   never `.fcl` records alone.

pub mod lighting_blend;
pub mod manifest;

pub use lighting_blend::lerp_draw_env_data;
pub use manifest::{
    build_door_portal_quad, extract_event_door_candidates, lookup_verified_door_portal,
    EventDoorCandidate, VerifiedDoorPortal, VERIFIED_DOOR_PORTALS,
};

use crate::types::{wrap_angle, EventResultKind};
use crate::world::outdoor_grid::OutdoorArea;

/// Default indoor doorway lighting/fog cross-fade duration in seconds, matching the retail
/// `ScreenEffectFadeStart` default fade **duration** (`SLUS_202.28` `0x0020dfc0`,
/// `Effect/screen_effect.c:38-40,60-63`; `sh2pc.exe` `FUN_004eeab0`, `sh2pc_004e0000.c:661-663`,
/// `sh2pc_00480000.c:9052`: `if (param_1 == 0.0) param_1 = 1.2; _DAT_011b67cc = param_1;`).
/// Note: `campaign::state::PS2_DEFAULT_FADE_SPEED` (`state.rs:15`) holds the same `1.2` literal
/// under a legacy misnomer; this constant is intentionally kept unchanged from unrelated fade code.
pub const SEAMLESS_CROSSFADE_DURATION_SECS: f32 = 1.2;

/// Lowercase indoor room IDs permanently excluded from seamless streaming and portal rendering:
/// - `ps66..=ps69`: Toluca Prison / Labyrinth elevator shaft (`sh2pc.exe` `0x0058341e..0x0058344a`,
///   `FUN_0047d260` dynamic vertical scroll & companion overlap `ps66 <-> ps67`).
/// - `ru73`, `ru74`: Lakeview Hotel Final Boss rooftop (`ru74` companion without `.cld`).
/// - `ap104`, `ap62`: Wood Side / Blue Creek companion overlap pair without `.cld`.
/// - `ru13`, `ru65`: Lakeview Hotel companion overlap pair without `.cld`.
pub const EXCLUDED_SEAMLESS_ROOM_IDS: &[&str] = &[
    "ps66", "ps67", "ps68", "ps69", "ru73", "ru74", "ap104", "ap62", "ru13", "ru65",
];

/// Reason why a doorway transition must fall back to the authentic PS2 fade-to-black
/// `DoorTransition` (`EventExecMove` `0x001aa670`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SeamlessFallbackReason {
    /// `VideoOptions::seamless_door_streaming` is `false` (default, `Ps2Authentic`, `Sh2ee`).
    ToggleDisabled,
    /// `VideoOptions::handheld_low_ram_mode` is `true` (background preloading is disabled).
    LowRamMode,
    /// Source or destination stage is an outdoor area driven by `OutdoorTileStreamer`.
    OutdoorStage,
    /// Cross-stage transition (`dest_stage_id != source_stage_id`).
    CrossStageTransition,
    /// `EventResultKind::MovePlusProgram` (`rslt == 5`) chains directly into a stage `ev_prog`.
    MovePlusProgram,
    /// Locked, broken, or unlocked feedback-only door (`EventExecDoor` `rslt ∈ {7, 8, 9}`).
    LockedOrBrokenDoor,
    /// Companion-overlap or dynamically translated room (`ps66..=ps69`, `ru73`/`ru74`,
    /// `ap104`/`ap62`, `ru13`/`ru65`, or active `FUN_0047d260` `room_translations`).
    SpecialScrollOrCompanionRoom,
    /// No matched verified visual doorway portal opening exists (prevents floating/Z-fighting rooms).
    MissingPortalOpening,
    /// Destination room `PreparedRoomLoad` was not ready in the background preloader cache.
    DestinationNotPreloaded,
    /// Non-finite anchor, yaw, or non-positive portal opening dimensions.
    NonFiniteGeometry,
}

/// Verified doorway portal opening and rigid alignment anchors connecting two intra-stage rooms.
///
/// Coordinate & angle convention (`SLUS_202.28` `EventResultMovePosition` `0x001a9730`,
/// `sh2pc.exe` `0x0048b780`):
/// - Positions are in PS2 world millimeters with `+Y` pointing **down**.
/// - `forward(yaw) = [sin(yaw), 0.0, cos(yaw)]` (`0 = +Z`, `+PI/2 = +X`, `PI = -Z`, `-PI/2 = -X`).
#[derive(Debug, Clone, PartialEq)]
pub struct DoorPortalDescriptor {
    /// Stage ID containing both rooms (`1..=58`).
    pub source_stage_id: u16,
    /// Canonical lowercase source room ID (e.g. `"ap01"`, `"hp01"`, `"rr01"`).
    pub source_room_id: String,
    /// Destination stage ID (must equal `source_stage_id` for eligible portals).
    pub dest_stage_id: u16,
    /// Canonical lowercase destination room ID (e.g. `"ap02"`, `"hp02"`).
    pub dest_room_id: String,
    /// Source-side doorway trigger anchor `[x, y, z]` in PS2 mm (`EventPositionSet` `0x001a9570`).
    pub trigger_anchor_mm: [f32; 3],
    /// Outward yaw in radians pointing from the source room through the doorway into the destination.
    pub trigger_yaw_rad: f32,
    /// Destination-side doorway threshold anchor `[x, y, z]` in PS2 mm (`EventPositionSet` on `dest_shape`).
    pub dest_anchor_mm: [f32; 3],
    /// Destination-side player landing pose `[x, y, z]` in PS2 mm (`EventResultMovePosition` `0x001a9730`).
    pub dest_pos_mm: [f32; 3],
    /// Destination-side landing yaw in radians (`EventResultMovePosition` `0x001a9730`).
    pub dest_yaw_rad: f32,
    /// Opening width in PS2 millimeters (`> 0.0`).
    pub portal_width_mm: f32,
    /// Opening height in PS2 millimeters (`> 0.0`, extending upward along `-Y` from `trigger_anchor_mm[1]`).
    pub portal_height_mm: f32,
    /// World-space doorway quad corners `[bl, br, tr, tl]` in the source room (PS2 mm).
    pub portal_quad_mm: [[f32; 3]; 4],
}

impl DoorPortalDescriptor {
    /// Returns `(dest_anchor_mm, trigger_anchor_mm, yaw_delta_rad)` to rigidly map destination
    /// room coordinates into the source room's doorway frame:
    /// `M = T(trigger_anchor_mm) * R_y(yaw_delta_rad) * T(-dest_anchor_mm)`, where
    /// `yaw_delta_rad = wrap_angle(trigger_yaw_rad - dest_yaw_rad)`.
    ///
    /// Pass directly to `RigidRoomTransform::align_portal_anchors(from_anchor, to_anchor, yaw_delta)`.
    #[inline]
    #[must_use]
    pub fn dest_to_source_alignment(&self) -> ([f32; 3], [f32; 3], f32) {
        (
            self.dest_anchor_mm,
            self.trigger_anchor_mm,
            wrap_angle(self.trigger_yaw_rad - self.dest_yaw_rad),
        )
    }

    /// Returns `true` when all coordinates, angles, and opening dimensions are finite and positive.
    #[must_use]
    pub fn has_valid_geometry(&self) -> bool {
        self.portal_width_mm.is_finite()
            && self.portal_height_mm.is_finite()
            && self.portal_width_mm > 0.0
            && self.portal_height_mm > 0.0
            && self.trigger_yaw_rad.is_finite()
            && self.dest_yaw_rad.is_finite()
            && self.trigger_anchor_mm.iter().all(|v| v.is_finite())
            && self.dest_anchor_mm.iter().all(|v| v.is_finite())
            && self.dest_pos_mm.iter().all(|v| v.is_finite())
            && self
                .portal_quad_mm
                .iter()
                .all(|corner| corner.iter().all(|v| v.is_finite()))
    }
}

/// Output of [`classify_seamless_door`].
#[derive(Debug, Clone, PartialEq)]
pub enum SeamlessDoorEligibility {
    /// Doorway satisfies every seamless-streaming and portal invariant.
    Eligible(DoorPortalDescriptor),
    /// Doorway must fall back to the authentic PS2 fade-to-black `DoorTransition`.
    FallbackFade(SeamlessFallbackReason),
}

/// Pure input record evaluated by [`classify_seamless_door`].
#[derive(Debug, Clone, Copy)]
pub struct SeamlessDoorQuery<'a> {
    /// Current `VideoOptions::seamless_door_streaming` setting.
    pub toggle_enabled: bool,
    /// Current `VideoOptions::handheld_low_ram_mode` setting.
    pub low_ram_mode: bool,
    /// Active stage ID (`1..=58`).
    pub source_stage_id: u16,
    /// Active room ID (case-insensitive, e.g. `"ap01"`).
    pub source_room_id: &'a str,
    /// Destination stage ID (`1..=58`).
    pub dest_stage_id: u16,
    /// Destination room ID (case-insensitive, e.g. `"ap02"`).
    pub dest_room_id: &'a str,
    /// Retail `Event_List` result kind (`Move`, `MovePlusProgram`, `DoorLocked`, etc.).
    pub result_kind: EventResultKind,
    /// `true` when either room currently carries a `FUN_0047d260` `room_translations` override.
    pub has_active_room_translation: bool,
    /// Matched verified portal descriptor, if present.
    pub portal_descriptor: Option<&'a DoorPortalDescriptor>,
}

/// Returns `true` if `room_id` is in [`EXCLUDED_SEAMLESS_ROOM_IDS`] (case-insensitive).
#[must_use]
pub fn is_excluded_seamless_room(room_id: &str) -> bool {
    EXCLUDED_SEAMLESS_ROOM_IDS
        .iter()
        .any(|ex| ex.eq_ignore_ascii_case(room_id))
}

/// Pure eligibility classifier for seamless indoor doorway streaming and portal rendering (`SH2-515`).
///
/// Enforces every mandatory PS2 fade-to-black fallback rule deterministically before permitting
/// a seamless transition or stencil portal preview.
#[must_use]
pub fn classify_seamless_door(query: &SeamlessDoorQuery<'_>) -> SeamlessDoorEligibility {
    if !query.toggle_enabled {
        return SeamlessDoorEligibility::FallbackFade(SeamlessFallbackReason::ToggleDisabled);
    }
    if query.low_ram_mode {
        return SeamlessDoorEligibility::FallbackFade(SeamlessFallbackReason::LowRamMode);
    }
    if OutdoorArea::from_stage_id(query.source_stage_id).is_some()
        || OutdoorArea::from_stage_id(query.dest_stage_id).is_some()
    {
        return SeamlessDoorEligibility::FallbackFade(SeamlessFallbackReason::OutdoorStage);
    }
    if query.dest_stage_id != query.source_stage_id {
        return SeamlessDoorEligibility::FallbackFade(SeamlessFallbackReason::CrossStageTransition);
    }
    match query.result_kind {
        EventResultKind::DoorLocked
        | EventResultKind::DoorBroken
        | EventResultKind::DoorUnlocked => {
            return SeamlessDoorEligibility::FallbackFade(
                SeamlessFallbackReason::LockedOrBrokenDoor,
            );
        }
        EventResultKind::MovePlusProgram => {
            return SeamlessDoorEligibility::FallbackFade(SeamlessFallbackReason::MovePlusProgram);
        }
        EventResultKind::Move => {}
        _ => {
            return SeamlessDoorEligibility::FallbackFade(
                SeamlessFallbackReason::MissingPortalOpening,
            );
        }
    }
    if query.has_active_room_translation
        || is_excluded_seamless_room(query.source_room_id)
        || is_excluded_seamless_room(query.dest_room_id)
    {
        return SeamlessDoorEligibility::FallbackFade(
            SeamlessFallbackReason::SpecialScrollOrCompanionRoom,
        );
    }
    let Some(desc) = query.portal_descriptor else {
        return SeamlessDoorEligibility::FallbackFade(SeamlessFallbackReason::MissingPortalOpening);
    };
    if !desc.has_valid_geometry() {
        return SeamlessDoorEligibility::FallbackFade(SeamlessFallbackReason::NonFiniteGeometry);
    }
    if desc.source_stage_id != query.source_stage_id
        || desc.dest_stage_id != query.dest_stage_id
        || !desc
            .source_room_id
            .eq_ignore_ascii_case(query.source_room_id)
        || !desc.dest_room_id.eq_ignore_ascii_case(query.dest_room_id)
    {
        return SeamlessDoorEligibility::FallbackFade(SeamlessFallbackReason::MissingPortalOpening);
    }
    SeamlessDoorEligibility::Eligible(desc.clone())
}

/// Input record evaluated by [`classify_seamless_warm_transition`] (`SH2-515` Phase 1).
#[derive(Debug, Clone, Copy)]
pub struct SeamlessWarmTransitionQuery<'a> {
    /// Current `VideoOptions::seamless_door_streaming` setting.
    pub toggle_enabled: bool,
    /// Current `VideoOptions::handheld_low_ram_mode` setting.
    pub low_ram_mode: bool,
    /// Active stage ID (`1..=58`).
    pub source_stage_id: u16,
    /// Active room ID (case-insensitive, e.g. `"ap01"`).
    pub source_room_id: &'a str,
    /// Destination stage ID (`1..=58`).
    pub dest_stage_id: u16,
    /// Destination room ID (case-insensitive, e.g. `"ap02"`).
    pub dest_room_id: &'a str,
    /// Retail `Event_List` result kind (`Move`, `MovePlusProgram`, `DoorLocked`, etc.).
    pub result_kind: EventResultKind,
    /// `true` when either room currently carries a `FUN_0047d260` `room_translations` override.
    pub has_active_room_translation: bool,
    /// `true` when the destination room's `PreparedRoomLoad` is already resident in the preloader.
    pub dest_preloaded: bool,
}

/// Checks Phase 1 warm-cache zero-black-screen transition eligibility (does **not** require a
/// stencil portal opening quad, while still enforcing toggle, low-RAM, intra-stage, `Move`-only,
/// and excluded/scroll-room guards).
pub fn classify_seamless_warm_transition(
    query: &SeamlessWarmTransitionQuery<'_>,
) -> Result<(), SeamlessFallbackReason> {
    if !query.toggle_enabled {
        return Err(SeamlessFallbackReason::ToggleDisabled);
    }
    if query.low_ram_mode {
        return Err(SeamlessFallbackReason::LowRamMode);
    }
    if OutdoorArea::from_stage_id(query.source_stage_id).is_some()
        || OutdoorArea::from_stage_id(query.dest_stage_id).is_some()
    {
        return Err(SeamlessFallbackReason::OutdoorStage);
    }
    if query.dest_stage_id != query.source_stage_id {
        return Err(SeamlessFallbackReason::CrossStageTransition);
    }
    match query.result_kind {
        EventResultKind::DoorLocked
        | EventResultKind::DoorBroken
        | EventResultKind::DoorUnlocked => return Err(SeamlessFallbackReason::LockedOrBrokenDoor),
        EventResultKind::MovePlusProgram => return Err(SeamlessFallbackReason::MovePlusProgram),
        EventResultKind::Move => {}
        _ => return Err(SeamlessFallbackReason::MissingPortalOpening),
    }
    if query.has_active_room_translation
        || is_excluded_seamless_room(query.source_room_id)
        || is_excluded_seamless_room(query.dest_room_id)
    {
        return Err(SeamlessFallbackReason::SpecialScrollOrCompanionRoom);
    }
    if !query.dest_preloaded {
        return Err(SeamlessFallbackReason::DestinationNotPreloaded);
    }
    Ok(())
}

/// Tracks linear `[0.0, 1.0]` fog/lighting cross-fade progress after a seamless indoor doorway
/// transition (`duration_secs` defaults to [`SEAMLESS_CROSSFADE_DURATION_SECS`]).
#[derive(Debug, Clone, PartialEq)]
pub struct SeamlessDoorCrossFadeState {
    elapsed_secs: f32,
    duration_secs: f32,
    active: bool,
}

impl Default for SeamlessDoorCrossFadeState {
    fn default() -> Self {
        Self::new()
    }
}

impl SeamlessDoorCrossFadeState {
    /// Creates an idle cross-fade state.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            elapsed_secs: 0.0,
            duration_secs: SEAMLESS_CROSSFADE_DURATION_SECS,
            active: false,
        }
    }

    /// Starts a new cross-fade ramp over `duration_secs` (clamped positive).
    pub fn start(&mut self, duration_secs: f32) {
        let dur = if duration_secs.is_finite() && duration_secs > 0.0 {
            duration_secs
        } else {
            SEAMLESS_CROSSFADE_DURATION_SECS
        };
        self.elapsed_secs = 0.0;
        self.duration_secs = dur;
        self.active = true;
    }

    /// Cancels any active cross-fade immediately.
    pub fn clear(&mut self) {
        self.elapsed_secs = 0.0;
        self.active = false;
    }

    /// Returns `true` while a cross-fade is actively running.
    #[inline]
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.active
    }

    /// Current blend factor `t` in `[0.0, 1.0]` without advancing time.
    #[inline]
    #[must_use]
    pub fn progress(&self) -> f32 {
        if !self.active {
            return 1.0;
        }
        (self.elapsed_secs / self.duration_secs).clamp(0.0, 1.0)
    }

    /// Advances the cross-fade timer by `dt_secs`, returning `Some(t)` while active (including
    /// the final `1.0` completion frame) and `None` once idle.
    pub fn tick(&mut self, dt_secs: f32) -> Option<f32> {
        if !self.active {
            return None;
        }
        if dt_secs.is_finite() && dt_secs > 0.0 {
            self.elapsed_secs += dt_secs;
        }
        if self.elapsed_secs >= self.duration_secs {
            self.active = false;
            self.elapsed_secs = self.duration_secs;
            Some(1.0)
        } else {
            Some((self.elapsed_secs / self.duration_secs).clamp(0.0, 1.0))
        }
    }
}

#[cfg(test)]
mod tests;
