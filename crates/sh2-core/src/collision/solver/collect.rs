//! Wall-hit collection vector solver (`clMakeWallHitCollectVector`) and multi-character solver (`clCollectCharaALL`).

use glam::Vec3;

use super::super::character::CollisionColumn;
use super::{
    cl_add_collect_vector, cl_add_wall_collect_vector, cl_check_sub_column_to_column,
    regulate_angle, sh_atan2, WallHitKind, WallHitRecord, CL_COLLECT_CHARA_ITERATIONS,
    CL_CORNER_SUPPRESS_RAD, CL_NO_MOVE_ANGLE, CL_PARALLEL_CORNER_SUPPRESS_RAD,
    CL_PINCH_SUPPRESS_RAD, CL_POST_FLAG_CLAMP_RAD, CL_POST_FLAG_CLAMP_SPEED,
    CL_TRAILING_NORMAL_SUPPRESS_RAD, CL_WEIGHT_DIFF_TABLE,
};

/// Context passed to `clMakeWallHitCollectVector` (`0x001341a0`).
#[derive(Debug, Clone, Copy)]
pub struct WallCollectContext {
    /// Movement direction angle (`shAtan2(dx, dz)` or `CL_NO_MOVE_ANGLE` when stationary).
    pub move_angle: f32,
    /// Character current position (`chara + 0x20`).
    pub cur_pos: Vec3,
    /// Character previous position (`chara + 0xe0`).
    pub prev_pos: Vec3,
    /// Character type (`chara + 0x170`; `1` or `2` enables 120-deg pinch suppression).
    pub chara_type: i32,
    /// Post-flag counter (`chara + 0x104` / `sh2pc +0xf0`) for `500.0 / fps` push clamp.
    pub post_flag_timer: i32,
    /// Current simulation FPS (30.0 or 60.0) for `500.0 / fps` clamp.
    pub fps: f32,
}

impl Default for WallCollectContext {
    fn default() -> Self {
        Self {
            move_angle: CL_NO_MOVE_ANGLE,
            cur_pos: Vec3::ZERO,
            prev_pos: Vec3::ZERO,
            chara_type: 1,
            post_flag_timer: 0,
            fps: 60.0,
        }
    }
}

/// Exact 1:1 `clMakeWallHitCollectVector` (`SLUS_202.28` `0x001341a0` / `sh2pc.exe` `0x005254f0`).
///
/// Processes collected `hits` (walls + static BG columns) and returns `(collect_vec, applied_count)`:
/// - Single hit: passes straight through `clAddWallCollectVector`.
/// - Multi-hit:
///   1. Normalizes wall plane normals and computes `normal_angle = shAtan2(nx, nz)`.
///   2. Suppresses corner hits (`kind == 2`) within `89 deg` (`1.553343` rad) of any face hit's
///      adjusted motion direction.
///   3. Suppresses non-BG-column hits whose normal is within `75 deg` (`1.3089969` rad) of `move_angle`.
///   4. Suppresses corner hits (`kind == 2`) within `2 deg` (`0.034906585` rad) of a parallel face hit.
///   5. If `post_flag_timer != 0`, clamps pushback magnitude to `500.0 / fps` for normals within `90 deg`.
///   6. For `chara_type == 1 || 2`, suppresses pairs of opposing push vectors separated by `> 120 deg`
///      (`2.0943952` rad) (`kind = PinchSuppressed`).
///   7. Accumulates surviving hits via `clAddWallCollectVector`.
pub fn cl_make_wall_hit_collect_vector(
    hits: &mut [WallHitRecord],
    ctx: &mut WallCollectContext,
) -> (Vec3, usize) {
    let mut collect_vec = Vec3::ZERO;
    let mut applied_count = 0usize;
    let count = hits.len();

    if count == 0 {
        return (collect_vec, 0);
    }

    if count == 1 {
        cl_add_wall_collect_vector(&mut collect_vec, hits[0].collect_vec, &mut applied_count);
        return (collect_vec, applied_count);
    }

    // Pass 1: normalize plane normals, compute normal_angle, and apply 89-deg / 75-deg suppression
    for i in 0..count {
        if hits[i].kind != WallHitKind::BgColumn {
            if let Some(eq) = hits[i].plane_eq {
                let len = (eq[0] * eq[0] + eq[1] * eq[1] + eq[2] * eq[2]).sqrt();
                let inv = if len > 0.0 && (1.0 / len) <= f32::MAX {
                    1.0 / len
                } else {
                    1.0
                };
                let nx = eq[0] * inv;
                let nz = eq[2] * inv;
                hits[i].normal_angle = sh_atan2(nx, nz);
            }

            if ctx.move_angle != CL_NO_MOVE_ANGLE {
                if hits[i].kind == WallHitKind::Corner {
                    let norm_ang = hits[i].normal_angle;
                    for j in 0..count {
                        if i != j && hits[j].kind == WallHitKind::Face {
                            let adj = (hits[j].collect_vec + ctx.cur_pos) - ctx.prev_pos;
                            let adj_ang = sh_atan2(adj.x, adj.z);
                            let diff = regulate_angle(norm_ang - adj_ang);
                            if diff.abs() < CL_CORNER_SUPPRESS_RAD {
                                hits[i].kind = WallHitKind::Suppressed;
                                break;
                            }
                        }
                    }
                }

                if hits[i].kind != WallHitKind::Suppressed {
                    let diff = regulate_angle(hits[i].normal_angle - ctx.move_angle);
                    if diff.abs() < CL_TRAILING_NORMAL_SUPPRESS_RAD {
                        hits[i].kind = WallHitKind::Suppressed;
                    }
                }
            }
        }
    }

    // Pass 2: suppress corner hits parallel (within 2 deg) to any face hit
    for i in 0..count {
        if hits[i].kind == WallHitKind::Corner {
            let ang_i = hits[i].normal_angle;
            for j in 0..count {
                if i != j && hits[j].kind == WallHitKind::Face {
                    let diff = regulate_angle(hits[j].normal_angle - ang_i);
                    if diff.abs() < CL_PARALLEL_CORNER_SUPPRESS_RAD {
                        hits[i].kind = WallHitKind::Suppressed;
                        break;
                    }
                }
            }
        }
    }

    // Pass 3: post-flag 500.0/fps pushback speed clamp within 90 deg of move_angle
    if ctx.post_flag_timer != 0 {
        let max_push = CL_POST_FLAG_CLAMP_SPEED / ctx.fps.max(1.0);
        for hit in hits.iter_mut() {
            if hit.kind != WallHitKind::Suppressed {
                let diff = regulate_angle(hit.normal_angle - ctx.move_angle);
                if diff.abs() < CL_POST_FLAG_CLAMP_RAD {
                    let mag = (hit.collect_vec.x * hit.collect_vec.x
                        + hit.collect_vec.z * hit.collect_vec.z)
                        .sqrt();
                    if mag > max_push && mag > 0.0 {
                        let scale = max_push / mag;
                        hit.collect_vec *= scale;
                    }
                }
            }
        }
        ctx.post_flag_timer -= 1;
    }

    // Pass 4: 120-degree opposing-wall pinch suppression for chara_type 1 or 2
    if ctx.chara_type == 1 || ctx.chara_type == 2 {
        for i in 0..count.saturating_sub(1) {
            if hits[i].kind == WallHitKind::Suppressed {
                continue;
            }
            for j in (i + 1)..count {
                if hits[j].kind == WallHitKind::Suppressed {
                    continue;
                }
                let vi = hits[i].collect_vec;
                let vj = hits[j].collect_vec;
                if (vi.x != 0.0 || vi.z != 0.0) && (vj.x != 0.0 || vj.z != 0.0) {
                    let ang_i = sh_atan2(vi.x, vi.z);
                    let ang_j = sh_atan2(vj.x, vj.z);
                    let diff = regulate_angle(ang_i - ang_j);
                    if diff.abs() > CL_PINCH_SUPPRESS_RAD {
                        hits[i].kind = WallHitKind::PinchSuppressed;
                        hits[j].kind = WallHitKind::PinchSuppressed;
                    }
                }
            }
        }
    }

    // Pass 5: accumulate surviving hits (`kind >= 0`)
    for hit in hits.iter() {
        if (hit.kind as i32) >= 0 {
            cl_add_wall_collect_vector(&mut collect_vec, hit.collect_vec, &mut applied_count);
        }
    }

    (collect_vec, applied_count)
}

/// Entry for a single character participating in `clCollectCharaALL` (`0x00132e20`).
#[derive(Debug, Clone, Copy)]
pub struct CharaCollectEntry {
    /// Active movement cylinder (`move_col`).
    pub col: CollisionColumn,
    /// Pending frame displacement `(cur_pos - prev_pos)` in XZ.
    pub move_vec: Vec3,
    /// Accumulated recoil pushback from other characters (`0x48e070`).
    pub push_vec: Vec3,
    /// Previous position before this frame (`chara + 0xe0`).
    pub prev_pos: Vec3,
    /// Character type (`1` = player, `2` = enemy/NPC).
    pub chara_type: i32,
    /// Freefall post-flag timer (`chara + 0x104` / `sh2pc +0xf0`) for `500.0 / fps` push clamp.
    pub post_flag_timer: i32,
}

impl CharaCollectEntry {
    /// Zero-initialized placeholder for stack-allocated `clCharaList[32]` buffers.
    pub const EMPTY: Self = Self {
        col: CollisionColumn {
            center_x: 0.0,
            y_bottom: 0.0,
            center_z: 0.0,
            y_top: 0.0,
            radius: 0.0,
            weight: 0,
            active: false,
        },
        move_vec: Vec3::ZERO,
        push_vec: Vec3::ZERO,
        prev_pos: Vec3::ZERO,
        chara_type: 1,
        post_flag_timer: 0,
    };
}

/// Computes the discrete weight-diff recoil factor `(1.0 - CL_WEIGHT_DIFF_TABLE[idx])`
/// from `clCollectCharaALL` (`SLUS_202.28` `0x00132e20` lines 488-499).
#[inline]
pub fn weight_diff_recoil_factor(weight_a: i32, weight_b: i32) -> f32 {
    let diff = weight_a - weight_b;
    let idx = if diff < 0 {
        0
    } else {
        ((diff + 1) as usize).min(CL_WEIGHT_DIFF_TABLE.len() - 1)
    };
    1.0 - CL_WEIGHT_DIFF_TABLE[idx]
}

/// Selects the per-axis displacement between `move_vec` and `push_vec` matching
/// `clCollectCharaALL` (`0x00132e20` lines 384-419).
#[inline]
fn select_axis_step(move_axis: f32, push_axis: f32) -> f32 {
    if push_axis == 0.0 {
        move_axis
    } else if push_axis * move_axis < 0.0 || move_axis.abs() < push_axis.abs() {
        push_axis
    } else {
        move_axis
    }
}

/// Exact 1:1 `clCollectCharaALL` (`SLUS_202.28` `0x00132e20` / `sh2pc.exe` `0x00526280`).
///
/// Runs up to **5 interleaved iterations** (`CL_COLLECT_CHARA_ITERATIONS = 5`, matching PS2
/// `SLUS_202.28` `0x00132e20`; note retail PC `sh2pc.exe` `0x00526280` reduced the loop cap
/// to 3 iterations and added the `<= radius` clamp on direct char-char pushout), breaking early
/// when an iteration produces zero character-to-character overlaps.
///
/// `bg_check` is invoked twice per active character per iteration (before and after character-to-character
/// separation) and returns the quantized BG wall/column collect vector (`clCheckBg2Chara`).
pub fn cl_collect_chara_all<F>(entries: &mut [CharaCollectEntry], mut bg_check: F) -> usize
where
    F: FnMut(&mut CharaCollectEntry) -> Vec3,
{
    let n = entries.len();
    if n == 0 {
        return 0;
    }

    let mut iterations_run = 0usize;

    for _iter in 0..CL_COLLECT_CHARA_ITERATIONS {
        iterations_run += 1;
        let mut chara_overlap_count = 0usize;

        for i in 0..n {
            // Snapshot column position at the start of this iteration (`0x00132e20` lines 379-382 /
            // `sh2pc 0x00526280` lines 3590-3593) before applying `select_axis_step`.
            let saved_x = entries[i].col.center_x;
            let saved_z = entries[i].col.center_z;

            // 1. Apply pending move_vec / push_vec along X and Z
            let step_x = select_axis_step(entries[i].move_vec.x, entries[i].push_vec.x);
            let step_z = select_axis_step(entries[i].move_vec.z, entries[i].push_vec.z);
            entries[i].col.center_x += step_x;
            entries[i].col.center_z += step_z;

            // Compute this iteration's displacement `new_col_pos - saved_pos` and clamp to <= col.radius
            // (`0x00132e20` lines 421-436 / `sh2pc 0x00526280` lines 3638-3650)
            let dx = entries[i].col.center_x - saved_x;
            let dz = entries[i].col.center_z - saved_z;
            let move_len = (dx * dx + dz * dz).sqrt();
            entries[i].move_vec = Vec3::new(dx, 0.0, dz);
            if move_len > 0.0 {
                let ratio = entries[i].col.radius / move_len;
                if ratio < 1.0 {
                    entries[i].move_vec *= ratio;
                }
            }

            // 2. First BG check (walls + side walls + static BG columns + dynamic walls)
            if entries[i].col.active {
                let bg_push = bg_check(&mut entries[i]);
                entries[i].col.center_x += bg_push.x;
                entries[i].col.center_z += bg_push.z;
            }

            // Clear i's incoming push_vec before char-char pass
            entries[i].push_vec = Vec3::ZERO;

            // 3. Character-to-character column separation (`clCheckSubColumnToColumn`)
            if entries[i].col.active {
                for j in 0..n {
                    if i == j || !entries[j].col.active {
                        continue;
                    }
                    if let Some(mut push) =
                        cl_check_sub_column_to_column(&entries[j].col, &entries[i].col)
                    {
                        push.y = 0.0;
                        // Retail PC (`sh2pc.exe` 0x00526280 lines 3709-3716) clamps push to <= radius_i
                        let push_len = (push.x * push.x + push.z * push.z).sqrt();
                        if push_len > entries[i].col.radius && push_len > 0.0 {
                            let s = entries[i].col.radius / push_len;
                            push.x *= s;
                            push.z *= s;
                        }

                        entries[i].col.center_x += push.x;
                        entries[i].col.center_z += push.z;

                        // Discrete weight-diff recoil applied to j's push_vec
                        let recoil_factor =
                            weight_diff_recoil_factor(entries[i].col.weight, entries[j].col.weight);
                        let mut recoil =
                            Vec3::new(-push.x * recoil_factor, 0.0, -push.z * recoil_factor);
                        let recoil_len = (recoil.x * recoil.x + recoil.z * recoil.z).sqrt();
                        if recoil_len > entries[i].col.radius && recoil_len > 0.0 {
                            let s = entries[i].col.radius / recoil_len;
                            recoil.x *= s;
                            recoil.z *= s;
                        }
                        cl_add_collect_vector(&mut entries[j].push_vec, recoil);
                        chara_overlap_count += 1;
                    }
                }
            }

            // Clear i's move_vec after char-char pass (0x00132e20 lines 525-528)
            entries[i].move_vec = Vec3::ZERO;

            // 4. Second BG check so char-char pushes cannot shove i through a wall
            if entries[i].col.active {
                let bg_push = bg_check(&mut entries[i]);
                entries[i].col.center_x += bg_push.x;
                entries[i].col.center_z += bg_push.z;
            }
        }

        if chara_overlap_count == 0 {
            break;
        }
    }

    iterations_run
}
