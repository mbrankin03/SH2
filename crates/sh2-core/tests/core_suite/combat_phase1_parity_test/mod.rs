//! Deterministic Phase 1 Player Combat, Hitboxes, Timing, Combo Gating, Auto-Aim & Input Parity Tests.
//!
//! Verifies 1:1 parity against `SLUS_202.28` (`docs/decomp/slus/`) and `sh2pc.exe` (`docs/decomp/sh2pc/`):
//! - P-C1: Gamepad rising-edge `action_triggered` vs held `action_pressed`.
//! - P-C2 / P-L2: Animated weapon bone rays (`shGetJamesWeaponPos`), 5-ray `clswPerc` sweep,
//!   early `prev_blade_tip` seeding before `first_hit_frame`, and no miss-lockout on Plank/Pipe.
//! - P-C3 / P-H2: Elevated-floor (`y = -3400.0`) Kick/Stomp hit & Plank/Cleaver stomp eligibility.
//! - P-C4: Runtime auto-aim target lock & yaw turning (`PlayerCheckAimingToEnemy`).
//! - P-C5 / P-H1: Authentic `_AnimeInfo` clip speed/duration & `shBattleRequestNextAttackIsOk`
//!   (`0x001231a0` / `0x00544e70`) combo gating.
//! - P-H3 / P-H5: Exact 3D capped-cylinder raycast (`clCheckSubLineToColumnPlus` `0x00131a10`),
//!   `.cld` wall occlusion, and Hunting Rifle piercing (`kind == 7`, `clCheckHitGunWeaponThrust`).
//! - P-H4: Wall & standing-enemy melee rebound (`CombatMode::Rebound`).
//! - P-M1 / P-M2: Hard Steel Pipe running override (`0x005343a0`), Great Knife `shoulder_side`
//!   (`19/20`, `21/22`), Handgun `ID 1` vs `ID 2` & discharge on `first_hit_frame`.

use glam::Vec3;
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::animation::{
    melee_rebound_clip_for, resolve_rebound_clip_from_impact, ChainsawClips, GreatKnifeClips,
    SteelPipeClips, WoodenPlankClips,
};
use sh2_core::collision::{CollisionWorld, DynamicWall};
use sh2_core::combat::{
    request_next_attack_is_ok, resolve_combat_clip_timing, CombatArena, CombatController,
    CombatHitbox, CombatInputSnapshot, CombatMode, PlayerCombatBonePose, WeaponGrip,
    ATK_CHAINSAW_LIGHT, ATK_CHAINSAW_THRUST, ATK_GREAT_KNIFE_OVERHEAD_1,
    ATK_GREAT_KNIFE_OVERHEAD_2, ATK_GREAT_KNIFE_SWING_1, ATK_GREAT_KNIFE_SWING_2, ATK_HANDGUN,
    ATK_HANDGUN_STANDING, ATK_HUNTING_RIFLE, ATK_HYPER_SPRAY_1, ATK_MARIA_CLEAVER_HEAVY,
    ATK_MARIA_CLEAVER_LIGHT, ATK_PIPE_LUNGE, ATK_PIPE_OVERHEAD, ATK_PIPE_SWING, ATK_PLANK_COMBO,
    ATK_PLANK_HEAVY, ATK_PLANK_LIGHT, ATK_SHOTGUN, SE_PLANK_WALL_HIT,
};
use sh2_core::{ControllerConfig, GamepadSnapshot, InputManager};

mod attacks_and_sweeps;
mod raycast_rebound_and_aim;
