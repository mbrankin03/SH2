//! Bubble Head Nurse (`nse.mdl` `0x207` / `xoo.mdl` `0x20b`) ragdoll rig profile (`SH2-520`).

use super::super::types::{
    RagdollConeSpec, RagdollHingeSpec, RagdollParticleSpec, RagdollRigSpec, RagdollWeldSpec,
};
use super::{
    INV_M_EXTREMITY, INV_M_HEAD, INV_M_LIMB, INV_M_PELVIS, INV_M_SPINE, INV_M_THIGH,
    MAX_HINGE_BEND_RAD,
};

/// Standard split roots `b00` (upper spine) ↔ `b01` (lower pelvis/legs).
const NSE_PARTICLES: &[RagdollParticleSpec] = &[
    RagdollParticleSpec {
        bone: 1,
        parent_particle: 255,
        inv_mass: INV_M_PELVIS,
        radius_mm: 95.0,
    },
    RagdollParticleSpec {
        bone: 0,
        parent_particle: 0,
        inv_mass: INV_M_PELVIS,
        radius_mm: 95.0,
    },
    // Spine & head: b00 -> b02 -> b03 -> b07 -> b09 -> b14.
    RagdollParticleSpec {
        bone: 2,
        parent_particle: 1,
        inv_mass: INV_M_SPINE,
        radius_mm: 85.0,
    },
    RagdollParticleSpec {
        bone: 3,
        parent_particle: 2,
        inv_mass: INV_M_SPINE,
        radius_mm: 90.0,
    },
    RagdollParticleSpec {
        bone: 7,
        parent_particle: 3,
        inv_mass: INV_M_HEAD,
        radius_mm: 60.0,
    },
    RagdollParticleSpec {
        bone: 9,
        parent_particle: 4,
        inv_mass: INV_M_HEAD,
        radius_mm: 75.0,
    },
    RagdollParticleSpec {
        bone: 14,
        parent_particle: 5,
        inv_mass: INV_M_HEAD,
        radius_mm: 80.0,
    },
    // Left leg: b01 -> b04 -> b06 -> b12.
    RagdollParticleSpec {
        bone: 4,
        parent_particle: 0,
        inv_mass: INV_M_THIGH,
        radius_mm: 65.0,
    },
    RagdollParticleSpec {
        bone: 6,
        parent_particle: 7,
        inv_mass: INV_M_LIMB,
        radius_mm: 52.0,
    },
    RagdollParticleSpec {
        bone: 12,
        parent_particle: 8,
        inv_mass: INV_M_EXTREMITY,
        radius_mm: 48.0,
    },
    // Right leg: b01 -> b05 -> b08 -> b13.
    RagdollParticleSpec {
        bone: 5,
        parent_particle: 0,
        inv_mass: INV_M_THIGH,
        radius_mm: 65.0,
    },
    RagdollParticleSpec {
        bone: 8,
        parent_particle: 10,
        inv_mass: INV_M_LIMB,
        radius_mm: 52.0,
    },
    RagdollParticleSpec {
        bone: 13,
        parent_particle: 11,
        inv_mass: INV_M_EXTREMITY,
        radius_mm: 48.0,
    },
    // Left arm: b03 -> b10 -> b15 -> b17 -> b19 -> b21.
    RagdollParticleSpec {
        bone: 10,
        parent_particle: 3,
        inv_mass: INV_M_THIGH,
        radius_mm: 48.0,
    },
    RagdollParticleSpec {
        bone: 15,
        parent_particle: 13,
        inv_mass: INV_M_LIMB,
        radius_mm: 44.0,
    },
    RagdollParticleSpec {
        bone: 17,
        parent_particle: 14,
        inv_mass: INV_M_LIMB,
        radius_mm: 40.0,
    },
    RagdollParticleSpec {
        bone: 19,
        parent_particle: 15,
        inv_mass: INV_M_LIMB,
        radius_mm: 36.0,
    },
    RagdollParticleSpec {
        bone: 21,
        parent_particle: 16,
        inv_mass: INV_M_EXTREMITY,
        radius_mm: 34.0,
    },
    // Right arm: b03 -> b11 -> b16 -> b18 -> b20 -> b22 (`b24` pipe socket follows `b22` rigidly).
    RagdollParticleSpec {
        bone: 11,
        parent_particle: 3,
        inv_mass: INV_M_THIGH,
        radius_mm: 48.0,
    },
    RagdollParticleSpec {
        bone: 16,
        parent_particle: 18,
        inv_mass: INV_M_LIMB,
        radius_mm: 44.0,
    },
    RagdollParticleSpec {
        bone: 18,
        parent_particle: 19,
        inv_mass: INV_M_LIMB,
        radius_mm: 40.0,
    },
    RagdollParticleSpec {
        bone: 20,
        parent_particle: 20,
        inv_mass: INV_M_LIMB,
        radius_mm: 36.0,
    },
    RagdollParticleSpec {
        bone: 22,
        parent_particle: 21,
        inv_mass: INV_M_EXTREMITY,
        radius_mm: 34.0,
    },
];

const NSE_CONES: &[RagdollConeSpec] = &[
    RagdollConeSpec {
        ref_parent: 1,
        parent: 2,
        child: 3,
        max_swing_rad: 0.61,
    }, // ±35° spine
    RagdollConeSpec {
        ref_parent: 2,
        parent: 3,
        child: 4,
        max_swing_rad: 0.70,
    }, // ±40° neck
    RagdollConeSpec {
        ref_parent: 3,
        parent: 4,
        child: 5,
        max_swing_rad: 0.70,
    }, // ±40° head
    RagdollConeSpec {
        ref_parent: 0,
        parent: 7,
        child: 8,
        max_swing_rad: 1.22,
    }, // ±70° L hip
    RagdollConeSpec {
        ref_parent: 0,
        parent: 10,
        child: 11,
        max_swing_rad: 1.22,
    }, // ±70° R hip
    RagdollConeSpec {
        ref_parent: 3,
        parent: 13,
        child: 14,
        max_swing_rad: 1.31,
    }, // ±75° L shoulder
    RagdollConeSpec {
        ref_parent: 3,
        parent: 18,
        child: 19,
        max_swing_rad: 1.31,
    }, // ±75° R shoulder
];

const NSE_HINGES: &[RagdollHingeSpec] = &[
    RagdollHingeSpec {
        proximal: 7,
        joint: 8,
        distal: 9,
        side_l: 7,
        side_r: 10,
        bend_sign: -1.0,
        max_bend_rad: MAX_HINGE_BEND_RAD,
    }, // L knee (backward)
    RagdollHingeSpec {
        proximal: 10,
        joint: 11,
        distal: 12,
        side_l: 7,
        side_r: 10,
        bend_sign: -1.0,
        max_bend_rad: MAX_HINGE_BEND_RAD,
    }, // R knee (backward)
    RagdollHingeSpec {
        proximal: 14,
        joint: 15,
        distal: 16,
        side_l: 13,
        side_r: 18,
        bend_sign: 1.0,
        max_bend_rad: MAX_HINGE_BEND_RAD,
    }, // L elbow (forward)
    RagdollHingeSpec {
        proximal: 19,
        joint: 20,
        distal: 21,
        side_l: 13,
        side_r: 18,
        bend_sign: 1.0,
        max_bend_rad: MAX_HINGE_BEND_RAD,
    }, // R elbow (forward)
];

pub(super) const NSE_RIG: RagdollRigSpec = RagdollRigSpec {
    upper_root_bone: 0,
    lower_root_bone: 1,
    roots_swapped: false,
    vel_damping_per_substep: 0.992,
    particles: NSE_PARTICLES,
    root_weld: RagdollWeldSpec {
        lower_particle: 0,
        upper_particle: 1,
        spine_child_particle: 2,
        max_swing_rad: 0.61, // ±35° (`docs/13` §4.3)
    },
    cones: NSE_CONES,
    hinges: NSE_HINGES,
};
