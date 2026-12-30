//! Safe interior sweep spawn and sightline derivation from `.cld` / `.cam` geometry (`SH2-290`).

use glam::Vec3;
use sh2_assets::{CamFile, CldFile};
use sh2_core::camera::CHARA_FALLBACK_HEAD_HEIGHT_MM;
use sh2_core::collision::raycast::{clamp_camera_ray, intersect_segment_xz_t, RaycastFilter};

use crate::stage_sweep::{
    metrics::SWEEP_FRAME_COUNT,
    pipelined::{
        MICRO_PAN_DEG_PER_TICK, MICRO_WALK_MM_PER_TICK, SWEEP_MIN_WALL_CLEARANCE_MM,
        SWEEP_NEAR_WALL_PROBE_MM,
    },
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

/// Minimum forward `±45°` cone clearance (PS2 world mm, matching `pipelined.rs`'s `250.0` mm
/// near-wall probe) across all `.cld` walls including `Thru` chain-link barriers (`SH2-486`),
/// preventing the synthetic sweep camera from spawning grazing a side wall (`ma13`) or foreground
/// bar (`ps109`) where `+2 mm/tick` translation parallax triggers false oscillation.
const FWD_CONE_CLEARANCE_MM: f32 = SWEEP_NEAR_WALL_PROBE_MM;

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
        // grates such as `ps109`) so the synthetic sweep camera does not spawn < 250 mm
        // (`FWD_CONE_CLEARANCE_MM`) behind foreground bars or grazing walls inside its
        // forward ±45° FOV (`SH2-486`).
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
    let has_side_clearance = fwd_cone_clear >= FWD_CONE_CLEARANCE_MM;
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

    let has_ideal_floor_centroid = best
        .as_ref()
        .is_some_and(|b| b.has_clearance && b.is_enclosed && b.in_cam_area && b.has_side_clearance);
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
