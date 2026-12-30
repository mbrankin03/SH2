//! Retail room & stage catalog enumerator for the autonomous 214-room visual sweep (`SH2-290`).
//!
//! Enumerates:
//! 1. All playable indoor `.map` + `.cld` room pairs across the 12 indoor `Stage_Data::glb_crd`
//!    areas (`5..=16`, `SLUS_202.28` `FilesBgStageList` `0x003401e0`, `Event/stg_name.c`
//!    `RoomName` `0x001af0f0..0x001b09e0`), plus the 3 retail cutscene rooms lacking `.cld`
//!    (`qp01`, `qp05`, `qt01`).
//! 2. Outdoor stage anchors (`glb_crd` `1..=4`, `SLUS_202.28` `BgIsOut` `0x001b0cd0`: `ca`, `cb`,
//!    `cc`, `cd`) across all 58 retail stages (`1..=58`), rendered via `OutdoorTileStreamer` +
//!    `GpuOutdoorTilePool` (`render_scene_multi_map`).

use std::collections::HashMap;
use std::path::Path;

use glam::Vec3;
use sh2_assets::{parse_cam, parse_cld, AssetPathResolver, CamFile, CldFile};
use sh2_core::camera::CHARA_FALLBACK_HEAD_HEIGHT_MM;
use sh2_core::campaign::indoor_rooms::indoor_area_dir_from_glb_crd;
use sh2_core::campaign::room_name::{room_name, stage_glb_crd};
use sh2_core::campaign::{resolve_canonical_stage_entry_pose, resolve_stage_manifest};
use sh2_core::collision::raycast::{clamp_camera_ray, intersect_segment_xz_t, RaycastFilter};
use sh2_core::room_loader::stage_room_descriptor;
use sh2_core::world::outdoor_grid::OutdoorArea;

use super::metrics::SWEEP_FRAME_COUNT;
use super::pipelined::{
    MICRO_PAN_DEG_PER_TICK, MICRO_WALK_MM_PER_TICK, SWEEP_MIN_WALL_CLEARANCE_MM,
    SWEEP_NEAR_WALL_PROBE_MM,
};

/// Camera eye height above `.cld` floor in PS2 world millimeters (PS2 `-Y` is up), matching
/// Team Silent's 1:1 standing player head height (`950.0` mm, `SLUS_202.28` `vcMoveAndSetCamera`
/// `0x0019df50` `view/vc_util.c:219` / `sh2pc.exe` `FUN_005193a0` `0x005193a0`
/// `sh2pc_00510000.c:7090`). Using the 1:1 head height keeps the sweep camera inside
/// single-story `1250 mm` rooms (e.g. Blue Creek Apartments `ap76`/`ap80`, `Y = [-1250, 0]`)
/// so `.cld` sightline probes intersect room walls rather than flying over the ceiling.
pub const SWEEP_EYE_HEIGHT_MM: f32 = CHARA_FALLBACK_HEAD_HEIGHT_MM;

/// Sightline probe length in PS2 world millimeters used to choose an unobstructed camera yaw.
const SIGHTLINE_PROBE_MM: f32 = 4_000.0;

/// Distinguishes single-`.map` indoor rooms from multi-tile streamed outdoor stage anchors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SweepTargetKind {
    /// Single indoor `.map` room (optionally paired with a `.cld` floor/wall collision file).
    IndoorRoom,
    /// Multi-tile outdoor stage anchor streamed via `OutdoorTileStreamer` + `GpuOutdoorTilePool`.
    OutdoorStage { area: OutdoorArea },
}

/// One deterministic room or outdoor anchor entry in the visual sweep catalog.
#[derive(Debug, Clone)]
pub struct SweepRoomTarget {
    /// Unique sweep identifier (e.g. `"er01"`, `"ap22"`, `"hp101"`, `"ca_stg04"`).
    pub target_id: String,
    /// Canonical retail room code (e.g. `"er01"`, `"ap22"`, `"ca11"`).
    pub room_id: String,
    /// Retail stage ID (`1..=58`) associated with this room/area for lighting & fog lookup.
    pub stage_id: u16,
    /// `Stage_Data::glb_crd` (`1..=16`, `SLUS_202.28` `RoomName` `0x001af0f0`).
    pub glb_crd: i32,
    /// Canonical numeric `RoomName` (`0x00..=0xd5`, `SLUS_202.28` `0x001af0f0`).
    pub room_name_id: u16,
    /// Relative path under `data/` to the primary `.map` file (e.g. `"bg/er/er01.map"`).
    pub map_rel_path: String,
    /// Relative path under `data/` to the `.cld` file, if one exists on disk.
    pub cld_rel_path: Option<String>,
    /// Safe interior floor spawn position `[x, y, z]` in PS2 world millimeters.
    pub spawn_pos_mm: [f32; 3],
    /// Initial camera yaw (radians) facing the longest unobstructed `.cld` sightline.
    pub initial_yaw_rad: f32,
    /// Indoor room vs. multi-tile outdoor anchor.
    pub kind: SweepTargetKind,
}

/// Optional filter configuration for subset sweeps (e.g. `--sweep-rooms er01,ob01,ap22`).
#[derive(Debug, Clone, Default)]
pub struct CatalogFilter {
    /// Optional list of lowercase room/target ID substrings to include.
    pub include_rooms: Vec<String>,
    /// Optional cap on total targets returned.
    pub max_rooms: Option<usize>,
}

/// Lookup table mapping retail indoor rooms (including multi-stage / Otherworld areas sharing a
/// `glb_crd` such as `ap`, `hp`, `ps`, `rr`, `ru`) to their most accurate `stage_id` (`2..=58`,
/// skipping Stage 1 `stg_tgs_trial` which duplicates `hp01`).
struct IndoorStageResolver {
    exact_room: HashMap<String, u16>,
    by_glb_crd: HashMap<i32, Vec<(u16, Option<u16>)>>,
}

impl IndoorStageResolver {
    fn build() -> Self {
        let mut exact_room = HashMap::new();
        let mut by_glb_crd: HashMap<i32, Vec<(u16, Option<u16>)>> = HashMap::new();
        for stage_id in 2..=58u16 {
            let g = stage_glb_crd(stage_id);
            let default_room =
                stage_room_descriptor(stage_id).map(|d| d.default_room_id.to_ascii_lowercase());
            let room_num = default_room.as_deref().and_then(parse_room_number);
            if let Some(ref r) = default_room {
                exact_room.entry(r.clone()).or_insert(stage_id);
            }
            by_glb_crd.entry(g).or_default().push((stage_id, room_num));
        }
        Self {
            exact_room,
            by_glb_crd,
        }
    }

    fn resolve(&self, room_id: &str, glb_crd: i32) -> u16 {
        let lower = room_id.to_ascii_lowercase();
        if let Some(&stage_id) = self.exact_room.get(&lower) {
            return stage_id;
        }
        let Some(candidates) = self.by_glb_crd.get(&glb_crd) else {
            return 1;
        };
        if let Some(target_num) = parse_room_number(&lower) {
            if let Some(&(best_stage, _)) = candidates
                .iter()
                .min_by_key(|&&(_, cand_num)| cand_num.map_or(u16::MAX, |n| n.abs_diff(target_num)))
            {
                return best_stage;
            }
        }
        candidates.first().map_or(1, |&(s, _)| s)
    }
}

fn parse_room_number(room_id: &str) -> Option<u16> {
    let digits: String = room_id
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .collect();
    digits.parse::<u16>().ok()
}

/// Picks a guaranteed-safe interior spawn position and unobstructed initial yaw from `cld`
/// floor triangles and wall segments (`clCheckHitEyeVectorWall` `0x00139b90`).
///
/// Convenience wrapper over [`derive_safe_spawn_from_cld_with_cam`] with no `.cam` filter.
#[must_use]
pub fn derive_safe_spawn_from_cld(cld: &CldFile) -> Option<([f32; 3], f32)> {
    derive_safe_spawn_from_cld_with_cam(cld, None)
}

struct SpawnCandidate {
    has_clearance: bool,
    is_enclosed: bool,
    in_cam_area: bool,
    has_side_clearance: bool,
    score: f32,
    pos: [f32; 3],
    yaw: f32,
}

fn evaluate_spawn_candidate(
    cx: f32,
    floor_y: f32,
    cz: f32,
    cld: &CldFile,
    cam: Option<&CamFile>,
    filter: &RaycastFilter,
) -> Option<SpawnCandidate> {
    if !cx.is_finite() || !cz.is_finite() || !floor_y.is_finite() {
        return None;
    }

    let in_cam_area = cam.is_some_and(|c| {
        c.records
            .iter()
            .any(|r| r.lim_sw.xz_sum_dist_from_lim_area(cx, cz, false).0 <= 0.0)
    });

    let eye = Vec3::new(cx, floor_y - SWEEP_EYE_HEIGHT_MM, cz);
    let mut best_any_yaw = 0.0f32;
    let mut max_any_clear = 0.0f32;
    let mut best_wall_yaw = 0.0f32;
    let mut max_wall_clear = 0.0f32;
    let mut best_any_idx = 0usize;
    let mut best_wall_idx = 0usize;
    let mut min_clear = SIGHTLINE_PROBE_MM;
    let mut wall_hits = 0u32;
    let mut all_wall_clear = [SIGHTLINE_PROBE_MM; 8];

    for (dir_idx, all_slot) in all_wall_clear.iter_mut().enumerate() {
        let yaw = (dir_idx as f32) * std::f32::consts::FRAC_PI_4;
        let probe = Vec3::new(
            eye.x + yaw.sin() * SIGHTLINE_PROBE_MM,
            eye.y,
            eye.z + yaw.cos() * SIGHTLINE_PROBE_MM,
        );
        let clamped = clamp_camera_ray(eye, probe, cld.walls.iter(), filter);
        let dist = (clamped - eye).length();
        if dist < SIGHTLINE_PROBE_MM - 1.0 {
            wall_hits += 1;
            if dist > max_wall_clear {
                max_wall_clear = dist;
                best_wall_yaw = yaw;
                best_wall_idx = dir_idx;
            }
        }
        if dist > max_any_clear {
            max_any_clear = dist;
            best_any_yaw = yaw;
            best_any_idx = dir_idx;
        }
        min_clear = min_clear.min(dist);

        // Track all-wall clearance including `.cld` `Thru` barriers (chain-link cages /
        // grates such as `ps109`) so the synthetic sweep camera does not spawn < 250 mm behind
        // foreground bars or grazing walls inside its forward ±45° FOV (`SH2-486`).
        let mut all_dist = dist;
        for w in &cld.walls {
            if !(w.y_top <= eye.y && w.y_bottom >= eye.y) {
                continue;
            }
            if let Some(t) = intersect_segment_xz_t(eye.x, eye.z, probe.x, probe.z, w) {
                if t >= 0.0 {
                    all_dist = all_dist.min(t * SIGHTLINE_PROBE_MM);
                }
            }
        }
        *all_slot = all_dist;
    }

    let (best_yaw, sightline_clear, best_idx) = if wall_hits > 0 {
        (best_wall_yaw, max_wall_clear, best_wall_idx)
    } else {
        (best_any_yaw, max_any_clear, best_any_idx)
    };
    let is_enclosed = wall_hits >= 4;
    let base_fwd = Vec3::new(best_yaw.sin(), 0.0, best_yaw.cos());
    let has_clearance = sightline_clear >= SWEEP_NEAR_WALL_PROBE_MM
        && (0..SWEEP_FRAME_COUNT).all(|t| {
            let fyaw = best_yaw + (t as f32) * MICRO_PAN_DEG_PER_TICK.to_radians();
            let walk = (t as f32) * MICRO_WALK_MM_PER_TICK;
            let feye = Vec3::new(eye.x + base_fwd.x * walk, eye.y, eye.z + base_fwd.z * walk);
            let ffwd = Vec3::new(fyaw.sin(), 0.0, fyaw.cos());
            let hit = clamp_camera_ray(
                feye,
                feye + ffwd * SWEEP_NEAR_WALL_PROBE_MM,
                cld.walls.iter(),
                filter,
            );
            (hit - feye).length() >= SWEEP_MIN_WALL_CLEARANCE_MM
        });
    let fwd_cone_clear = all_wall_clear[best_idx]
        .min(all_wall_clear[(best_idx + 7) % 8])
        .min(all_wall_clear[(best_idx + 1) % 8]);
    let has_side_clearance = fwd_cone_clear >= SWEEP_NEAR_WALL_PROBE_MM;
    let score = sightline_clear + 0.5 * min_clear;
    Some(SpawnCandidate {
        has_clearance,
        is_enclosed,
        in_cam_area,
        has_side_clearance,
        score,
        pos: [cx, floor_y, cz],
        yaw: best_yaw,
    })
}

fn consider_spawn_candidate(best: &mut Option<SpawnCandidate>, cand: SpawnCandidate) {
    let rank = (
        cand.has_clearance,
        cand.is_enclosed,
        cand.in_cam_area,
        cand.has_side_clearance,
    );
    let is_better = best.as_ref().is_none_or(|b| {
        let b_rank = (
            b.has_clearance,
            b.is_enclosed,
            b.in_cam_area,
            b.has_side_clearance,
        );
        rank > b_rank || (rank == b_rank && cand.score > b.score)
    });
    if is_better {
        *best = Some(cand);
    }
}

/// Picks a guaranteed-safe interior spawn position and unobstructed initial yaw from `cld`
/// floor triangles and wall segments (`clCheckHitEyeVectorWall` `0x00139b90`), optionally
/// constrained to Team Silent's 1:1 playable `.cam` `lim_sw` trigger volumes (`SLUS_202.28`
/// `vcGetXZSumDistFromLimArea` `0x0019d980`).
///
/// Evaluates `.cld` floor triangle centroids (up to 64 evenly sampled triangles), ranking
/// candidates by `(has_clearance, is_enclosed, in_cam_area, has_side_clearance)` so a `< 250 mm`
/// near-wall centroid or foreground `Thru` bar grazing spawn (`ma13`, `ps109`) can never outrank
/// an enclosed room interior. When no floor centroid satisfies all criteria (e.g. `bg2/ma/ma85`,
/// which has only 1 giant bounding floor quad), falls back to evaluating every `.cam` record's
/// `lim_sw.center()` projected onto `cld.floors`.
#[must_use]
pub fn derive_safe_spawn_from_cld_with_cam(
    cld: &CldFile,
    cam: Option<&CamFile>,
) -> Option<([f32; 3], f32)> {
    if cld.floors.is_empty() {
        return None;
    }

    let filter = RaycastFilter::default();
    let step = (cld.floors.len() / 64).max(1);
    let mut best: Option<SpawnCandidate> = None;

    for tri in cld.floors.iter().step_by(step) {
        let cx = (tri.v[0][0] + tri.v[1][0] + tri.v[2][0]) / 3.0;
        let cz = (tri.v[0][2] + tri.v[1][2] + tri.v[2][2]) / 3.0;
        let Some(floor_y) = tri.sample_height(cx, cz) else {
            continue;
        };
        if let Some(cand) = evaluate_spawn_candidate(cx, floor_y, cz, cld, cam, &filter) {
            consider_spawn_candidate(&mut best, cand);
        }
    }

    let has_ideal_floor_centroid = best.as_ref().is_some_and(|b| {
        b.has_clearance && b.is_enclosed && b.in_cam_area && b.has_side_clearance
    });
    if !has_ideal_floor_centroid {
        if let Some(c) = cam {
            for rec in &c.records {
                let [cx, _, cz] = rec.lim_sw.center();
                let (min_y, max_y) = rec.lim_sw.y_bounds();
                let floor_y = cld
                    .floors
                    .iter()
                    .filter_map(|tri| tri.sample_height(cx, cz))
                    .find(|&fy| fy >= min_y && fy <= max_y)
                    .or_else(|| cld.floors.iter().find_map(|tri| tri.sample_height(cx, cz)));
                let Some(floor_y) = floor_y else {
                    continue;
                };
                if let Some(cand) = evaluate_spawn_candidate(cx, floor_y, cz, cld, cam, &filter) {
                    consider_spawn_candidate(&mut best, cand);
                }
            }
        }
    }

    best.map(|b| (b.pos, b.yaw))
}

/// Enumerates all ~214 playable retail indoor rooms plus outdoor stage anchors under `resolver`.
#[must_use]
pub fn enumerate_retail_sweep_catalog(
    resolver: &AssetPathResolver,
    filter: &CatalogFilter,
) -> Vec<SweepRoomTarget> {
    let stage_resolver = IndoorStageResolver::build();
    let mut targets = Vec::with_capacity(230);

    // 1. Enumerate all indoor areas (`glb_crd` 5..=16, `SLUS_202.28` `FilesBgStageList` `0x003401e0`).
    for glb_crd in 5..=16i32 {
        let Some(area_dir) = indoor_area_dir_from_glb_crd(glb_crd) else {
            continue;
        };
        let dir_path = resolver.data_dir.join(area_dir);
        collect_indoor_area_targets(&dir_path, area_dir, glb_crd, &stage_resolver, &mut targets);
    }

    // 2. Include the 3 retail cutscene rooms lacking `.cld` (`qp01` Stage 51, `qp05` Stage 52,
    //    `qt01` Stage 53) at their canonical stage entry poses.
    for stage_id in [51u16, 52, 53] {
        let (spawn_pos, spawn_yaw) = resolve_canonical_stage_entry_pose(stage_id);
        let manifest = resolve_stage_manifest(stage_id, None, false, false);
        let map_path = resolver.data_dir.join(&manifest.map_rel_path);
        if !map_path.is_file() {
            continue;
        }
        if targets
            .iter()
            .any(|t| t.room_id.eq_ignore_ascii_case(&manifest.room_id))
        {
            continue;
        }
        let glb_crd = stage_glb_crd(stage_id);
        let rn = room_name(spawn_pos[0], spawn_pos[2], glb_crd);
        targets.push(SweepRoomTarget {
            target_id: manifest.room_id.clone(),
            room_id: manifest.room_id,
            stage_id,
            glb_crd,
            room_name_id: rn,
            map_rel_path: manifest.map_rel_path,
            cld_rel_path: None,
            spawn_pos_mm: spawn_pos,
            initial_yaw_rad: spawn_yaw,
            kind: SweepTargetKind::IndoorRoom,
        });
    }

    // 3. Enumerate outdoor stage anchors (`glb_crd` 1..=4, `BgIsOut` `0x001b0cd0`).
    // Deduplicate by `(area, rounded_spawn_tile)` so every distinct outdoor stage/time-of-day
    // anchor (`ca`, `cb`, `cc`, `cd`) is covered without redundant duplicates.
    let mut seen_outdoor = std::collections::HashSet::new();
    for stage_id in 1..=58u16 {
        let Some(area) = OutdoorArea::from_stage_id(stage_id) else {
            continue;
        };
        let (spawn_pos, spawn_yaw) = resolve_canonical_stage_entry_pose(stage_id);
        let manifest = resolve_stage_manifest(stage_id, None, false, false);
        let gx = (spawn_pos[0] / 20_000.0).floor() as i32;
        let gz = (spawn_pos[2] / 20_000.0).floor() as i32;
        if !seen_outdoor.insert((area.prefix(), gx, gz, stage_id >= 53)) {
            continue;
        }
        let glb_crd = stage_glb_crd(stage_id);
        let rn = room_name(spawn_pos[0], spawn_pos[2], glb_crd);
        targets.push(SweepRoomTarget {
            target_id: format!("{}_stg{:02}", area.prefix(), stage_id),
            room_id: manifest.room_id,
            stage_id,
            glb_crd,
            room_name_id: rn,
            map_rel_path: manifest.map_rel_path,
            cld_rel_path: Some(manifest.cld_rel_path),
            spawn_pos_mm: spawn_pos,
            initial_yaw_rad: spawn_yaw,
            kind: SweepTargetKind::OutdoorStage { area },
        });
    }

    // Deterministic order: indoor rooms sorted by target_id, followed by outdoor anchors.
    targets.sort_by(|a, b| {
        let a_out = matches!(a.kind, SweepTargetKind::OutdoorStage { .. });
        let b_out = matches!(b.kind, SweepTargetKind::OutdoorStage { .. });
        a_out
            .cmp(&b_out)
            .then_with(|| a.target_id.cmp(&b.target_id))
    });

    if !filter.include_rooms.is_empty() {
        targets.retain(|t| {
            filter.include_rooms.iter().any(|pat| {
                let p = pat.to_ascii_lowercase();
                t.target_id.to_ascii_lowercase().contains(&p)
                    || t.room_id.to_ascii_lowercase().contains(&p)
            })
        });
    }
    if let Some(max_n) = filter.max_rooms {
        targets.truncate(max_n);
    }

    targets
}

fn collect_indoor_area_targets(
    dir_path: &Path,
    area_dir: &str,
    glb_crd: i32,
    stage_resolver: &IndoorStageResolver,
    out: &mut Vec<SweepRoomTarget>,
) {
    let Ok(entries) = std::fs::read_dir(dir_path) else {
        return;
    };
    let mut room_stems = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("cld") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let room_id = stem.to_ascii_lowercase();
        if dir_path.join(format!("{room_id}.map")).is_file() {
            room_stems.push(room_id);
        }
    }
    room_stems.sort();

    for room_id in room_stems {
        let cld_path = dir_path.join(format!("{room_id}.cld"));
        let Ok(cld_bytes) = std::fs::read(&cld_path) else {
            continue;
        };
        let Ok(cld) = parse_cld(&cld_bytes) else {
            continue;
        };
        let cam = std::fs::read(dir_path.join(format!("{room_id}.cam")))
            .ok()
            .and_then(|bytes| parse_cam(&bytes).ok());
        let Some((spawn_pos, initial_yaw)) =
            derive_safe_spawn_from_cld_with_cam(&cld, cam.as_ref())
        else {
            continue;
        };
        let rn = room_name(spawn_pos[0], spawn_pos[2], glb_crd);
        let stage_id = stage_resolver.resolve(&room_id, glb_crd);
        out.push(SweepRoomTarget {
            target_id: room_id.clone(),
            room_id: room_id.clone(),
            stage_id,
            glb_crd,
            room_name_id: rn,
            map_rel_path: format!("{area_dir}/{room_id}.map"),
            cld_rel_path: Some(format!("{area_dir}/{room_id}.cld")),
            spawn_pos_mm: spawn_pos,
            initial_yaw_rad: initial_yaw,
            kind: SweepTargetKind::IndoorRoom,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sweep_eye_height_matches_ps2_chara_fallback_head_height() {
        assert_eq!(SWEEP_EYE_HEIGHT_MM, CHARA_FALLBACK_HEAD_HEIGHT_MM);
        assert_eq!(SWEEP_EYE_HEIGHT_MM, 950.0);
    }

    #[test]
    fn retail_ap76_and_ap80_spawns_sit_below_1250mm_ceiling_and_see_walls() {
        let resolver = AssetPathResolver::resolve();
        if !resolver.data_dir.is_dir() {
            return;
        }
        let filter = RaycastFilter::default();
        for stem in ["bg/ap/ap76", "bg/ap/ap80"] {
            let Ok(bytes) = std::fs::read(resolver.data_dir.join(format!("{stem}.cld"))) else {
                continue;
            };
            let cld = parse_cld(&bytes).expect("retail apartment .cld must parse");
            let cam = std::fs::read(resolver.data_dir.join(format!("{stem}.cam")))
                .ok()
                .and_then(|b| parse_cam(&b).ok());
            let (spawn_pos, yaw) = derive_safe_spawn_from_cld_with_cam(&cld, cam.as_ref())
                .expect("safe spawn must be derived");
            let eye = Vec3::new(
                spawn_pos[0],
                spawn_pos[1] - SWEEP_EYE_HEIGHT_MM,
                spawn_pos[2],
            );
            // Eye must sit strictly below the 1250 mm single-story ceiling (PS2 -Y is up).
            assert!(
                eye.y > -1_250.0 && eye.y < 0.0,
                "{stem}: eye.y={} must be inside [-1250, 0]",
                eye.y
            );
            // Forward sightline must intersect the room enclosure (proving we spawned inside
            // the room and below the `.cld` wall top rather than in an unwalled exterior strip).
            let fwd = Vec3::new(yaw.sin(), 0.0, yaw.cos());
            let clamped = clamp_camera_ray(eye, eye + fwd * 10_000.0, cld.walls.iter(), &filter);
            assert!(
                (clamped - eye).length() < 10_000.0,
                "{stem}: forward sightline from {eye:?} yaw={yaw} missed all .cld walls"
            );
        }
    }
}
