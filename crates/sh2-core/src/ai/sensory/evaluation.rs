use super::{
    check_hit_eyes, check_hit_eyes_no_thru, check_hit_eyes_thru, intersect_segment_xz_t,
    is_lit_by_flashlight, normalize_angle, DifficultyLevel, EyeRayMode, PerceivableTarget,
    RoomLighting, SensoryNotice, SensoryProfile,
};
use crate::collision::CollisionWorld;
use glam::Vec3;
use sh2_assets::formats::cld::WallSegment;

/// Evaluates sensory contact of an enemy observing a target (`en*CanSeePlayer` + `en*GetFeelRange`),
/// without `.cld` wall occlusion (for unit tests or open arenas).
#[allow(clippy::too_many_arguments)]
pub fn evaluate_sensory(
    profile: &SensoryProfile,
    enemy_pos: Vec3,
    enemy_yaw: f32,
    target: &PerceivableTarget,
    lighting: RoomLighting,
    difficulty: DifficultyLevel,
) -> SensoryNotice {
    evaluate_sensory_with_los(
        profile,
        enemy_pos,
        enemy_yaw,
        target,
        lighting,
        difficulty,
        &[],
    )
}

/// Wall obstacle source for AI LOS (`enCheckHitEyes` `0x00145540`) and pathfinding (`enSetPath`).
///
/// Uses `SpatialGrid`-accelerated [`CollisionWorld::check_ai_los`] when a [`CollisionWorld`] is
/// available, falling back to a flat [`WallSegment`] slice for unit tests.
#[derive(Debug, Clone, Copy)]
pub enum AiWallSource<'a> {
    /// Flat wall slice (linear scan with `intersect_segment_xz_t`).
    Slice(&'a [WallSegment]),
    /// Full [`CollisionWorld`] using per-sector `SpatialGrid` cell traversal.
    World(&'a CollisionWorld),
}

impl AiWallSource<'_> {
    /// Returns `true` when there are no static, extra, or dynamic walls to test.
    #[inline]
    pub fn is_empty(self) -> bool {
        match self {
            Self::Slice(w) => w.is_empty(),
            Self::World(c) => {
                c.walls.is_empty() && c.extra_walls.is_empty() && c.dynamic_walls.is_empty()
            }
        }
    }

    /// Returns `true` if there is any static plane, wall segment, BG column, or dynamic obstacle
    /// tested by `clCheckHitEyes` (`SLUS_202.28` `0x00138ea0`).
    #[inline]
    pub fn has_geometry(self) -> bool {
        match self {
            Self::Slice(w) => !w.is_empty(),
            Self::World(c) => {
                !c.walls.is_empty()
                    || !c.extra_walls.is_empty()
                    || !c.dynamic_walls.is_empty()
                    || !c.dynamic_floors.is_empty()
                    || !c.raw_walls.is_empty()
                    || !c.raw_side_walls.is_empty()
                    || !c.raw_floors.is_empty()
                    || !c.raw_ceilings.is_empty()
                    || !c.columns.is_empty()
            }
        }
    }

    /// Evaluates `enCheckHitEyes` (`0x00145540`, `EyeRayMode::AllNoThru`) against this wall source.
    #[inline]
    pub fn check_hit_eyes(self, eye_from: Vec3, eye_to: Vec3) -> f32 {
        match self {
            Self::Slice(w) => check_hit_eyes(eye_from, eye_to, w),
            Self::World(c) => c.check_ai_los(eye_from, eye_to),
        }
    }

    /// Evaluates `enCheckPlayerHitEyes` (`SLUS_202.28` `0x00145920` / `sh2pc.exe` `FUN_004a7630`
    /// `0x004a7630`, `EyeRayMode::NoThru`: skips `swd` and `material == 12`) against this wall
    /// source.
    #[inline]
    pub fn check_hit_eyes_no_thru(self, eye_from: Vec3, eye_to: Vec3) -> f32 {
        match self {
            Self::Slice(w) => check_hit_eyes_no_thru(eye_from, eye_to, w),
            Self::World(c) => c.check_ai_los_with_mode(eye_from, eye_to, EyeRayMode::NoThru),
        }
    }

    /// Evaluates final retail `enCheckHitEyes2` (`sh2pc.exe` `FUN_004a7550` `0x004a7550` ->
    /// `FUN_00527c00(..., 1)`, `EyeRayMode::Thru`: skips `swd` and materials `9, 11, 12`) against
    /// this wall source. (`SLUS_202.28` prototype `0x00145770` used mode `0` `NoThru`.)
    #[inline]
    pub fn check_hit_eyes_thru(self, eye_from: Vec3, eye_to: Vec3) -> f32 {
        match self {
            Self::Slice(w) => check_hit_eyes_thru(eye_from, eye_to, w),
            Self::World(c) => c.check_ai_los_with_mode(eye_from, eye_to, EyeRayMode::Thru),
        }
    }

    /// Evaluates `clCheckHitEyesOnlyWall` (`SLUS_202.28` `0x00139110`, used by `enTYUCheckNearWall`
    /// `0x00167090` and `enTYUCheckWall` `0x001675f0`) and returns `(hit_pos, outward_normal_xz)`.
    ///
    /// For [`Self::World`], delegates directly to [`CollisionWorld::check_hit_eyes_only_wall`] so
    /// hits are strictly one-sided and cover dynamic walls, static `wld`, `ced` ceilings, and BG
    /// columns with exact PS2 parity.
    pub fn check_hit_eyes_only_wall(self, from: Vec3, to: Vec3) -> Option<(Vec3, [f32; 2])> {
        match self {
            Self::World(c) => c
                .check_hit_eyes_only_wall(from, to)
                .map(|hit| (hit.point, [hit.normal.x, hit.normal.z])),
            Self::Slice(walls) => {
                let ray_y = (from.y + to.y) * 0.5;
                let mut best: Option<(f32, [f32; 2])> = None;
                for w in walls {
                    if w.group == 2 || !(w.y_top <= ray_y && ray_y <= w.y_bottom) {
                        continue;
                    }
                    if let Some(t) = intersect_segment_xz_t(from.x, from.z, to.x, to.z, w) {
                        if t > 0.0 && t < 1.0 && best.is_none_or(|(bt, _)| t < bt) {
                            let ex = w.end[0] - w.start[0];
                            let ez = w.end[1] - w.start[1];
                            let len = (ex * ex + ez * ez).sqrt();
                            if len > 1e-4 {
                                let mut nx = -ez / len;
                                let mut nz = ex / len;
                                // Orient normal to face the ray origin (`from`) for flat slices.
                                let hx = from.x + (to.x - from.x) * t;
                                let hz = from.z + (to.z - from.z) * t;
                                if nx * (from.x - hx) + nz * (from.z - hz) < 0.0 {
                                    nx = -nx;
                                    nz = -nz;
                                }
                                best = Some((t, [nx, nz]));
                            }
                        }
                    }
                }
                best.map(|(t, n)| (from + (to - from) * t, n))
            }
        }
    }
}

/// Evaluates sensory contact with full `.cld` wall LOS occlusion (`enCheckHitEyes2` `0x00145770`),
/// 4-state `enGetWorldCondition` (`0x00141ca0`), Nurse dual attack cones (`enNSECanSeePlayer`
/// `0x00159400`), and exact difficulty-indexed `en*GetFeelRange` hearing (no `* 1.5` run hack).
#[allow(clippy::too_many_arguments)]
pub fn evaluate_sensory_with_los(
    profile: &SensoryProfile,
    enemy_pos: Vec3,
    enemy_yaw: f32,
    target: &PerceivableTarget,
    lighting: RoomLighting,
    difficulty: DifficultyLevel,
    walls: &[WallSegment],
) -> SensoryNotice {
    evaluate_sensory_with_wall_source(
        profile,
        enemy_pos,
        enemy_yaw,
        target,
        lighting,
        difficulty,
        AiWallSource::Slice(walls),
    )
}

/// Evaluates sensory contact using [`AiWallSource`] (`SpatialGrid`-accelerated when backed by a
/// [`CollisionWorld`]).
#[allow(clippy::too_many_arguments)]
pub fn evaluate_sensory_with_wall_source(
    profile: &SensoryProfile,
    enemy_pos: Vec3,
    enemy_yaw: f32,
    target: &PerceivableTarget,
    lighting: RoomLighting,
    difficulty: DifficultyLevel,
    wall_source: AiWallSource<'_>,
) -> SensoryNotice {
    if !target.is_alive {
        return SensoryNotice::None;
    }

    let dx = target.position.x - enemy_pos.x;
    let dz = target.position.z - enemy_pos.z;
    let dist = (dx * dx + dz * dz).sqrt();

    let angle_to_target = dx.atan2(dz);
    let facing_diff = (normalize_angle(angle_to_target - enemy_yaw)).abs();

    let is_lit = is_lit_by_flashlight(
        enemy_pos,
        target.position,
        target.yaw,
        target.is_flashlight_on,
    );

    // Cast horizontal `enCheckPath2` (`SLUS_202.28` `0x00145440` / `sh2pc.exe` `0x004a9d20`)
    // -> retail `enCheckHitEyes2` (`sh2pc.exe` `FUN_004a7550` `0x004a7550` -> `FUN_00527c00(..., 1)`,
    // `EyeRayMode::Thru`) at `enemy_pos.y - profile.eye_y_mm` (`enSCUCanSeePlayer` `0x00163b80`,
    // `enMKNCanSeePlayer` `0x00156800`, `enNSECanSeePlayer` `0x00159400`,
    // `enREDCanSeePlayer` `0x0015f530`).
    let ray_y = enemy_pos.y - profile.eye_y_mm;
    let los_occluded = wall_source.has_geometry()
        && wall_source.check_hit_eyes_thru(
            Vec3::new(enemy_pos.x, ray_y, enemy_pos.z),
            Vec3::new(target.position.x, ray_y, target.position.z),
        ) >= 0.0;
    if los_occluded {
        // Behind a wall: only alerted if illuminated by flashlight at night (`en*CanSeePlayer`
        // `if (lVar2 >= 2 && enCheckSeeLight()) return 1`) or within auditory feel range.
        if lighting.is_night() && is_lit {
            return SensoryNotice::VisualContact;
        }
        let hear_range = profile.feel_range(difficulty, lighting);
        if dist <= hear_range {
            return SensoryNotice::AuditoryContact;
        }
        return SensoryNotice::None;
    }

    let diff_idx = difficulty.as_index();
    let sight_max = profile.sight_range(lighting);
    let hear_range = profile.feel_range(difficulty, lighting);

    // 1. Optional long narrow lunge cone (e.g. Nurse 1500mm @ 5° in `enNSECanSeePlayer` `0x00159400`;
    //    disabled in `NightLightOff`).
    if let Some((lunge_dist, lunge_angle)) = profile.lunge_cone {
        if !lighting.is_dark_no_light() && dist < lunge_dist && facing_diff < lunge_angle {
            return SensoryNotice::InLungeRange;
        }
    }

    // 2. Primary close-combat attack cone (`en*CanSeePlayer` code `2`).
    if dist < profile.attack_ranges[diff_idx] && facing_diff < profile.attack_half_angles[diff_idx]
    {
        return SensoryNotice::InAttackRange;
    }

    // 3. Visual contact within lighting-dependent sight range & FOV cone (or flashlight alert).
    if dist <= sight_max
        && (facing_diff <= profile.view_half_angle || (lighting.is_night() && is_lit))
    {
        return SensoryNotice::VisualContact;
    }

    // 4. Difficulty-indexed omnidirectional feel/hearing range (`en*GetFeelRange`, no `* 1.5` run hack).
    if dist <= hear_range {
        return SensoryNotice::AuditoryContact;
    }

    SensoryNotice::None
}

// ============================================================================
// HP- & Endurance-Scaled Walk/Move Speed Formulas (`SLUS_202.28` Enemy/en_*.c)
// ============================================================================
