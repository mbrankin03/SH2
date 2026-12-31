//! Core types, constants, and rig descriptors for clean-room XPBD corpse ragdoll settling
//! (`SH2-520`, `SH2-514` follow-up M5, `docs/13` §4.3 & §5.3).
//!
//! Zero external physics dependencies (`glam = "0.29"` only). Every constant without a direct
//! PS2/PC binary counterpart is explicitly marked `native-upgrade` or `math-derived` and gated
//! strictly behind `GameOptions::enable_corpse_ragdoll` (default `false` across all presets).

use glam::{Mat4, Quat, Vec3};

/// Maximum particle count per ragdoll rig (`nse`/`xoo` = 23, `scu` = 15, `mkn` = 17, `math-derived`).
pub const RAGDOLL_MAX_PARTICLES: usize = 24;

/// Fixed simulation timestep matching SH2's 60 Hz tick (`1 / 60 s`, `math-derived`).
pub const RAGDOLL_FIXED_DT_SECS: f32 = 1.0 / 60.0;

/// Maximum fixed 60 Hz catch-up steps executed per render frame (`4`, `native-upgrade`, `SH2-520`).
pub const RAGDOLL_MAX_STEPS_PER_FRAME: usize = 4;

/// XPBD substeps per 60 Hz tick (`h = 1 / 240 s`, `native-upgrade`, `docs/13` §5.3).
pub const RAGDOLL_SUBSTEPS: usize = 4;

/// Standard gravity in SH2 PS2 world mm/s² (`+Y` down, `9.80665 m/s²`, `math-derived`).
pub const RAGDOLL_GRAVITY_MM_S2: f32 = 9_806.65;

/// Linear speed threshold (`18 mm/s` = `1.8 cm/s`) below which a particle counts as settled
/// (`native-upgrade`, `SH2-520`).
pub const RAGDOLL_SLEEP_SPEED_EPS_MM_S: f32 = 18.0;

/// Consecutive low-velocity 60 Hz ticks before sleeping (`15 ticks = 0.25 s`, `docs/13` §5.3).
pub const RAGDOLL_SLEEP_TICKS: u16 = 15;

/// Hard maximum active simulation time before force-sleeping (`3.0 s`, `docs/13` §5.3).
pub const RAGDOLL_HARD_SLEEP_SECS: f32 = 3.0;

/// Maximum simultaneously awake ragdolls on desktop (`native-upgrade`, `docs/13` §5.3).
pub const RAGDOLL_MAX_ACTIVE_DESKTOP: usize = 8;

/// Maximum simultaneously awake ragdolls in `handheld_low_ram_mode` (`2–3`, `native-upgrade`, `docs/13` §7).
pub const RAGDOLL_MAX_ACTIVE_LOW_RAM: usize = 3;

/// Maximum allowed actor root teleport before re-initializing a cached ragdoll (`50 mm`,
/// `native-upgrade`, `SH2-520`).
pub const RAGDOLL_TELEPORT_REINIT_MM: f32 = 50.0;

/// Safety upward probe offset for `.cld` floor clamping (`250 mm`, `PlayerCheckFootLine` `0x001078f0`).
pub const RAGDOLL_CLD_PROBE_UP_MM: f32 = 250.0;

/// Safety downward probe offset for `.cld` floor clamping (`750 mm`, `PlayerCheckFootLine` `0x001078f0`).
pub const RAGDOLL_CLD_PROBE_DOWN_MM: f32 = 750.0;

/// Maximum distance a BVH surface hit can deviate from the coarse `.cld` floor clamp (`250 mm`,
/// `PlayerSetHeight` `0x00107aa0`).
pub const RAGDOLL_MAX_CLD_BVH_DELTA_MM: f32 = 250.0;

/// Tangential velocity retained **once per 60 Hz tick** on ground contact (`0.78`,
/// `native-upgrade`, `SH2-520`) so corpses slide and drape naturally across stairs before settling
/// rather than gluing immediately (`0.35^4 = 0.015`).
pub const RAGDOLL_GROUND_FRICTION_KEEP: f32 = 0.78;

/// Maximum particle linear speed in mm/s (`2.5 m/s`, `native-upgrade`, `SH2-520`) preventing
/// explosive rebound impulses after resolving deep initial contact overlaps.
pub const RAGDOLL_MAX_SPEED_MM_S: f32 = 2_500.0;

/// Lifecycle state of a single presentation-only corpse ragdoll (`docs/13` §5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RagdollState {
    /// Not yet active (alive, downed stomp window, or ineligible).
    Dormant,
    /// Actively integrating XPBD substeps against `StaticMapContactBvh` and `.cld`.
    Active,
    /// Frozen at final settled pose (`0.00 ms` CPU, cached local pose matrices).
    Sleeping,
}

/// One simulated skeletal particle bound to a retail `.mdl` bone index.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RagdollParticleSpec {
    /// Retail `.mdl` bone index represented by this particle.
    pub bone: u8,
    /// Parent particle index (`255` for the primary pelvis root `particle 0`).
    pub parent_particle: u8,
    /// Inverse mass weight (`1.0 / mass`; unitless relative ratio from `docs/13` §4.3).
    pub inv_mass: f32,
    /// Collision sphere radius in PS2 mm (`native-upgrade`, `SH2-520`).
    pub radius_mm: f32,
}

/// Synthetic zero-length pelvis-to-spine weld uniting split root pairs `[0, 1]` (`docs/13` §4.2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RagdollWeldSpec {
    /// Lower-body root particle index (always `0`).
    pub lower_particle: u8,
    /// Upper-body root particle index (always `1`).
    pub upper_particle: u8,
    /// First spine particle attached to `upper_particle` (`b02`, particle `2` on all 4 rigs).
    pub spine_child_particle: u8,
    /// Maximum waist swing angle between upper spine and pelvis frame (`rad`, `docs/13` §4.3).
    pub max_swing_rad: f32,
}

/// Swing-cone limit constraining segment `(parent -> child)` around its anatomical rest direction
/// relative to `ref_parent -> parent` (`native-upgrade`, `SH2-520`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RagdollConeSpec {
    /// Reference grandparent particle index (`255` uses world-init axis).
    pub ref_parent: u8,
    /// Joint anchor particle index.
    pub parent: u8,
    /// Distal child particle index.
    pub child: u8,
    /// Maximum cone half-angle in radians (`native-upgrade`).
    pub max_swing_rad: f32,
}

/// Directional anatomical hinge limit clamping flexion to `[0°, max_bend_rad]` (`0°..135°`,
/// no backward hyperextension, `docs/13` §4.3).
///
/// Flexion direction is computed live as `((pos[side_r] - pos[side_l]) × u) * bend_sign`, so the
/// constraint stays immune to standing/prone/supine/yawed poses and left/right mirroring.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RagdollHingeSpec {
    /// Proximal segment start particle (hip / shoulder).
    pub proximal: u8,
    /// Hinge vertex particle (knee / elbow).
    pub joint: u8,
    /// Distal segment end particle (ankle / wrist).
    pub distal: u8,
    /// Left lateral reference particle defining the actor's right axis (`hip_L` / `shoulder_L`).
    pub side_l: u8,
    /// Right lateral reference particle defining the actor's right axis (`hip_R` / `shoulder_R`).
    pub side_r: u8,
    /// Sign selecting flexion hemisphere: `-1.0` for knees (backward), `+1.0` for elbows (forward).
    pub bend_sign: f32,
    /// Maximum anatomical bend angle from straight line in radians (`3π/4 = 135°`).
    pub max_bend_rad: f32,
}

/// Per-species clean-room XPBD ragdoll rig descriptor (`nse`, `xoo`, `scu`, `mkn` only).
#[derive(Debug, Clone, Copy)]
pub struct RagdollRigSpec {
    /// Retail `b00` vs `b01` spine root (`0` on `nse`/`xoo`, `1` on swapped `scu`/`mkn`).
    pub upper_root_bone: u8,
    /// Retail `b00` vs `b01` pelvis/leg root (`1` on `nse`/`xoo`, `0` on swapped `scu`/`mkn`).
    pub lower_root_bone: u8,
    /// `true` on `scu.mdl` (`0x200`) and `mkn.mdl` (`0x201`) where roots are swapped vs `nse`/`xoo`.
    pub roots_swapped: bool,
    /// Substep linear velocity retention (`0.985..0.996`; lower = stiffer joints, `native-upgrade`).
    pub vel_damping_per_substep: f32,
    /// Simulated bone particles (index `0` = lower root, index `1` = upper root).
    pub particles: &'static [RagdollParticleSpec],
    /// Synthetic zero-length weld uniting split root particles `0` and `1`.
    pub root_weld: RagdollWeldSpec,
    /// Per-segment swing-cone angular limits.
    pub cones: &'static [RagdollConeSpec],
    /// Knee/elbow anatomical flexion limits.
    pub hinges: &'static [RagdollHingeSpec],
}

/// Live presentation-only state for one ragdoll corpse instance.
#[derive(Debug, Clone)]
pub struct RagdollInstance {
    /// Current lifecycle state (`Active` or `Sleeping`).
    pub state: RagdollState,
    /// Monotonic activation order for oldest-awake force-sleep eviction.
    pub activation_order: u64,
    /// Particle world positions in SH2 mm (`+Y` down).
    pub positions: [Vec3; RAGDOLL_MAX_PARTICLES],
    /// Particle previous substep world positions in SH2 mm.
    pub prev_positions: [Vec3; RAGDOLL_MAX_PARTICLES],
    /// Particle world velocities in mm/s.
    pub velocities: [Vec3; RAGDOLL_MAX_PARTICLES],
    /// Exact structural bone rest lengths captured from the unmodified `DEAD` pose (`mm`).
    pub rest_lengths: [f32; RAGDOLL_MAX_PARTICLES],
    /// Unit world direction from each particle's parent to this particle at initialization.
    pub rest_parent_dirs: [Vec3; RAGDOLL_MAX_PARTICLES],
    /// Initial world-space quaternion for every bone in the `.mdl` skeleton.
    pub initial_bone_quats: Vec<Quat>,
    /// Initial local-space child-to-parent rigid transform (`parent_init^-1 * child_init`).
    pub initial_bone_rel_mats: Vec<Mat4>,
    /// Primary child particle index used to derive bone orientation (`255` = leaf).
    pub orient_child_particle: [u8; RAGDOLL_MAX_PARTICLES],
    /// Secondary child particle index for orthonormal 2-child hub bases (pelvis/chest, `255` = none).
    pub orient_sec_child_particle: [u8; RAGDOLL_MAX_PARTICLES],
    /// Unit world vector from particle bone to primary orientation child at initialization.
    pub rest_orient_dirs: [Vec3; RAGDOLL_MAX_PARTICLES],
    /// Unit world secondary axis vector for 2-child hubs at initialization.
    pub rest_orient_sec_dirs: [Vec3; RAGDOLL_MAX_PARTICLES],
    /// Rest unit direction of `spine_child_particle` relative to pelvis orthonormal basis.
    pub rest_waist_local_dir: Vec3,
    /// Precomputed mapping from `.mdl` bone index -> particle index (`255` = rigid follower).
    pub bone_to_particle: Vec<u8>,
    /// Number of active particles in this instance (`rig.particles.len()`).
    pub particle_count: usize,
    /// Fixed `1/60 s` step accumulator (`s`) keeping 30/60/120 Hz simulation rates identical.
    pub step_accum_secs: f32,
    /// Total accumulated active simulation time (`s`, hard cap `3.0 s`).
    pub elapsed_secs: f32,
    /// Consecutive 60 Hz ticks below `RAGDOLL_SLEEP_SPEED_EPS_MM_S`.
    pub low_vel_ticks: u16,
    /// Total XPBD substeps executed for diagnostics and unit tests.
    pub substep_count: u32,
    /// Last `MapPartVisibilityFilter` fingerprint observed while active/settled.
    pub filter_fingerprint: u64,
    /// Whether a [`super::StaticMapContactBvh`] was present at initialization (mid-room rebuild guard).
    pub had_bvh: bool,
    /// Actor root XYZ (`mm`) at initialization for teleport invalidation.
    pub actor_pos_mm: [f32; 3],
    /// Actor yaw (`rad`) at initialization.
    pub actor_yaw: f32,
    /// Last reconstructed row-major local pose matrices (`0.00 ms` replay when `Sleeping`).
    pub cached_pose_local: Vec<[[f32; 4]; 4]>,
    /// Maximum weld separation observed across all solver steps (`mm`, invariant test metric).
    pub max_weld_error_mm: f32,
    /// Peak particle speed from the last completed tick (`mm/s`).
    pub last_max_speed_mm_s: f32,
}
