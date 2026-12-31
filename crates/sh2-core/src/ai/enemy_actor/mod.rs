//! Unified runtime enemy actor wrapping [`ActiveEnemy`] for both AI simulation and combat
//! hit/grapple/animation resolution (eliminates the legacy `CombatTargetEnemy` split-brain).
//!
//! # Ground Truth & Binary References
//! - `en_common.c`: `enCheckDamage` (`0x001423a0`), `enReduceHP` (`0x00142200`),
//!   `enSetHitBack` (`0x00142630`), `enSetSize` (`0x001426e0`), `enMoveExec` (`0x00143aa0`).

use crate::ai::creatures::abstract_daddy::PapState;
use crate::ai::creatures::anim::{CreatureAnimStateKind, CreatureAnimationController};
use crate::ai::creatures::creeper::TyuState;
use crate::ai::creatures::eddie::EdbState;
use crate::ai::creatures::flesh_lips::IkeState;
use crate::ai::creatures::insects::InsectState;
use crate::ai::creatures::lying_figure::ScuState;
use crate::ai::creatures::mandarin::ArmState;
use crate::ai::creatures::mannequin::MknState;
use crate::ai::creatures::mary::BosState;
use crate::ai::creatures::nurse::NseState;
use crate::ai::creatures::pyramid_head::RedState;
use crate::ai::creatures::twin_pyramid_head::OniState;
use crate::ai::creatures::{
    normalize_attack_id_for_reaction, relative_hit_angle_rad, resolve_enemy_reaction_clip,
    CreatureStats, EnemyReactionKind, EnemySize, EnemySpecies,
};
use crate::ai::sensory::DifficultyLevel;
use crate::ai::sfx::EnemySoundState;
use crate::ai::ActiveEnemy;
use crate::combat::attack_list::{AttackSpec, HyperSprayColor};
use crate::combat::enemy_attack::EnemyAttackWork;
use crate::combat::hitboxes::CombatHitbox;
use glam::{Mat4, Vec3};

mod anim_and_motion;
mod boss_damage;
mod collision;
mod damage;
mod post_damage;
mod queries;

pub use collision::{MANDARIN_COL_Y_BOTTOM_OFFSET_MM, MANDARIN_COL_Y_TOP_OFFSET_MM};

/// Read-only impact telemetry captured when a player weapon hit connects (`SH2-519`).
///
/// Strictly excluded from `sh2-replay`'s `EnemyTickSnapshot` so presentation-only hit-reaction
/// springs can edge-detect hits via `seq` without mutating or consuming `pending_player_hit_applied`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnemyHitSnapshot {
    /// Monotonically increasing per-actor hit counter (`>= 1`).
    pub seq: u64,
    /// Canonical Retail PC `SH2_ATTACK_LIST` attack ID (`0..=71`, `sh2pc.exe` `0x00629000`).
    pub attack_id: u32,
    /// World-space XZ impact direction vector passed to `enSetHitBack` (`0x00142630`).
    pub dir_xz: [f32; 2],
}

/// Single unified enemy slot owned by [`crate::ai::AiSubsystem`].
///
/// Combines the authentic per-species AI controller (`ActiveEnemy`) with sub-frame interpolation
/// pose history, grapple binding state, sleep culling state, attack-window state, and skeletal
/// animation playback.
#[derive(Debug, Clone)]
pub struct EnemyActor {
    /// Authentic per-species AI controller state machine.
    pub controller: ActiveEnemy,
    /// Previous tick world position in mm (for sub-frame render interpolation).
    pub prev_position: Vec3,
    /// Previous tick yaw in radians (for sub-frame render interpolation).
    pub prev_yaw: f32,
    /// True while this enemy is actively holding James in a [`crate::combat::GrappleSession`].
    pub is_grappling_player: bool,
    /// True while culled by `enCheckSleepIn` (`15000.0` mm outdoor, `0x00142950`).
    pub is_sleeping: bool,
    /// Retail `enLocalWork[5]` / `*(i32*)(chara + 0x100)` enemy subtype (`enSetRadioVolume` `0x00143890`).
    pub sub_type: u8,
    /// Per-attack hit-check state against James (`shBattleAttackHitCheckInit` `0x00123130`).
    pub attack_work: EnemyAttackWork,
    /// Independent per-attack hit-check state against companion Maria (`MariaCheckDamage`
    /// `0x002270d0` + `shBattleAttackHitCheckInit` `0x00123130`), preserving `prev_weapon_tip`
    /// across ticks so swept `Strike`/`Hug` attacks can connect on Maria with independent `hit_already`.
    pub maria_attack_work: EnemyAttackWork,
    /// Lying orientation when knocked down (`0` = face-down, `1` = face-up; `enGetLieDirection` `0x00146160`).
    pub lie_dir: u8,
    /// Post-death camera timer in seconds (`SubCharacter+0x134`, `0.0..=10.0` s; updated by
    /// `vcSetAllNpcDeadTimer` `SLUS_202.28` `0x001962a0` `view/vc_main.c:447-474`).
    pub camera_dead_timer_secs: f32,
    /// Most recently evaluated column-major world-space skeletal bone matrices (populated by
    /// `evaluate_enemy_skinning`) for bone-driven attack rays (`shGetEnemyAttackStartPos`
    /// `SLUS_202.28` `0x00122150`, e.g. Pyramid Head Great Knife bone `36`, Abstract Daddy bone `14`).
    pub world_bone_matrices: Vec<Mat4>,
    /// True while granted the 3D sound priority bit (`0x1000`) as one of the `2` nearest active
    /// enemies (`enExecTask` `SLUS_202.28` `0x001413f0` / `sh2pc.exe` `DAT_01f7ce1c = 2`).
    pub is_3d_sound_priority: bool,
    /// Per-enemy persistent sound timing & frame-crossing state (`ai/sfx`).
    pub sound: EnemySoundState,
    /// True when a player weapon hit landed with `scaled_ap > 0.0` (`shBattleGetResult`
    /// `SLUS_202.28` `0x001233a0:1671`) and has not yet been consumed for impact SFX/VFX.
    /// Ensures non-boss roaming Pyramid Head (`stats.health = 1_000_000.0`, endurance-only drain
    /// in `enREDSetDamage` `0x0015f480`) still emits `0x3eee`/`0x3eef`/`0x3ef0` and hit splashes.
    pub pending_player_hit_applied: bool,
    /// Read-only latest player hit snapshot for presentation-only hit-reaction springs (`SH2-519`).
    /// Never cleared by consumers and excluded from `sh2-replay` hashes.
    pub last_hit_snapshot: Option<EnemyHitSnapshot>,
    next_hit_seq: u64,
    /// Persistent post-freefall pushback clamp counter (`chara + 0x104` / `sh2pc +0xf0`)
    /// threaded through `clMakeWallHitCollectVector` (`SLUS_202.28` `0x001341a0` /
    /// `sh2pc.exe` `0x005254f0`).
    pub post_flag_timer: i32,
    /// Animation controller for species that do not store one directly on their inner controller.
    fallback_anim: CreatureAnimationController,
}

impl EnemyActor {
    /// Wrap an [`ActiveEnemy`] in a unified [`EnemyActor`].
    pub fn new(controller: ActiveEnemy) -> Self {
        let pos = controller.position();
        let yaw = controller.yaw();
        let fallback_anim = match &controller {
            ActiveEnemy::LyingFigure(_) => CreatureAnimationController::new_lying_figure(),
            ActiveEnemy::Mannequin(_) => CreatureAnimationController::new_mannequin(),
            ActiveEnemy::Nurse(_) => CreatureAnimationController::new_nurse(),
            ActiveEnemy::Creeper(_) => CreatureAnimationController::new_creeper(),
            ActiveEnemy::PyramidHead(_) => CreatureAnimationController::new_pyramid_head(),
            ActiveEnemy::TwinPyramidHead(_) => CreatureAnimationController::new_twin_pyramid_head(),
            ActiveEnemy::AbstractDaddy(_) => CreatureAnimationController::new_abstract_daddy(),
            ActiveEnemy::FleshLips(_) => CreatureAnimationController::new_flesh_lips(),
            ActiveEnemy::Mandarin(_) => CreatureAnimationController::new_mandarin(),
            ActiveEnemy::MaryBoss(_) => CreatureAnimationController::new_mary_boss(),
            ActiveEnemy::Eddie(_) => CreatureAnimationController::new_eddie_boss(),
            ActiveEnemy::RoomInsect(_) => CreatureAnimationController::new_lying_figure(),
        };
        Self {
            controller,
            prev_position: pos,
            prev_yaw: yaw,
            is_grappling_player: false,
            is_sleeping: false,
            sub_type: 0,
            attack_work: EnemyAttackWork::default(),
            maria_attack_work: EnemyAttackWork::default(),
            lie_dir: 0,
            camera_dead_timer_secs: 0.0,
            world_bone_matrices: Vec::new(),
            is_3d_sound_priority: false,
            sound: EnemySoundState::default(),
            pending_player_hit_applied: false,
            last_hit_snapshot: None,
            next_hit_seq: 0,
            post_flag_timer: 0,
            fallback_anim,
        }
    }

    /// Sets the retail `enLocalWork[5]` / `chara+0x100` `sub_type` (`enSetRadioVolume` `0x00143890`).
    #[inline]
    pub fn with_sub_type(mut self, sub_type: u8) -> Self {
        self.sub_type = sub_type;
        self
    }

    /// Overwrite current world position in PS2 mm.
    pub fn set_position(&mut self, pos: Vec3) {
        match &mut self.controller {
            ActiveEnemy::LyingFigure(e) => e.position = pos,
            ActiveEnemy::Mannequin(e) => e.position = pos,
            ActiveEnemy::Nurse(e) => e.position = pos,
            ActiveEnemy::Creeper(e) => e.position = pos,
            ActiveEnemy::PyramidHead(e) => e.position = pos,
            ActiveEnemy::AbstractDaddy(e) => e.position = pos,
            ActiveEnemy::FleshLips(e) => e.position = pos,
            ActiveEnemy::Mandarin(e) => e.position = pos,
            ActiveEnemy::Eddie(e) => e.position = pos,
            ActiveEnemy::TwinPyramidHead(e) => e.position = pos,
            ActiveEnemy::MaryBoss(e) => e.position = pos,
            ActiveEnemy::RoomInsect(e) => e.position = pos,
        }
    }

    /// Overwrite current facing yaw in radians.
    pub fn set_yaw(&mut self, yaw: f32) {
        match &mut self.controller {
            ActiveEnemy::LyingFigure(e) => e.yaw = yaw,
            ActiveEnemy::Mannequin(e) => e.yaw = yaw,
            ActiveEnemy::Nurse(e) => e.yaw = yaw,
            ActiveEnemy::Creeper(e) => e.yaw = yaw,
            ActiveEnemy::PyramidHead(e) => e.yaw = yaw,
            ActiveEnemy::AbstractDaddy(e) => e.yaw = yaw,
            ActiveEnemy::FleshLips(e) => e.yaw = yaw,
            ActiveEnemy::Mandarin(e) => e.yaw = yaw,
            ActiveEnemy::Eddie(e) => e.yaw = yaw,
            ActiveEnemy::TwinPyramidHead(e) => e.yaw = yaw,
            ActiveEnemy::MaryBoss(e) => e.yaw = yaw,
            ActiveEnemy::RoomInsect(e) => e.yaw = yaw,
        }
    }

    /// Capture current `(position, yaw)` as the previous-tick interpolation anchor.
    #[inline]
    pub fn record_prev_pose(&mut self) {
        self.prev_position = self.position();
        self.prev_yaw = self.yaw();
    }

    /// Snap both previous and current transforms to `(position, yaw)`.
    #[inline]
    pub fn snap_pose(&mut self, position: Vec3, yaw: f32) {
        self.set_position(position);
        self.set_yaw(yaw);
        self.prev_position = position;
        self.prev_yaw = yaw;
    }

    /// Consumes and returns whether a player weapon hit landed since the last drain.
    #[inline]
    pub fn take_pending_player_hit(&mut self) -> bool {
        std::mem::take(&mut self.pending_player_hit_applied)
    }

    /// Records a read-only hit telemetry snapshot (`SH2-519`) without affecting gameplay flags.
    #[inline]
    pub(crate) fn record_hit_snapshot(&mut self, attack_id: u32, dir_xz: [f32; 2]) {
        self.next_hit_seq = self.next_hit_seq.wrapping_add(1).max(1);
        self.last_hit_snapshot = Some(EnemyHitSnapshot {
            seq: self.next_hit_seq,
            attack_id,
            dir_xz,
        });
    }

    /// Mutably borrow shared `en_common.c` combat stats.
    pub fn stats_mut(&mut self) -> &mut CreatureStats {
        match &mut self.controller {
            ActiveEnemy::LyingFigure(e) => &mut e.stats,
            ActiveEnemy::Mannequin(e) => &mut e.stats,
            ActiveEnemy::Nurse(e) => &mut e.stats,
            ActiveEnemy::Creeper(e) => &mut e.stats,
            ActiveEnemy::PyramidHead(e) => &mut e.stats,
            ActiveEnemy::AbstractDaddy(e) => &mut e.stats,
            ActiveEnemy::FleshLips(e) => &mut e.stats,
            ActiveEnemy::Mandarin(e) => &mut e.stats,
            ActiveEnemy::Eddie(e) => &mut e.stats,
            ActiveEnemy::TwinPyramidHead(e) => &mut e.stats,
            ActiveEnemy::MaryBoss(e) => &mut e.stats,
            ActiveEnemy::RoomInsect(e) => &mut e.stats,
        }
    }
}
