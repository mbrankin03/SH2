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
use crate::ai::ActiveEnemy;
use crate::combat::attack_list::{AttackSpec, HyperSprayColor};
use crate::combat::enemy_attack::EnemyAttackWork;
use crate::combat::hitboxes::CombatHitbox;
use glam::{Mat4, Vec3};

mod anim_and_motion;
mod boss_damage;
mod damage;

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
            fallback_anim,
        }
    }

    /// Sets the retail `enLocalWork[5]` / `chara+0x100` `sub_type` (`enSetRadioVolume` `0x00143890`).
    #[inline]
    pub fn with_sub_type(mut self, sub_type: u8) -> Self {
        self.sub_type = sub_type;
        self
    }

    /// Unique enemy instance / bestiary ID.
    #[inline]
    pub fn id(&self) -> u32 {
        self.controller.id()
    }

    /// Species enum (`0x200..=0x20f`).
    #[inline]
    pub fn species(&self) -> EnemySpecies {
        match &self.controller {
            ActiveEnemy::LyingFigure(_) => EnemySpecies::LyingFigure,
            ActiveEnemy::Mannequin(_) => EnemySpecies::Mannequin,
            ActiveEnemy::Nurse(_) => EnemySpecies::Nurse,
            ActiveEnemy::Creeper(_) => EnemySpecies::Creeper,
            ActiveEnemy::PyramidHead(_) => EnemySpecies::PyramidHead,
            ActiveEnemy::AbstractDaddy(_) => EnemySpecies::AbstractDaddy,
            ActiveEnemy::FleshLips(_) => EnemySpecies::FleshLips,
            ActiveEnemy::Mandarin(_) => EnemySpecies::Mandarin,
            ActiveEnemy::Eddie(_) => EnemySpecies::Eddie,
            ActiveEnemy::TwinPyramidHead(_) => EnemySpecies::TwinPyramidHead,
            ActiveEnemy::MaryBoss(_) => EnemySpecies::MaryBoss,
            ActiveEnemy::RoomInsect(_) => EnemySpecies::RoomInsect,
        }
    }

    /// Returns `true` if this enemy is a targetable `SubCharacter` (`kind >> 8 == 2`) in
    /// `shBattleCheckTargetChara` (`SLUS_202.28` `0x00123f70` / `sh2pc.exe` `FUN_005426b0`),
    /// excluding `RoomInsect` (`0x0f`) ambient/boss moths (`SH2-375`).
    #[must_use]
    #[inline]
    pub fn is_subcharacter_targetable(&self) -> bool {
        self.species().is_subcharacter_targetable()
    }

    /// Human-readable species label for HUD/debug overlays.
    pub fn name(&self) -> &'static str {
        match &self.controller {
            ActiveEnemy::LyingFigure(_) => "Lying Figure (scu)",
            ActiveEnemy::Mannequin(_) => "Mannequin (mkn)",
            ActiveEnemy::Nurse(_) => "Bubble Head Nurse (nse)",
            ActiveEnemy::Creeper(_) => "Creeper (tyu)",
            ActiveEnemy::PyramidHead(_) => "Pyramid Head (red)",
            ActiveEnemy::AbstractDaddy(_) => "Abstract Daddy (pap)",
            ActiveEnemy::FleshLips(_) => "Flesh Lips (ike)",
            ActiveEnemy::Mandarin(_) => "Mandarin (arm)",
            ActiveEnemy::Eddie(_) => "Eddie Boss (edb)",
            ActiveEnemy::TwinPyramidHead(_) => "Twin Pyramid Head (oni)",
            ActiveEnemy::MaryBoss(_) => "Mary Final Boss (bos)",
            ActiveEnemy::RoomInsect(_) => "Room Insect (ins)",
        }
    }

    /// Current world position in PS2 mm.
    #[inline]
    pub fn position(&self) -> Vec3 {
        self.controller.position()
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

    /// Current facing yaw in radians.
    #[inline]
    pub fn yaw(&self) -> f32 {
        self.controller.yaw()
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

    /// Evaluate sub-frame interpolated `(position, yaw)` for `alpha` in `[0.0, 1.0]`.
    #[inline]
    pub fn interpolated_pose(&self, alpha: f32) -> (Vec3, f32) {
        let t = alpha.clamp(0.0, 1.0);
        let pos = self.prev_position.lerp(self.position(), t);
        let yaw = crate::timing::lerp_angle_shortest(self.prev_yaw, self.yaw(), t);
        (pos, yaw)
    }

    /// Borrow shared `en_common.c` combat stats.
    pub fn stats(&self) -> &CreatureStats {
        match &self.controller {
            ActiveEnemy::LyingFigure(e) => &e.stats,
            ActiveEnemy::Mannequin(e) => &e.stats,
            ActiveEnemy::Nurse(e) => &e.stats,
            ActiveEnemy::Creeper(e) => &e.stats,
            ActiveEnemy::PyramidHead(e) => &e.stats,
            ActiveEnemy::AbstractDaddy(e) => &e.stats,
            ActiveEnemy::FleshLips(e) => &e.stats,
            ActiveEnemy::Mandarin(e) => &e.stats,
            ActiveEnemy::Eddie(e) => &e.stats,
            ActiveEnemy::TwinPyramidHead(e) => &e.stats,
            ActiveEnemy::MaryBoss(e) => &e.stats,
            ActiveEnemy::RoomInsect(e) => &e.stats,
        }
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

    /// Authentic `enSetSize` (`0x001426e0`) dimensions for this enemy's current posture.
    ///
    /// Lying Figure retains its prone `250.0` mm cylinder (`enSetNewSize(250.0, 200.0, 100.0, 200.0)`,
    /// `enSCUCtrlDown` `0x00163010:1365`) throughout [`ScuState::Crawl`] and [`ScuState::WaitCar`]
    /// until standing get-up (`enSCUCtrlCrawl` `0x00161c20:970, 1001`).
    #[inline]
    pub fn size(&self) -> EnemySize {
        let is_prone = self.is_downed()
            || matches!(
                &self.controller,
                ActiveEnemy::LyingFigure(e)
                    if matches!(e.state, ScuState::Crawl | ScuState::WaitCar)
            );
        let mut sz = if is_prone {
            EnemySize::downed_for(self.species())
        } else {
            EnemySize::standing_for(self.species())
        };
        // Dynamic `enSetNewSize` overrides verified 1:1 from `en_pap.c` (`Attack` 150mm / `Rush`
        // 200mm / `Down` 300mm / `hugging` 0mm — required so Abstract Daddy closes inside 400mm
        // grapple range!) and `en_edb.c` (`Shoot sub 2` aiming 250mm).
        match &self.controller {
            ActiveEnemy::AbstractDaddy(e) => sz.radius = e.radius_mm,
            ActiveEnemy::Eddie(e) => sz.radius = e.radius_mm,
            _ => {}
        }
        sz
    }

    /// Returns `true` when this enemy registers a world wall collision cylinder with
    /// `clSetCharaHitColumn` (`SLUS_202.28` `enMoveExec` `0x00143aa0` -> `enSetHitColumn`
    /// `0x001440c0`, `en_common.c:2154, 2223-2258`).
    ///
    /// - Includes hovering Phase 1 `MaryBoss` (resolves `.cld` Group 1 perimeter walls in `ru73`
    ///   without floor snapping via [`Self::should_snap_to_floor`] & [`Self::world_collision_y_bottom_offset`]).
    /// - Skips dead corpses, event/under-car Lying Figures, ceiling-waiting Mannequins,
    ///   `FleshLips`, `Mandarin`, `RoomInsect`, and receding `PyramidHead` (`Leave sub >= 6`).
    #[inline]
    pub fn should_resolve_world_collision(&self) -> bool {
        if self.is_dead() {
            return false;
        }
        match &self.controller {
            ActiveEnemy::LyingFigure(e) => {
                !e.is_event_actor
                    && !(e.state == ScuState::WaitCar && e.under_vehicle_collision_bit)
            }
            ActiveEnemy::Mannequin(e) => {
                !(matches!(e.state, MknState::Fall | MknState::Fall2) && e.sub_state < 2)
            }
            ActiveEnemy::FleshLips(_) | ActiveEnemy::Mandarin(_) | ActiveEnemy::RoomInsect(_) => {
                false
            }
            ActiveEnemy::MaryBoss(e) => !e.is_phase2_floor,
            ActiveEnemy::PyramidHead(e) => !(e.state == RedState::Leave && e.sub_state >= 6),
            ActiveEnemy::Nurse(_)
            | ActiveEnemy::Creeper(_)
            | ActiveEnemy::AbstractDaddy(_)
            | ActiveEnemy::Eddie(_)
            | ActiveEnemy::TwinPyramidHead(_) => true,
        }
    }

    /// Returns `true` when world collision should snap `pos.y` to the `.cld` floor (`false` for
    /// hovering `MaryBoss`, matching `enFlyingFunc` `SLUS_202.28` `0x00144a60` no-op height callback).
    #[inline]
    pub fn should_snap_to_floor(&self) -> bool {
        !matches!(self.controller, ActiveEnemy::MaryBoss(ref e) if !e.is_phase2_floor)
    }

    /// Vertical cylinder bottom offset (`y_bottom = pos.y + offset`) for `clCheckBg2Chara`
    /// (`enSetHitColumn` `SLUS_202.28` `0x001440c0:2253-2258`: hovering `MaryBoss` shifts her
    /// `800 mm` cylinder down by `+400.0 mm` so it clears `ru73` stairwell railings while colliding
    /// with the Group 1 rooftop perimeter walls).
    #[inline]
    pub fn world_collision_y_bottom_offset(&self) -> f32 {
        match &self.controller {
            ActiveEnemy::MaryBoss(e) if !e.is_phase2_floor && e.state != BosState::Dead => 400.0,
            _ => crate::collision::PLAYER_MOVE_COL_Y_BOTTOM_OFFSET,
        }
    }

    /// Active weapon-hit cylinder (`enSetHitColumn` `0x001440c0` + `EnBattleCollisionRate` `0x002a9bf0`).
    ///
    /// - Hanging / hovering species follow `enSetHitColumn` (`SLUS_202.28` `0x001440c0` lines 2253–2293):
    ///   - `FleshLips` (`flag & 0x40`, type `0x07`): `[pos.y, pos.y + height]`
    ///   - `Mandarin` (`flag & 0x40`, type `0x0a`): `[pos.y + 500.0, pos.y + height + 500.0]`
    ///   - Hovering `MaryBoss` (type `0x0b`, `state < Dead`): `[pos.y - height + 400.0, pos.y + 400.0]`
    /// - Standing upright humanoids extend cylinder height to `2.0 * size.height` (matching James's
    ///   chest/head ray height `-1000..-1100` mm when `enSetSize` stores half-height `800..900` mm).
    pub fn hitbox(&self) -> CombatHitbox {
        let sz = self.size();
        let pos = self.position();
        let radius = sz.battle_radius(self.species(), self.is_downed());
        if self.is_downed() {
            return CombatHitbox::new_downed(pos, radius, sz.height);
        }
        match &self.controller {
            ActiveEnemy::FleshLips(_) => {
                CombatHitbox::new_y_range(pos, radius, pos.y, pos.y + sz.height)
            }
            ActiveEnemy::Mandarin(_) => {
                CombatHitbox::new_y_range(pos, radius, pos.y + 500.0, pos.y + sz.height + 500.0)
            }
            ActiveEnemy::MaryBoss(e) if e.state != BosState::Dead => {
                CombatHitbox::new_y_range(pos, radius, pos.y - sz.height + 400.0, pos.y + 400.0)
            }
            _ => CombatHitbox::new_standing(pos, radius, sz.height * 2.0),
        }
    }

    /// Pitch (`rot_x`) and roll (`rot_z`) orientation in radians for wall/ceiling enemies
    /// (`enTYUCheckNearWall` `SLUS_202.28` `0x00167090:1380-1385`, `enTYUCtrlOnCeiling`
    /// `0x00166050:687-690`, `enTYUCtrlDown` `0x00166330:901-902`).
    #[inline]
    pub fn orientation_xz(&self) -> (f32, f32) {
        match &self.controller {
            ActiveEnemy::Creeper(e) => e.orientation_xz(),
            _ => (0.0, 0.0),
        }
    }

    #[inline]
    pub fn is_dead(&self) -> bool {
        self.controller.is_dead()
    }

    #[inline]
    pub fn is_downed(&self) -> bool {
        self.controller.is_downed()
    }

    /// True when this enemy is currently in an attacking/grappling FSM state.
    ///
    /// Regular enemies (`SCU`, `MKN`, `NSE`) only dispatch active attack checks in `sub_state == 1`
    /// (`enSCUCtrlAttack` `0x00162910`, `enMKNCtrlAttack` `0x00155620`, `enNSECtrlAttack` `0x001583a0`
    /// lines 458–488), preventing phantom hits during hesitation (`sub_state == 2`).
    pub fn is_attacking(&self) -> bool {
        if self.is_grappling_player {
            return true;
        }
        match &self.controller {
            ActiveEnemy::LyingFigure(e) => e.state == ScuState::Attack && e.sub_state == 1,
            ActiveEnemy::Mannequin(e) => e.state == MknState::Attack && e.sub_state == 1,
            ActiveEnemy::Nurse(e) => e.state == NseState::Attack && e.sub_state == 1,
            ActiveEnemy::Creeper(e) => e.state == TyuState::Attack,
            ActiveEnemy::PyramidHead(e) => e.active_attack_id.is_some(),
            ActiveEnemy::AbstractDaddy(e) => e.active_attack_id.is_some(),
            ActiveEnemy::FleshLips(e) => e.active_attack_id.is_some(),
            ActiveEnemy::Mandarin(e) => e.active_attack_id.is_some(),
            ActiveEnemy::Eddie(e) => e.active_attack_id.is_some(),
            ActiveEnemy::TwinPyramidHead(e) => e.active_attack_id.is_some(),
            ActiveEnemy::MaryBoss(e) => e.active_attack_id.is_some(),
            ActiveEnemy::RoomInsect(e) => e.state == InsectState::Attack,
        }
    }

    /// Returns a monotonic token identifying the current active attack swing (or `None` when not
    /// actively swinging), used by [`crate::ai::AiSubsystem`] to detect swing initiations and call
    /// `enAttackStart` (`0x00142830`) -> `shBattleAttackHitCheckInit` (`0x00123130`).
    pub(crate) fn attack_swing_token(&self) -> Option<(u32, u8, u8)> {
        if !self.is_attacking() || self.is_dead() {
            return None;
        }
        let atk_id = self.active_attack_id()?;
        let (sub, extra) = match &self.controller {
            ActiveEnemy::LyingFigure(e) => (e.sub_state, 0),
            ActiveEnemy::Mannequin(e) => (e.sub_state, u8::from(e.is_kick_next)),
            ActiveEnemy::Nurse(e) => (e.sub_state, e.attack_combo_count),
            ActiveEnemy::Creeper(e) => (e.sub_state as u8, 0),
            ActiveEnemy::PyramidHead(e) => (e.sub_state, 0),
            ActiveEnemy::AbstractDaddy(e) => (e.sub_state, 0),
            ActiveEnemy::FleshLips(e) => (e.sub_state, 0),
            ActiveEnemy::Mandarin(e) => (e.sub_state, e.active_hand.unwrap_or(0)),
            ActiveEnemy::Eddie(e) => (e.sub_state, e.ammo),
            ActiveEnemy::TwinPyramidHead(e) => (e.sub_state, e.spin_loops_remaining),
            ActiveEnemy::MaryBoss(e) => (e.sub_state, 0),
            ActiveEnemy::RoomInsect(_) => (0, 0),
        };
        Some((atk_id, sub, extra))
    }

    /// True when this enemy is actively pursuing or fighting the player.
    pub fn is_aggroed(&self) -> bool {
        if self.is_attacking() {
            return true;
        }
        match &self.controller {
            ActiveEnemy::LyingFigure(e) => matches!(
                e.state,
                ScuState::Precaution | ScuState::Chase | ScuState::Backward | ScuState::Crawl
            ),
            ActiveEnemy::Mannequin(e) => {
                matches!(
                    e.state,
                    MknState::Precaution | MknState::Chase | MknState::Circle
                )
            }
            ActiveEnemy::Nurse(e) => matches!(e.state, NseState::Precaution | NseState::Chase),
            ActiveEnemy::Creeper(e) => matches!(e.state, TyuState::Chase | TyuState::Gathering),
            ActiveEnemy::PyramidHead(e) => matches!(e.state, RedState::Chase | RedState::Stairs),
            ActiveEnemy::AbstractDaddy(e) => matches!(e.state, PapState::Chase | PapState::Rush),
            ActiveEnemy::FleshLips(e) => matches!(e.state, IkeState::Chase | IkeState::Move),
            ActiveEnemy::Mandarin(e) => e.state == ArmState::Wander,
            ActiveEnemy::Eddie(e) => matches!(e.state, EdbState::Approach | EdbState::Search),
            ActiveEnemy::TwinPyramidHead(e) => {
                matches!(e.state, OniState::Chase | OniState::Berserk)
            }
            ActiveEnemy::MaryBoss(e) => matches!(e.state, BosState::Approach | BosState::Distance),
            ActiveEnemy::RoomInsect(e) => e.state == InsectState::Approach,
        }
    }

    /// Retail `sh2_attack_list` ID for this enemy's active attack (or `None` when not attacking).
    ///
    /// Verified 1:1 against `SLUS_202.28` `Enemy/en_*.c` `enAttackCheck` / `enAttackCheckHug`
    /// with the retail PC **+6** Born From a Wish shift (`sh2pc.exe` `0x00629000`):
    /// - Lying Figure (`SCU`, `en_scu.c:1161` `0x24`): `42` (`0x2a`)
    /// - Mannequin (`MKN`, `en_mkn.c:325,328,1080,1083` `0x26`/`0x27`): `44` (arm) / `45` (kick)
    /// - Nurse (`NSE`, `en_nse.c:471-488` `0x28..=0x2b`): `46`/`47` (normal) or `48`/`49` (dark)
    /// - Creeper (`TYU`, `en_tyu.c:740` `0x33`): `57` (`0x39`)
    /// - Pyramid Head (`RED`, `en_red.c:560,563,767,955,973` `0x2c..=0x30`): `50`/`51`/`53`/`54`
    /// - Twin Pyramid Head (`ONI`, `en_oni.c:281,792,869` `0x31`/`0x32`): `55`/`56`
    /// - Eddie (`EDB`, `en_edb.c:943,1176` `0x34`/`0x35`): `58`/`59`
    /// - Flesh Lips (`IKE`, `en_ike.c:663,688,739` `0x36..=0x38`): `60`/`61`/`62`
    /// - Abstract Daddy (`PAP`, `en_pap.c:649,663` `0x39`/`0x3a`): `63`/`64`
    /// - Mary Boss (`BOS`, `en_bos.c:328,337,468,497,548` `0x3b..=0x3f`): `65..=69`
    /// - Mandarin (`ARM`, `en_arm.c:337,340` `0x40`/`0x41`): `70`/`71`
    /// - Room Insect (`INS`, `en_insect.c`): `None` (moth swarm attacks `68`/`69` are dispatched by Mary Boss)
    pub fn active_attack_id(&self) -> Option<u32> {
        if !self.is_attacking() || self.is_dead() {
            return None;
        }
        match &self.controller {
            ActiveEnemy::LyingFigure(_) => Some(42),
            ActiveEnemy::Mannequin(e) => Some(if e.is_kick_next { 45 } else { 44 }),
            ActiveEnemy::Nurse(e) => Some(u32::from(e.active_attack_id())),
            ActiveEnemy::Creeper(_) => Some(57),
            ActiveEnemy::PyramidHead(e) => e.active_attack_id.map(u32::from),
            ActiveEnemy::AbstractDaddy(e) => e.active_attack_id.map(u32::from),
            ActiveEnemy::FleshLips(e) => e.active_attack_id.map(u32::from),
            ActiveEnemy::Mandarin(e) => e.active_attack_id.map(u32::from),
            ActiveEnemy::Eddie(e) => e.active_attack_id.map(u32::from),
            ActiveEnemy::TwinPyramidHead(e) => e.active_attack_id.map(u32::from),
            ActiveEnemy::MaryBoss(e) => e.active_attack_id.map(u32::from),
            ActiveEnemy::RoomInsect(_) => None,
        }
    }
}
