//! Presentation-only post-pose physics & spatial contact helpers (`native-upgrade`, `SH2-514`).
//!
//! # Determinism & Layering Mandate (`AGENTS.md` §3.4)
//! Every subsystem in `sh2-core::presentation` is strictly opt-in (`native-upgrade`), hard-off in
//! `EnhancedPreset::Ps2Authentic` and `EnhancedPreset::Sh2ee`, zero-allocation/zero-cost when
//! disabled, and strictly read-only with respect to deterministic 60 Hz simulation state
//! (`EnemyActor`, `.cld` collision world, `Event_List`, and `sh2-replay` hashes).

pub mod contact_bvh;
pub mod corpse_settle;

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
