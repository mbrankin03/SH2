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

    /// Feed per-tick skeletal root-motion displacement (`fallback_anim.root_motion_delta().length()`)
    /// into `root_motion_mm` for bosses driven by skeletal locomotion (`AbstractDaddy`, `Mandarin`,
    /// `TwinPyramidHead`; `enMoveExec` `SLUS_202.28` `0x00143aa0`).
    ///
    /// Note: `tick_fallback_anim` already applies `anim_speed_q12 / 4096.0` via
    /// `set_playback_rate_scale` for `AbstractDaddy`, `Mandarin`, and `TwinPyramidHead`, so
    /// `base_mm` is already Q12-scaled.
    pub fn feed_boss_root_motion(&mut self) {
        let base_mm = self.fallback_anim.root_motion_delta().length();
        match &mut self.controller {
            ActiveEnemy::AbstractDaddy(e) => {
                e.root_motion_mm = base_mm;
            }
            ActiveEnemy::Mandarin(e) => {
                e.root_motion_mm = base_mm;
            }
            ActiveEnemy::TwinPyramidHead(e) => {
                e.root_motion_mm = base_mm;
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
            // Apply authentic PS2/PC Q12 animation playback speed scaling (`work+0xc / 4096.0`),
            // un-clamped per `SLUS_202.28` `enAnimeExec` (`0x001463e0`, `Enemy/en_common.c:3384..3418`)
            // so `0`-speed freeze frames and `>2.0×` speed bursts are preserved 1:1:
            // - `enREDGetWalkSpeed`/`enREDGetAttackSpeed` (`0x0015ffa0`/`0x004bf060`)
            // - `enPAPGetWalkSpeed` + boss death `0x200` slow-mo (`en_pap.c:830`)
            // - `enONIGetWalkSpeed`/`enONIGetAttackSpeed` (`0x004bc0a0`/`0x004bc110`)
            // - `enEDBGetSpeed` + death `0x200` slow-mo (`en_edb.c`)
            // - `enBOSAnimeExec` (`0x001411c0`): `0.25×` slow-mo on `5802` frames `12..=14` (`71..=73`)
            let cur_frame = self.fallback_anim.current_frame_index();
            let anim_speed_mult = match &self.controller {
                ActiveEnemy::PyramidHead(e) => {
                    if matches!(e.state, RedState::Chase | RedState::Attack) {
                        (e.anim_speed_q12 / 4096.0).max(0.0)
                    } else {
                        1.0
                    }
                }
                ActiveEnemy::AbstractDaddy(e) => {
                    if e.is_boss && e.state == PapState::LastMove {
                        0.125
                    } else if matches!(
                        e.state,
                        PapState::Wander | PapState::Straight | PapState::Chase | PapState::Rush
                    ) {
                        (f32::from(e.anim_speed_q12) / 4096.0).max(0.0)
                    } else {
                        1.0
                    }
                }
                ActiveEnemy::TwinPyramidHead(e) => {
                    if matches!(
                        e.state,
                        OniState::Wander
                            | OniState::Chase
                            | OniState::BothAttack
                            | OniState::Berserk
                            | OniState::Attack
                            | OniState::Attack3
                            | OniState::Suicide
                    ) {
                        (f32::from(e.anim_speed_q12) / 4096.0).max(0.0)
                    } else {
                        1.0
                    }
                }
                ActiveEnemy::Eddie(e) => {
                    if e.state == EdbState::Dead {
                        0.125
                    } else if matches!(
                        (e.state, e.sub_state),
                        (EdbState::Shoot, 2 | 4) | (EdbState::Escape, 6) | (EdbState::Escape2, 4)
                    ) {
                        // Retail PC `sh2pc.exe` `FUN_004b1110` (`0x004b1110`) + `0x004b34a0:1318`,
                        // computed inside `EddieController::compute_hold_speed_scale`.
                        e.hold_anim_speed_scale.max(0.0)
                    } else {
                        e.speed_scale.max(0.0)
                    }
                }
                ActiveEnemy::Mandarin(e) => {
                    // `enARMGetMoveSpeed` (`SLUS_202.28` `0x0023ab30`): Q12 anim speed
                    // `mult[mode] * (hp_pct / 250.0 + 0.6) * (dist > 5000 ? 4.0 : 1.0)`.
                    if matches!(e.state, ArmState::Wander | ArmState::Turn) {
                        (f32::from(e.anim_speed_q12) / 4096.0).max(0.0)
                    } else {
                        1.0
                    }
                }
                ActiveEnemy::MaryBoss(e)
                    if e.state == BosState::Attack
                        && e.sub_state == 1
                        && !e.is_hugging_player
                        && (71..=73).contains(&cur_frame) =>
                {
                    0.25
                }
                _ => 1.0,
            };
            self.fallback_anim.set_playback_rate_scale(anim_speed_mult);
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

    /// Apply hitback impulse displacement from `enMoveExec` (`0x00143aa0` lines 2113–2140)
    /// scaled to the PS2 30 Hz decay rate for frame delta `dt` seconds.
    pub fn step_hitback(&mut self, dt: f32) {
        let radius = self.size().radius;
        let disp = self.stats_mut().step_hit_back(radius, dt);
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

    /// Advance boss grapple animation sub-states while `is_grappling_player == true` so
    /// `FleshLips` (`GRAB_DESCEND` -> `GRAB_LATCH` -> `CHOKE_HOLD`, `enIKECtrlAttack` `0x00151f70`),
    /// `PyramidHead` (`SEIZE_REACH` -> `CHOKE_LIFT` -> `CHOKE_HOLD`, `enREDCtrlSeize` `0x0015e7d0`),
    /// `AbstractDaddy` (`LUNGE_GRAB` -> `STRUGGLE_HOLD`, `enPAPCtrlAttack` `0x0015b160`), and
    /// `MaryBoss` (`LUNGE_CATCH` -> `LIFT_CARRY` -> `CHOKE_HOLD`, `enBOSCtrlAttack` `0x001404a0`)
    /// progress cleanly instead of freezing on their initial descend/reach clip (`SH2-408`).
    pub fn advance_grapple_anim_substate(&mut self) {
        if !self.is_grappling_player {
            return;
        }
        let clip_finished = self.anim().is_clip_finished();
        let mut transitioned = false;
        match &mut self.controller {
            ActiveEnemy::FleshLips(e) => {
                e.is_hugging_player = true;
                if e.state == IkeState::Attack {
                    match e.sub_state {
                        0 => {
                            e.was_grab_hit = true;
                            e.anim_finished = false;
                            e.sub_state = 1;
                            transitioned = true;
                        }
                        1 if e.anim_finished || clip_finished => {
                            e.was_grab_hit = true;
                            e.anim_finished = false;
                            e.sub_state = 2;
                            transitioned = true;
                        }
                        2 if e.anim_finished || clip_finished => {
                            e.anim_finished = false;
                            e.sub_state = 3;
                            transitioned = true;
                        }
                        _ => {}
                    }
                }
            }
            ActiveEnemy::PyramidHead(e) => {
                e.is_hugging_player = true;
                if e.state == RedState::Grab {
                    match e.sub_state {
                        0 => {
                            e.anim_finished = false;
                            e.sub_state = 1;
                            transitioned = true;
                        }
                        1 if e.anim_finished || clip_finished => {
                            e.anim_finished = false;
                            e.sub_state = 2;
                            transitioned = true;
                        }
                        2 if e.anim_finished || clip_finished => {
                            e.anim_finished = false;
                            e.sub_state = 3;
                            transitioned = true;
                        }
                        _ => {}
                    }
                }
            }
            ActiveEnemy::AbstractDaddy(e) => {
                e.is_hugging_player = true;
                if e.state == PapState::Attack
                    && e.sub_state <= 1
                    && (e.anim_finished || clip_finished)
                {
                    e.anim_finished = false;
                    e.sub_state = 2;
                    transitioned = true;
                }
            }
            ActiveEnemy::MaryBoss(e) => {
                e.is_hugging_player = true;
                if e.state == BosState::Attack {
                    match e.sub_state {
                        0 => {
                            e.anim_finished = false;
                            e.sub_state = 1;
                            transitioned = true;
                        }
                        1 if e.anim_finished || clip_finished => {
                            e.anim_finished = false;
                            e.sub_state = 2;
                            transitioned = true;
                        }
                        2 if e.anim_finished || clip_finished => {
                            e.anim_finished = false;
                            e.sub_state = 3;
                            transitioned = true;
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        if transitioned && self.controller.anim().is_none() {
            self.sync_fallback_anim_only();
        }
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
                    e.sub_state = 1;
                    e.active_attack_id =
                        Some(crate::ai::creatures::pyramid_head::RED_ATTACK_ID_SEIZE_PC);
                    RedState::Grab
                } else {
                    e.sub_state = 0;
                    e.active_attack_id = None;
                    RedState::Chase
                };
            }
            ActiveEnemy::AbstractDaddy(e) => {
                e.state = if attacking {
                    e.sub_state = 1;
                    e.active_attack_id =
                        Some(crate::ai::creatures::abstract_daddy::PAP_ATTACK_ID_GRAB_PC);
                    PapState::Attack
                } else {
                    e.sub_state = 0;
                    e.active_attack_id = None;
                    PapState::Chase
                };
            }
            ActiveEnemy::FleshLips(e) => {
                e.state = if attacking {
                    e.sub_state = 1;
                    e.active_attack_id =
                        Some(crate::ai::creatures::flesh_lips::IKE_ATTACK_ID_GRAB_PC);
                    IkeState::Attack
                } else {
                    e.sub_state = 0;
                    e.active_attack_id = None;
                    IkeState::Chase
                };
            }
            ActiveEnemy::Mandarin(e) => {
                e.active_hand = if attacking { Some(0) } else { None };
                e.sub_state = if attacking { 3 } else { 1 };
                e.active_attack_id = if attacking {
                    Some(crate::ai::creatures::mandarin::ARM_ATTACK_ID_LEFT_PC)
                } else {
                    None
                };
                e.state = ArmState::Wander;
            }
            ActiveEnemy::Eddie(e) => {
                e.state = if attacking {
                    e.sub_state = 3;
                    e.active_attack_id = Some(crate::ai::creatures::eddie::EDB_ATTACK_ID_PUNCH_PC);
                    EdbState::Punch
                } else {
                    e.sub_state = 0;
                    e.active_attack_id = None;
                    EdbState::Approach
                };
            }
            ActiveEnemy::TwinPyramidHead(e) => {
                e.state = if attacking {
                    e.sub_state = 1;
                    e.active_attack_id = Some(
                        crate::ai::creatures::twin_pyramid_head::ONI_ATTACK_ID_SPEAR_THRUST_PC,
                    );
                    OniState::Attack
                } else {
                    e.sub_state = 0;
                    e.active_attack_id = None;
                    OniState::Chase
                };
            }
            ActiveEnemy::MaryBoss(e) => {
                e.state = if attacking {
                    e.sub_state = 1;
                    e.active_attack_id =
                        Some(crate::ai::creatures::mary::BOS_ATTACK_ID_STRANGLE_GRAB_PC);
                    BosState::Attack
                } else {
                    e.sub_state = 0;
                    e.active_attack_id = None;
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
        if attacking && self.controller.anim().is_none() {
            self.sync_fallback_anim_only();
            if let Some(atk_id) = self.active_attack_id() {
                if let Some(atk) = crate::combat::attack_list::get_attack_spec(atk_id as usize) {
                    // Match `enAnimeSetDirectFrame` (`SLUS_202.28` `0x001462b0`): immediate cut
                    // (`param_3 = 0`) before seeking so the next tick does not reset `clip_time`.
                    self.fallback_anim
                        .cut_to_relative_frame(u32::from(atk.first_hit_frame));
                }
            }
        }
    }

    /// Force an enemy into its active aggro/chase state (used by CombatArena TAB target cycling).
    pub fn force_aggro(&mut self) {
        self.stats_mut().flinch_timer = 0.0;
        self.stats_mut().no_damage = false;
        self.set_attacking(false);
    }

    /// Force a regular non-boss enemy into downed state for stomp/kick testing.
    ///
    /// Boss FSM transitions live exclusively in `super::boss_damage`; calling this helper on a
    /// boss only updates stats/clip without transitioning its inner boss FSM.
    pub fn force_downed(&mut self, down_secs: f32) {
        self.stats_mut().down_timer = down_secs;
        self.apply_post_damage_state(false, true, 1);
    }
}
