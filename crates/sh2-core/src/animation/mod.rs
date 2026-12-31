//! Character animation state machine (Locomotion, Combat, Actions) and skeletal track evaluation.
//!
//! # Architecture & Submodules
//! - [`clip`]: Core types (`AnimationClip`, `AnimationStateKind`, `BlendMode`, `FrameCursor`, `BlendedFrameCursor`).
//! - [`controller`]: Runtime state machine (`CharacterAnimationController`) with PS2/PC Mode 2/4/6/10 blend timing.
//! - [`tables`]: Authentic PS2/PC `_AnimeInfo` tables (`JamesBasicClips`, `JamesStageClips`, `MariaLocomotionClips`).
//! - [`gait_sync`]: Pure locomotion-to-animation synchronization (`LocomotionAnimationSync`, `LocomotionAnimCommand`,
//!   Mode 10 gait phase preservation across 24-frame stride cycles).

pub mod clip;
pub mod controller;
pub mod foot_ik;
pub mod gait_sync;
pub mod head_tracking;
pub mod split_body;
pub mod tables;
pub mod weapon_tables;

pub use clip::{
    ps2_speed_to_fps, AnimationClip, AnimationStateKind, BlendMode, BlendedFrameCursor,
    FrameCursor, PlayerEventAnimState, MODE10_GAIT_SYNC_BLEND_DURATION_SECS,
    MODE4_POSE_BLEND_DURATION_SECS, PS2_BASE_FPS, PS2_SPEED_UNIT_30FPS, PS2_VBLANK_HZ,
};
pub use controller::CharacterAnimationController;
pub use foot_ik::{
    clamped_normal_alignment, is_enemy_foot_ik_active, model_to_world_pos, probe_foot_ground,
    probe_foot_ground_hybrid, solve_two_bone_ik_angles, world_to_model_dir, FootGroundSample,
    FootIkRigSpec, FootIkSolver, LegChainSpec, FOOT_IK_SMOOTH_SPEED, FOOT_PROBE_DOWN_MM,
    FOOT_PROBE_UP_MM, MAX_ANKLE_TILT_RAD, MAX_FOOT_IK_STEP_MM,
};
pub use gait_sync::{
    LocomotionAnimCommand, LocomotionAnimationSync, BASE_SPOT_TURN_RAD_PER_SEC,
    MAX_BACK_LINEAR_SPEED, MAX_WALK_LINEAR_SPEED,
};
pub use head_tracking::{
    arm_pitch_bones_for_weapon, compute_desired_arm_pitch, compute_desired_neck_angles,
    compute_search_view_neck_angles, enemy_look_target_y_offset_mm, select_head_look_target,
    select_head_look_target_with_los, BothArmsPitchTracker, HeadLookTracker, LookTargetCandidate,
    LookTargetKind, PlayerLookContext, PlayerSearchArea, ARM_PITCH_BONES_WEAPON1,
    ARM_PITCH_BONES_WEAPON3, ARM_PITCH_BONES_WEAPON9, ARM_PITCH_CLAMP_DEFAULT_RAD,
    ARM_PITCH_CLAMP_WEAPON3_RAD, ARM_PITCH_SHOULDER_Y_OFFSET_MM, ARM_PITCH_SLEW_SPEED_PC,
    ARM_PITCH_SLEW_SPEED_PS2, DEFAULT_LOOK_SEARCH_RADIUS_MM, JAMES_HEAD_BONE_INDEX,
    JAMES_NECK_BONE_INDEX, LOOK_ITEM_MAX_DY_MM, LOOK_ITEM_MIN_DY_MM, MARIA_HEAD_BONE_INDEX,
    MARIA_NECK_BONE_INDEX, MAX_LOOK_TARGET_CANDIDATES, NECK_CRANIAL_SHARE, NECK_PITCH_MAX_RAD,
    NECK_PITCH_MIN_RAD, NECK_TURN_SPEED, NECK_UPPER_SPINE_SHARE, NECK_YAW_MAX_RAD,
    NECK_YAW_MIN_RAD, PLAYER_BODY_CENTER_Y_OFFSET_MM, PLAYER_FEEL_OFFSET_TABLE,
    PLAYER_FEEL_RADIUS_TABLE, PLAYER_HIT_COLUMN_BOTTOM_Y_OFFSET_MM,
    PLAYER_HIT_COLUMN_TOP_Y_OFFSET_MM, PLAYER_LOOK_OFFSET_TABLE, PLAYER_LOOK_RADIUS_TABLE,
    SEARCH_AREA_UNIT_MM,
};
pub use split_body::{
    combat_mode_uses_split_body, is_james_lower_body_bone, JAMES_LOWER_BODY_BONES,
    JAMES_SKELETON_BONE_COUNT, JAMES_UPPER_BODY_BONES,
};
pub use tables::{
    CharacterLocomotionClips, JamesBasicClips, JamesStageClips, MariaLocomotionClips,
};
pub use weapon_tables::{
    james_weapon_anm_rel_path, james_weapon_asset_spec, maria_weapon_anm_rel_path,
    maria_weapon_asset_spec, melee_rebound_clip_for, player_weapon_asset_spec,
    resolve_player_combat_anim, resolve_rebound_clip_from_impact, stage_james_gameplay_model_path,
    ChainsawClips, GreatKnifeClips, HandgunClips, HuntingRifleClips, HyperSprayClips,
    PlayerCombatAnimCommand, ShotgunClips, SteelPipeClips, WeaponAssetSpec, WoodenPlankClips,
    JAMES_WEAPON_ASSET_SPECS, MARIA_WEAPON_ASSET_SPECS, MODE6_WEAPON_BLEND_DURATION_SECS,
};

#[cfg(test)]
mod tests;
