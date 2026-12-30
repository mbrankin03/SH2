//! Active enemy controller wrapper and shared cross-entity update context.
//!
//! # Ground Truth:
//! - PS2 prototype unstripped: `src/Enemy/en_common.c` (`enExecTask` `0x001413f0`)

use crate::ai::creatures::abstract_daddy::AbstractDaddyController;
use crate::ai::creatures::creeper::CreeperController;
use crate::ai::creatures::eddie::EddieController;
use crate::ai::creatures::flesh_lips::FleshLipsController;
use crate::ai::creatures::insects::{InsectState, RoomInsectController};
use crate::ai::creatures::lying_figure::LyingFigureController;
use crate::ai::creatures::mandarin::MandarinController;
use crate::ai::creatures::mannequin::MannequinController;
use crate::ai::creatures::mary::MaryBossController;
use crate::ai::creatures::nurse::NurseController;
use crate::ai::creatures::pyramid_head::PyramidHeadController;
use crate::ai::creatures::twin_pyramid_head::{TwinPartnerSnapshot, TwinPyramidHeadController};
use crate::ai::pathfinding::RoomForbiddenAreas;
use crate::ai::sensory::{AiWallSource, DifficultyLevel, PerceivableTarget, RoomLighting};
use crate::collision::CollisionWorld;
use glam::Vec3;
use sh2_assets::formats::cld::WallSegment;

/// Shared cross-entity context passed into [`ActiveEnemy::update_with_context`].
#[derive(Debug, Clone, Copy)]
pub struct EnemyUpdateContext<'a> {
    pub player_radius_mm: f32,
    pub player_ammo_empty: bool,
    pub player_spraying: bool,
    /// Equipped player weapon (`enGetPlayerWeapon` `0x00142c00` / `sh2pc 0x004a66b0`).
    pub player_weapon: crate::combat::attack_list::WeaponGrip,
    /// True while player is aiming/readying a weapon (`DAT_003c8403` in `enCheckPlayerCondition` `0x00142cc0`).
    pub player_is_aiming: bool,
    /// True when James is hurt, held, dying/dead, or post-hit invulnerable (`enCheckNoDamageHuman` `0x001427e0`).
    pub player_no_damage: bool,
    /// True when James is actively swinging a melee weapon (`sh2pc.exe` `FUN_004a6730`,
    /// used by Mary Boss `FUN_004b4940` hover descent gate & `FUN_004b4790` mercy guard).
    pub player_melee_swinging: bool,
    pub twin_partner: Option<TwinPartnerSnapshot>,
    pub other_flesh_lips_alive: usize,
    pub other_flesh_lips_attacking: bool,
    pub mandarin_near_other_turn: Option<f32>,
    pub mandarin_over_grating: bool,
    pub insect_leader: Option<(InsectState, Vec3)>,
    /// Exact ANSI-LCG hover sway sample in `[-250.0, 250.0]` (`shSway1f(-250.0, 0.1)` `enBOSMoveExec` `0x00140df0`).
    pub mary_sway_y_sample: f32,
    /// Exact ANSI-LCG wander sway sample in `[-0.017453292, 0.017453292]` (`enEDBCtrlSearch` `0x0014ac80`).
    pub eddie_search_sway_sample: f32,
    /// Uniform `[0.0, 1.0)` roll for `enEDBCtrlSearch` (`0x0014ac80:821`: `shRandF() < 0.001`).
    pub eddie_search_rand_f32: f32,
    /// Active `.cld` wall segments for `enCheckHitEyes` (`0x00145540`) LOS & `enSetPath` (`0x00144ae0`).
    pub walls: &'a [WallSegment],
    /// Optional [`CollisionWorld`] enabling `SpatialGrid`-accelerated AI LOS & pathfinding raycasts.
    pub collision: Option<&'a CollisionWorld>,
    /// Active room forbidden rectangles (`enRoomForbiddenArea` `0x00147000` / `sh2pc 0x004a84a0`).
    pub forbidden_areas: Option<&'a RoomForbiddenAreas>,
    /// Nearest active tribe alert position matching this enemy's tribe (`enCommunicateTribe` `0x00146e40`).
    pub tribe_alert_pos: Option<Vec3>,
    /// Normalized sway sample in `[-0.5, 0.5]` for `enSetPath` wall-follow lock duration (`0x00144ae0`).
    pub path_sway_sample: f32,
    /// Optional camera viewport frustum for `enCheckIntoScreen` (`sh2pc FUN_004a6cb0` `0x004a6cb0`).
    pub screen_frustum: Option<crate::ai::creatures::eddie::ScreenFrustum>,
}

impl Default for EnemyUpdateContext<'_> {
    fn default() -> Self {
        Self {
            player_radius_mm: crate::collision::JAMES_MOVE_RADIUS,
            player_ammo_empty: false,
            player_spraying: false,
            player_weapon: crate::combat::attack_list::WeaponGrip::None,
            player_is_aiming: false,
            player_no_damage: false,
            player_melee_swinging: false,
            twin_partner: None,
            other_flesh_lips_alive: 0,
            other_flesh_lips_attacking: false,
            mandarin_near_other_turn: None,
            mandarin_over_grating: true,
            insect_leader: None,
            mary_sway_y_sample: 0.0,
            eddie_search_sway_sample: 0.0,
            eddie_search_rand_f32: 1.0,
            walls: &[],
            collision: None,
            forbidden_areas: None,
            tribe_alert_pos: None,
            path_sway_sample: 0.0,
            screen_frustum: None,
        }
    }
}

/// Polymorphic wrapper around the active creature/boss controller inside [`super::EnemyActor`].
#[derive(Debug, Clone)]
pub enum ActiveEnemy {
    LyingFigure(LyingFigureController),
    Mannequin(MannequinController),
    Nurse(NurseController),
    Creeper(CreeperController),
    PyramidHead(PyramidHeadController),
    AbstractDaddy(AbstractDaddyController),
    FleshLips(FleshLipsController),
    Mandarin(MandarinController),
    Eddie(EddieController),
    TwinPyramidHead(TwinPyramidHeadController),
    MaryBoss(MaryBossController),
    RoomInsect(RoomInsectController),
}

impl ActiveEnemy {
    /// Return the entity's slot/spawn ID.
    pub fn id(&self) -> u32 {
        match self {
            Self::LyingFigure(e) => e.id,
            Self::Mannequin(e) => e.id,
            Self::Nurse(e) => e.id,
            Self::Creeper(e) => e.id,
            Self::PyramidHead(e) => e.id,
            Self::AbstractDaddy(e) => e.id,
            Self::FleshLips(e) => e.id,
            Self::Mandarin(e) => e.id,
            Self::Eddie(e) => e.id,
            Self::TwinPyramidHead(e) => e.id,
            Self::MaryBoss(e) => e.id,
            Self::RoomInsect(e) => e.id,
        }
    }

    /// Return the entity's current world position in PS2 mm.
    pub fn position(&self) -> Vec3 {
        match self {
            Self::LyingFigure(e) => e.position,
            Self::Mannequin(e) => e.position,
            Self::Nurse(e) => e.position,
            Self::Creeper(e) => e.position,
            Self::PyramidHead(e) => e.position,
            Self::AbstractDaddy(e) => e.position,
            Self::FleshLips(e) => e.position,
            Self::Mandarin(e) => e.position,
            Self::Eddie(e) => e.position,
            Self::TwinPyramidHead(e) => e.position,
            Self::MaryBoss(e) => e.position,
            Self::RoomInsect(e) => e.position,
        }
    }

    /// Return the entity's current yaw in radians.
    pub fn yaw(&self) -> f32 {
        match self {
            Self::LyingFigure(e) => e.yaw,
            Self::Mannequin(e) => e.yaw,
            Self::Nurse(e) => e.yaw,
            Self::Creeper(e) => e.yaw,
            Self::PyramidHead(e) => e.yaw,
            Self::AbstractDaddy(e) => e.yaw,
            Self::FleshLips(e) => e.yaw,
            Self::Mandarin(e) => e.yaw,
            Self::Eddie(e) => e.yaw,
            Self::TwinPyramidHead(e) => e.yaw,
            Self::MaryBoss(e) => e.yaw,
            Self::RoomInsect(e) => e.yaw,
        }
    }

    /// Return the entity's current health (0.0 for dead/retreated).
    ///
    /// Returns live `e.stats.health` for `PyramidHead` (`enREDInitData` `SLUS_202.28` `0x0015d410`:
    /// `[1200, 3000, 4000, 5000]` for stairwell boss `sub_type == 6`, `1_000_000.0` for roaming
    /// encounters) rather than a hardcoded constant so combat hit tracking observes boss HP deltas.
    pub fn health(&self) -> f32 {
        match self {
            Self::LyingFigure(e) => e.stats.health,
            Self::Mannequin(e) => e.stats.health,
            Self::Nurse(e) => e.stats.health,
            Self::Creeper(e) => e.stats.health,
            Self::PyramidHead(e) => {
                if e.battle_end_complete {
                    0.0
                } else {
                    e.stats.health
                }
            }
            Self::AbstractDaddy(e) => e.stats.health,
            Self::FleshLips(e) => e.stats.health,
            Self::Mandarin(e) => e.stats.health,
            Self::Eddie(e) => e.stats.health,
            Self::TwinPyramidHead(e) => e.stats.health,
            Self::MaryBoss(e) => e.stats.health,
            Self::RoomInsect(e) => e.stats.health,
        }
    }

    /// Return true when the entity is dead (or Pyramid Head 1st encounter retreated).
    ///
    /// For `LyingFigure`, `Mannequin`, and `Nurse`, `SLUS_202.28` (`en_scu.c:1241-1255`,
    /// `en_mkn.c:1147-1193`, `en_nse.c:559-601`) keeps a standing enemy that hits `0.0 HP`
    /// alive in `Down` (writhing/stompable) until a ground finisher or `Beginner` down-timer
    /// expiry transitions it to `Dying`.
    pub fn is_dead(&self) -> bool {
        match self {
            Self::LyingFigure(e) => e.state == crate::ai::creatures::lying_figure::ScuState::Dying,
            Self::Mannequin(e) => {
                e.state == crate::ai::creatures::mannequin::MknState::Dying || e.event_dead_flag
            }
            Self::Nurse(e) => e.state == crate::ai::creatures::nurse::NseState::Dying,
            Self::Creeper(e) => e.stats.health <= 0.0,
            Self::PyramidHead(e) => e.battle_end_complete,
            Self::AbstractDaddy(e) => e.stats.health <= 0.0,
            Self::FleshLips(e) => e.stats.health <= 0.0,
            Self::Mandarin(e) => e.stats.health <= 0.0,
            Self::Eddie(e) => {
                e.state == crate::ai::creatures::eddie::EdbState::Dead || e.room1_escaped_event
            }
            Self::TwinPyramidHead(e) => {
                e.state == crate::ai::creatures::twin_pyramid_head::OniState::Dead
                    || e.suicide_cutscene_ready
            }
            Self::MaryBoss(e) => {
                e.phase1_cleared_event
                    || e.ending_triggered_event
                    || (e.state == crate::ai::creatures::mary::BosState::Dead && !e.is_phase2_floor)
            }
            Self::RoomInsect(e) => e.stats.health <= 0.0,
        }
    }

    /// Return true when the entity is currently knocked down.
    pub fn is_downed(&self) -> bool {
        match self {
            Self::LyingFigure(e) => {
                e.state == crate::ai::creatures::lying_figure::ScuState::Down
                    || (e.state != crate::ai::creatures::lying_figure::ScuState::Dying
                        && e.stats.down_timer > 0.0)
            }
            Self::Mannequin(e) => {
                e.state == crate::ai::creatures::mannequin::MknState::Down
                    || (e.state != crate::ai::creatures::mannequin::MknState::Dying
                        && e.stats.down_timer > 0.0)
            }
            Self::Nurse(e) => {
                e.state == crate::ai::creatures::nurse::NseState::Down
                    || (e.state != crate::ai::creatures::nurse::NseState::Dying
                        && e.stats.down_timer > 0.0)
            }
            Self::AbstractDaddy(e) => {
                e.state == crate::ai::creatures::abstract_daddy::PapState::Down
            }
            Self::MaryBoss(e) => e.is_phase2_floor,
            Self::Creeper(_)
            | Self::PyramidHead(_)
            | Self::FleshLips(_)
            | Self::Mandarin(_)
            | Self::Eddie(_)
            | Self::TwinPyramidHead(_)
            | Self::RoomInsect(_) => false,
        }
    }

    /// Access the creature's skeletal animation controller if supported.
    pub fn anim(&self) -> Option<&crate::ai::creatures::anim::CreatureAnimationController> {
        match self {
            Self::LyingFigure(e) => Some(&e.anim),
            Self::Mannequin(e) => Some(&e.anim),
            Self::Nurse(e) => Some(&e.anim),
            Self::Creeper(e) => Some(&e.anim),
            _ => None,
        }
    }

    /// Step the controller for one frame using [`EnemyUpdateContext::default`].
    pub fn update(
        &mut self,
        target: &PerceivableTarget,
        lighting: RoomLighting,
        difficulty: DifficultyLevel,
        dt: f32,
    ) {
        self.update_with_context(
            target,
            lighting,
            difficulty,
            EnemyUpdateContext::default(),
            dt,
        );
    }

    /// Update with full cross-entity room context (Twin PH partner, Flesh Lips counter, Mandarin
    /// siblings, Insect leader, ammo/spray, `.cld` walls, forbidden areas, and tribe alerts).
    pub fn update_with_context(
        &mut self,
        target: &PerceivableTarget,
        lighting: RoomLighting,
        difficulty: DifficultyLevel,
        ctx: EnemyUpdateContext<'_>,
        dt: f32,
    ) {
        let wall_source = ctx
            .collision
            .map_or(AiWallSource::Slice(ctx.walls), AiWallSource::World);
        match self {
            Self::LyingFigure(e) => e.update_with_wall_source(
                target,
                lighting,
                difficulty,
                wall_source,
                ctx.forbidden_areas,
                ctx.tribe_alert_pos,
                ctx.path_sway_sample,
                dt,
            ),
            Self::Mannequin(e) => e.update_with_wall_source(
                target,
                lighting,
                difficulty,
                wall_source,
                ctx.forbidden_areas,
                ctx.tribe_alert_pos,
                ctx.path_sway_sample,
                dt,
            ),
            Self::Nurse(e) => e.update_with_wall_source(
                target,
                lighting,
                difficulty,
                wall_source,
                ctx.forbidden_areas,
                ctx.path_sway_sample,
                dt,
            ),
            Self::Creeper(e) => e.update_with_context(
                target,
                wall_source,
                ctx.forbidden_areas,
                ctx.path_sway_sample,
                dt,
            ),
            Self::PyramidHead(e) => e.update_with_wall_source(
                target,
                lighting,
                difficulty,
                wall_source,
                ctx.forbidden_areas,
                ctx.path_sway_sample,
                ctx.player_no_damage,
                dt,
            ),
            Self::AbstractDaddy(e) => e.update_with_wall_source(
                target,
                ctx.player_radius_mm,
                ctx.player_no_damage,
                wall_source,
                ctx.forbidden_areas,
                ctx.path_sway_sample,
                difficulty,
                dt,
            ),
            Self::FleshLips(e) => e.update_with_wall_source(
                target,
                ctx.other_flesh_lips_alive,
                ctx.other_flesh_lips_attacking,
                ctx.player_no_damage,
                wall_source,
                ctx.forbidden_areas,
                ctx.path_sway_sample,
                difficulty,
                dt,
            ),
            Self::Mandarin(e) => e.update_with_wall_source(
                target,
                ctx.mandarin_over_grating,
                ctx.mandarin_near_other_turn,
                wall_source,
                ctx.forbidden_areas,
                ctx.path_sway_sample,
                difficulty,
                dt,
            ),
            Self::Eddie(e) => e.update_with_full_context(
                target,
                difficulty,
                wall_source,
                ctx.forbidden_areas,
                ctx.path_sway_sample,
                ctx.eddie_search_sway_sample,
                ctx.eddie_search_rand_f32,
                ctx.player_weapon,
                ctx.player_is_aiming,
                ctx.screen_frustum.as_ref(),
                dt,
            ),
            Self::TwinPyramidHead(e) => e.update_with_wall_source(
                target,
                ctx.twin_partner,
                wall_source,
                ctx.forbidden_areas,
                ctx.path_sway_sample,
                difficulty,
                dt,
            ),
            Self::MaryBoss(e) => e.update_with_context(
                target,
                ctx.player_ammo_empty,
                ctx.mary_sway_y_sample,
                ctx.insect_leader.map(|(st, _)| st),
                ctx.player_melee_swinging,
                ctx.player_no_damage,
                wall_source,
                difficulty,
                dt,
            ),
            Self::RoomInsect(e) => e.update_with_difficulty_and_collision(
                target,
                ctx.insect_leader,
                ctx.player_spraying,
                difficulty,
                ctx.collision,
                dt,
            ),
        }
    }
}
