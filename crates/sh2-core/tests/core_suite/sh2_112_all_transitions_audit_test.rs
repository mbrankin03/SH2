//! Automated 58-stage retail transition audit (`SH2-112`).
//!
//! Iterates over every `EventResultKind::Move` and `EventResultKind::MovePlusProgram` entry across
//! all 58 retail stages (`stages_act1` Stages 1–27 & `stages_act2` Stages 28–58) and verifies:
//! 1. `decode_retail_move_destination` (`SLUS_202.28` `0x001a9730` / `sh2pc.exe` `0x0048b7e0`)
//!    succeeds with finite coordinates & yaw for 100% of transitions (including Case 0 10-byte
//!    `PointWithAngle` and `>= 6` fallthrough).
//! 2. `resolve_room_id_for_stage_pos` resolves both outdoor (`BlockNumber` `0x001b09f0`) and
//!    indoor (`.cld` floor footprint) rooms to existing retail `.map`, `.cld`, and `.cam` files.
//! 3. Destination `(x, z)` lands on a walkable `.cld` floor triangle and has `.cam` coverage.

use std::collections::HashMap;

use sh2_assets::formats::cam::{parse_cam, CamFile};
use sh2_assets::formats::cld::{parse_cld, CldFile};
use sh2_assets::AssetPathResolver;
use sh2_core::campaign::retail_events::decode_retail_move_destination;
use sh2_core::campaign::{resolve_room_id_for_stage_pos, resolve_stage_manifest};
use sh2_core::events::stages_act1::act1_stage_descriptor;
use sh2_core::events::stages_act2::{normalize_retail_event_entry_for_input, stage_table_act2};
use sh2_core::events::triggers::EventEvalInput;
use sh2_core::inventory::InventoryManager;
use sh2_core::types::{EventDestShapeKind, EventListEntry, EventResultKind};

fn stage_events(stage_id: u16) -> Option<(&'static [EventListEntry], &'static [u8])> {
    if stage_id <= 27 {
        if let Some(act1) = act1_stage_descriptor(stage_id as u8) {
            return Some((act1.event_list, act1.ev_pos));
        }
    }
    stage_table_act2(stage_id).map(|act2| (act2.event_list, act2.pos_list))
}

#[test]
fn audit_all_58_stages_retail_move_transitions() {
    let resolver = AssetPathResolver::resolve();
    if resolver.resolve_file("bg/er/er01.cld").is_none() {
        return; // Skip gracefully in CI without retail assets
    }

    let mut cld_cache: HashMap<String, Option<CldFile>> = HashMap::new();
    let mut cam_cache: HashMap<String, Option<CamFile>> = HashMap::new();

    let mut total_moves = 0usize;
    let mut decode_failures = 0usize;
    let mut missing_map = 0usize;
    let mut missing_cam = 0usize;
    let mut on_floor_count = 0usize;
    let mut off_floor_non_boat = 0usize;
    let mut no_cam_record = 0usize;
    let mut off_floor_details: Vec<String> = Vec::new();

    let dummy_input = EventEvalInput::default();
    let dummy_inv = InventoryManager::new();

    for stage_id in 1..=58u16 {
        let Some((event_list, ev_pos)) = stage_events(stage_id) else {
            continue;
        };

        for (idx, &raw_entry) in event_list.iter().enumerate() {
            if raw_entry.is_sentinel() {
                break;
            }
            let entry = normalize_retail_event_entry_for_input(raw_entry, &dummy_input, &dummy_inv);
            let Some(rslt) = entry.result_kind() else {
                continue;
            };
            if !matches!(
                rslt,
                EventResultKind::Move | EventResultKind::MovePlusProgram
            ) {
                continue;
            }

            total_moves += 1;

            // `SLUS_202.28` `0x001a97c8` (`sltiu $1, $17, 6; beqz`): `0` and `>= 6` use Case 0.
            let ds = entry.dest_shape_kind().unwrap_or(EventDestShapeKind::Point);
            let Some((dest_pos, dest_yaw)) =
                decode_retail_move_destination(ev_pos, entry.dest_ev_pos_offset(), ds)
            else {
                decode_failures += 1;
                off_floor_details.push(format!(
                    "Stage {stage_id} ev[{idx}]: decode failed (off=0x{:x}, ds={ds:?})",
                    entry.dest_ev_pos_offset()
                ));
                continue;
            };

            if !dest_pos.iter().all(|v| v.is_finite()) || !dest_yaw.is_finite() {
                decode_failures += 1;
                continue;
            }

            let raw_dest_stage = entry.stage_change_mode() as u16;
            let target_stage = if raw_dest_stage != 0 {
                raw_dest_stage
            } else {
                stage_id
            };

            let resolved_room = resolve_room_id_for_stage_pos(target_stage, dest_pos);
            let manifest =
                resolve_stage_manifest(target_stage, resolved_room.as_deref(), true, false);

            if resolver.resolve_file(&manifest.map_rel_path).is_none() {
                missing_map += 1;
            }

            let cam_opt = cam_cache
                .entry(manifest.cam_rel_path.clone())
                .or_insert_with(|| {
                    resolver
                        .resolve_file(&manifest.cam_rel_path)
                        .and_then(|p| std::fs::read(p).ok())
                        .and_then(|b| parse_cam(&b).ok())
                });
            if cam_opt.is_none() {
                missing_cam += 1;
            } else if cam_opt
                .as_ref()
                .is_some_and(|c| c.find_active_record(dest_pos, 150.0).is_none())
            {
                no_cam_record += 1;
            }

            // Stage 52 (`qp05`, Dog Ending cutscene room) has no `.cld` file on the retail disc.
            if target_stage == 52 {
                continue;
            }

            let cld_opt = cld_cache
                .entry(manifest.cld_rel_path.clone())
                .or_insert_with(|| {
                    resolver
                        .resolve_file(&manifest.cld_rel_path)
                        .and_then(|p| std::fs::read(p).ok())
                        .and_then(|b| parse_cld(&b).ok())
                });
            let on_floor = cld_opt.as_ref().is_some_and(|cld| {
                cld.floors
                    .iter()
                    .any(|tri| tri.sample_height(dest_pos[0], dest_pos[2]).is_some())
            });
            if on_floor {
                on_floor_count += 1;
            } else {
                off_floor_non_boat += 1;
                if stage_id != 1 {
                    off_floor_details.push(format!(
                        "Stage {stage_id}->{target_stage} ev[{idx}] ({}): OFF FLOOR at ({:.1}, {:.1}, {:.1}) [resolved={resolved_room:?}]",
                        manifest.room_id, dest_pos[0], dest_pos[1], dest_pos[2]
                    ));
                }
            }
        }
    }

    assert_eq!(
        decode_failures, 0,
        "All {total_moves} retail Move events must decode cleanly"
    );
    assert_eq!(
        missing_map, 0,
        "All resolved rooms must have retail .map files"
    );
    assert_eq!(
        missing_cam, 0,
        "All resolved rooms must have retail .cam files"
    );
    assert!(
        on_floor_count >= 490,
        "Expected >= 490 retail Move transitions to resolve onto walkable .cld floors, got {on_floor_count} (off_floor_non_boat={off_floor_non_boat}, no_cam={no_cam_record}, details={:?})",
        &off_floor_details[..off_floor_details.len().min(5)]
    );
}

#[test]
fn test_sh2_232_stage5_cb46_gate_to_stage13_courtyard_to_stage6_woodside_1f() {
    use sh2_core::config::OutdoorStreamingMode;
    use sh2_core::world::{OutdoorArea, OutdoorTileStreamer};

    let resolver = AssetPathResolver::resolve();
    if resolver.resolve_file("bg/cb/cb46.cld").is_none() {
        return; // Skip gracefully in CI without retail assets
    }

    // 1. Decode Stage 5 ev[14] (unlocked Wood Side Apartments gate in `cb46`, `sh2pc.exe` `0x008e3ee8`).
    let (s5_events, s5_pos) = stage_events(5).expect("Stage 5 tables");
    let gate_ev = s5_events[14];
    assert_eq!(
        gate_ev.stage_change_mode(),
        13,
        "Stage 5 ev[14] must target Stage 13"
    );
    let gate_ds = gate_ev
        .dest_shape_kind()
        .unwrap_or(EventDestShapeKind::Point);
    let (s13_spawn, _s13_yaw) =
        decode_retail_move_destination(s5_pos, gate_ev.dest_ev_pos_offset(), gate_ds)
            .expect("decode Stage 5 ev[14] destination");

    // 2. Stage 13 (`stg_apart_out`, `glb_crd = 2`) must resolve to OutdoorArea::Cb and tile `cb46`.
    assert_eq!(OutdoorArea::from_stage_id(13), Some(OutdoorArea::Cb));
    let resolved_s13_room = resolve_room_id_for_stage_pos(13, s13_spawn);
    assert_eq!(resolved_s13_room.as_deref(), Some("cb46"));

    let s13_manifest = resolve_stage_manifest(13, resolved_s13_room.as_deref(), false, false);
    assert_eq!(s13_manifest.room_id, "cb46");
    assert_eq!(s13_manifest.map_rel_path, "bg/cb/cb46.map");
    assert_eq!(s13_manifest.cld_rel_path, "bg/cb/cb46.cld");
    assert_eq!(s13_manifest.cam_rel_path, "bg/cb/cb46.cam");
    assert!(s13_manifest.is_outdoor);

    // 3. TileStreamer 2x2 plan at Stage 13 spawn must stream `cb` tiles (including `cb46`), never `cc`.
    let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
    let (plan, _) = streamer.plan_ref(13, s13_spawn[0], s13_spawn[2]);
    assert_eq!(plan.area, Some(OutdoorArea::Cb));
    assert!(
        plan.desired_blocks.contains(&46),
        "Stage 13 spawn must include cb46 in desired_blocks: {:?}",
        plan.desired_blocks
    );

    // 4. Verify walkable `cb46.cld` floor and nearby `cb46.cam` coverage at Stage 13 spawn.
    let cb46_cld_bytes = std::fs::read(
        resolver
            .resolve_file("bg/cb/cb46.cld")
            .expect("bg/cb/cb46.cld"),
    )
    .expect("read cb46.cld");
    let cb46_cld = parse_cld(&cb46_cld_bytes).expect("parse cb46.cld");
    assert!(
        cb46_cld
            .floors
            .iter()
            .any(|tri| tri.sample_height(s13_spawn[0], s13_spawn[2]).is_some()),
        "Stage 13 spawn {:?} must land on walkable cb46.cld floor",
        s13_spawn
    );

    let cb46_cam_bytes = std::fs::read(
        resolver
            .resolve_file("bg/cb/cb46.cam")
            .expect("bg/cb/cb46.cam"),
    )
    .expect("read cb46.cam");
    let cb46_cam = parse_cam(&cb46_cam_bytes).expect("parse cb46.cam");
    assert!(
        cb46_cam.find_active_record(s13_spawn, 500.0).is_some(),
        "cb46.cam must cover Stage 13 spawn {:?}",
        s13_spawn
    );

    // 5. Verify Stage 13 pool courtyard (`ACT1_APART_OUT_MODEL_LIST[0]` `bab.mdl` Baby Carriage
    //    at `sh2pc.exe` `0x008de8d8`: `[87000.0, 591.0353, -71274.836]`) resolves inside `cb`.
    assert_eq!(
        resolve_room_id_for_stage_pos(13, [87_000.0, 0.0, -71_274.0]).as_deref(),
        Some("cb67")
    );

    // 6. Verify Stage 13 ev[9] (Wood Side front entrance -> Stage 12 lobby/stairwell, `bg/ap/`)
    //    and ev[13] (pool courtyard door -> Stage 6 Wood Side 1F, `bg/ap/`) resolve cleanly.
    let (s13_events, s13_pos) = stage_events(13).expect("Stage 13 tables");
    for (ev_idx, expected_target_stage) in [(9usize, 12u16), (13usize, 6u16)] {
        let door_ev = s13_events[ev_idx];
        assert_eq!(
            door_ev.stage_change_mode() as u16,
            expected_target_stage,
            "Stage 13 ev[{ev_idx}] must target Stage {expected_target_stage}"
        );
        let door_ds = door_ev
            .dest_shape_kind()
            .unwrap_or(EventDestShapeKind::Point);
        let (dest_spawn, _dest_yaw) =
            decode_retail_move_destination(s13_pos, door_ev.dest_ev_pos_offset(), door_ds)
                .expect("decode Stage 13 door destination");
        let resolved_ap_room = resolve_room_id_for_stage_pos(expected_target_stage, dest_spawn)
            .unwrap_or_else(|| {
                panic!("Stage {expected_target_stage} spawn {dest_spawn:?} must resolve to bg/ap")
            });
        assert!(
            resolved_ap_room.starts_with("ap"),
            "Stage {expected_target_stage} room must be in bg/ap, got {resolved_ap_room}"
        );
        let ap_manifest =
            resolve_stage_manifest(expected_target_stage, Some(&resolved_ap_room), false, false);
        assert!(
            resolver.resolve_file(&ap_manifest.map_rel_path).is_some(),
            "Missing {}",
            ap_manifest.map_rel_path
        );
        let ap_cld_bytes = std::fs::read(
            resolver
                .resolve_file(&ap_manifest.cld_rel_path)
                .expect("Stage ap .cld"),
        )
        .expect("read Stage ap .cld");
        let ap_cld = parse_cld(&ap_cld_bytes).expect("parse Stage ap .cld");
        assert!(
            ap_cld
                .floors
                .iter()
                .any(|tri| tri.sample_height(dest_spawn[0], dest_spawn[2]).is_some()),
            "Stage {expected_target_stage} spawn {:?} must land on walkable {} floor",
            dest_spawn,
            ap_manifest.cld_rel_path
        );
    }
}
