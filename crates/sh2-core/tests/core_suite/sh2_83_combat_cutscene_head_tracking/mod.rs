//! Golden-vector and retail-asset integration tests for SH2-83:
//! - Pressure-sensitive combat (`0xC0 < pressure`), SH2:EE `HoldToStomp` / `SwapLightHeavyAttack` (`200 ms`),
//!   running light-attack override, and Native zero-latency split bindings / `R2` analog trigger thresholds.
//! - `CutsceneUnequip` (`RemoveWeaponFromCutscene.cpp` + `PlayerCheckModelParts` `0x001098d0`).
//! - Procedural head/neck bone tracking (`PlayerCheckNeckAngle` `0x00108e10`, `FUN_005424a0` / `FUN_005426b0`)
//!   and `TeddyBearLookFix` (`0x0727`, flag `0xAA`).

use glam::Vec3;
use sh2_assets::formats::anm::mat4_mul;
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::animation::{
    enemy_look_target_y_offset_mm, select_head_look_target, select_head_look_target_with_los,
    HeadLookTracker, LookTargetCandidate, LookTargetKind, PlayerLookContext, PlayerSearchArea,
    DEFAULT_LOOK_SEARCH_RADIUS_MM, JAMES_HEAD_BONE_INDEX, JAMES_NECK_BONE_INDEX,
    MARIA_HEAD_BONE_INDEX, MARIA_NECK_BONE_INDEX, NECK_CRANIAL_SHARE, NECK_PITCH_MAX_RAD,
    NECK_PITCH_MIN_RAD, NECK_UPPER_SPINE_SHARE, NECK_YAW_MAX_RAD, NECK_YAW_MIN_RAD,
};
use sh2_core::campaign::resolve_stage_manifest;
use sh2_core::combat::{
    CombatController, CombatInputSnapshot, CombatMode, WeaponGrip, ATK_CHAINSAW_LIGHT,
    ATK_CHAINSAW_THRUST, ATK_GREAT_KNIFE_OVERHEAD_1, ATK_GREAT_KNIFE_SWING_1, ATK_KICKS,
    ATK_MARIA_CLEAVER_HEAVY, ATK_MARIA_CLEAVER_LIGHT, ATK_PIPE_LUNGE, ATK_PIPE_OVERHEAD,
    ATK_PLANK_HEAVY, ATK_PLANK_LIGHT, ATK_STOMPS, PS2_PRESSURE_HEAVY_THRESHOLD,
};
use sh2_core::config::{
    ActionDifficulty, AppConfig, CombatInputMode, EnhancedPreset, PS2_HEAVY_PRESSURE_THRESHOLD_NORM,
};
use sh2_core::cutscene::{
    effective_right_hand_pose, should_unequip_weapon_in_cutscene, JAMES_EMPTY_RIGHT_HAND_POSE,
};
use sh2_core::events::{EventFlags, ACT1_FLAG_TEDDY_BEAR_NEEDLE_TAKEN, ACT1_PROP_KIND_TEDDY_BEAR};
use sh2_core::modern_camera::CharacterHeadRigSpec;
use sh2_core::world::resolve_active_room_pickups;

mod head_tracking_and_search;
mod pressure_and_poses;
