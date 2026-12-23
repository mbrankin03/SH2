//! Phase 2 Enemy AI, Attacks, Hitbox Y-Extents, Boss Motion & Reactions 1:1 Parity Tests.
//!
//! Covers findings E-C1, E-C2, E-C3, E-H1, E-H2, E-H3, E-H4, E-M1, E-M2, E-M3, E-L1, E-L2
//! verified against `SLUS_202.28` (`docs/decomp/slus/Enemy/`) and `sh2pc.exe`.

use glam::Vec3;
use sh2_core::ai::creatures::abstract_daddy::{AbstractDaddyController, PapState};
use sh2_core::ai::creatures::anim::{CreatureAnimStateKind, NurseAnimClips};
use sh2_core::ai::creatures::flesh_lips::FleshLipsController;
use sh2_core::ai::creatures::lying_figure::{
    LyingFigureController, ScuState, SCU_ATTACK_SPEED_SCALE, SCU_CRAWL_SPEED_SCALE,
    SCU_DOWN_TIME_TICKS, SCU_HESITATION_DURATION_SECS,
};
use sh2_core::ai::creatures::mandarin::MandarinController;
use sh2_core::ai::creatures::mannequin::{
    MannequinController, MknState, MKN_ATTACK_SPEED_SCALE, MKN_DOWN_TIME_TICKS,
    MKN_HESITATION_DURATION_SECS,
};
use sh2_core::ai::creatures::mary::MaryBossController;
use sh2_core::ai::creatures::nurse::{
    NseState, NurseController, NSE_ATTACK_SPEED_SCALE, NSE_DOWN_TIME_TICKS,
    NSE_HESITATION_DURATION_SECS,
};
use sh2_core::ai::creatures::pyramid_head::{
    PyramidHeadController, RedState, RED_ATTACK_ID_CLEAVE_PC,
};
use sh2_core::ai::creatures::twin_pyramid_head::TwinPyramidHeadController;
use sh2_core::ai::creatures::{CreatureStats, EnemySpecies};
use sh2_core::ai::sensory::{DifficultyLevel, PerceivableTarget, RoomLighting};
use sh2_core::ai::{ActiveEnemy, AiSubsystem, EnemyActor};
use sh2_core::combat::attack_list::get_attack_spec;
use sh2_core::combat::{CombatArena, CombatInputSnapshot};

const DT_60HZ: f32 = 1.0 / 60.0;

mod hitboxes_speed_and_ai;
mod reactions_and_bosses;
mod regular_enemy_anim_parity;
