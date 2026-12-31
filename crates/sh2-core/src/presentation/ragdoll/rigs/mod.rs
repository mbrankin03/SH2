//! Verified retail `.mdl` ragdoll rig descriptors for `nse`, `xoo`, `scu`, and `mkn` only
//! (`SH2-520`, `docs/13` §4.1–§4.3).
//!
//! Every parent edge and root polarity was verified directly against retail PC binaries
//! (`data/chr/{nse,xoo,scu,mkn}/*.mdl`) and cross-checked with `EnSkeletonData`:
//! - `nse.mdl` (`0x207`, 30 bones) & `xoo.mdl` (`0x20b`, 30 bones): `b00` = upper, `b01` = lower.
//! - `scu.mdl` (`0x200`, 30 bones): **swapped** — `b00` = lower, `b01` = upper.
//! - `mkn.mdl` (`0x201`, 17 bones): **swapped** — `b00` = lower, `b01` = upper.
//!
//! Bosses (`edi`, `red`, `oni`, `bos`, `ike`, `pap`), `tyu`, and `arm` are explicitly excluded
//! (`for_enemy_species` returns `None`).

mod nurse;
mod scu_mkn;

use std::f32::consts::PI;

use crate::ai::creatures::EnemySpecies;

use super::types::RagdollRigSpec;

/// Maximum anatomical knee/elbow flexion angle (`135°`, `docs/13` §4.3, `math-derived`).
pub(super) const MAX_HINGE_BEND_RAD: f32 = 0.75 * PI;

// Unitless relative inverse-mass weights derived from `docs/13` §4.3 mass ratios:
// pelvis/torso 1.0, upper spine 0.8, head 0.25, thighs 0.45, shins/forearms 0.25, hands/feet 0.12.
pub(super) const INV_M_PELVIS: f32 = 1.0;
pub(super) const INV_M_SPINE: f32 = 1.25;
pub(super) const INV_M_HEAD: f32 = 4.0;
pub(super) const INV_M_THIGH: f32 = 1.0 / 0.45;
pub(super) const INV_M_LIMB: f32 = 4.0;
pub(super) const INV_M_EXTREMITY: f32 = 1.0 / 0.12;

impl RagdollRigSpec {
    /// Bubble Head Nurse (`0x207`, `nse.mdl`, normal root polarity).
    pub const NSE: Self = nurse::NSE_RIG;

    /// Bubble Head Nurse variant (`0x20b`, `xoo.mdl`, bit-identical skeleton to `nse.mdl`).
    pub const XOO: Self = nurse::NSE_RIG;

    /// Lying Figure (`0x200`, `scu.mdl`, swapped root polarity `b00`=lower, `b01`=upper).
    pub const SCU: Self = scu_mkn::SCU_RIG;

    /// Mannequin (`0x201`, `mkn.mdl`, swapped root polarity `b00`=lower, `b01`=upper).
    pub const MKN: Self = scu_mkn::MKN_RIG;

    /// Returns the ragdoll rig strictly for `nse`/`xoo`, `scu`, and `mkn` only; returns `None`
    /// for all bosses (`edi`/`red`/`oni`/`bos`/`ike`/`pap`), `tyu`, and `arm` (`docs/13` §1).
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

    /// Returns `true` when every particle bone index fits inside `bone_count`.
    #[inline]
    #[must_use]
    pub fn fits_bone_count(&self, bone_count: usize) -> bool {
        self.particles
            .iter()
            .all(|p| usize::from(p.bone) < bone_count)
    }
}

/// Strictly gates ragdoll settling (`SH2-520`): returns `true` only when `enabled`, `species` is
/// one of `nse`/`xoo`/`scu`/`mkn`, `is_dead == true`, `!is_downed` (never during the stomp-to-kill
/// window!), and `clip_finished_or_static == true`.
#[inline]
#[must_use]
pub const fn is_ragdoll_eligible(
    enabled: bool,
    species: EnemySpecies,
    is_dead: bool,
    is_downed: bool,
    clip_finished_or_static: bool,
) -> bool {
    enabled
        && RagdollRigSpec::for_enemy_species(species).is_some()
        && is_dead
        && !is_downed
        && clip_finished_or_static
}
