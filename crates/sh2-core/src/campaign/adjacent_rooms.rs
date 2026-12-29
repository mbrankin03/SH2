//! Pure `Event_List` door-adjacency resolver for background adjacent indoor room preloading
//! (`SH2-456`).
//!
//! Scans the active stage's retail `Event_List` (`SLUS_202.28` `EventCheck` `0x001a7ed0` /
//! `EventExecMove` `0x001aa670`, `sh2pc.exe` `FUN_0048dd70` `0x0048dd70`) for `Move` and
//! `MovePlusProgram` transitions originating from `current_room_id`, decodes trigger and
//! destination poses via `event_position_set` (`0x001a9570`) and `event_result_move_position`
//! (`0x001a9730`), resolves destination room IDs against retail `.cld` floor footprints (or
//! outdoor `BlockNumber` grids for building exits), deduplicates by `(dest_stage_id, room_id)`,
//! and sorts nearest-first by 3D distance to `player_pos_mm`.

use std::collections::HashMap;

use crate::events::triggers::{event_position_set, event_result_move_position};
use crate::types::EventResultKind;
use crate::world::outdoor_grid::OutdoorArea;

use super::indoor_rooms::resolve_indoor_room_id;
use super::stage_entry::stage_events_and_ev_pos;
use super::stage_loader::resolve_room_id_for_stage_pos;

/// Candidate adjacent room reachable via a retail `Event_List` `Move` / `MovePlusProgram` door
/// (`SLUS_202.28` `EventExecMove` `0x001aa670`).
#[derive(Debug, Clone, PartialEq)]
pub struct AdjacentDoorRoom {
    /// Destination retail stage ID (`1..=58`; equals current `stage_id` for intra-stage doors,
    /// derived from `EventListEntry::stage_change_mode()` selector `16`).
    pub dest_stage_id: u16,
    /// Canonical lowercase destination room ID (e.g. `"hp02"`, `"ap11"`, `"cb54"`).
    pub room_id: String,
    /// World-space trigger anchor `[x, y, z]` in PS2 millimeters (`EventPositionSet` `0x001a9570`).
    pub trigger_pos_mm: [f32; 3],
    /// World-space landing position `[x, y, z]` in PS2 millimeters (`EventResultMovePosition` `0x001a9730`).
    pub dest_pos_mm: [f32; 3],
    /// Landing yaw angle in radians (`EventResultMovePosition` `0x001a9730`).
    pub dest_yaw_rad: f32,
    /// Euclidean 3D distance in PS2 millimeters from `player_pos_mm` to `trigger_pos_mm`.
    pub distance_mm: f32,
}

/// Returns adjacent rooms reachable via `Event_List` `Move` / `MovePlusProgram` doors from
/// `(stage_id, current_room_id)`, deduplicated by `(dest_stage_id, room_id)` and sorted
/// ascending by 3D distance to `player_pos_mm` (PS2 world millimeters).
///
/// Outdoor stages (`OutdoorArea::from_stage_id(stage_id).is_some()`) return an empty `Vec`
/// because outdoor neighborhood streaming is driven by [`crate::world::OutdoorTileStreamer`].
///
/// Zero-guessing parity:
/// - Destination stage comes from `EventListEntry::stage_change_mode()` (selector `16`,
///   `SLUS_202.28` `EventExecMove` `0x001aa670`), falling back to `stage_id` when `0`.
/// - Trigger point uses `event_position_set` (`0x001a9570`).
/// - Landing pose uses `event_result_move_position` (`0x001a9730`).
#[must_use]
pub fn adjacent_door_rooms(
    stage_id: u16,
    current_room_id: &str,
    player_pos_mm: [f32; 3],
) -> Vec<AdjacentDoorRoom> {
    if OutdoorArea::from_stage_id(stage_id).is_some() {
        return Vec::new();
    }
    let Some((events, ev_pos)) = stage_events_and_ev_pos(stage_id) else {
        return Vec::new();
    };
    let current_lower = current_room_id.to_ascii_lowercase();
    let mut best_by_room: HashMap<(u16, String), AdjacentDoorRoom> = HashMap::new();

    for ev in events {
        if ev.is_sentinel() {
            break;
        }
        if !matches!(
            ev.result_kind(),
            Some(EventResultKind::Move | EventResultKind::MovePlusProgram)
        ) {
            continue;
        }
        let Some(trigger_shape) = ev.shape_kind() else {
            continue;
        };
        let Some(trigger_pos_mm) = event_position_set(ev_pos, ev.ev_pos_offset(), trigger_shape)
        else {
            continue;
        };
        if !trigger_pos_mm.iter().all(|v| v.is_finite()) {
            continue;
        }

        // Only consider doors belonging to `current_room_id` when the trigger resolves to an
        // indoor room, preventing preloading across a solid wall from a neighboring room's door.
        if let Some(trig_room) = resolve_indoor_room_id(stage_id, trigger_pos_mm) {
            if !trig_room.eq_ignore_ascii_case(&current_lower) {
                continue;
            }
        }

        let Some(dest_shape) = ev.dest_shape_kind() else {
            continue;
        };
        let Some((dest_pos_mm, dest_yaw_rad)) =
            event_result_move_position(ev_pos, ev.dest_ev_pos_offset(), dest_shape, 0.0)
        else {
            continue;
        };
        if !dest_pos_mm.iter().all(|v| v.is_finite()) || !dest_yaw_rad.is_finite() {
            continue;
        }

        let mode = ev.stage_change_mode();
        let dest_stage_id = if mode != 0 { u16::from(mode) } else { stage_id };

        let Some(dest_room_id) = resolve_room_id_for_stage_pos(dest_stage_id, dest_pos_mm) else {
            continue;
        };
        if dest_stage_id == stage_id && dest_room_id.eq_ignore_ascii_case(&current_lower) {
            continue;
        }

        let dx = trigger_pos_mm[0] - player_pos_mm[0];
        let dy = trigger_pos_mm[1] - player_pos_mm[1];
        let dz = trigger_pos_mm[2] - player_pos_mm[2];
        let distance_mm = (dx * dx + dy * dy + dz * dz).sqrt();
        if !distance_mm.is_finite() {
            continue;
        }

        let key = (dest_stage_id, dest_room_id.clone());
        let replace = match best_by_room.get(&key) {
            None => true,
            Some(prev) => distance_mm < prev.distance_mm,
        };
        if replace {
            best_by_room.insert(
                key,
                AdjacentDoorRoom {
                    dest_stage_id,
                    room_id: dest_room_id,
                    trigger_pos_mm,
                    dest_pos_mm,
                    dest_yaw_rad,
                    distance_mm,
                },
            );
        }
    }

    let mut out: Vec<AdjacentDoorRoom> = best_by_room.into_values().collect();
    out.sort_by(|a, b| {
        a.distance_mm
            .total_cmp(&b.distance_mm)
            .then_with(|| a.dest_stage_id.cmp(&b.dest_stage_id))
            .then_with(|| a.room_id.cmp(&b.room_id))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::campaign::resolve_canonical_stage_entry_pose;

    #[test]
    fn outdoor_stage_returns_empty_adjacent_doors() {
        assert!(adjacent_door_rooms(5, "cb64", [108_773.5, 0.0, 36_210.5]).is_empty());
        assert!(adjacent_door_rooms(4, "ca11", [0.0, 0.0, 0.0]).is_empty());
    }

    #[test]
    fn retail_hp01_returns_sorted_adjacent_rooms_and_excludes_self() {
        let (hp01_pos, _) = resolve_canonical_stage_entry_pose(18);
        let Some(cur_room) = resolve_indoor_room_id(18, hp01_pos) else {
            return; // Retail assets absent in minimal environment.
        };
        assert_eq!(cur_room, "hp01");
        let adj = adjacent_door_rooms(18, &cur_room, hp01_pos);
        assert!(
            !adj.is_empty(),
            "Brookhaven 1F hp01 must expose at least one adjacent Move door room"
        );
        for w in adj.windows(2) {
            assert!(
                w[0].distance_mm <= w[1].distance_mm,
                "adjacent_door_rooms must be sorted ascending by distance: {adj:?}"
            );
        }
        assert!(
            adj.iter()
                .all(|r| !(r.dest_stage_id == 18 && r.room_id.eq_ignore_ascii_case("hp01"))),
            "adjacent_door_rooms must not list the current room itself"
        );
        // Deduplication check: every (dest_stage_id, room_id) appears at most once.
        let unique: std::collections::HashSet<_> =
            adj.iter().map(|r| (r.dest_stage_id, &r.room_id)).collect();
        assert_eq!(unique.len(), adj.len());
    }

    #[test]
    fn retail_apartment_and_prison_resolve_adjacent_door_rooms() {
        // Stage 6 (Wood Side Apartments 1F `ap*`)
        let (ap_pos, _) = resolve_canonical_stage_entry_pose(6);
        if let Some(ap_room) = resolve_indoor_room_id(6, ap_pos) {
            let ap_adj = adjacent_door_rooms(6, &ap_room, ap_pos);
            assert!(
                !ap_adj.is_empty(),
                "Wood Side 1F {ap_room} must have adjacent door rooms"
            );
            for w in ap_adj.windows(2) {
                assert!(w[0].distance_mm <= w[1].distance_mm);
            }
            // Moving the player right onto the farthest door flips it to index 0.
            if ap_adj.len() >= 2 {
                let far = ap_adj.last().unwrap();
                let re_sorted = adjacent_door_rooms(6, &ap_room, far.trigger_pos_mm);
                assert_eq!(re_sorted[0].room_id, far.room_id);
                assert_eq!(re_sorted[0].dest_stage_id, far.dest_stage_id);
                assert!(re_sorted[0].distance_mm < 1.0);
            }
        }

        // Stage 34 (Toluca Prison / Labyrinth `ps*` — includes `ps66`)
        let (ps_pos, _) = resolve_canonical_stage_entry_pose(34);
        if let Some(ps_room) = resolve_indoor_room_id(34, ps_pos) {
            let ps_adj = adjacent_door_rooms(34, &ps_room, ps_pos);
            for w in ps_adj.windows(2) {
                assert!(w[0].distance_mm <= w[1].distance_mm);
            }
            assert!(ps_adj
                .iter()
                .all(|r| !(r.dest_stage_id == 34 && r.room_id.eq_ignore_ascii_case(&ps_room))));
        }
    }
}
