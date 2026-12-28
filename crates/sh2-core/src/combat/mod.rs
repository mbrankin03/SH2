//! Authentic Silent Hill 2 combat and weapon mechanics (PS2/PC 1:1 parity).
//!
//! # Parity & Ground Truth References
//! - **`SLUS_202.28` (`docs/decomp/slus/Chacter/`):**
//!   - `sh_character_battle.c`: `shBattleAttackByHumanGunshotTypeA` (`0x00120cf0`),
//!     `shBattleAttackByHumanGunshotTypeB` (`0x00120f30`), `shBattleAttackByHumanFightType` (`0x00121370`),
//!     `shGetHumanAttackSprayPos` (`0x00121630`), `shBattleAttackByHumanFog` (`0x00121a40`),
//!     `shBattleAttackByHumanFinish` (`0x00121f40`), `shBattleExecAttackQueue` (`0x00123760`).
//!   - `sh_character_status.c`: `shBattleGetTargetEnemy` (`0x00124390`),
//!     `shBattleChangeTargetEnemy` (`0x001244d0`), `shBattleGetNearDeadlyTargetEnemy` (`0x00124800`).
//!   - `m3_play.c`: `PlayerCheckHuggingAttack` (`0x00110070`), `PlayerChectGuardSuccess` (`0x001101d0`),
//!     `PlayerRequestAttack` (`0x00110530`).
//!   - `m3_play_common.c`: `PlayerCheckHuggingButton` (`0x0021c360`), `PlayerCheckAimingToEnemy` (`0x0021c7a0`),
//!     `PlayerCheckAttack` (`0x0021c920`), `upper_attack` (`0x0021ef50`).
//! - **`sh2pc.exe` Director's Cut (`docs/decomp/sh2pc/`):**
//!   - `0x00629000` / `0x006ec380`: Complete 72-entry `sh2_attack_list` (with +6 Born From a Wish shift).
//!   - `0x005340b0` (`PlayerCheckHuggingAttack`), `0x00534210` (`PlayerChectGuardSuccess`),
//!     `0x005343a0` (`PlayerRequestAttack`), `0x00543bc0` (Shotgun), `0x00543ec0` (Melee multi-hit).

pub mod arena;
pub mod attack_list;
pub mod combo_gate;
pub mod controller;
pub mod debug_hitboxes;
pub mod enemy_attack;
pub mod enemy_attack_origin;
pub mod grapple;
pub mod hitboxes;
pub mod targeting;
pub mod weapon_ray;

pub use arena::CombatArena;
pub use attack_list::{
    get_attack_spec, is_continuous_weapon_sfx, resolve_enemy_hit_sfx,
    resolve_player_damage_impact_sfx, AttackDispatchKind, AttackSpec, DelayedHitSoundEntry,
    EnemyHitSoundQueue, HyperSprayColor, PlayerHandPoseState, WeaponGrip, ATK_CHAINSAW_LIGHT,
    ATK_CHAINSAW_THRUST, ATK_GREAT_KNIFE_OVERHEAD_1, ATK_GREAT_KNIFE_OVERHEAD_2,
    ATK_GREAT_KNIFE_SWING_1, ATK_GREAT_KNIFE_SWING_2, ATK_HANDGUN, ATK_HANDGUN_STANDING,
    ATK_HUNTING_RIFLE, ATK_HYPER_SPRAY_1, ATK_HYPER_SPRAY_2, ATK_KICKS, ATK_MARIA_CLEAVER_COMBO,
    ATK_MARIA_CLEAVER_HEAVY, ATK_MARIA_CLEAVER_LIGHT, ATK_MARIA_REVOLVER_1, ATK_MARIA_REVOLVER_2,
    ATK_PIPE_COMBO, ATK_PIPE_LUNGE, ATK_PIPE_OVERHEAD, ATK_PIPE_SWING, ATK_PLANK_COMBO,
    ATK_PLANK_HEAVY, ATK_PLANK_LIGHT, ATK_SHOTGUN, ATK_STOMPS, ENEMY_HIT_SOUND_QUEUE_CAPACITY,
    FIREARM_HIT_SFX_DELAY_SECS, QUICK_KICK_SFX_FRAME, SE_CHAINSAW_ATTACK, SE_CHAINSAW_ATTACK_REV,
    SE_CHAINSAW_ENEMY_HIT, SE_CHAINSAW_IDLE_START, SE_CHAINSAW_WALL_HIT, SE_CLEAVER_WALL_HIT,
    SE_EDDIE_MEAT_HIT, SE_FIREARM_RELOAD, SE_GREAT_KNIFE_WALL_HIT, SE_GUARD_RECOIL_IMPACT,
    SE_GUARD_RECOIL_VOCAL, SE_HANDGUN_DRY_FIRE, SE_HANDGUN_SHOT, SE_HYPER_SPRAY_SHOT,
    SE_KICK_STOMP_GRUNT, SE_KICK_STOMP_GRUNT_VOLUME, SE_MELEE_SWISH, SE_PIPE_WALL_HIT,
    SE_PLANK_SWING, SE_PLANK_WALL_HIT, SE_RIFLE_DRY_FIRE, SE_RIFLE_SHOT, SE_SHOTGUN_DRY_FIRE,
    SE_SHOTGUN_SHOT, SE_STOMP_ENEMY_HIT, SH2_ATTACK_LIST, TWO_FOOTED_STOMP_SFX_FRAME,
};
pub use combo_gate::{request_next_attack_is_ok, resolve_combat_clip_timing};
pub use controller::{
    CombatController, CombatInputSnapshot, CombatMode, ContinuousWeaponSfxState, HurtRecoilState,
    FIRE_WALL_RECOIL_DURATION_SECS, FIRE_WALL_RECOIL_SPEED_MM_S, HOLD_TIMER_THRESHOLD,
    PS2_PRESSURE_HEAVY_THRESHOLD,
};
pub use debug_hitboxes::{
    CombatDebugSegment, CombatDebugSegmentKind, COMBAT_DEBUG_SEGMENT_CAPACITY,
    DEFAULT_COMBAT_DEBUG_SEGMENT_TTL_SECS,
};
pub use enemy_attack::{
    dispatch_enemy_attack, dispatch_enemy_attack_ex, enemy_fog_range_at_frame,
    select_enemy_dispatcher, EnemyAttackDispatcher, EnemyAttackGuardInput, EnemyAttackOutcome,
    EnemyAttackWork, GUARD_CHIP_DAMAGE_SCALE, PH_OVERHEAD_CHOP_ATTACK_ID,
};
pub use enemy_attack_origin::{
    compute_enemy_attack_start_pos, compute_scu_fog_ray_origin, enemy_attack_bone_spec,
    EnemyAttackBoneSpec, EnemyAttackRayOrigin, BOS_MOTH_SWARM_Y_OFFSET_MM,
    SCU_FOG_ORIGIN_Y_OFFSET_MM, SCU_FOG_SPREAD_RAD,
};
pub use grapple::{
    compute_creature_grapple_transform, compute_grapple_coupling, get_grapple_spec, BestiaryId,
    GrappleAnchor, GrappleFacingMode, GrapplePhase, GrappleSession, GrappleSpec, PS2_HUGGING_POS,
    PS2_HURIHODOKI_TIMER, SPEC_ABSTRACT_DADDY, SPEC_FLESH_LIPS, SPEC_MARY_BOSS,
    SPEC_MARY_MOTH_SWARM, SPEC_PYRAMID_HEAD,
};
pub use hitboxes::{
    generate_hyper_spray_rays, generate_shotgun_cone_rays, hyper_spray_effective_range,
    CombatHitbox, CombatRng, SweptBladeQuad, HYPER_SPRAY_HALF_ANGLE_RAD,
    HYPER_SPRAY_INITIAL_SHAKES, HYPER_SPRAY_MAX_CHARGE_SECS, HYPER_SPRAY_STEP_MM,
    HYPER_SPRAY_TAPER_THRESHOLD_SECS, SHOTGUN_CONE_HALF_ANGLE_RAD, SHOTGUN_PELLET_COUNT,
};
pub use targeting::{
    aim_turn_toward_target, check_guard_success, cycle_auto_aim_target, find_near_deadly_target,
    is_guardable_attack, select_auto_aim_target, wrap_angle_pi, GuardState, TargetCandidate,
    AUTO_AIM_ANGLE_DIVISOR, AUTO_AIM_TURN_SPEED, GUARD_MIN_FACING_DELTA_RAD, MAX_TARGET_SLOTS,
    STOMP_TARGET_MAX_DIST_MM,
};
pub use weapon_ray::{
    generate_sword_sweep_rays, james_foot_ray, james_weapon_end_ray, james_weapon_start_ray,
    weapon_local_dir_890, PlayerCombatBonePose, CLSW_PERC, FALLBACK_WEAPON_CHEST_Y_OFFSET_MM,
    FALLBACK_WEAPON_FORWARD_OFFSET_MM, JAMES_KICK_BONE_INDEX, JAMES_KICK_LOCAL_DIR,
    JAMES_TRAMP_BONE_INDEX, JAMES_TRAMP_LOCAL_DIR,
};

#[cfg(test)]
mod tests;
