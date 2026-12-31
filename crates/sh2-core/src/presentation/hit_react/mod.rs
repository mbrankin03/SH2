//! Presentation-only analytical per-bone hit-reaction spring impulses (`SH2-519`, `SH2-514` M4).
//!
//! # Determinism & Layering Mandate (`AGENTS.md` §3.4 & `docs/13` §5.2)
//! - Strictly opt-in (`GameOptions::enable_hit_reaction_springs`, default `false` across all
//!   presets until visual sign-off; hard-off in `Ps2Authentic` and `Sh2ee`).
//! - Reuses [`crate::secondary_physics::step_torsional_spring_damper`] (`SecondaryJointConfig`,
//!   `SecondaryJointState`) with zero external physics dependencies.
//! - Uses read-only edge detection on [`crate::ai::EnemyHitSnapshot::seq`] — **never** consumes
//!   or mutates `EnemyActor::pending_player_hit_applied`, `EnemyActor::world_bone_matrices`,
//!   `.cld`, `Event_List`, or `sh2-replay`.
//! - Derives weapon impulse magnitude directly from canonical `SH2_ATTACK_LIST[attack_id]`
//!   (`sh2pc.exe` `0x00629000` / `0x006ec380`, `sp` from `enSetHitBack` `0x00142630`).
//! - Disabled during `DEAD`, `DramaDemo` / `FmvPlayback` cutscenes, `Ps2Authentic`, and `Sh2ee`.

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use glam::{Quat, Vec3};

use crate::ai::creatures::EnemySpecies;
use crate::ai::EnemyHitSnapshot;
use crate::animation::foot_ik::{rotate_subtree_around, world_to_model_dir};
use crate::combat::attack_list::{get_attack_spec, AttackDispatchKind, SH2_ATTACK_LIST};
use crate::secondary_physics::{
    step_torsional_spring_damper, SecondaryJointConfig, SecondaryJointState,
};

/// Maximum number of spring-reactive subtree bones per species rig (`nse`/`xoo` = 5, `native-upgrade`).
pub const MAX_HIT_REACT_BONES: usize = 5;

/// Reference stagger power `sp` from Handgun (`SH2_ATTACK_LIST[1]`, `sh2pc.exe` `0x00629000`,
/// `sp = 60.0`) so Handgun yields unit scale `1.0×`, Shotgun (`120.0`) `2.0×`, Rifle (`150.0`) `2.5×`.
pub const HIT_REACT_REF_SP: f32 = SH2_ATTACK_LIST[1].sp;

/// Reference attack power `ap` from Handgun (`SH2_ATTACK_LIST[1]`, `120.0`) used only when a
/// weapon entry in `SH2_ATTACK_LIST` carries `sp == 0.0` (e.g. Maria Revolver, Great Knife).
pub const HIT_REACT_REF_AP: f32 = SH2_ATTACK_LIST[1].ap;

/// Lower clamp on derived weapon impulse scale so light melee/gunshots still register visually
/// (`native-upgrade`, `SH2-519`).
pub const MIN_HIT_REACT_WEAPON_SCALE: f32 = 0.4;

/// Maximum upper-bound weapon impulse scale preventing violent overshoot on Rifle/Great Knife
/// (`native-upgrade`, `SH2-519`).
pub const MAX_HIT_REACT_WEAPON_SCALE: f32 = 2.5;

/// Presentation override impulse scale for `AttackDispatchKind::HumanFinish` (`ATK_KICKS` /
/// `ATK_STOMPS`, which carry `sp = 0.1` in `sh2pc.exe` `0x00629000`, `native-upgrade`, `SH2-519`).
pub const HIT_REACT_FINISH_SCALE: f32 = 0.5;

/// Fallback `ap / HIT_REACT_REF_AP` multiplier used only for weapons whose `SH2_ATTACK_LIST` entry
/// carries `sp == 0.0` (Great Knife, Chainsaw, Maria Revolver, Cleaver; `native-upgrade`, `SH2-519`).
pub const HIT_REACT_AP_FALLBACK_FACTOR: f32 = 0.85;

/// Base angular-velocity impulse (`rad/s`) imparted at `1.0×` weapon scale (`Handgun`), scaled
/// per-bone by `weight` (`native-upgrade`, `SH2-519`).
pub const BASE_HIT_REACT_IMPULSE_RAD_PER_SEC: f32 = 3.2;

/// Maximum clamped pitch deflection (`±0.24 rad ≈ ±13.75°`, `native-upgrade`, `SH2-519`) keeping
/// hit-reactions cleanly below mesh self-clipping.
pub const MAX_HIT_REACT_PITCH_RAD: f32 = 0.24;

/// Maximum clamped lateral sway deflection (`±0.20 rad ≈ ±11.46°`, `native-upgrade`, `SH2-519`).
pub const MAX_HIT_REACT_SWAY_RAD: f32 = 0.20;

/// Joint torsional spring-damper configuration tuned for crisp flinch snapback (`native-upgrade`,
/// `SH2-519`; `stiffness = 180.0`, `damping = 18.0`, ζ ≈ `0.67` underdamped snapback settling in
/// ~0.4 s).
#[must_use]
pub const fn hit_react_joint_config() -> SecondaryJointConfig {
    SecondaryJointConfig {
        stiffness: 180.0,
        damping: 18.0,
        linear_coupling: 0.0,
        angular_coupling: 0.0,
        min_pitch: -MAX_HIT_REACT_PITCH_RAD,
        max_pitch: MAX_HIT_REACT_PITCH_RAD,
        max_sway: MAX_HIT_REACT_SWAY_RAD,
    }
}

/// Verified retail `.mdl` bone subtree descriptor for analytical hit-reaction springs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitReactRigSpec {
    /// Active bone count (`<= MAX_HIT_REACT_BONES`).
    pub count: usize,
    /// Model bone indices receiving damped torsional impulses (unused tail padded with `0`).
    pub bones: [usize; MAX_HIT_REACT_BONES],
    /// Relative per-bone impulse weights (unused tail padded with `0.0`).
    pub weights: [f32; MAX_HIT_REACT_BONES],
}

impl HitReactRigSpec {
    /// Bubble Head Nurse (`0x207`, `nse.mdl` 30 bones, standard roots `b00`=upper, `b01`=lower):
    /// spine `b02`, upper torso `b03`, neck/head `b07`, left shoulder `b10`, right shoulder `b11`.
    pub const NSE: Self = Self {
        count: 5,
        bones: [2, 3, 7, 10, 11],
        weights: [0.65, 1.0, 0.85, 0.45, 0.45],
    };

    /// Bubble Head Nurse variant (`0x20b`, `xoo.mdl` 30 bones): bit-identical hierarchy to `nse.mdl`.
    pub const XOO: Self = Self::NSE;

    /// Lying Figure (`0x200`, `scu.mdl` 30 bones, swapped roots `b00`=lower, `b01`=upper):
    /// lower spine `b02`, chest `b03`, upper torso `b08`, neck/head `b11`.
    pub const SCU: Self = Self {
        count: 4,
        bones: [2, 3, 8, 11, 0],
        weights: [0.6, 0.9, 1.0, 0.7, 0.0],
    };

    /// Mannequin (`0x201`, `mkn.mdl` 17 bones, swapped roots `b00`=lower, `b01`=upper, armless):
    /// upper torso `b02`, upper-leg hip/thigh joints `b05`, `b07` (`b09`/`b11` are the leg tips).
    pub const MKN: Self = Self {
        count: 3,
        bones: [2, 5, 7, 0, 0],
        weights: [1.0, 0.55, 0.55, 0.0, 0.0],
    };

    /// Returns the hit-reaction rig for live humanoid creatures (`nse`/`xoo`/`scu`/`mkn`),
    /// or `None` for bosses, `tyu`, and `arm` (`SH2-514` §1).
    #[inline]
    #[must_use]
    pub const fn for_enemy_species(species: EnemySpecies) -> Option<Self> {
        match species {
            EnemySpecies::Nurse => Some(Self::NSE),
            EnemySpecies::LyingFigure => Some(Self::SCU),
            EnemySpecies::Mannequin => Some(Self::MKN),
            _ => None,
        }
    }

    /// Returns `true` when every configured bone index fits inside `bone_count`.
    #[inline]
    #[must_use]
    pub fn fits_bone_count(self, bone_count: usize) -> bool {
        self.bones[..self.count].iter().all(|&b| b < bone_count)
    }
}

/// Returns `true` when analytical hit-reaction springs should run for this enemy.
///
/// Strictly disabled when `!enabled`, during `DEAD`, during active cutscenes, or for non-humanoid
/// / boss species (`SH2-519`).
#[inline]
#[must_use]
pub const fn is_hit_react_eligible(
    enabled: bool,
    species: EnemySpecies,
    is_dead: bool,
    cutscene_active: bool,
) -> bool {
    enabled && !is_dead && !cutscene_active && HitReactRigSpec::for_enemy_species(species).is_some()
}

/// Derives the normalized hit-reaction impulse scale directly from canonical `SH2_ATTACK_LIST`
/// (`sh2pc.exe` `0x00629000` / `0x006ec380`), returning `0.0` for Hyper Spray / sentinels.
#[must_use]
pub fn weapon_impulse_scale(attack_id: u32) -> f32 {
    let Some(spec) = get_attack_spec(attack_id as usize) else {
        return 0.0;
    };
    match spec.dispatch_kind() {
        AttackDispatchKind::None | AttackDispatchKind::HumanFog | AttackDispatchKind::Enemy => 0.0,
        AttackDispatchKind::HumanFinish => HIT_REACT_FINISH_SCALE,
        AttackDispatchKind::GunshotTypeA
        | AttackDispatchKind::GunshotTypeB
        | AttackDispatchKind::HumanFight => {
            let raw = if spec.sp > 0.0 {
                spec.sp / HIT_REACT_REF_SP
            } else {
                (spec.ap / HIT_REACT_REF_AP) * HIT_REACT_AP_FALLBACK_FACTOR
            };
            raw.clamp(MIN_HIT_REACT_WEAPON_SCALE, MAX_HIT_REACT_WEAPON_SCALE)
        }
    }
}

/// Per-enemy spring state for analytical hit-reaction impulses (`zero` heap allocation per actor).
#[derive(Debug, Clone, Copy)]
pub struct HitReactActorState {
    /// Last observed [`EnemyHitSnapshot::seq`] (`0` before any hit observed).
    pub last_seen_seq: u64,
    /// Per-bone torsional spring-damper states matching [`HitReactRigSpec::bones`].
    pub joints: [SecondaryJointState; MAX_HIT_REACT_BONES],
}

impl Default for HitReactActorState {
    fn default() -> Self {
        Self {
            last_seen_seq: 0,
            joints: [SecondaryJointState::default(); MAX_HIT_REACT_BONES],
        }
    }
}

impl HitReactActorState {
    /// Returns `true` when all spring deflections and velocities have decayed to rest.
    #[must_use]
    pub fn is_at_rest(&self, bone_count: usize) -> bool {
        self.joints[..bone_count.min(MAX_HIT_REACT_BONES)]
            .iter()
            .all(|j| {
                j.deflection.length_squared() < 1e-6 && j.angular_velocity.length_squared() < 1e-6
            })
    }
}

/// Per-room collection of presentation-only hit-reaction spring states keyed by `enemy_id`.
#[derive(Debug, Clone, Default)]
pub struct HitReactSystem {
    states: HashMap<u32, HitReactActorState>,
}

impl HitReactSystem {
    /// Creates an empty hit-reaction system.
    #[must_use]
    pub fn new() -> Self {
        Self {
            states: HashMap::new(),
        }
    }

    /// Clears all per-enemy spring state (room load/exit or toggle disabled).
    pub fn clear(&mut self) {
        self.states.clear();
    }

    /// Removes one enemy's spring state (death or room eviction).
    pub fn remove(&mut self, enemy_id: u32) {
        self.states.remove(&enemy_id);
    }

    /// Zeroes spring deflections/velocities during a cutscene while preserving `last_seen_seq`
    /// so hits taken before/during the cutscene never trigger a ghost flinch on exit (`SH2-519`).
    pub fn suppress_during_cutscene(
        &mut self,
        enemy_id: u32,
        hit_snapshot: Option<EnemyHitSnapshot>,
    ) {
        if let Some(state) = self.states.get_mut(&enemy_id) {
            state.joints = [SecondaryJointState::default(); MAX_HIT_REACT_BONES];
            if let Some(snap) = hit_snapshot {
                state.last_seen_seq = snap.seq;
            }
        } else if let Some(snap) = hit_snapshot.filter(|s| s.seq > 0) {
            self.states.insert(
                enemy_id,
                HitReactActorState {
                    last_seen_seq: snap.seq,
                    joints: [SecondaryJointState::default(); MAX_HIT_REACT_BONES],
                },
            );
        }
    }

    /// Seeds `last_seen_seq` for an unseen enemy when toggling Hit-Reaction Springs ON mid-room
    /// so stale hits from before enable never produce a retroactive ghost flinch (`SH2-519`).
    pub fn acknowledge_if_unseen(&mut self, enemy_id: u32, hit_snapshot: Option<EnemyHitSnapshot>) {
        if let Some(snap) = hit_snapshot.filter(|s| s.seq > 0) {
            self.states
                .entry(enemy_id)
                .or_insert_with(|| HitReactActorState {
                    last_seen_seq: snap.seq,
                    joints: [SecondaryJointState::default(); MAX_HIT_REACT_BONES],
                });
        }
    }

    /// Returns the stored state for `enemy_id`, if active.
    #[inline]
    #[must_use]
    pub fn get(&self, enemy_id: u32) -> Option<&HitReactActorState> {
        self.states.get(&enemy_id)
    }

    /// Advances hit-reaction springs via read-only edge detection on `hit_snapshot` and applies
    /// clamped subtree rotations strictly to renderer-facing `pose_world` matrices.
    ///
    /// Returns `true` when `pose_world` was modified.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_if_eligible(
        &mut self,
        enabled: bool,
        enemy_id: u32,
        species: EnemySpecies,
        is_dead: bool,
        cutscene_active: bool,
        hit_snapshot: Option<EnemyHitSnapshot>,
        actor_yaw: f32,
        dt: f32,
        parents: &[u8],
        pose_world: &mut [[[f32; 4]; 4]],
    ) -> bool {
        if !is_hit_react_eligible(enabled, species, is_dead, cutscene_active) {
            if enabled {
                if cutscene_active {
                    self.suppress_during_cutscene(enemy_id, hit_snapshot);
                } else {
                    self.states.remove(&enemy_id);
                }
            }
            return false;
        }
        let Some(rig) = HitReactRigSpec::for_enemy_species(species) else {
            return false;
        };
        if pose_world.len() < parents.len() || !rig.fits_bone_count(pose_world.len()) {
            return false;
        }

        let new_hit = hit_snapshot.filter(|snap| {
            self.states
                .get(&enemy_id)
                .map_or(snap.seq > 0, |s| snap.seq != s.last_seen_seq)
        });
        if new_hit.is_none() && !self.states.contains_key(&enemy_id) {
            return false;
        }

        let entry = self.states.entry(enemy_id).or_default();
        let cfg = hit_react_joint_config();

        if let Some(snap) = new_hit {
            entry.last_seen_seq = snap.seq;
            let scale = weapon_impulse_scale(snap.attack_id);
            if scale > 0.0 {
                let world_dir = Vec3::new(snap.dir_xz[0], 0.0, snap.dir_xz[1]).normalize_or_zero();
                let model_dir = if world_dir.length_squared() > 1e-6 {
                    world_to_model_dir(world_dir, actor_yaw)
                } else {
                    Vec3::NEG_Z
                };
                // `attack_dir_xz` is player->enemy travel direction (`hit_resolution.rs:21`).
                // In SH2 right-handed `+Y`-down space (`up = -Y`), upper-body torque is
                // `r x dir = (0, -h, 0) x (dx, 0, dz) = (-h * dz, 0, +h * dx)`.
                let base_vel = Vec3::new(
                    -model_dir.z * BASE_HIT_REACT_IMPULSE_RAD_PER_SEC * scale,
                    0.0,
                    model_dir.x * BASE_HIT_REACT_IMPULSE_RAD_PER_SEC * scale,
                );
                for (slot, &w) in entry.joints[..rig.count]
                    .iter_mut()
                    .zip(&rig.weights[..rig.count])
                {
                    slot.angular_velocity += base_vel * w;
                }
            }
        }

        if dt > 0.0 {
            let safe_dt = dt.min(1.0 / 30.0);
            for joint in &mut entry.joints[..rig.count] {
                step_torsional_spring_damper(joint, &cfg, Vec3::ZERO, safe_dt);
            }
        }

        if entry.is_at_rest(rig.count) {
            for joint in &mut entry.joints[..rig.count] {
                *joint = SecondaryJointState::default();
            }
            return false;
        }

        let mut any_rotated = false;
        for i in 0..rig.count {
            let bone = rig.bones[i];
            let defl = entry.joints[i].deflection;
            if defl.length_squared() < 1e-6 {
                continue;
            }
            let rot = Quat::from_euler(glam::EulerRot::ZYX, defl.z, defl.y, defl.x);
            let w_old = pose_world[bone];
            let pivot_pos = Vec3::new(w_old[0][3], w_old[1][3], w_old[2][3]);
            // Pre-multiply in model space around `w_old`'s pivot so torso/shoulder bones never
            // spin around their ~90°-rotated/mirrored local rest axes (`foot_ik/math.rs`).
            rotate_subtree_around(pose_world, parents, bone, pivot_pos, rot);
            any_rotated = true;
        }

        any_rotated
    }
}
