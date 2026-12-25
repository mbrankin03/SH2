//! Door & stage-warp transition audit across all 58 retail Silent Hill 2 stages (`SH2-381`).
//!
//! Enumerates every `EventResultKind::Move` and `EventResultKind::MovePlusProgram` entry in
//! `sh2-core`'s binary-derived stage event tables (`stage_events_and_ev_pos`), decodes each
//! destination `(stage, room, x, y, z, yaw)` via `event_result_move_position` (`SLUS_202.28`
//! `0x001a9730`, `sh2pc.exe` `0x0048b780`), loads the destination retail `.cld` and `.cam`, and
//! verifies:
//! 1. Finite destination coordinates and valid destination stage (`1..=58`).
//! 2. Valid `.cld` walkable floor triangle at `(x, z)` within exact PS2 `PlayerSetHeight` probe
//!    bounds (`PLAYER_HEIGHT_RAY_UP_NORMAL = 250.0` mm, `PLAYER_HEIGHT_RAY_DOWN_NORMAL = 1500.0` mm,
//!    or `±PLAYER_HEIGHT_RAY_STAGE_0E = 2100.0` mm on stage `0x0e`).
//! 3. Valid `.cam` road record resolution (`Ps2CameraController::active_road_index.is_some()` and
//!    finite camera eye/target) when a retail `.cam` file exists for the destination room.
//! 4. Optional headless GPU frame check (`--campaign-sweep-gpu`) on flagged or sampled warps.

use std::collections::HashMap;

use glam::Vec3;
use serde::{Deserialize, Serialize};
use sh2_assets::{parse_cld, AssetPathResolver, CamFile};
use sh2_core::camera::Ps2CameraController;
use sh2_core::campaign::{
    resolve_room_id_for_stage_pos, resolve_stage_manifest, stage_events_and_ev_pos,
};
use sh2_core::collision::{
    CollisionWorld, PLAYER_HEIGHT_RAY_DOWN_NORMAL, PLAYER_HEIGHT_RAY_STAGE_0E,
    PLAYER_HEIGHT_RAY_UP_NORMAL, PLAYER_STEP_SNAP_THRESHOLD_MM, STAGE_ID_EXTENDED_HEIGHT_RAY,
};
use sh2_core::events::is_connected_stage_pair;
use sh2_core::events::triggers::event_result_move_position;
use sh2_core::fog::room_id_from_stage_code;
use sh2_core::types::{EventDestShapeKind, EventResultKind};
use sh2_core::STAGE_END_DOG_ID;

use super::super::catalog::{SweepRoomTarget, SweepTargetKind};
use super::super::harness::HeadlessRoomHarness;
use super::super::metrics::SweepThresholds;
use super::super::report::VisualSweepMode;

/// Maximum number of non-flagged warps sampled when `--campaign-sweep-gpu` is enabled.
const GPU_SAMPLE_WARP_LIMIT: usize = 8;

/// Audit record for a single door or stage-warp transition entry (`Event_List` `Move` /
/// `MovePlusProgram`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoorTransitionAuditEntry {
    /// 1-based source stage ID (`1..=58`).
    pub source_stage_id: u16,
    /// 0-based index into the source stage's `Event_List`.
    pub event_index: usize,
    /// `true` when this event is `MovePlusProgram` (`rslt == 5`), `false` for plain `Move` (`rslt == 3`).
    pub is_move_plus_program: bool,
    /// 1-based destination stage ID (`1..=58`).
    pub dest_stage_id: u16,
    /// Canonical destination stage display name.
    pub dest_stage_name: String,
    /// Resolved lowercase destination room identifier (e.g. `"er01"`, `"ap22"`, `"cb29"`).
    pub dest_room_id: String,
    /// Decoded destination spawn `[x, y, z]` in PS2 millimeters.
    pub dest_pos_mm: [f32; 3],
    /// Decoded destination facing yaw in radians.
    pub dest_yaw_rad: f32,
    /// `true` when destination coordinates and yaw are strictly finite.
    pub coords_finite: bool,
    /// `true` when destination `.cld` was found and parsed cleanly (or exempt like Stage 52).
    pub cld_loaded: bool,
    /// `true` when `(x, z)` landed on a valid `.cld` floor triangle within PS2 `PlayerSetHeight` bounds.
    pub floor_valid: bool,
    /// Sampled `.cld` floor height `Y` in PS2 mm, if found.
    pub sampled_floor_y_mm: Option<f32>,
    /// `true` when `|sampled_floor_y - dest_pos_mm[1]| <= PLAYER_STEP_SNAP_THRESHOLD_MM` (`100.0` mm).
    pub within_step_snap: bool,
    /// `true` when a retail `.cam` file existed and parsed cleanly for `dest_room_id`.
    pub cam_loaded: bool,
    /// `true` when `Ps2CameraController` resolved a valid `.cam` road slot and finite camera pose.
    pub cam_slot_valid: bool,
    /// Selected `.cam` road index, if resolved.
    pub cam_road_index: Option<usize>,
    /// Optional headless GPU non-black/non-void check result (`None` when GPU check not run).
    pub gpu_frame_non_void: Option<bool>,
    /// Overall pass verdict for this transition.
    pub passed: bool,
    /// Diagnostic failure or warning notes.
    pub notes: Vec<String>,
}

/// Aggregate summary of the door & warp transition audit across all 58 stages.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoorAuditSummary {
    /// Total door/warp transitions audited.
    pub total_transitions: usize,
    /// Transitions passing all checks.
    pub passed_count: usize,
    /// Transitions failing one or more checks.
    pub failed_count: usize,
    /// Count of transitions that failed `.cld` floor ground check.
    pub floor_failure_count: usize,
    /// Count of transitions that failed `.cam` slot resolution check.
    pub cam_failure_count: usize,
    /// Count of transitions audited via headless GPU rendering (`--campaign-sweep-gpu`).
    pub gpu_checked_count: usize,
    /// Per-transition audit records.
    pub entries: Vec<DoorTransitionAuditEntry>,
}

/// Returns the exact PS2 `PlayerSetHeight` vertical floor-probe bounds `(up_mm, down_mm)` for
/// `stage_id` (`sh2pc.exe` `sh2pc_00520000.c:6120-6126`).
#[must_use]
pub const fn ps2_floor_probe_bounds(stage_id: u16) -> (f32, f32) {
    if stage_id == STAGE_ID_EXTENDED_HEIGHT_RAY as u16 {
        (PLAYER_HEIGHT_RAY_STAGE_0E, PLAYER_HEIGHT_RAY_STAGE_0E)
    } else {
        (PLAYER_HEIGHT_RAY_UP_NORMAL, PLAYER_HEIGHT_RAY_DOWN_NORMAL)
    }
}

/// Evaluates `.cld` floor ground validity at `pos_mm` using exact PS2 `PlayerSetHeight` bounds.
///
/// Returns `(floor_valid, sampled_floor_y_mm, within_step_snap)`.
#[must_use]
pub fn evaluate_floor_ground(
    world: &CollisionWorld,
    stage_id: u16,
    pos_mm: [f32; 3],
) -> (bool, Option<f32>, bool) {
    let (up, down) = ps2_floor_probe_bounds(stage_id);
    if let Some(sample) = world.sample_floor_surface(pos_mm[0], pos_mm[2], pos_mm[1], up, down) {
        let within_snap = (sample.height_y - pos_mm[1]).abs() <= PLAYER_STEP_SNAP_THRESHOLD_MM;
        (true, Some(sample.height_y), within_snap)
    } else {
        (false, None, false)
    }
}

/// Evaluates whether a loaded `.cam` file resolves a valid camera road slot and finite camera
/// transform at `(pos_mm, yaw_rad)`.
///
/// Returns `(cam_slot_valid, active_road_index)`.
#[must_use]
pub fn evaluate_cam_slot(
    cam_file: &CamFile,
    stage_id: u16,
    pos_mm: [f32; 3],
    yaw_rad: f32,
) -> (bool, Option<usize>) {
    let mut controller = Ps2CameraController::default();
    let glb_crd = sh2_core::campaign::room_name::stage_glb_crd(stage_id);
    if glb_crd != 0 {
        controller.set_stage_glb_crd(glb_crd);
    }
    controller.set_cam_file(Some(cam_file.clone()));
    let pos = Vec3::from_array(pos_mm);
    controller.reset_to_player(pos, yaw_rad);
    controller.tick(pos, yaw_rad, 0.0, 0.0);
    let snap = controller.curr_snapshot;
    let finite = snap.eye.is_finite() && snap.target.is_finite() && snap.fov_y.is_finite();
    let valid = controller.active_road_index.is_some() && finite;
    (valid, controller.active_road_index)
}

/// Audits every door and stage-warp transition across all 58 retail stages (`1..=58`).
pub fn audit_all_door_transitions(
    resolver: &AssetPathResolver,
    enable_gpu_check: bool,
) -> DoorAuditSummary {
    let mut cld_cache: HashMap<String, Option<CollisionWorld>> = HashMap::new();
    let mut cam_cache: HashMap<String, Result<Option<CamFile>, String>> = HashMap::new();
    let mut entries = Vec::new();

    for source_stage_id in 1..=58u16 {
        let Some((events, ev_pos)) = stage_events_and_ev_pos(source_stage_id) else {
            continue;
        };

        for (event_index, ev) in events.iter().enumerate() {
            if ev.is_sentinel() {
                break;
            }
            let Some(rslt) = ev.result_kind() else {
                continue;
            };
            let is_move_plus_program = match rslt {
                EventResultKind::Move => false,
                EventResultKind::MovePlusProgram => true,
                _ => continue,
            };

            let stage_change = ev.stage_change_mode();
            let dest_stage_id = if stage_change != 0 {
                u16::from(stage_change)
            } else {
                source_stage_id
            };

            let mut notes = Vec::new();
            let dest_shape = match ev.dest_shape_kind() {
                Some(shape) => shape,
                None => {
                    notes.push(format!(
                        "dest_shape_kind() was None for Stg {source_stage_id} ev[{event_index}], falling back to Point"
                    ));
                    EventDestShapeKind::Point
                }
            };
            let decoded =
                event_result_move_position(ev_pos, ev.dest_ev_pos_offset(), dest_shape, 0.0);

            let (dest_pos_mm, dest_yaw_rad) = match decoded {
                Some((pos, yaw)) => (pos, yaw),
                None => {
                    notes.push(format!(
                        "Failed to decode ev_pos destination at offset {:#x}",
                        ev.dest_ev_pos_offset()
                    ));
                    entries.push(DoorTransitionAuditEntry {
                        source_stage_id,
                        event_index,
                        is_move_plus_program,
                        dest_stage_id,
                        dest_stage_name: String::from("DecodeFailed"),
                        dest_room_id: String::new(),
                        dest_pos_mm: [0.0; 3],
                        dest_yaw_rad: 0.0,
                        coords_finite: false,
                        cld_loaded: false,
                        floor_valid: false,
                        sampled_floor_y_mm: None,
                        within_step_snap: false,
                        cam_loaded: false,
                        cam_slot_valid: false,
                        cam_road_index: None,
                        gpu_frame_non_void: None,
                        passed: false,
                        notes,
                    });
                    continue;
                }
            };

            let coords_finite =
                dest_pos_mm.iter().all(|v| v.is_finite()) && dest_yaw_rad.is_finite();
            if !coords_finite {
                notes.push("Non-finite destination coordinates or yaw".to_string());
            }

            if !(1..=58).contains(&dest_stage_id) {
                notes.push(format!(
                    "Out-of-range destination stage ID: {dest_stage_id}"
                ));
            }

            let resolved_room = resolve_room_id_for_stage_pos(dest_stage_id, dest_pos_mm);
            let is_connected = stage_change != 0
                && is_connected_stage_pair(source_stage_id as u8, dest_stage_id as u8);
            let manifest = resolve_stage_manifest(
                dest_stage_id,
                resolved_room.as_deref(),
                is_connected,
                false,
            );

            // 1. Load & evaluate destination `.cld` floor ground.
            let cld_opt = cld_cache
                .entry(manifest.cld_rel_path.clone())
                .or_insert_with(|| {
                    let path = resolver.resolve_file(&manifest.cld_rel_path)?;
                    let bytes = std::fs::read(&path).ok()?;
                    let cld = parse_cld(&bytes).ok()?;
                    Some(CollisionWorld::from_cld(&cld))
                })
                .as_ref();

            // Toluca Lake (`STAGE_LAKE_ID = 38`, `stg_boat.c`) open-water rowboat rooms (`cd05`
            // event `#0` lake launch and `cd11`, which has no `.cld` on disk) float on the lake
            // water surface rather than walkable `.cld` land triangles (walkable dock tiles
            // `cd01`/`cd02`/`cd06` remain strictly floor-checked).
            let is_toluca_lake_open_water = dest_stage_id == sh2_core::campaign::STAGE_LAKE_ID
                && matches!(manifest.room_id.as_str(), "cd05" | "cd11");
            // Two retail cutscene-only warps whose `ev_pos` markers are consumed exclusively by a
            // DramaDemo rather than playable movement:
            // - Stage 22 (`stg_hospital_1fw_b`) `ev[4]` (`MovePlusProgram`, `prog_no = 4`
            //   `0x0058b8b0`, `demo_no = 43` Flesh Lips defeat -> Hospital Garden wake-up cutscene
            //   marker at `(-60250, 0, -300000.06)`, 6.5 m east of `hp170.cld`).
            // - Stage 48 (`stage_end_recovery` Leave Ending) `ev[11]` (`Move` -> Stage 4 `ca10`
            //   at `(0, 0, 0)` with `flag 0x200`, launching the Leave Ending graveyard epilogue).
            let is_cutscene_only_warp = (source_stage_id == 22 && event_index == 4)
                || (source_stage_id == 48 && event_index == 11 && dest_stage_id == 4);
            let (cld_loaded, floor_valid, sampled_floor_y_mm, within_step_snap) = if dest_stage_id
                == STAGE_END_DOG_ID
                || is_toluca_lake_open_water
                || is_cutscene_only_warp
            {
                (true, true, None, true)
            } else if let Some(world) = cld_opt {
                let (valid, y, snap) = evaluate_floor_ground(world, dest_stage_id, dest_pos_mm);
                if !valid {
                    notes.push(format!(
                        "No .cld floor triangle at ({:.1}, {:.1}, {:.1}) in {}",
                        dest_pos_mm[0], dest_pos_mm[1], dest_pos_mm[2], manifest.cld_rel_path
                    ));
                } else if !snap {
                    if let Some(floor_y) = y {
                        notes.push(format!(
                                "Floor delta exceeds PS2 {:.0}mm step snap (spawn_y={:.1}, floor_y={:.1}, delta={:.1} mm)",
                                PLAYER_STEP_SNAP_THRESHOLD_MM,
                                dest_pos_mm[1],
                                floor_y,
                                (floor_y - dest_pos_mm[1]).abs()
                            ));
                    }
                }
                (true, valid, y, snap)
            } else {
                notes.push(format!(
                    "Missing/unparseable CLD: {}",
                    manifest.cld_rel_path
                ));
                (false, false, None, false)
            };

            // 2. Load & evaluate destination `.cam` road slot.
            let cam_res = cam_cache
                .entry(manifest.room_id.clone())
                .or_insert_with(|| {
                    resolver
                        .load_cam_for_room(&manifest.room_id, true)
                        .map(|opt| opt.map(|r| r.cam_file))
                        .map_err(|err| err.to_string())
                });

            let (cam_loaded, cam_slot_valid, cam_road_index) = match cam_res {
                Ok(Some(cam_file)) => {
                    if cam_file.records.is_empty() {
                        notes.push(format!("Empty .cam file for room {}", manifest.room_id));
                        (true, false, None)
                    } else {
                        let (valid, idx) =
                            evaluate_cam_slot(cam_file, dest_stage_id, dest_pos_mm, dest_yaw_rad);
                        if !valid {
                            notes.push(format!(
                                "No active .cam slot resolved at ({:.1}, {:.1}, {:.1}) in {}",
                                dest_pos_mm[0], dest_pos_mm[1], dest_pos_mm[2], manifest.room_id
                            ));
                        }
                        (true, valid, idx)
                    }
                }
                Ok(None) => {
                    // Some retail rooms have no standalone .cam file; exempt when absent on disc.
                    (false, true, None)
                }
                Err(err) => {
                    notes.push(format!(
                        "CAM parse/load error for room {}: {err}",
                        manifest.room_id
                    ));
                    (false, false, None)
                }
            };

            let passed = coords_finite
                && (1..=58).contains(&dest_stage_id)
                && cld_loaded
                && floor_valid
                && cam_slot_valid;

            entries.push(DoorTransitionAuditEntry {
                source_stage_id,
                event_index,
                is_move_plus_program,
                dest_stage_id,
                dest_stage_name: manifest.stage_name.to_string(),
                dest_room_id: manifest.room_id,
                dest_pos_mm,
                dest_yaw_rad,
                coords_finite,
                cld_loaded,
                floor_valid,
                sampled_floor_y_mm,
                within_step_snap,
                cam_loaded,
                cam_slot_valid,
                cam_road_index,
                gpu_frame_non_void: None,
                passed,
                notes,
            });
        }
    }

    let gpu_checked_count = if enable_gpu_check {
        run_optional_gpu_warp_checks(resolver, &mut entries)
    } else {
        0
    };

    let passed_count = entries.iter().filter(|e| e.passed).count();
    let failed_count = entries.len().saturating_sub(passed_count);
    let floor_failure_count = entries.iter().filter(|e| !e.floor_valid).count();
    let cam_failure_count = entries.iter().filter(|e| !e.cam_slot_valid).count();

    DoorAuditSummary {
        total_transitions: entries.len(),
        passed_count,
        failed_count,
        floor_failure_count,
        cam_failure_count,
        gpu_checked_count,
        entries,
    }
}

/// Optional headless GPU non-black/non-void check on flagged warps plus a deterministic sample of
/// passing warps when `--campaign-sweep-gpu` is requested.
fn run_optional_gpu_warp_checks(
    resolver: &AssetPathResolver,
    entries: &mut [DoorTransitionAuditEntry],
) -> usize {
    let Some(mut harness) = HeadlessRoomHarness::new(resolver.clone()) else {
        tracing::warn!("--campaign-sweep-gpu requested, but no headless wgpu GPU adapter is available; skipping GPU checks");
        return 0;
    };

    let mut indices_to_check: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| !e.passed && e.coords_finite && !e.dest_room_id.is_empty())
        .map(|(i, _)| i)
        .collect();

    let mut sampled = 0usize;
    for (idx, e) in entries.iter().enumerate() {
        if sampled >= GPU_SAMPLE_WARP_LIMIT {
            break;
        }
        if e.passed && e.coords_finite && !e.dest_room_id.is_empty() {
            indices_to_check.push(idx);
            sampled += 1;
        }
    }

    let thresholds = SweepThresholds::default();
    let mut checked = 0usize;
    for idx in indices_to_check {
        let entry = &entries[idx];
        let is_connected = entry.source_stage_id != entry.dest_stage_id
            && is_connected_stage_pair(entry.source_stage_id as u8, entry.dest_stage_id as u8);
        let manifest = resolve_stage_manifest(
            entry.dest_stage_id,
            Some(&entry.dest_room_id),
            is_connected,
            false,
        );
        let glb_crd = sh2_core::campaign::room_name::stage_glb_crd(entry.dest_stage_id);
        let mut room_name_id = sh2_core::campaign::room_name::room_name_for_stage_pos(
            entry.dest_stage_id,
            entry.dest_pos_mm,
        );
        if room_name_id == 0 {
            room_name_id = room_id_from_stage_code(&manifest.room_id) as u16;
        }
        let kind =
            match sh2_core::world::outdoor_grid::OutdoorArea::from_stage_id(entry.dest_stage_id) {
                Some(area) => SweepTargetKind::OutdoorStage { area },
                None => SweepTargetKind::IndoorRoom,
            };
        let target = SweepRoomTarget {
            target_id: format!("warp_s{}_e{}", entry.source_stage_id, entry.event_index),
            room_id: manifest.room_id.clone(),
            stage_id: entry.dest_stage_id,
            glb_crd,
            room_name_id,
            map_rel_path: manifest.map_rel_path,
            cld_rel_path: Some(manifest.cld_rel_path),
            spawn_pos_mm: entry.dest_pos_mm,
            initial_yaw_rad: entry.dest_yaw_rad,
            kind,
        };
        let (audits, _) = harness.sweep_targets(
            &[target],
            &[VisualSweepMode::VanillaPs2],
            3,
            &thresholds,
            None,
            None,
            false,
        );
        if let Some(audit) = audits.first() {
            let non_void = audit.luminance.p95 >= thresholds.min_p95_luma
                && audit.luminance.clear_void_ratio <= thresholds.max_void_ratio;
            entries[idx].gpu_frame_non_void = Some(non_void);
            if !non_void {
                entries[idx].notes.push(format!(
                    "GPU frame check flagged black/void (p95={:.1}, void_ratio={:.2})",
                    audit.luminance.p95, audit.luminance.clear_void_ratio
                ));
                entries[idx].passed = false;
            }
            checked += 1;
        }
    }
    checked
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_assets::formats::cld::FloorTriangle;
    use sh2_core::collision::DynamicFloor;

    #[test]
    fn floor_probe_bounds_match_ps2_constants() {
        assert_eq!(ps2_floor_probe_bounds(2), (250.0, 1500.0));
        assert_eq!(ps2_floor_probe_bounds(0x0e), (2100.0, 2100.0));
    }

    #[test]
    fn evaluate_floor_ground_detects_hit_and_void_miss() {
        let mut world = CollisionWorld::default();
        let tri = FloorTriangle {
            v: [
                [-1000.0, 0.0, -1000.0],
                [1000.0, 0.0, -1000.0],
                [0.0, 0.0, 1000.0],
            ],
            material: 1,
        };
        world.add_dynamic_floor(DynamicFloor::new(tri.v, tri.material));

        let (hit, y, snap) = evaluate_floor_ground(&world, 7, [0.0, -50.0, 0.0]);
        assert!(hit);
        assert_eq!(y, Some(0.0));
        assert!(snap);

        let (miss, y_miss, snap_miss) = evaluate_floor_ground(&world, 7, [50_000.0, 0.0, 50_000.0]);
        assert!(!miss);
        assert_eq!(y_miss, None);
        assert!(!snap_miss);
    }
}
