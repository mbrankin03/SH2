//! Opt-in verified doorway portal manifest and retail `Event_List` doorway extraction (`SH2-515`).
//!
//! Zero-guessing policy:
//! - Every doorway portal quad is built directly from `SLUS_202.28` `EventPositionSet` (`0x001a9570`)
//!   and `EventResultMovePosition` (`0x001a9730`) using SH2's Y-down coordinate system where
//!   `forward(yaw) = [sin(yaw), 0.0, cos(yaw)]`.
//! - Only doorway openings verified against retail `Event_List` + `.map`/`.cld` geometry are listed
//!   in [`VERIFIED_DOOR_PORTALS`]; all other doors cleanly fall back to fade-to-black until audited.

use crate::events::triggers::{event_position_set, event_result_move_position};
use crate::types::{EventDestShapeKind, EventResultKind, EventShapeKind};
use crate::world::outdoor_grid::OutdoorArea;

use super::super::indoor_rooms::resolve_indoor_room_id;
use super::super::stage_entry::stage_events_and_ev_pos;
use super::super::stage_loader::resolve_room_id_for_stage_pos;
use super::{is_excluded_seamless_room, DoorPortalDescriptor};

/// Opt-in manifest entry for an audited intra-stage indoor doorway opening.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VerifiedDoorPortal {
    /// Stage ID (`1..=58`).
    pub stage_id: u16,
    /// Lowercase source room ID (e.g. `"hp01"`).
    pub source_room_id: &'static str,
    /// Lowercase destination room ID (e.g. `"hp02"`).
    pub dest_room_id: &'static str,
    /// Verified source-side trigger anchor `[x, y, z]` in PS2 mm.
    pub trigger_anchor_mm: [f32; 3],
    /// Outward doorway normal yaw in radians (facing from source room into destination).
    pub trigger_yaw_rad: f32,
    /// Verified destination-side doorway anchor `[x, y, z]` in PS2 mm.
    pub dest_anchor_mm: [f32; 3],
    /// Verified destination-side landing pose `[x, y, z]` in PS2 mm.
    pub dest_pos_mm: [f32; 3],
    /// Verified destination-side landing yaw in radians.
    pub dest_yaw_rad: f32,
    /// Measured doorway opening width in PS2 mm.
    pub portal_width_mm: f32,
    /// Measured doorway opening height in PS2 mm.
    pub portal_height_mm: f32,
}

impl VerifiedDoorPortal {
    /// Materializes a [`DoorPortalDescriptor`] with computed world-space quad corners.
    #[must_use]
    pub fn to_descriptor(&self) -> DoorPortalDescriptor {
        DoorPortalDescriptor {
            source_stage_id: self.stage_id,
            source_room_id: self.source_room_id.to_string(),
            dest_stage_id: self.stage_id,
            dest_room_id: self.dest_room_id.to_string(),
            trigger_anchor_mm: self.trigger_anchor_mm,
            trigger_yaw_rad: self.trigger_yaw_rad,
            dest_anchor_mm: self.dest_anchor_mm,
            dest_pos_mm: self.dest_pos_mm,
            dest_yaw_rad: self.dest_yaw_rad,
            portal_width_mm: self.portal_width_mm,
            portal_height_mm: self.portal_height_mm,
            portal_quad_mm: build_door_portal_quad(
                self.trigger_anchor_mm,
                self.trigger_yaw_rad,
                self.portal_width_mm,
                self.portal_height_mm,
            ),
        }
    }
}

/// Opt-in manifest of visually verified indoor doorway portals (`SH2-515`).
///
/// Entries are added strictly after verifying both `Event_List` coordinates and `.map` opening
/// dimensions against retail files so no unrelated wall or companion mesh ever leaks through.
pub const VERIFIED_DOOR_PORTALS: &[VerifiedDoorPortal] = &[];

/// Looks up a verified doorway portal descriptor for `(stage_id, source_room_id, dest_room_id)`.
#[must_use]
pub fn lookup_verified_door_portal(
    stage_id: u16,
    source_room_id: &str,
    dest_room_id: &str,
) -> Option<DoorPortalDescriptor> {
    if is_excluded_seamless_room(source_room_id) || is_excluded_seamless_room(dest_room_id) {
        return None;
    }
    VERIFIED_DOOR_PORTALS
        .iter()
        .find(|p| {
            p.stage_id == stage_id
                && p.source_room_id.eq_ignore_ascii_case(source_room_id)
                && p.dest_room_id.eq_ignore_ascii_case(dest_room_id)
        })
        .map(VerifiedDoorPortal::to_descriptor)
}

/// Builds a vertical doorway opening quad `[bl, br, tr, tl]` in SH2 right-handed Y-down space
/// (`SLUS_202.28` `EventResultMovePosition` `0x001a9730`, `sh2pc.exe` `0x0048b780`):
/// - `forward(yaw) = [sin(yaw), 0.0, cos(yaw)]`
/// - `up = [0.0, -1.0, 0.0]` (`+Y` points down)
/// - `right = forward × up = [cos(yaw), 0.0, -sin(yaw)]`
/// - Bottom edge lies at `trigger_anchor_mm[1]`; top edge lies at `trigger_anchor_mm[1] - height_mm`.
#[must_use]
pub fn build_door_portal_quad(
    trigger_anchor_mm: [f32; 3],
    outward_yaw_rad: f32,
    width_mm: f32,
    height_mm: f32,
) -> [[f32; 3]; 4] {
    let half_w = width_mm * 0.5;
    let (sin_y, cos_y) = outward_yaw_rad.sin_cos();
    let rx = cos_y * half_w;
    let rz = -sin_y * half_w;
    let [cx, floor_y, cz] = trigger_anchor_mm;
    let top_y = floor_y - height_mm;
    [
        [cx - rx, floor_y, cz - rz],
        [cx + rx, floor_y, cz + rz],
        [cx + rx, top_y, cz + rz],
        [cx - rx, top_y, cz - rz],
    ]
}

/// Raw decoded `Event_List` doorway record from a retail stage table (`EventPositionSet` `0x001a9570`
/// + `EventResultMovePosition` `0x001a9730`), used for manifest authoring and retail verification tests.
#[derive(Debug, Clone, PartialEq)]
pub struct EventDoorCandidate {
    /// Index in the stage's `Event_List`.
    pub event_index: usize,
    /// `Event_List` result kind (`Move`, `MovePlusProgram`, `DoorLocked`, `DoorBroken`, `DoorUnlocked`).
    pub result_kind: EventResultKind,
    /// Destination stage ID (`dest_stage_id == source_stage_id` for intra-stage doors).
    pub dest_stage_id: u16,
    /// Resolved lowercase destination room ID (when `Move`/`MovePlusProgram` lands on a `.cld`/tile).
    pub dest_room_id: Option<String>,
    /// Source-side shape kind (`EventShapeKind`).
    pub trigger_shape: EventShapeKind,
    /// Source-side trigger anchor `[x, y, z]` in PS2 mm.
    pub trigger_anchor_mm: [f32; 3],
    /// Destination-side shape kind (`EventDestShapeKind`).
    pub dest_shape: Option<EventDestShapeKind>,
    /// Destination-side doorway anchor `[x, y, z]` in PS2 mm (`EventPositionSet` on `dest_shape`).
    pub dest_anchor_mm: Option<[f32; 3]>,
    /// Destination-side landing pose `[x, y, z]` in PS2 mm (`EventResultMovePosition`).
    pub dest_pos_mm: Option<[f32; 3]>,
    /// Destination-side landing yaw in radians (`EventResultMovePosition`).
    pub dest_yaw_rad: Option<f32>,
}

/// Extracts all `Event_List` door entries (`Move`, `MovePlusProgram`, `DoorLocked`, `DoorBroken`,
/// `DoorUnlocked`) originating inside `(stage_id, source_room_id)`.
///
/// Reuses `stage_events_and_ev_pos`, `event_position_set` (`0x001a9570`),
/// `event_result_move_position` (`0x001a9730`), and `resolve_indoor_room_id`.
#[must_use]
pub fn extract_event_door_candidates(
    stage_id: u16,
    source_room_id: &str,
) -> Vec<EventDoorCandidate> {
    if OutdoorArea::from_stage_id(stage_id).is_some() {
        return Vec::new();
    }
    let Some((events, ev_pos)) = stage_events_and_ev_pos(stage_id) else {
        return Vec::new();
    };
    let source_lower = source_room_id.to_ascii_lowercase();
    let mut out = Vec::new();

    for (event_index, ev) in events.iter().enumerate() {
        if ev.is_sentinel() {
            break;
        }
        let Some(result_kind) = ev.result_kind() else {
            continue;
        };
        if !matches!(
            result_kind,
            EventResultKind::Move
                | EventResultKind::MovePlusProgram
                | EventResultKind::DoorLocked
                | EventResultKind::DoorBroken
                | EventResultKind::DoorUnlocked
        ) {
            continue;
        }
        let Some(trigger_shape) = ev.shape_kind() else {
            continue;
        };
        let Some(trigger_anchor_mm) = event_position_set(ev_pos, ev.ev_pos_offset(), trigger_shape)
        else {
            continue;
        };
        if !trigger_anchor_mm.iter().all(|v| v.is_finite()) {
            continue;
        }
        if let Some(trig_room) = resolve_indoor_room_id(stage_id, trigger_anchor_mm) {
            if !trig_room.eq_ignore_ascii_case(&source_lower) {
                continue;
            }
        } else {
            continue;
        }

        let mode = ev.stage_change_mode();
        let dest_stage_id = if mode != 0 { u16::from(mode) } else { stage_id };
        let is_move = matches!(
            result_kind,
            EventResultKind::Move | EventResultKind::MovePlusProgram
        );
        let dest_shape = is_move.then(|| ev.dest_shape_kind()).flatten();
        let dest_anchor_mm = dest_shape
            .and_then(|ds| EventShapeKind::from_raw(ds as u8))
            .and_then(|shape| event_position_set(ev_pos, ev.dest_ev_pos_offset(), shape));
        let dest_pose = dest_shape
            .and_then(|ds| event_result_move_position(ev_pos, ev.dest_ev_pos_offset(), ds, 0.0));
        let (dest_pos_mm, dest_yaw_rad) = match dest_pose {
            Some((pos, yaw)) => (Some(pos), Some(yaw)),
            None => (None, None),
        };
        let dest_room_id =
            dest_pos_mm.and_then(|p| resolve_room_id_for_stage_pos(dest_stage_id, p));

        out.push(EventDoorCandidate {
            event_index,
            result_kind,
            dest_stage_id,
            dest_room_id,
            trigger_shape,
            trigger_anchor_mm,
            dest_shape,
            dest_anchor_mm,
            dest_pos_mm,
            dest_yaw_rad,
        });
    }

    out
}
