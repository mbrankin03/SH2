//! Opt-in clean-room XPBD articulated ragdoll settling for permanently dead `nse`, `xoo`, `scu`,
//! and `mkn` creatures (`SH2-520`, `SH2-514` follow-up M5, `docs/13` §4.3 & §5.3).
//!
//! # Determinism & Stomp-Window Mandate (`AGENTS.md` §3.4)
//! - Default **`false`** across **all** presets (`Ps2Authentic`, `Sh2ee`, and `NativeEnhanced`).
//! - Runs strictly **after** `EnemyActor::world_bone_matrices` hitbox writeback (`actors.rs:368-375`),
//!   mutating only renderer-facing pose scratch (`0 B` / `0 ms` when disabled).
//! - Engages **strictly** when `is_dead && !is_downed && anim_clip_finished_or_static` (never during
//!   the writhing `is_downed()` stomp-to-kill window).
//! - Bosses (`edi`/`red`/`oni`/`bos`/`ike`/`pap`), `tyu`, and `arm` are explicitly excluded.

pub mod rigs;
mod solver;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_invariants;
pub mod types;

use std::collections::HashMap;

use glam::Vec3;

use crate::ai::creatures::EnemySpecies;
use crate::collision::CollisionWorld;
use crate::events::stageparts::MapPartVisibilityFilter;
use crate::presentation::contact_bvh::ContactHit;
use crate::presentation::corpse_settle::visibility_filter_fingerprint;
use crate::presentation::StaticMapContactBvh;

pub use rigs::is_ragdoll_eligible;
pub use types::{
    RagdollConeSpec, RagdollHingeSpec, RagdollInstance, RagdollParticleSpec, RagdollRigSpec,
    RagdollState, RagdollWeldSpec, RAGDOLL_CLD_PROBE_DOWN_MM, RAGDOLL_CLD_PROBE_UP_MM,
    RAGDOLL_FIXED_DT_SECS, RAGDOLL_GRAVITY_MM_S2, RAGDOLL_GROUND_FRICTION_KEEP,
    RAGDOLL_HARD_SLEEP_SECS, RAGDOLL_MAX_ACTIVE_DESKTOP, RAGDOLL_MAX_ACTIVE_LOW_RAM,
    RAGDOLL_MAX_CLD_BVH_DELTA_MM, RAGDOLL_MAX_PARTICLES, RAGDOLL_MAX_SPEED_MM_S,
    RAGDOLL_MAX_STEPS_PER_FRAME, RAGDOLL_SLEEP_SPEED_EPS_MM_S, RAGDOLL_SLEEP_TICKS,
    RAGDOLL_SUBSTEPS, RAGDOLL_TELEPORT_REINIT_MM,
};

/// Per-room presentation-only manager of opt-in XPBD dead-biped ragdolls (`enemy_id -> state`).
#[derive(Debug, Clone, Default)]
pub struct RagdollSystem {
    entries: HashMap<u32, RagdollInstance>,
    next_activation_order: u64,
    contacts_scratch: Vec<ContactHit>,
}

impl RagdollSystem {
    /// Creates an empty ragdoll manager (`0 B` heap allocated).
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
            next_activation_order: 0,
            contacts_scratch: Vec::new(),
        }
    }

    /// Clears all ragdoll instances (room change/exit, cutscene, or toggle disabled).
    pub fn clear(&mut self) {
        self.entries.clear();
        self.contacts_scratch.clear();
    }

    /// Removes one enemy's ragdoll instance (e.g. if revived, culled, or ineligible).
    pub fn remove(&mut self, enemy_id: u32) {
        self.entries.remove(&enemy_id);
    }

    /// Returns a read-only reference to an enemy's ragdoll state for diagnostics and tests.
    #[inline]
    #[must_use]
    pub fn get(&self, enemy_id: u32) -> Option<&RagdollInstance> {
        self.entries.get(&enemy_id)
    }

    /// Returns the number of currently awake (`RagdollState::Active`) ragdolls.
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.entries
            .values()
            .filter(|e| e.state == RagdollState::Active)
            .count()
    }

    /// Returns the number of currently sleeping (`RagdollState::Sleeping`, `0.00 ms`) ragdolls.
    #[must_use]
    pub fn sleeping_count(&self) -> usize {
        self.entries
            .values()
            .filter(|e| e.state == RagdollState::Sleeping)
            .count()
    }

    /// Forces the oldest `Active` ragdoll(s) to sleep whenever awake count meets or exceeds `cap`.
    fn enforce_active_pool_cap(&mut self, cap: usize) {
        let max_awake = cap.max(1);
        while self.active_count() >= max_awake {
            let Some((&oldest_id, _)) = self
                .entries
                .iter()
                .filter(|(_, inst)| inst.state == RagdollState::Active)
                .min_by_key(|(_, inst)| inst.activation_order)
            else {
                break;
            };
            if let Some(oldest) = self.entries.get_mut(&oldest_id) {
                oldest.state = RagdollState::Sleeping;
                oldest.velocities[..oldest.particle_count].fill(Vec3::ZERO);
            }
        }
    }

    /// Applies opt-in XPBD ragdoll settling into `pose_local` when eligible, returning `true` if
    /// `pose_local` was updated. Never mutates `EnemyActor`, `.cld`, hitboxes, or `sh2-replay`.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_if_eligible(
        &mut self,
        enabled: bool,
        low_ram_mode: bool,
        cutscene_active: bool,
        enemy_id: u32,
        species: EnemySpecies,
        is_dead: bool,
        is_downed: bool,
        clip_finished_or_static: bool,
        cld_world: &CollisionWorld,
        bvh: Option<&StaticMapContactBvh>,
        vis_filter: Option<&MapPartVisibilityFilter>,
        parents: &[u8],
        world_mat: [[f32; 4]; 4],
        actor_pos: Vec3,
        actor_yaw: f32,
        dt_secs: f32,
        pose_local: &mut Vec<[[f32; 4]; 4]>,
    ) -> bool {
        if cutscene_active
            || !is_ragdoll_eligible(
                enabled,
                species,
                is_dead,
                is_downed,
                clip_finished_or_static,
            )
        {
            self.entries.remove(&enemy_id);
            return false;
        }
        let Some(rig) = RagdollRigSpec::for_enemy_species(species) else {
            self.entries.remove(&enemy_id);
            return false;
        };
        if !rig.fits_bone_count(pose_local.len()) {
            self.entries.remove(&enemy_id);
            return false;
        }

        let filter_fp = visibility_filter_fingerprint(vis_filter);
        let has_bvh = bvh.is_some();
        let world_m = solver::row_major_to_mat4(&world_mat);
        let needs_init = match self.entries.get(&enemy_id) {
            None => true,
            Some(existing) => {
                let teleported = Vec3::from_array(existing.actor_pos_mm).distance(actor_pos)
                    > RAGDOLL_TELEPORT_REINIT_MM;
                existing.cached_pose_local.len() != pose_local.len()
                    || teleported
                    || (existing.actor_yaw - actor_yaw).abs() > 1e-3
                    || existing.filter_fingerprint != filter_fp
                    || (has_bvh && !existing.had_bvh)
            }
        };

        if needs_init {
            let cap = if low_ram_mode {
                RAGDOLL_MAX_ACTIVE_LOW_RAM
            } else {
                RAGDOLL_MAX_ACTIVE_DESKTOP
            };
            self.enforce_active_pool_cap(cap);
            self.next_activation_order = self.next_activation_order.wrapping_add(1);
            let inst = solver::init_instance_from_pose(
                &rig,
                parents,
                pose_local,
                world_m,
                actor_pos,
                actor_yaw,
                filter_fp,
                has_bvh,
                self.next_activation_order,
            );
            self.entries.insert(enemy_id, inst);
        }

        let Some(inst) = self.entries.get_mut(&enemy_id) else {
            return false;
        };
        if inst.state == RagdollState::Sleeping {
            // `0.00 ms` steady-state: replay cached settled local pose without BVH queries.
            pose_local.clear();
            pose_local.extend_from_slice(&inst.cached_pose_local);
            return true;
        }

        solver::step_instance(
            inst,
            &rig,
            dt_secs,
            cld_world,
            bvh,
            vis_filter,
            &mut self.contacts_scratch,
        );
        solver::reconstruct_local_pose_into(inst, &rig, parents, world_m, pose_local);
        true
    }
}
