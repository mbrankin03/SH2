//! Deterministic parity and unit tests for SH2-178:
//! - `SpatialGrid`-accelerated raycasts (`check_hit_eyes`, `check_hit_eyes_only_*`,
//!   `check_ai_los`, `raycast_acoustic_occlusion`, `clamp_camera`) 1:1 parity against brute-force
//!   scans on retail `.cld` files (indoor, outdoor, merged multi-tile outdoor, `sector.disable`,
//!   multi-cell shapes, and boundary-grazing rays).
//! - `OutdoorTileStreamer` caching & `room_id_matches_outdoor_block` zero-alloc fast path.
//! - Stack-allocated `Copy` `EvPosShape::Polyline` (`2..=7` vertices).
//! - Stack top-3 `evaluate_character_lighting` tie-breaking parity.
//! - Stack top-20 combat targeting parity (`select_auto_aim_target`, `cycle_auto_aim_target`,
//!   `find_near_deadly_target`).
//! - `BloodEffectSystem` `VecDeque` FIFO eviction & empty room archive skipping.
//! - `MariaCompanionController` `VecDeque` trail & `*_into` scratch buffer helpers.

use std::path::{Path, PathBuf};

use glam::{Mat4, Vec3};
use sh2_assets::formats::cld::{
    parse_cld, FloorTriangle, HitPolyColumn, HitPolyPlane, WallSegment,
};
use sh2_core::ai::maria::MariaCompanionController;
use sh2_core::ai::sensory::check_hit_eyes as brute_ai_check_hit_eyes;
use sh2_core::campaign::{resolve_outdoor_area_block, room_id_matches_outdoor_block};
use sh2_core::collision::{
    cl_check_sub_line_to_plane, intersect_segment_bg_column, intersect_segment_xz,
    intersect_segment_xz_t, raycast_acoustic_occlusion as brute_acoustic_occlusion,
    should_skip_material_for_mode, CollisionWorld, EyeHitKind, EyeRayHit, EyeRayMode,
    RaycastFilter,
};
use sh2_core::combat::{
    cycle_auto_aim_target, find_near_deadly_target, select_auto_aim_target, TargetCandidate,
};
use sh2_core::config::OutdoorStreamingMode;
use sh2_core::effects::{
    BloodEffectSystem, BloodSystemConfig, FxRng, ImpactDescriptor, ImpactKind, ImpactSparkSystem,
    MAX_BLOOD_DROPS, MAX_BLOOD_STAINS,
};
use sh2_core::events::triggers::{decode_ev_pos_shape, event_check_look, EvPosShape};
use sh2_core::lighting::{
    evaluate_character_lighting, evaluate_lens_flares, evaluate_lens_flares_into, lookup_draw_env,
    CharacterLightCandidate, CharacterLightKind, LensFlareSource, LENS_FLARE_SPRITE_COUNT,
};
use sh2_core::types::event::{float_to_char2, EventShapeKind};
use sh2_core::world::{OutdoorArea, OutdoorTileStreamer};

fn retail_data_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data")
}

fn load_retail_cld(rel: &str) -> Option<CollisionWorld> {
    let path = retail_data_root().join(rel);
    if !path.exists() {
        return None;
    }
    let bytes = std::fs::read(&path).expect("read retail .cld");
    let cld = parse_cld(&bytes).expect("parse retail .cld");
    Some(CollisionWorld::from_cld(&cld))
}

mod spatial_grid_raycast;
mod streamer_and_allocations;
