//! SH2-128 1:1 Retail Combat Parity Golden-Vector & Binary Integration Tests.
//!
//! Verifies all 6 acceptance criteria of SH2-128 against `SLUS_202.28` (`docs/decomp/slus/Chacter/`)
//! and Retail PC `sh2pc.exe` (`0x00629000` / `0x006ec380`):
//! 1. Complete 72-entry Retail PC `sh2_attack_list` (+6 Born From a Wish ID shift).
//! 2. Missing weapons: Great Knife (19-22, multi-hit), Chainsaw (23-24, multi-hit),
//!    Hyper Spray (8-9, 5-ray cone + taper + shake recharge + color stun), Pipe Lunge (18),
//!    Maria Revolver (25-26), Maria Chinese Cleaver (28-30, multi-hit).
//! 3. Swept melee blade quad (`min_range..max_range`) & 10-pellet 3D cone Shotgun (30° half-angle).
//! 4. Weapon SFX IDs: Handgun `11028`, per-gun dry-fire `11030`/`11052`/`11049`.
//! 5. Guard/Block (`PlayerChectGuardSuccess`), Auto-Aim (`shBattleGetTargetEnemy` /
//!    `shBattleChangeTargetEnemy` / `PlayerCheckAimingToEnemy`), LOS-gated stomp (`600.0` mm).
//! 6. Grapple breakout parity (`PlayerCheckHuggingButton`: zero passive decay, no `SPEC_CREEPER`,
//!    Retail PC +6 strike/hug IDs, `6.0` DPS hold).

use glam::Vec3;
use sh2_core::combat::{
    aim_turn_toward_target, check_guard_success, cycle_auto_aim_target, find_near_deadly_target,
    generate_hyper_spray_rays, generate_shotgun_cone_rays, get_attack_spec, get_grapple_spec,
    hyper_spray_effective_range, is_guardable_attack, select_auto_aim_target, AttackDispatchKind,
    BestiaryId, CombatArena, CombatController, CombatHitbox, CombatMode, CombatRng, GuardState,
    HyperSprayColor, SweptBladeQuad, TargetCandidate, WeaponGrip, ATK_CHAINSAW_LIGHT,
    ATK_CHAINSAW_THRUST, ATK_GREAT_KNIFE_OVERHEAD_1, ATK_GREAT_KNIFE_SWING_1, ATK_HANDGUN,
    ATK_HUNTING_RIFLE, ATK_HYPER_SPRAY_1, ATK_MARIA_CLEAVER_COMBO, ATK_MARIA_CLEAVER_HEAVY,
    ATK_MARIA_CLEAVER_LIGHT, ATK_MARIA_REVOLVER_1, ATK_MARIA_REVOLVER_2, ATK_PIPE_LUNGE,
    ATK_SHOTGUN, AUTO_AIM_ANGLE_DIVISOR, AUTO_AIM_TURN_SPEED, HYPER_SPRAY_HALF_ANGLE_RAD,
    PS2_HURIHODOKI_TIMER, SE_HANDGUN_DRY_FIRE, SE_HANDGUN_SHOT, SE_HYPER_SPRAY_SHOT,
    SE_RIFLE_DRY_FIRE, SE_RIFLE_SHOT, SE_SHOTGUN_DRY_FIRE, SE_SHOTGUN_SHOT, SH2_ATTACK_LIST,
    SHOTGUN_CONE_HALF_ANGLE_RAD, SHOTGUN_PELLET_COUNT, SPEC_ABSTRACT_DADDY, SPEC_FLESH_LIPS,
    SPEC_MARY_BOSS, SPEC_MARY_MOTH_SWARM, SPEC_PYRAMID_HEAD, STOMP_TARGET_MAX_DIST_MM,
};
use std::f32::consts::{FRAC_PI_2, PI};
use std::path::Path;

mod attack_list_and_weapons;
mod geometry_guard_and_grapple;
