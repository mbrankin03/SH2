//! Read-only query helpers extracted from [`super::EnemyActor`] (`en_common.c`).

use super::*;

impl EnemyActor {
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

    /// Current facing yaw in radians.
    #[inline]
    pub fn yaw(&self) -> f32 {
        self.controller.yaw()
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

    #[inline]
    pub fn is_dead(&self) -> bool {
        self.controller.is_dead()
    }

    #[inline]
    pub fn is_downed(&self) -> bool {
        self.controller.is_downed()
    }

    /// True when this enemy is currently grappling or dispatching an active attack ID.
    ///
    /// Derived directly from [`Self::active_attack_id`] (single source of truth, avoiding
    /// parallel FSM state matches that drift into phantom attacks or dropped hits).
    /// `RoomInsect` (`en_insect.c`) never dispatches direct attacks (`active_attack_id() == None`),
    /// so `is_attacking()` is `false` even in `InsectState::Attack`.
    /// Note: `is_grappling_player` is only raised inside active `GrappleSession`s (where the
    /// grappling enemy holds an active grab/hug ID), so `is_attacking()` stays `true` during
    /// grapples even if an external caller sets `is_grappling_player` directly.
    pub fn is_attacking(&self) -> bool {
        self.is_grappling_player || self.active_attack_id().is_some()
    }

    /// Returns a monotonic token identifying the current active attack swing (or `None` when not
    /// actively swinging), used by [`crate::ai::AiSubsystem`] to detect swing initiations and call
    /// `enAttackStart` (`0x00142830`) -> `shBattleAttackHitCheckInit` (`0x00123130`).
    pub(crate) fn attack_swing_token(&self) -> Option<(u32, u8, u8)> {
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
            ActiveEnemy::RoomInsect(_) => {
                unreachable!("RoomInsect never produces an active_attack_id() (en_insect.c)")
            }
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
    /// Self-contained single source of truth queried by [`Self::is_attacking`]. Regular enemies
    /// (`SCU`, `MKN`, `NSE`) only dispatch active attack checks in `sub_state == 1`
    /// (`enSCUCtrlAttack` `0x00162910`, `enMKNCtrlAttack` `0x00155620`, `enNSECtrlAttack` `0x001583a0`
    /// lines 458–488), preventing phantom hits during hesitation (`sub_state == 2`).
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
    /// - Room Insect (`INS`, `en_insect.c` `enINSCtrlAttack` `0x0027d800`): `None` (no direct attack;
    ///   moth swarm attacks `68`/`69` are dispatched by Mary Boss)
    pub fn active_attack_id(&self) -> Option<u32> {
        if self.is_dead() {
            return None;
        }
        match &self.controller {
            ActiveEnemy::LyingFigure(e) => {
                (e.state == ScuState::Attack && e.sub_state == 1).then_some(42)
            }
            ActiveEnemy::Mannequin(e) => (e.state == MknState::Attack && e.sub_state == 1)
                .then_some(if e.is_kick_next { 45 } else { 44 }),
            ActiveEnemy::Nurse(e) => (e.state == NseState::Attack && e.sub_state == 1)
                .then(|| u32::from(e.active_attack_id())),
            ActiveEnemy::Creeper(e) => (e.state == TyuState::Attack).then_some(57),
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
