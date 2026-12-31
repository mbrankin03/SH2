//! Presentation-only post-pose physics & spatial contact helpers (`native-upgrade`, `SH2-514`).
//!
//! # Determinism & Layering Mandate (`AGENTS.md` §3.4)
//! Every subsystem in `sh2-core::presentation` is strictly opt-in (`native-upgrade`), hard-off in
//! `EnhancedPreset::Ps2Authentic` and `EnhancedPreset::Sh2ee`, zero-allocation/zero-cost when
//! disabled, and strictly read-only with respect to deterministic 60 Hz simulation state
//! (`EnemyActor`, `.cld` collision world, `Event_List`, and `sh2-replay` hashes).

pub mod contact_bvh;
pub mod corpse_settle;
pub mod hit_react;
pub mod ragdoll;

pub use contact_bvh::{
    needs_static_contact_bvh, parse_base_room_id_from_map_name, Aabb, BvhNode, BvhStats,
    ContactBvhConfig, ContactHit, StaticMapContactBvh, TriMeta, BVH_LEAF_MAX_TRIS,
    CONTACT_BVH_SAH_BINS, TRI_FLAG_NONE,
};
pub use corpse_settle::{
    is_corpse_settle_eligible, visibility_filter_fingerprint, CorpseAnchorSpec, CorpseSettleCache,
    CorpseSettleEntry, CORPSE_PROBE_DOWN_MM, CORPSE_PROBE_UP_MM, CORPSE_SETTLE_CONVERGE_EPS_MM,
    CORPSE_SETTLE_CONVERGE_EPS_RAD, CORPSE_SETTLE_SMOOTH_SPEED, MAX_CORPSE_HEIGHT_DELTA_MM,
    MAX_CORPSE_TILT_RAD,
};
pub use hit_react::{
    hit_react_joint_config, is_hit_react_eligible, weapon_impulse_scale, HitReactActorState,
    HitReactRigSpec, HitReactSystem, BASE_HIT_REACT_IMPULSE_RAD_PER_SEC, HIT_REACT_REF_AP,
    HIT_REACT_REF_SP, MAX_HIT_REACT_BONES, MAX_HIT_REACT_PITCH_RAD, MAX_HIT_REACT_SWAY_RAD,
    MAX_HIT_REACT_WEAPON_SCALE,
};
pub use ragdoll::{
    is_ragdoll_eligible, RagdollConeSpec, RagdollHingeSpec, RagdollInstance, RagdollParticleSpec,
    RagdollRigSpec, RagdollState, RagdollSystem, RagdollWeldSpec, RAGDOLL_CLD_PROBE_DOWN_MM,
    RAGDOLL_CLD_PROBE_UP_MM, RAGDOLL_FIXED_DT_SECS, RAGDOLL_GRAVITY_MM_S2,
    RAGDOLL_GROUND_FRICTION_KEEP, RAGDOLL_HARD_SLEEP_SECS, RAGDOLL_MAX_ACTIVE_DESKTOP,
    RAGDOLL_MAX_ACTIVE_LOW_RAM, RAGDOLL_MAX_CLD_BVH_DELTA_MM, RAGDOLL_MAX_PARTICLES,
    RAGDOLL_MAX_SPEED_MM_S, RAGDOLL_MAX_STEPS_PER_FRAME, RAGDOLL_SLEEP_SPEED_EPS_MM_S,
    RAGDOLL_SLEEP_TICKS, RAGDOLL_SUBSTEPS, RAGDOLL_TELEPORT_REINIT_MM,
};
