//! Binary-derived canonical stage entry poses and stage key-item collectors for all 58 retail stages.
//!
//! Zero hardcoded/guessed coordinates (`AGENTS.md` §3):
//! - Cross-stage entry poses are decoded directly from incoming `EventResultKind::Move` /
//!   `EventResultKind::MovePlusProgram` transitions in `stages_act1` (Stages `1..=27`) and
//!   `stages_act2` (Stages `28..=58`) via `event_result_move_position` (`SLUS_202.28` `0x001a9730`,
//!   `sh2pc.exe` `0x0048b780`).
//! - Initial scenario start poses use verified `SLUS_202.28` / `sh2pc.exe` constants (`stg_toilet.c`,
//!   `stg_ovservation.c` `0x008e7b38`, or the stage's own first decoded `ev_pos` trigger point).
//! - Stage key items are extracted directly from each stage's `Event_List` item-required conditions
//!   (`EventTriggerKind::supports_consume_item`, triggers `5..=10`).

use std::collections::BTreeSet;

use crate::events::stages_act1::act1_stage_descriptor;
use crate::events::stages_act2::stage_table_act2;
use crate::events::triggers::{decode_ev_pos_shape, event_result_move_position, EvPosShape};
use crate::types::{EventListEntry, EventResultKind};

use super::cutscene_handoff::{TENBOU_POST_POS, TENBOU_POST_YAW};

/// Verified post-mirror spawn in Stage 2 (`stg_toilet.c` / `er01.map`, `AUTO_STAGE_DEMO_RULES`;
/// `sh2pc.exe` `0x008e7f34`, `imm32` operand at `0x005a1684`, `push` opcode `0x68` at `0x005a1683`).
const STAGE2_RESTROOM_POS: [f32; 3] = [-19_606.6, 0.0, 20_429.55];
/// Verified post-mirror facing yaw in Stage 2 (`sh2pc.exe` `push` opcode `0x68` at `0x005a167e`,
/// `imm32` operand `0xbfc90fdb` = `-FRAC_PI_2` at `0x005a167f`).
const STAGE2_RESTROOM_YAW: f32 = -std::f32::consts::FRAC_PI_2;

/// Returns `(event_list, ev_pos)` for any retail stage `1..=58` from `stages_act1` / `stages_act2`.
#[must_use]
pub fn stage_events_and_ev_pos(
    stage_id: u16,
) -> Option<(&'static [EventListEntry], &'static [u8])> {
    if stage_id <= 27 {
        if let Some(desc) = act1_stage_descriptor(stage_id as u8) {
            return Some((desc.event_list, desc.ev_pos));
        }
    }
    if let Some(tbl) = stage_table_act2(stage_id) {
        return Some((tbl.event_list, tbl.pos_list));
    }
    None
}

/// Resolves a binary-derived entry pose `(pos_mm, yaw_rad)` for any retail stage `1..=58`.
///
/// Resolution order (all 100% binary-derived from `SLUS_202.28` / `sh2pc.exe`):
/// 1. Explicit verified initial-start poses for Stage 2 (`stg_toilet.c`) and Stage 3 (`0x008e7b38`).
/// 2. First incoming cross-stage `Move` / `MovePlusProgram` destination targeting `stage_id`,
///    preferring the immediately preceding stage (`stage_id - 1`) before scanning all stages `1..=58`.
/// 3. First valid decoded `ev_pos` trigger point inside `stage_id`'s own `Event_List`.
/// 4. Origin `[0.0, 0.0, 0.0]` only if a stage has an empty `Event_List` and no incoming transitions.
#[must_use]
pub fn resolve_canonical_stage_entry_pose(stage_id: u16) -> ([f32; 3], f32) {
    if stage_id == 2 {
        return (STAGE2_RESTROOM_POS, STAGE2_RESTROOM_YAW);
    }
    if stage_id == 3 || stage_id == 1 {
        return (TENBOU_POST_POS, TENBOU_POST_YAW);
    }

    // Prefer an incoming transition from the immediately preceding stage (story progression order).
    if stage_id > 1 {
        if let Some(pose) = find_incoming_move_pose(stage_id - 1, stage_id) {
            return pose;
        }
    }

    // Otherwise scan all retail stages 1..=58 for an incoming cross-stage transition.
    for src_stage in 1..=58u16 {
        if src_stage == stage_id {
            continue;
        }
        if let Some(pose) = find_incoming_move_pose(src_stage, stage_id) {
            return pose;
        }
    }

    // Fallback: first valid intra-stage Move destination or trigger shape inside `stage_id` itself.
    if let Some((events, ev_pos)) = stage_events_and_ev_pos(stage_id) {
        for ev in events {
            if ev.is_sentinel() {
                break;
            }
            if matches!(
                ev.result_kind(),
                Some(EventResultKind::Move | EventResultKind::MovePlusProgram)
            ) && ev.stage_change_mode() == 0
            {
                if let Some(shape) = ev.dest_shape_kind() {
                    if let Some((pos, yaw)) =
                        event_result_move_position(ev_pos, ev.dest_ev_pos_offset(), shape, 0.0)
                    {
                        if pos.iter().all(|v| v.is_finite()) && yaw.is_finite() {
                            return (pos, yaw);
                        }
                    }
                }
            }
        }
        for ev in events {
            if ev.is_sentinel() {
                break;
            }
            if let Some(shape_kind) = ev.shape_kind() {
                if let Some(shape) = decode_ev_pos_shape(ev_pos, ev.ev_pos_offset(), shape_kind) {
                    let pos = shape_anchor_point(&shape);
                    if pos.iter().all(|v| v.is_finite()) {
                        return (pos, 0.0);
                    }
                }
            }
        }
    }

    ([0.0, 0.0, 0.0], 0.0)
}

/// Scans `src_stage`'s `Event_List` for a `Move` / `MovePlusProgram` targeting `target_stage`
/// (`stage_change_mode() == target_stage`, Selector `0x10` per `SLUS_202.28` `EventExecMove`
/// `0x001aa670` lines 1543–1560; Selector `0x12` is `DOOR_SE_TABLE` index) and decodes its
/// `ev_pos` destination pose.
fn find_incoming_move_pose(src_stage: u16, target_stage: u16) -> Option<([f32; 3], f32)> {
    let (events, ev_pos) = stage_events_and_ev_pos(src_stage)?;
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
        if u16::from(ev.stage_change_mode()) != target_stage {
            continue;
        }
        let shape = ev.dest_shape_kind()?;
        if let Some((pos, yaw)) =
            event_result_move_position(ev_pos, ev.dest_ev_pos_offset(), shape, 0.0)
        {
            if pos.iter().all(|v| v.is_finite()) && yaw.is_finite() {
                return Some((pos, yaw));
            }
        }
    }
    None
}

fn shape_anchor_point(shape: &EvPosShape) -> [f32; 3] {
    match shape {
        EvPosShape::Point { x, y, z } => [*x, *y, *z],
        EvPosShape::Polyline { y, vertices, len } => {
            if *len > 0 {
                [vertices[0][0], *y, vertices[0][1]]
            } else {
                [0.0, *y, 0.0]
            }
        }
        EvPosShape::Rectangle { x, y, z, w, d } => [x + w * 0.5, *y, z + d * 0.5],
        EvPosShape::Triangle { y, vertices } => [
            (vertices[0][0] + vertices[1][0] + vertices[2][0]) / 3.0,
            *y,
            (vertices[0][1] + vertices[1][1] + vertices[2][1]) / 3.0,
        ],
        EvPosShape::Quad { y, vertices } => [
            (vertices[0][0] + vertices[1][0] + vertices[2][0] + vertices[3][0]) * 0.25,
            *y,
            (vertices[0][1] + vertices[1][1] + vertices[2][1] + vertices[3][1]) * 0.25,
        ],
    }
}

/// Collects all unique retail inventory item IDs required by `Event_List` item triggers
/// (`EventTriggerKind::supports_consume_item`, triggers `5..=10`) in `stage_id` (`1..=58`).
///
/// Used by the Developer Console `keys` command and `F8` hotkey so players can unlock doors
/// and test puzzles on any stage without guessing key IDs.
#[must_use]
pub fn collect_stage_key_items(stage_id: u16) -> Vec<u8> {
    let mut ids = BTreeSet::new();
    if let Some((events, _)) = stage_events_and_ev_pos(stage_id) {
        for ev in events {
            if ev.is_sentinel() {
                break;
            }
            if ev
                .trigger_kind()
                .is_some_and(|tk| tk.supports_consume_item())
            {
                let item_id = ev.required_item_id();
                if item_id > 0 {
                    ids.insert(item_id);
                }
            }
        }
    }
    ids.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_entry_pose_is_finite_for_all_58_stages() {
        for stage_id in 1..=58u16 {
            let (pos, yaw) = resolve_canonical_stage_entry_pose(stage_id);
            assert!(
                pos.iter().all(|v| v.is_finite()) && yaw.is_finite(),
                "Stage {stage_id} produced non-finite pose: {pos:?} yaw={yaw}"
            );
        }
    }

    #[test]
    fn stage_2_and_3_match_verified_start_poses() {
        let (p2, y2) = resolve_canonical_stage_entry_pose(2);
        assert_eq!(p2, STAGE2_RESTROOM_POS);
        assert_eq!(y2, STAGE2_RESTROOM_YAW);

        let (p3, y3) = resolve_canonical_stage_entry_pose(3);
        assert_eq!(p3, TENBOU_POST_POS);
        assert_eq!(y3, TENBOU_POST_YAW);
    }

    #[test]
    fn stage_14_to_stage_18_brookhaven_1f_resolves_hp01_entry_pose() {
        // `EventExecMove` (`SLUS_202.28` `0x001aa670`): Selector `0x10` (`stage_change_mode()`)
        // carries the destination stage ID (18 = Brookhaven Hospital 1F `hp01`), whereas
        // Selector `0x12` (`dest_stage_or_door_se()`) is the `DOOR_SE_TABLE` sound index.
        // Stage 14 `ev(0x00fb0000, 0x20ac3000, 0x40b82240, 0x01c00000)` has `DoorLineNegX`
        // (`dest_offset = 0x0b8`, anchor `[-19587.5, 0.0, -16050.0]`, `len = 825.0`), which
        // `EventResultMovePosition` (`0x001a983c`) resolves to `[-20000.0, 0.0, -16300.0]`, yaw `PI`.
        let (pos, yaw) = find_incoming_move_pose(14, 18)
            .expect("Stage 14 (Town West) must have an incoming Move into Stage 18 (hp01)");
        assert!(
            (pos[0] - (-20_000.0)).abs() < 1.0
                && pos[1].abs() < 1.0
                && (pos[2] - (-16_300.0)).abs() < 1.0,
            "Stage 14 -> Stage 18 must land at [-20000.0, 0.0, -16300.0] inside hp01 lobby, got {pos:?}"
        );
        assert!(yaw.is_finite());

        let (canonical_pos, canonical_yaw) = resolve_canonical_stage_entry_pose(18);
        assert_eq!(canonical_pos, pos);
        assert_eq!(canonical_yaw, yaw);
    }

    #[test]
    fn wood_side_apartments_collects_stage_key_items() {
        // Stage 6 (Wood Side 1F) and Stage 7 (Wood Side 2F) have retail item-gated events.
        let mut combined = collect_stage_key_items(6);
        combined.extend(collect_stage_key_items(7));
        assert!(
            !combined.is_empty(),
            "Expected retail Event_List item requirements in Wood Side Apartments"
        );
    }
}
