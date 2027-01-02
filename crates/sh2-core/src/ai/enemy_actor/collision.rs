//! Collision, hitbox, size, and orientation helpers for [`EnemyActor`].
//!
//! Extracted from `enemy_actor/mod.rs` to keep modules well under the 500–600 LOC ceiling
//! (`AGENTS.md` §2).

use super::*;

/// Mandarin under-grate cylinder vertical bottom offset in world mm (`+Y` down) from
/// `enSetHitColumn` (`SLUS_202.28` `0x001440c0`, `en_common.c:2273-2279`):
/// `fStack_4c = pos.y + 500.0`, `y_top = pos.y + height(500.0) + 500.0 = pos.y + 1000.0`.
/// In `CollisionColumn` (`y_top <= y_bottom`), `y_bottom = pos.y + 1000.0` and `height = 500.0`.
pub const MANDARIN_COL_Y_BOTTOM_OFFSET_MM: f32 = 1000.0;

/// Mandarin under-grate cylinder vertical top offset in world mm (`+Y` down, `enSetHitColumn`
/// `SLUS_202.28` `0x001440c0:2273-2275`).
pub const MANDARIN_COL_Y_TOP_OFFSET_MM: f32 = 500.0;

impl EnemyActor {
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
    /// - Includes hovering Phase 1 `MaryBoss` and under-grate `Mandarin` (resolve `.cld` perimeter
    ///   walls without floor snapping via [`Self::should_snap_to_floor`] &
    ///   [`Self::world_collision_y_bottom_offset`]).
    /// - Skips dead corpses, event/under-car Lying Figures, ceiling-waiting Mannequins,
    ///   `FleshLips`, `RoomInsect`, and receding `PyramidHead` (`Leave sub >= 6`).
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
            ActiveEnemy::FleshLips(_) | ActiveEnemy::RoomInsect(_) => false,
            ActiveEnemy::MaryBoss(e) => !e.is_phase2_floor,
            ActiveEnemy::PyramidHead(e) => !(e.state == RedState::Leave && e.sub_state >= 6),
            ActiveEnemy::Nurse(_)
            | ActiveEnemy::Creeper(_)
            | ActiveEnemy::AbstractDaddy(_)
            | ActiveEnemy::Eddie(_)
            | ActiveEnemy::Mandarin(_)
            | ActiveEnemy::TwinPyramidHead(_) => true,
        }
    }

    /// Returns `true` when world collision should snap `pos.y` to the `.cld` floor via
    /// `clCollectCharaHeightNormal` (`enSetHitColumn` `SLUS_202.28` `0x001440c0` / `sh2pc.exe`
    /// `0x004a9680`: `(work+0x10 & 0x08) == 0 && (work+0x10 & 0x02) == 0`).
    ///
    /// - Decoupled from [`Self::should_resolve_world_collision`] so `PyramidHead` in
    ///   `RedState::Leave` `sub_state 6..=8` (`work+0x10 |= 0x10`, `SLUS 0x0015eeb0` / `sh2pc
    ///   0x004c0a70`) bypasses `.cld` walls while continuing to snap down `ap88.cld` stairs, and
    ///   only `sub_state >= 9` (`work+0x10 |= 0x02`) disables floor snapping to submerge.
    /// - Returns `false` for dead corpses, event/under-car Lying Figures, ceiling-waiting
    ///   Mannequins, `FleshLips`, `RoomInsect`, `MaryBoss`, and under-grate `Mandarin`
    ///   (`enFlyingFunc` `0x00144a60` / `sh2pc &DAT_004a73e0`).
    #[inline]
    pub fn should_snap_to_floor(&self) -> bool {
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
            ActiveEnemy::FleshLips(_)
            | ActiveEnemy::RoomInsect(_)
            | ActiveEnemy::MaryBoss(_)
            | ActiveEnemy::Mandarin(_) => false,
            ActiveEnemy::PyramidHead(e) => !(e.state == RedState::Leave && e.sub_state >= 9),
            ActiveEnemy::Nurse(_)
            | ActiveEnemy::Creeper(_)
            | ActiveEnemy::AbstractDaddy(_)
            | ActiveEnemy::Eddie(_)
            | ActiveEnemy::TwinPyramidHead(_) => true,
        }
    }

    /// Vertical cylinder bottom offset (`y_bottom = pos.y + offset`) for `clCheckBg2Chara`
    /// (`enSetHitColumn` `SLUS_202.28` `0x001440c0:2253-2279`: hovering `MaryBoss` shifts her
    /// `800 mm` cylinder down by `+400.0 mm`; hanging `Mandarin` spans `[pos.y + 500, pos.y + 1000]`).
    #[inline]
    pub fn world_collision_y_bottom_offset(&self) -> f32 {
        match &self.controller {
            ActiveEnemy::MaryBoss(e) if !e.is_phase2_floor && e.state != BosState::Dead => 400.0,
            ActiveEnemy::Mandarin(_) => MANDARIN_COL_Y_BOTTOM_OFFSET_MM,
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
            ActiveEnemy::Mandarin(_) => CombatHitbox::new_y_range(
                pos,
                radius,
                pos.y + MANDARIN_COL_Y_TOP_OFFSET_MM,
                pos.y + sz.height + MANDARIN_COL_Y_TOP_OFFSET_MM,
            ),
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
}
