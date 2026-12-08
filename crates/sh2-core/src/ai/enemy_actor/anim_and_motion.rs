use super::*;

impl EnemyActor {
    /// Borrow this enemy's skeletal animation controller.
    pub fn anim(&self) -> &CreatureAnimationController {
        self.controller.anim().unwrap_or(&self.fallback_anim)
    }

    /// Mutably borrow this enemy's skeletal animation controller.
    pub fn anim_mut(&mut self) -> &mut CreatureAnimationController {
        match &mut self.controller {
            ActiveEnemy::LyingFigure(e) => &mut e.anim,
            ActiveEnemy::Mannequin(e) => &mut e.anim,
            ActiveEnemy::Nurse(e) => &mut e.anim,
            ActiveEnemy::Creeper(e) => &mut e.anim,
            _ => &mut self.fallback_anim,
        }
    }

    /// Feed per-tick skeletal root-motion displacement (`fallback_anim.root_motion_delta().length()`,
    /// scaled by `anim_speed_q12 / 4096.0`) into `root_motion_mm` for bosses driven by skeletal
    /// locomotion (`AbstractDaddy`, `Mandarin`, `TwinPyramidHead`; `enMoveExec` `SLUS_202.28` `0x00143aa0`).
    pub fn feed_boss_root_motion(&mut self) {
        let base_mm = self.fallback_anim.root_motion_delta().length();
        match &mut self.controller {
            ActiveEnemy::AbstractDaddy(e) => {
                let scale = (f32::from(e.anim_speed_q12) / 4096.0).max(0.0);
                e.root_motion_mm = base_mm * scale;
            }
            ActiveEnemy::Mandarin(e) => {
                let scale = (f32::from(e.anim_speed_q12) / 4096.0).max(0.0);
                e.root_motion_mm = base_mm * scale;
            }
            ActiveEnemy::TwinPyramidHead(e) => {
                let scale = (f32::from(e.anim_speed_q12) / 4096.0).max(0.0);
                e.root_motion_mm = base_mm * scale;
            }
            _ => {}
        }
    }

    /// Synchronize `fallback_anim` state/clip from `self.controller` without advancing time.
    fn sync_fallback_anim_only(&mut self) {
        match &self.controller {
            ActiveEnemy::AbstractDaddy(e) => self.fallback_anim.sync_abstract_daddy(e),
            ActiveEnemy::Mandarin(e) => self.fallback_anim.sync_mandarin(e),
            ActiveEnemy::FleshLips(e) => self.fallback_anim.sync_flesh_lips(e),
            ActiveEnemy::PyramidHead(e) => self.fallback_anim.sync_pyramid_head_controller(e),
            ActiveEnemy::TwinPyramidHead(e) => self.fallback_anim.sync_twin_pyramid_head(e),
            ActiveEnemy::MaryBoss(e) => self.fallback_anim.sync_mary_boss(e),
            ActiveEnemy::Eddie(e) => self.fallback_anim.sync_eddie(e),
            _ => {}
        }
    }

    /// Reset per-swing hit-check state (`enAttackStart` `0x00142830` ->
    /// `shBattleAttackHitCheckInit` `0x00123130`) and restart fallback attack clips on swing start.
    pub fn on_attack_swing_start(&mut self) {
        self.attack_work.init();
        self.maria_attack_work.init();
        if self.controller.anim().is_none() {
            self.sync_fallback_anim_only();
            self.fallback_anim.restart_current_clip();
        }
    }

    /// Synchronize and advance fallback skeletal animation for controllers without an embedded
    /// `anim` field (`AbstractDaddy`, `Mandarin`, `FleshLips`, `PyramidHead`, `TwinPyramidHead`,
    /// `MaryBoss`, `Eddie`), and promote completed knockdown-fall clips into looping floor-writhe
    /// (`en*CtrlDown` `0x18+lie_dir`) while downed (`SH2-216`).
    pub fn tick_fallback_anim(&mut self, dt: f32) {
        if self.controller.anim().is_none() {
            let yaw = self.yaw();
            self.sync_fallback_anim_only();
            self.fallback_anim.update(dt, yaw);
        }
        if self.is_downed() && !self.is_dead() {
            let species = self.species();
            let lie_dir = self.lie_dir;
            let anim = self.anim_mut();
            if anim.state() == CreatureAnimStateKind::Knockdown
                && !anim.current_clip().looping
                && anim.is_clip_finished()
            {
                let (writhe_clip, _) = resolve_enemy_reaction_clip(
                    species,
                    EnemyReactionKind::FloorWrithe,
                    0,
                    0.0,
                    lie_dir,
                );
                anim.transition_to(
                    CreatureAnimStateKind::Knockdown,
                    writhe_clip,
                    0.0,
                    None,
                    None,
                );
            }
        }
    }

    /// Apply hitback impulse displacement from `enMoveExec` (`0x00143aa0` lines 2113–2140).
    pub fn step_hitback(&mut self) {
        let radius = self.size().radius;
        let disp = self.stats_mut().step_hit_back(radius);
        if disp != Vec3::ZERO {
            let next = self.position() + disp;
            self.set_position(next);
        }
    }

    /// Authentic `SLUS_202.28` `en*SetDownTime` knockdown duration in seconds for this species &
    /// difficulty (`SCU` `0x002ab268`, `MKN` `0x002aa5f8`, `NSE` `0x002aa798`, `PAP` `0x002aa978`).
    pub fn down_time_seconds(&self, difficulty: DifficultyLevel) -> f32 {
        let idx = difficulty.as_index();
        let ticks: i32 = match &self.controller {
            ActiveEnemy::LyingFigure(_) => {
                i32::from(crate::ai::creatures::lying_figure::SCU_DOWN_TIME_TICKS[idx])
            }
            ActiveEnemy::Mannequin(_) => {
                i32::from(crate::ai::creatures::mannequin::MKN_DOWN_TIME_TICKS[idx])
            }
            ActiveEnemy::Nurse(_) => {
                i32::from(crate::ai::creatures::nurse::NSE_DOWN_TIME_TICKS[idx])
            }
            ActiveEnemy::AbstractDaddy(e) => {
                if e.is_boss {
                    crate::ai::creatures::abstract_daddy::PAP_BOSS_DOWN_TICKS[idx]
                } else {
                    crate::ai::creatures::abstract_daddy::PAP_REGULAR_DOWN_TICKS[idx]
                }
            }
            _ => 600,
        };
        ticks as f32 / 60.0
    }

    /// Force an enemy into attacking or non-attacking state (used by grapple sessions & tests).
    pub fn set_attacking(&mut self, attacking: bool) {
        if !attacking {
            self.is_grappling_player = false;
            self.attack_work.init();
            self.maria_attack_work.init();
        }
        match &mut self.controller {
            ActiveEnemy::LyingFigure(e) => {
                e.state = if attacking {
                    e.sub_state = 1;
                    ScuState::Attack
                } else {
                    e.sub_state = 0;
                    ScuState::Chase
                };
            }
            ActiveEnemy::Mannequin(e) => {
                e.state = if attacking {
                    e.sub_state = 1;
                    MknState::Attack
                } else {
                    e.sub_state = 0;
                    MknState::Chase
                };
            }
            ActiveEnemy::Nurse(e) => {
                e.state = if attacking {
                    e.sub_state = 1;
                    NseState::Attack
                } else {
                    e.sub_state = 0;
                    NseState::Chase
                };
            }
            ActiveEnemy::Creeper(e) => {
                e.state = if attacking {
                    TyuState::Attack
                } else {
                    TyuState::Chase
                };
            }
            ActiveEnemy::PyramidHead(e) => {
                e.state = if attacking {
                    RedState::Grab
                } else {
                    RedState::Chase
                };
            }
            ActiveEnemy::AbstractDaddy(e) => {
                e.state = if attacking {
                    PapState::Attack
                } else {
                    PapState::Chase
                };
            }
            ActiveEnemy::FleshLips(e) => {
                e.state = if attacking {
                    IkeState::Attack
                } else {
                    IkeState::Chase
                };
            }
            ActiveEnemy::Mandarin(e) => {
                e.active_hand = if attacking { Some(0) } else { None };
                e.state = ArmState::Wander;
            }
            ActiveEnemy::Eddie(e) => {
                e.state = if attacking {
                    EdbState::Punch
                } else {
                    EdbState::Approach
                };
            }
            ActiveEnemy::TwinPyramidHead(e) => {
                e.state = if attacking {
                    OniState::Attack
                } else {
                    OniState::Chase
                };
            }
            ActiveEnemy::MaryBoss(e) => {
                e.state = if attacking {
                    BosState::Attack
                } else {
                    BosState::Approach
                };
            }
            ActiveEnemy::RoomInsect(e) => {
                e.state = if attacking {
                    InsectState::Attack
                } else {
                    InsectState::Approach
                };
            }
        }
    }

    /// Force an enemy into its active aggro/chase state (used by CombatArena TAB target cycling).
    pub fn force_aggro(&mut self) {
        self.stats_mut().flinch_timer = 0.0;
        self.stats_mut().no_damage = false;
        self.set_attacking(false);
    }

    /// Force an enemy into downed state for stomp/kick testing.
    pub fn force_downed(&mut self, down_secs: f32) {
        self.stats_mut().down_timer = down_secs;
        self.apply_post_damage_state(false, true, 1);
    }
}
