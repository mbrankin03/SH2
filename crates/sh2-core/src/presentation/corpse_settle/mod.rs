//! Presentation-only 3-point corpse ground-normal & height settling (`SH2-518`, `SH2-514` M3).
//!
//! # Determinism & Stomp-Window Mandate (`AGENTS.md` §3.4 & `docs/13` §2.4)
//! - Strictly opt-in (`native-upgrade`, sharing `GameOptions::enable_foot_ik`; hard-off in
//!   `EnhancedPreset::Ps2Authentic` and `EnhancedPreset::Sh2ee`).
//! - Executes **strictly after** `evaluate_enemy_skinning` writes unmodified deterministic poses
//!   into `EnemyActor::world_bone_matrices` (`actors.rs:333`). Never mutates `EnemyActor`, `.cld`,
//!   hitboxes, `Event_List`, or `sh2-replay`.
//! - Engages **only** when `is_dead == true && !is_downed` and the active animation is a static
//!   1-frame `DEAD` pose or finished death clip — preserving James's `shBattleGetNearDeadlyTargetEnemy`
//!   (`0x00124800`, `600.0 mm`) stomp-to-kill window on writhing `Down` enemies.
//! - Caches settled transforms per `enemy_id` (`0.00 ms` steady-state, zero raycasts) until room
//!   exit/change, actor XZ/yaw change, or [`MapPartVisibilityFilter`] fingerprint change.

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use glam::{Mat4, Quat, Vec3};
use sh2_assets::formats::anm::mat4_mul;

use crate::ai::creatures::EnemySpecies;
use crate::animation::foot_ik::{
    clamped_normal_alignment, model_to_world_pos, world_to_model_dir, FOOT_IK_SMOOTH_SPEED,
    FOOT_PROBE_DOWN_MM, MAX_FOOT_IK_STEP_MM,
};
use crate::collision::CollisionWorld;
use crate::events::stageparts::MapPartVisibilityFilter;
use crate::presentation::contact_bvh::hybrid_ground_height;
use crate::presentation::StaticMapContactBvh;

/// Maximum ground-plane pitch/roll tilt (`pi / 6` = `30°`) preventing corpses from snapping
/// vertically against walls or sharp drop-offs (`native-upgrade`, `SH2-514` §5.1 / `SH2-518`).
pub const MAX_CORPSE_TILT_RAD: f32 = std::f32::consts::FRAC_PI_6;

/// Exponential settling slew rate in `s^-1` (`20.0`, `0x41a00000`, reusing `FOOT_IK_SMOOTH_SPEED`
/// from `PlayerCheckNeckAngle` `0x00108e10`).
pub const CORPSE_SETTLE_SMOOTH_SPEED: f32 = FOOT_IK_SMOOTH_SPEED;

/// Upward vertical probe offset in SH2 `+Y`-down mm (`-750.0`, symmetric with `FOOT_PROBE_DOWN_MM`
/// from `PlayerCheckFootLine` `0x001078f0`) so the uphill probe of a `~900 mm` prone corpse on a
/// `30°–50°` staircase never starts underground inside the upper riser.
pub const CORPSE_PROBE_UP_MM: f32 = FOOT_PROBE_DOWN_MM;

/// Downward vertical probe offset in SH2 `+Y`-down mm (`+750.0`, reusing `FOOT_PROBE_DOWN_MM` from
/// `PlayerCheckFootLine` `0x001078f0`).
pub const CORPSE_PROBE_DOWN_MM: f32 = FOOT_PROBE_DOWN_MM;

/// Maximum clamped corpse height shift around `actor_pos.y` in mm (`250.0`, reusing
/// `MAX_FOOT_IK_STEP_MM` from `PlayerSetHeight` `0x00107aa0`).
pub const MAX_CORPSE_HEIGHT_DELTA_MM: f32 = MAX_FOOT_IK_STEP_MM;

/// Steady-state vertical convergence epsilon in mm (`native-upgrade`, `SH2-518`).
pub const CORPSE_SETTLE_CONVERGE_EPS_MM: f32 = 0.25;

/// Steady-state angular convergence epsilon in radians (`~0.11°`, `native-upgrade`, `SH2-518`).
pub const CORPSE_SETTLE_CONVERGE_EPS_RAD: f32 = 0.002;

/// Minimum cross-product magnitude squared (`1000 mm²` = `5 cm²` triangle footprint area,
/// `math-derived`) rejecting near-collinear probe triples before plane-normal normalization.
const MIN_PLANE_NORMAL_SQ: f32 = 1.0e6;

/// Verified retail `.mdl` / `DEAD`-frame bone anchors for 3-point corpse ground-plane fitting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CorpseAnchorSpec {
    /// Pelvis/lower-body root bone used as the tilt rotation pivot (`b00`/`b01` are coincident).
    pub pelvis_pivot_bone: usize,
    /// Three well-separated, non-collinear bones spanning the prone `DEAD` corpse footprint.
    pub probe_bones: [usize; 3],
}

impl CorpseAnchorSpec {
    /// Lying Figure (`0x200`, `scu.mdl` `DEAD` frame `367`, swapped roots `b00`=lower, `b01`=upper):
    /// - Pivot `b00` (`(-15.8, -113.7, +2.7)` mm)
    /// - Probes: head tip `b18` (`(-74.2, -21.2, +230.0)`), right foot `b20` (`(+32.3, -45.8, -444.9)`,
    ///   `shEnemySCU_EffectFoot` `0x0011ff30`), left foot `b21` (`(-124.8, -49.8, -373.1)`, `0x0011ff30`).
    pub const SCU: Self = Self {
        pelvis_pivot_bone: 0,
        probe_bones: [18, 20, 21],
    };

    /// Mannequin (`0x201`, `mkn.mdl` `DEAD` frame `371`, swapped roots `b00`=lower, `b01`=upper):
    /// - Pivot `b00` (`(+35.0, -75.3, +5.6)` mm)
    /// - Probes: upper right leg tip `b11` (`(+122.7, -10.0, +302.9)`), lower left foot `b15`
    ///   (`(-92.1, -23.5, -543.3)`), lower right foot `b16` (`(+108.3, -29.6, -592.3)`).
    pub const MKN: Self = Self {
        pelvis_pivot_bone: 0,
        probe_bones: [11, 15, 16],
    };

    /// Bubble Head Nurse (`0x207`, `nse.mdl` `DEAD` frame `418`, standard roots `b00`=upper, `b01`=lower):
    /// - Pivot `b01` (`(-20.3, -56.1, +43.4)` mm)
    /// - Probes: head `b14` (`(-91.4, -36.7, +258.9)`), left foot `b12` (`(-96.4, -53.6, -423.3)`),
    ///   right foot `b13` (`(+102.6, -62.0, -455.8)`).
    pub const NSE: Self = Self {
        pelvis_pivot_bone: 1,
        probe_bones: [14, 12, 13],
    };

    /// Bubble Head Nurse variant (`0x20b`, `xoo.mdl` `DEAD` frame `418`): bit-identical skeleton
    /// and `DEAD` pose bone coordinates to `nse.mdl`.
    pub const XOO: Self = Self::NSE;

    /// Returns the verified corpse ground-settling anchors for `species`, or `None` for bosses,
    /// `tyu`, and `arm` (`SH2-514` §1 NO-GO list).
    #[inline]
    #[must_use]
    pub const fn for_enemy_species(species: EnemySpecies) -> Option<Self> {
        match species {
            EnemySpecies::LyingFigure => Some(Self::SCU),
            EnemySpecies::Mannequin => Some(Self::MKN),
            EnemySpecies::Nurse => Some(Self::NSE),
            _ => None,
        }
    }

    /// Returns `true` when all bone indices fall within `bone_count`.
    #[inline]
    #[must_use]
    pub const fn fits_bone_count(self, bone_count: usize) -> bool {
        self.pelvis_pivot_bone < bone_count
            && self.probe_bones[0] < bone_count
            && self.probe_bones[1] < bone_count
            && self.probe_bones[2] < bone_count
    }
}

/// Strictly gates 3-point corpse settling (`SH2-518`): returns `true` only when `enabled`,
/// `species` is supported (`scu`/`mkn`/`nse`/`xoo`), `is_dead == true`, `!is_downed`
/// (`shBattleGetNearDeadlyTargetEnemy` `0x00124800` `600.0 mm` stomp window), and the clip is
/// either a static 1-frame `DEAD` pose or finished death fall clip.
#[inline]
#[must_use]
pub const fn is_corpse_settle_eligible(
    enabled: bool,
    species: EnemySpecies,
    is_dead: bool,
    is_downed: bool,
    clip_finished_or_static: bool,
) -> bool {
    enabled
        && CorpseAnchorSpec::for_enemy_species(species).is_some()
        && is_dead
        && !is_downed
        && clip_finished_or_static
}

/// Computes a deterministic 64-bit FNV-1a fingerprint over `filter`'s sorted room bitmasks
/// (`0` when `filter` is `None` or empty) so `stageparts` door toggles invalidate cached corpses.
#[must_use]
pub fn visibility_filter_fingerprint(filter: Option<&MapPartVisibilityFilter>) -> u64 {
    let Some(f) = filter else {
        return 0;
    };
    if f.masks().is_empty() {
        return 0;
    }
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for (&room_id, &mask) in f.masks() {
        let word = (u32::from(room_id) << 16) | u32::from(mask);
        for b in word.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

/// Cached presentation-only height & tilt transform for one permanently dead enemy corpse.
#[derive(Debug, Clone, Copy)]
pub struct CorpseSettleEntry {
    /// Current smoothed vertical offset in PS2 `+Y`-down mm.
    pub delta_y_mm: f32,
    /// Current smoothed model-space tilt rotation around `pivot_model`.
    pub tilt_quat: Quat,
    /// Target clamped vertical offset in PS2 `+Y`-down mm.
    pub target_delta_y_mm: f32,
    /// Target clamped model-space tilt rotation around `pivot_model`.
    pub target_tilt_quat: Quat,
    /// Model-space pelvis pivot captured when probing.
    pub pivot_model: Vec3,
    /// Precomputed row-major 4×4 model-space matrix applied to every bone when settled or updated.
    pub cached_model_xform: [[f32; 4]; 4],
    /// `true` once smoothing has converged (`0.00 ms` steady-state, zero raycasts/trig).
    pub settled: bool,
    /// `MapPartVisibilityFilter` fingerprint used for the last probe batch.
    pub filter_fingerprint: u64,
    /// Actor XYZ coordinates (`mm`) used for the last probe batch.
    pub actor_pos_mm: [f32; 3],
    /// Actor yaw (`rad`) used for the last probe batch.
    pub actor_yaw: f32,
    /// Cumulative vertical probes issued for this entry (diagnostic / test counter).
    pub probe_count: u32,
}

/// Fitted target `(delta_y_mm, world_up_normal)` from 3 vertical ground probes.
#[derive(Debug, Clone, Copy, PartialEq)]
struct GroundPlaneFit {
    delta_y_mm: f32,
    world_normal: Vec3,
}

/// Fits a clamped ground plane (`±MAX_CORPSE_TILT_RAD`) through 3 hybrid `.cld` + BVH probes.
fn probe_corpse_ground_plane(
    cld_world: &CollisionWorld,
    bvh: Option<&StaticMapContactBvh>,
    vis_filter: Option<&MapPartVisibilityFilter>,
    actor_pos: Vec3,
    actor_yaw: f32,
    anchor: CorpseAnchorSpec,
    pose_world: &[[[f32; 4]; 4]],
) -> GroundPlaneFit {
    let mut hits = [Vec3::ZERO; 3];
    let mut hit_count = 0usize;
    let y_start = actor_pos.y - CORPSE_PROBE_UP_MM;
    let y_end = actor_pos.y + CORPSE_PROBE_DOWN_MM;

    for &bone_idx in &anchor.probe_bones {
        let m = &pose_world[bone_idx];
        let bone_model = Vec3::new(m[0][3], m[1][3], m[2][3]);
        let bone_world = model_to_world_pos(bone_model, actor_pos, actor_yaw);
        if let Some((hit_y, _)) = hybrid_ground_height(
            cld_world,
            bvh,
            vis_filter,
            (bone_world.x, bone_world.z),
            y_start,
            y_end,
            MAX_CORPSE_HEIGHT_DELTA_MM,
        ) {
            hits[hit_count] = Vec3::new(bone_world.x, hit_y, bone_world.z);
            hit_count += 1;
        }
    }

    if hit_count == 0 {
        return GroundPlaneFit {
            delta_y_mm: 0.0,
            world_normal: Vec3::NEG_Y,
        };
    }

    if hit_count < 3 {
        let mean_y = hits[..hit_count].iter().map(|p| p.y).sum::<f32>() / (hit_count as f32);
        return GroundPlaneFit {
            delta_y_mm: (mean_y - actor_pos.y)
                .clamp(-MAX_CORPSE_HEIGHT_DELTA_MM, MAX_CORPSE_HEIGHT_DELTA_MM),
            world_normal: Vec3::NEG_Y,
        };
    }

    let raw_n = (hits[1] - hits[0]).cross(hits[2] - hits[0]);
    let raw_normal = if raw_n.length_squared() >= MIN_PLANE_NORMAL_SQ {
        let mut n = raw_n.normalize();
        if n.y > 0.0 {
            n = -n;
        }
        n
    } else {
        Vec3::NEG_Y
    };

    let clamped_q = clamped_normal_alignment(raw_normal, MAX_CORPSE_TILT_RAD);
    let clamped_normal = (clamped_q * Vec3::NEG_Y).normalize_or_zero();
    let centroid = (hits[0] + hits[1] + hits[2]) / 3.0;

    let pm = &pose_world[anchor.pelvis_pivot_bone];
    let pelvis_model = Vec3::new(pm[0][3], pm[1][3], pm[2][3]);
    let pelvis_world = model_to_world_pos(pelvis_model, actor_pos, actor_yaw);

    // `clamped_normal · (q - centroid) = 0`, where `clamped_normal.y <= -cos(30°) <= -0.866`.
    let ny = clamped_normal.y.min(-0.5);
    let plane_y = centroid.y
        - (clamped_normal.x * (pelvis_world.x - centroid.x)
            + clamped_normal.z * (pelvis_world.z - centroid.z))
            / ny;
    let delta_y_mm =
        (plane_y - actor_pos.y).clamp(-MAX_CORPSE_HEIGHT_DELTA_MM, MAX_CORPSE_HEIGHT_DELTA_MM);

    GroundPlaneFit {
        delta_y_mm,
        world_normal: clamped_normal,
    }
}

/// Builds the row-major 4×4 model-space transform rotating around `pivot_model` by `tilt_quat`
/// and translating vertically along `+Y` by `delta_y_mm`.
#[inline]
fn build_model_settle_xform(pivot_model: Vec3, delta_y_mm: f32, tilt_quat: Quat) -> [[f32; 4]; 4] {
    let shift = Vec3::new(pivot_model.x, pivot_model.y + delta_y_mm, pivot_model.z);
    let m = Mat4::from_translation(shift)
        * Mat4::from_quat(tilt_quat)
        * Mat4::from_translation(-pivot_model);
    m.transpose().to_cols_array_2d()
}

/// Per-room cache of settled corpse transforms keyed by `enemy_id` (`0.00 ms` steady-state CPU).
#[derive(Debug, Clone, Default)]
pub struct CorpseSettleCache {
    entries: HashMap<u32, CorpseSettleEntry>,
}

impl CorpseSettleCache {
    /// Creates an empty corpse-settle cache.
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }

    /// Clears all cached corpse transforms (room exit, room change, or toggle disabled).
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Removes one enemy entry (e.g. when returning to active/alive state or superseded by ragdoll).
    pub fn remove(&mut self, enemy_id: u32) {
        self.entries.remove(&enemy_id);
    }

    /// Returns the cached entry for `enemy_id`, if present.
    #[inline]
    #[must_use]
    pub fn get(&self, enemy_id: u32) -> Option<&CorpseSettleEntry> {
        self.entries.get(&enemy_id)
    }

    /// Returns the number of cached corpses currently held.
    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when zero corpses are cached.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Evaluates (or reuses cached) 3-point corpse settling strictly onto renderer-facing
    /// `pose_world` matrices. Returns `true` when `pose_world` was modified.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_if_eligible(
        &mut self,
        enabled: bool,
        enemy_id: u32,
        species: EnemySpecies,
        is_dead: bool,
        is_downed: bool,
        clip_finished_or_static: bool,
        cld_world: &CollisionWorld,
        bvh: Option<&StaticMapContactBvh>,
        vis_filter: Option<&MapPartVisibilityFilter>,
        actor_pos: Vec3,
        actor_yaw: f32,
        dt: f32,
        pose_world: &mut [[[f32; 4]; 4]],
    ) -> bool {
        if !is_corpse_settle_eligible(
            enabled,
            species,
            is_dead,
            is_downed,
            clip_finished_or_static,
        ) {
            if enabled {
                self.entries.remove(&enemy_id);
            }
            return false;
        }
        let Some(anchor) = CorpseAnchorSpec::for_enemy_species(species) else {
            return false;
        };
        if !anchor.fits_bone_count(pose_world.len()) {
            return false;
        }

        let fp = visibility_filter_fingerprint(vis_filter);
        let needs_reprobe = self.entries.get(&enemy_id).is_none_or(|e| {
            e.filter_fingerprint != fp
                || (e.actor_pos_mm[0] - actor_pos.x).abs() > 1e-2
                || (e.actor_pos_mm[1] - actor_pos.y).abs() > 1e-2
                || (e.actor_pos_mm[2] - actor_pos.z).abs() > 1e-2
                || (e.actor_yaw - actor_yaw).abs() > 1e-4
        });

        let entry = self
            .entries
            .entry(enemy_id)
            .or_insert_with(|| CorpseSettleEntry {
                delta_y_mm: 0.0,
                tilt_quat: Quat::IDENTITY,
                target_delta_y_mm: 0.0,
                target_tilt_quat: Quat::IDENTITY,
                pivot_model: Vec3::ZERO,
                cached_model_xform: Mat4::IDENTITY.to_cols_array_2d(),
                settled: false,
                filter_fingerprint: fp,
                actor_pos_mm: actor_pos.to_array(),
                actor_yaw,
                probe_count: 0,
            });

        if needs_reprobe {
            let fit = probe_corpse_ground_plane(
                cld_world, bvh, vis_filter, actor_pos, actor_yaw, anchor, pose_world,
            );
            let pm = &pose_world[anchor.pelvis_pivot_bone];
            let model_n = world_to_model_dir(fit.world_normal, actor_yaw);
            entry.pivot_model = Vec3::new(pm[0][3], pm[1][3], pm[2][3]);
            entry.target_delta_y_mm = fit.delta_y_mm;
            entry.target_tilt_quat = clamped_normal_alignment(model_n, MAX_CORPSE_TILT_RAD);
            entry.filter_fingerprint = fp;
            entry.actor_pos_mm = actor_pos.to_array();
            entry.actor_yaw = actor_yaw;
            entry.settled = false;
            entry.probe_count = entry.probe_count.saturating_add(3);
            entry.cached_model_xform =
                build_model_settle_xform(entry.pivot_model, entry.delta_y_mm, entry.tilt_quat);
        } else if !entry.settled && dt > 0.0 {
            let alpha = (1.0 - (-CORPSE_SETTLE_SMOOTH_SPEED * dt).exp()).clamp(0.0, 1.0);
            entry.delta_y_mm += (entry.target_delta_y_mm - entry.delta_y_mm) * alpha;
            entry.tilt_quat = entry
                .tilt_quat
                .slerp(entry.target_tilt_quat, alpha)
                .normalize();
            let err_y = (entry.target_delta_y_mm - entry.delta_y_mm).abs();
            let err_ang = entry.tilt_quat.angle_between(entry.target_tilt_quat);
            if err_y <= CORPSE_SETTLE_CONVERGE_EPS_MM && err_ang <= CORPSE_SETTLE_CONVERGE_EPS_RAD {
                entry.delta_y_mm = entry.target_delta_y_mm;
                entry.tilt_quat = entry.target_tilt_quat;
                entry.settled = true;
            }
            entry.cached_model_xform =
                build_model_settle_xform(entry.pivot_model, entry.delta_y_mm, entry.tilt_quat);
        }

        let xform = entry.cached_model_xform;
        for bone in pose_world.iter_mut() {
            *bone = mat4_mul(xform, *bone);
        }
        true
    }
}
