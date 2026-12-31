//! Lying Figure (`scu.mdl` `0x200`) & Mannequin (`mkn.mdl` `0x201`) swapped-root ragdoll profiles
//! (`SH2-520`; `b00` = lower pelvis/legs, `b01` = upper torso).

use super::super::types::{
    RagdollConeSpec, RagdollHingeSpec, RagdollParticleSpec, RagdollRigSpec, RagdollWeldSpec,
};
use super::{
    INV_M_EXTREMITY, INV_M_HEAD, INV_M_LIMB, INV_M_PELVIS, INV_M_SPINE, INV_M_THIGH,
    MAX_HINGE_BEND_RAD,
};

/// Lying Figure (`0x200`, `scu.mdl`): bound arm sleeves `b04`/`b05` follow `b01` rigidly so the
/// straightjacket mesh never tears (`docs/13` §4.3).
const SCU_PARTICLES: &[RagdollParticleSpec] = &[
    RagdollParticleSpec {
        bone: 0,
        parent_particle: 255,
        inv_mass: INV_M_PELVIS,
        radius_mm: 95.0,
    },
    RagdollParticleSpec {
        bone: 1,
        parent_particle: 0,
        inv_mass: INV_M_PELVIS,
        radius_mm: 95.0,
    },
    // Spine/head: b01 -> b02 -> b03 -> b08 -> b11 -> b18.
    RagdollParticleSpec {
        bone: 2,
        parent_particle: 1,
        inv_mass: INV_M_SPINE,
        radius_mm: 95.0,
    },
    RagdollParticleSpec {
        bone: 3,
        parent_particle: 2,
        inv_mass: INV_M_SPINE,
        radius_mm: 100.0,
    },
    RagdollParticleSpec {
        bone: 8,
        parent_particle: 3,
        inv_mass: INV_M_SPINE,
        radius_mm: 90.0,
    },
    RagdollParticleSpec {
        bone: 11,
        parent_particle: 4,
        inv_mass: INV_M_HEAD,
        radius_mm: 72.0,
    },
    RagdollParticleSpec {
        bone: 18,
        parent_particle: 5,
        inv_mass: INV_M_HEAD,
        radius_mm: 76.0,
    },
    // Right leg: b00 -> b06 -> b09 -> b12 -> b20 (`ScuRightFoot = 20`).
    RagdollParticleSpec {
        bone: 6,
        parent_particle: 0,
        inv_mass: INV_M_THIGH,
        radius_mm: 65.0,
    },
    RagdollParticleSpec {
        bone: 9,
        parent_particle: 7,
        inv_mass: INV_M_LIMB,
        radius_mm: 52.0,
    },
    RagdollParticleSpec {
        bone: 12,
        parent_particle: 8,
        inv_mass: INV_M_LIMB,
        radius_mm: 48.0,
    },
    RagdollParticleSpec {
        bone: 20,
        parent_particle: 9,
        inv_mass: INV_M_EXTREMITY,
        radius_mm: 44.0,
    },
    // Left leg: b00 -> b07 -> b10 -> b13 -> b21 (`ScuLeftFoot = 21`).
    RagdollParticleSpec {
        bone: 7,
        parent_particle: 0,
        inv_mass: INV_M_THIGH,
        radius_mm: 65.0,
    },
    RagdollParticleSpec {
        bone: 10,
        parent_particle: 11,
        inv_mass: INV_M_LIMB,
        radius_mm: 52.0,
    },
    RagdollParticleSpec {
        bone: 13,
        parent_particle: 12,
        inv_mass: INV_M_LIMB,
        radius_mm: 48.0,
    },
    RagdollParticleSpec {
        bone: 21,
        parent_particle: 13,
        inv_mass: INV_M_EXTREMITY,
        radius_mm: 44.0,
    },
];

const SCU_CONES: &[RagdollConeSpec] = &[
    RagdollConeSpec {
        ref_parent: 1,
        parent: 2,
        child: 3,
        max_swing_rad: 0.44,
    },
    RagdollConeSpec {
        ref_parent: 2,
        parent: 3,
        child: 4,
        max_swing_rad: 0.44,
    },
    RagdollConeSpec {
        ref_parent: 3,
        parent: 4,
        child: 5,
        max_swing_rad: 0.52,
    },
    RagdollConeSpec {
        ref_parent: 0,
        parent: 7,
        child: 8,
        max_swing_rad: 1.05,
    },
    RagdollConeSpec {
        ref_parent: 0,
        parent: 11,
        child: 12,
        max_swing_rad: 1.05,
    },
];

const SCU_HINGES: &[RagdollHingeSpec] = &[
    RagdollHingeSpec {
        proximal: 7,
        joint: 8,
        distal: 9,
        side_l: 11,
        side_r: 7,
        bend_sign: -1.0,
        max_bend_rad: MAX_HINGE_BEND_RAD,
    }, // R knee (b06->b09->b12)
    RagdollHingeSpec {
        proximal: 11,
        joint: 12,
        distal: 13,
        side_l: 11,
        side_r: 7,
        bend_sign: -1.0,
        max_bend_rad: MAX_HINGE_BEND_RAD,
    }, // L knee (b07->b10->b13)
];

/// Mannequin (`0x201`, `mkn.mdl`, 17 bones): every bone simulated with stiff damping.
const MKN_PARTICLES: &[RagdollParticleSpec] = &[
    RagdollParticleSpec {
        bone: 0,
        parent_particle: 255,
        inv_mass: INV_M_PELVIS,
        radius_mm: 90.0,
    },
    RagdollParticleSpec {
        bone: 1,
        parent_particle: 0,
        inv_mass: INV_M_PELVIS,
        radius_mm: 90.0,
    },
    // Upper torso + inverted upper legs: b01 -> b02 -> {b05 -> b09, b07 -> b11}.
    RagdollParticleSpec {
        bone: 2,
        parent_particle: 1,
        inv_mass: INV_M_SPINE,
        radius_mm: 85.0,
    },
    RagdollParticleSpec {
        bone: 5,
        parent_particle: 2,
        inv_mass: INV_M_THIGH,
        radius_mm: 60.0,
    },
    RagdollParticleSpec {
        bone: 9,
        parent_particle: 3,
        inv_mass: INV_M_LIMB,
        radius_mm: 52.0,
    },
    RagdollParticleSpec {
        bone: 7,
        parent_particle: 2,
        inv_mass: INV_M_THIGH,
        radius_mm: 60.0,
    },
    RagdollParticleSpec {
        bone: 11,
        parent_particle: 5,
        inv_mass: INV_M_LIMB,
        radius_mm: 52.0,
    },
    // Lower left leg: b00 -> b03 -> b06 -> b10 -> b13 -> b15.
    RagdollParticleSpec {
        bone: 3,
        parent_particle: 0,
        inv_mass: INV_M_THIGH,
        radius_mm: 62.0,
    },
    RagdollParticleSpec {
        bone: 6,
        parent_particle: 7,
        inv_mass: INV_M_LIMB,
        radius_mm: 54.0,
    },
    RagdollParticleSpec {
        bone: 10,
        parent_particle: 8,
        inv_mass: INV_M_LIMB,
        radius_mm: 48.0,
    },
    RagdollParticleSpec {
        bone: 13,
        parent_particle: 9,
        inv_mass: INV_M_LIMB,
        radius_mm: 44.0,
    },
    RagdollParticleSpec {
        bone: 15,
        parent_particle: 10,
        inv_mass: INV_M_EXTREMITY,
        radius_mm: 42.0,
    },
    // Lower right leg: b00 -> b04 -> b08 -> b12 -> b14 -> b16.
    RagdollParticleSpec {
        bone: 4,
        parent_particle: 0,
        inv_mass: INV_M_THIGH,
        radius_mm: 62.0,
    },
    RagdollParticleSpec {
        bone: 8,
        parent_particle: 12,
        inv_mass: INV_M_LIMB,
        radius_mm: 54.0,
    },
    RagdollParticleSpec {
        bone: 12,
        parent_particle: 13,
        inv_mass: INV_M_LIMB,
        radius_mm: 48.0,
    },
    RagdollParticleSpec {
        bone: 14,
        parent_particle: 14,
        inv_mass: INV_M_LIMB,
        radius_mm: 44.0,
    },
    RagdollParticleSpec {
        bone: 16,
        parent_particle: 15,
        inv_mass: INV_M_EXTREMITY,
        radius_mm: 42.0,
    },
];

const MKN_CONES: &[RagdollConeSpec] = &[
    RagdollConeSpec {
        ref_parent: 1,
        parent: 2,
        child: 3,
        max_swing_rad: 0.95,
    },
    RagdollConeSpec {
        ref_parent: 1,
        parent: 2,
        child: 5,
        max_swing_rad: 0.95,
    },
    RagdollConeSpec {
        ref_parent: 0,
        parent: 7,
        child: 8,
        max_swing_rad: 1.05,
    },
    RagdollConeSpec {
        ref_parent: 0,
        parent: 12,
        child: 13,
        max_swing_rad: 1.05,
    },
];

const MKN_HINGES: &[RagdollHingeSpec] = &[
    RagdollHingeSpec {
        proximal: 2,
        joint: 3,
        distal: 4,
        side_l: 3,
        side_r: 5,
        bend_sign: 1.0,
        max_bend_rad: MAX_HINGE_BEND_RAD,
    }, // Upper inverted L leg
    RagdollHingeSpec {
        proximal: 2,
        joint: 5,
        distal: 6,
        side_l: 3,
        side_r: 5,
        bend_sign: 1.0,
        max_bend_rad: MAX_HINGE_BEND_RAD,
    }, // Upper inverted R leg
    RagdollHingeSpec {
        proximal: 7,
        joint: 8,
        distal: 9,
        side_l: 7,
        side_r: 12,
        bend_sign: -1.0,
        max_bend_rad: MAX_HINGE_BEND_RAD,
    }, // Lower L knee
    RagdollHingeSpec {
        proximal: 12,
        joint: 13,
        distal: 14,
        side_l: 7,
        side_r: 12,
        bend_sign: -1.0,
        max_bend_rad: MAX_HINGE_BEND_RAD,
    }, // Lower R knee
];

pub(super) const SCU_RIG: RagdollRigSpec = RagdollRigSpec {
    upper_root_bone: 1,
    lower_root_bone: 0,
    roots_swapped: true,
    vel_damping_per_substep: 0.990,
    particles: SCU_PARTICLES,
    root_weld: RagdollWeldSpec {
        lower_particle: 0,
        upper_particle: 1,
        spine_child_particle: 2,
        max_swing_rad: 0.44,
    },
    cones: SCU_CONES,
    hinges: SCU_HINGES,
};

pub(super) const MKN_RIG: RagdollRigSpec = RagdollRigSpec {
    upper_root_bone: 1,
    lower_root_bone: 0,
    roots_swapped: true,
    vel_damping_per_substep: 0.985,
    particles: MKN_PARTICLES,
    root_weld: RagdollWeldSpec {
        lower_particle: 0,
        upper_particle: 1,
        spine_child_particle: 2,
        max_swing_rad: 0.44,
    },
    cones: MKN_CONES,
    hinges: MKN_HINGES,
};
