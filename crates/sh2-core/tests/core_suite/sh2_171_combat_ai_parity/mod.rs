//! Deterministic golden-vector & integration tests for SH2-171:
//! - Exact retail PC `sh2_attack_list` IDs across all 12 species/bosses (`EnemyActor::active_attack_id`).
//! - 10% Guard chip damage (`m3_play.c:1440-1448`), rising-edge Normal/Hard vs held Easy, and
//!   `player_can_guard` eligibility (`PlayerChectGuardSuccess` `0x001101d0` / `sh2pc 0x00534210`).
//! - Downed enemy hitbox single `1.5x` radius scaling & exact `200.0` mm height (`enSetHitColumn` `0x001440c0`).
//! - Wired AI `.cld` wall LOS (`enCheckHitEyes` `0x00145540`), `EnemyPathState::set_path` (`0x00144ae0`)
//!   + `RoomForbiddenAreas` (`0x00147000`), and `TribeCommunicationBus` (`0x00146d80`/`0x00146e40`).
//! - Hyper Spray -> `Confuse` state transitions (`enCheckSpray` `0x001425a0` / `en*CtrlConfuse`).
//! - Pyramid Head overhead chop instant-kill (`hp = -1.0` on retail `51`, `shBattleDamageRevise` `0x001205a0`),
//!   friendly-fire immunities (SCU vs `42`, Creeper vs `57`, `enCheckDamage` `0x001423a0`), and
//!   Mandarin Needle SFX randomization `0x2fdc`/`0x2fdd` (`shBattleAttackByEnemyNeedle` `0x00122d10`).

use glam::Vec3;
use sh2_assets::formats::cld::WallSegment;
use sh2_core::ai::creatures::abstract_daddy::{
    AbstractDaddyController, PapState, PAP_ATTACK_ID_GRAB_PC, PAP_ATTACK_ID_HUG_PC,
};
use sh2_core::ai::creatures::creeper::CreeperController;
use sh2_core::ai::creatures::eddie::{
    EdbState, EddieController, EDB_ATTACK_ID_PUNCH_PC, EDB_ATTACK_ID_SHOOT_PC,
};
use sh2_core::ai::creatures::flesh_lips::{
    FleshLipsController, IkeState, IKE_ATTACK_ID_GRAB_PC, IKE_ATTACK_ID_HUG_PC,
    IKE_ATTACK_ID_LUNGE_PC,
};
use sh2_core::ai::creatures::insects::{InsectState, RoomInsectController};
use sh2_core::ai::creatures::lying_figure::{LyingFigureController, ScuState};
use sh2_core::ai::creatures::mandarin::{
    MandarinController, ARM_ATTACK_ID_LEFT_PC, ARM_ATTACK_ID_RIGHT_PC,
};
use sh2_core::ai::creatures::mannequin::{MannequinController, MknState};
use sh2_core::ai::creatures::mary::{
    BosState, MaryBossController, BOS_ATTACK_ID_MOTH_GRAB_PC, BOS_ATTACK_ID_MOTH_HUG_PC,
    BOS_ATTACK_ID_STRANGLE_GRAB_PC, BOS_ATTACK_ID_STRANGLE_HUG_PC, BOS_ATTACK_ID_TENTACLE_PC,
};
use sh2_core::ai::creatures::nurse::{NseState, NurseController};
use sh2_core::ai::creatures::pyramid_head::{
    PyramidHeadController, RedState, RED_ATTACK_ID_CHOKE_PC, RED_ATTACK_ID_CLEAVE_PC,
    RED_ATTACK_ID_SEIZE_PC, RED_ATTACK_ID_SWING_PC,
};
use sh2_core::ai::creatures::twin_pyramid_head::{
    OniState, TwinPyramidHeadController, ONI_ATTACK_ID_SPEAR_SPIN_PC, ONI_ATTACK_ID_SPEAR_THRUST_PC,
};
use sh2_core::ai::creatures::{CreatureStats, EnemySpecies, StagePlace};
use sh2_core::ai::pathfinding::PathSteerState;
use sh2_core::ai::sensory::{DifficultyLevel, RoomLighting};
use sh2_core::ai::{ActiveEnemy, AiSubsystem, EnemyActor};
use sh2_core::collision::CollisionWorld;
use sh2_core::combat::{
    dispatch_enemy_attack_ex, get_attack_spec, CombatArena, CombatInputSnapshot, CombatMode,
    EnemyAttackGuardInput, EnemyAttackWork, GuardState, HyperSprayColor, ATK_HYPER_SPRAY_1,
    GUARD_CHIP_DAMAGE_SCALE, PH_OVERHEAD_CHOP_ATTACK_ID,
};

mod attacks_and_guard;
mod hitboxes_ai_and_specials;
