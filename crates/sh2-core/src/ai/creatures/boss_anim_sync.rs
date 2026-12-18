//! Per-species boss & special-enemy animation synchronization helpers (`E-C3`).
//!
//! Extracted from `anim.rs` to keep both modules cohesive and non-monolithic.
//!
//! # Ground Truth & Binary References
//! - `enMoveExec` (`SLUS_202.28` `0x00143aa0`): advances skeletal clips and applies root-motion
//!   displacement scaled by Q12 animation playback speed (`*(i16*)(work + 0xc) / 4096.0`).
//! - `en*AnimeExec` completion signal (`*(i32*)(work + 0x14) == -1`):
//!   - `enPAPAnimeExec` (`en_pap.c`), `enARMAnimeExec` (`en_arm.c`), `enIKEAnimeExec` (`en_ike.c`),
//!   - `enREDAnimeExec` (`en_red.c`), `enONIAnimeExec` (`en_oni.c`), `enBOSAnimeExec` (`en_bos.c`),
//!   - `enEDBAnimeExec` (`en_edb.c`).

use crate::ai::creatures::abstract_daddy::{AbstractDaddyController, PapState};
use crate::ai::creatures::anim::{
    AbstractDaddyAnimClips, CreatureAnimStateKind, CreatureAnimationController, EddieBossAnimClips,
    FleshLipsAnimClips, MandarinAnimClips, MaryBossAnimClips, PyramidHeadAnimClips,
    TwinPyramidHeadAnimClips,
};
use crate::ai::creatures::eddie::{EdbState, EddieController};
use crate::ai::creatures::flesh_lips::{FleshLipsController, IkeState};
use crate::ai::creatures::mandarin::{ArmState, MandarinController};
use crate::ai::creatures::mary::{BosState, MaryBossController};
use crate::ai::creatures::pyramid_head::{
    PyramidHeadController, RedState, RED_ATTACK_ID_CLEAVE_PC,
};
use crate::ai::creatures::twin_pyramid_head::{OniState, TwinPyramidHeadController};

impl CreatureAnimationController {
    /// Synchronize Abstract Daddy (`chr/pap`, `enPAPAnimeExec` `en_pap.c`) animation from FSM state.
    pub fn sync_abstract_daddy(&mut self, ctrl: &AbstractDaddyController) {
        match ctrl.state {
            PapState::Wander | PapState::Straight | PapState::Chase | PapState::Rush => {
                self.transition_to(
                    CreatureAnimStateKind::Locomotion,
                    AbstractDaddyAnimClips::WALK,
                    AbstractDaddyAnimClips::WALK_ROOT_MOTION_PER_FRAME,
                    None,
                    None,
                );
            }
            PapState::Attack => {
                if ctrl.is_hugging_player {
                    self.transition_to(
                        CreatureAnimStateKind::AttackSecondary,
                        AbstractDaddyAnimClips::STRUGGLE_HOLD,
                        0.0,
                        None,
                        None,
                    );
                } else {
                    self.transition_to(
                        CreatureAnimStateKind::AttackPrimary,
                        AbstractDaddyAnimClips::LUNGE_GRAB,
                        0.0,
                        Some((
                            AbstractDaddyAnimClips::ATTACK_HIT_START,
                            AbstractDaddyAnimClips::ATTACK_HIT_END,
                        )),
                        None,
                    );
                }
            }
            PapState::Damage => {
                if self.state() != CreatureAnimStateKind::Flinch {
                    self.transition_to(
                        CreatureAnimStateKind::Flinch,
                        AbstractDaddyAnimClips::FLINCH,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            PapState::Down => {
                if self.state() != CreatureAnimStateKind::Knockdown {
                    self.transition_to(
                        CreatureAnimStateKind::Knockdown,
                        AbstractDaddyAnimClips::KNOCKDOWN,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            PapState::LastMove | PapState::Dying => {
                if self.state() != CreatureAnimStateKind::Knockdown {
                    self.transition_to(
                        CreatureAnimStateKind::Knockdown,
                        AbstractDaddyAnimClips::DEATH,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            PapState::Confuse => {
                self.transition_to(
                    CreatureAnimStateKind::Idle,
                    AbstractDaddyAnimClips::STAND,
                    0.0,
                    None,
                    None,
                );
            }
        }
    }

    /// Synchronize Mandarin (`chr/arm`, `enARMAnimeExec` `en_arm.c`) animation from FSM state.
    pub fn sync_mandarin(&mut self, ctrl: &MandarinController) {
        match ctrl.state {
            ArmState::Wander | ArmState::Turn => {
                if ctrl.state == ArmState::Wander && ctrl.sub_state == 3 {
                    self.transition_to(
                        CreatureAnimStateKind::AttackPrimary,
                        MandarinAnimClips::TENTACLE_STRIKE,
                        0.0,
                        Some((
                            MandarinAnimClips::ATTACK_HIT_START,
                            MandarinAnimClips::ATTACK_HIT_END,
                        )),
                        None,
                    );
                } else {
                    self.transition_to(
                        CreatureAnimStateKind::Locomotion,
                        MandarinAnimClips::CRAWL,
                        MandarinAnimClips::CRAWL_ROOT_MOTION_PER_FRAME,
                        None,
                        None,
                    );
                }
            }
            ArmState::Damage => {
                if self.state() != CreatureAnimStateKind::Flinch {
                    self.transition_to(
                        CreatureAnimStateKind::Flinch,
                        MandarinAnimClips::FLINCH,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            ArmState::Dead => {
                if self.state() != CreatureAnimStateKind::Knockdown {
                    self.transition_to(
                        CreatureAnimStateKind::Knockdown,
                        MandarinAnimClips::KNOCKDOWN,
                        0.0,
                        None,
                        None,
                    );
                }
            }
        }
    }

    /// Synchronize Flesh Lips (`chr/ike`, `enIKEAnimeExec` `en_ike.c`) animation from FSM state.
    pub fn sync_flesh_lips(&mut self, ctrl: &FleshLipsController) {
        match ctrl.state {
            IkeState::Wait => {
                self.transition_to(
                    CreatureAnimStateKind::Idle,
                    FleshLipsAnimClips::HANG_IDLE,
                    0.0,
                    None,
                    None,
                );
            }
            IkeState::Appearance | IkeState::Move | IkeState::Chase => {
                self.transition_to(
                    CreatureAnimStateKind::Locomotion,
                    FleshLipsAnimClips::GLIDE_ADVANCE,
                    FleshLipsAnimClips::SWING_ROOT_MOTION_PER_FRAME,
                    None,
                    None,
                );
            }
            IkeState::Kick | IkeState::Swing => {
                self.transition_to(
                    CreatureAnimStateKind::AttackSecondary,
                    FleshLipsAnimClips::KICK_THRASH,
                    0.0,
                    Some((
                        FleshLipsAnimClips::KICK_HIT_START,
                        FleshLipsAnimClips::KICK_HIT_END,
                    )),
                    None,
                );
            }
            IkeState::Attack | IkeState::Attack2 | IkeState::TakePlayer => {
                if ctrl.is_hugging_player {
                    self.transition_to(
                        CreatureAnimStateKind::AttackSecondary,
                        FleshLipsAnimClips::CHOKE_HOLD,
                        0.0,
                        None,
                        None,
                    );
                } else {
                    self.transition_to(
                        CreatureAnimStateKind::AttackPrimary,
                        FleshLipsAnimClips::GRAB_DESCEND,
                        0.0,
                        Some((
                            FleshLipsAnimClips::ATTACK_HIT_START,
                            FleshLipsAnimClips::ATTACK_HIT_END,
                        )),
                        None,
                    );
                }
            }
            IkeState::Damage => {
                if self.state() != CreatureAnimStateKind::Flinch {
                    self.transition_to(
                        CreatureAnimStateKind::Flinch,
                        FleshLipsAnimClips::FLINCH,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            IkeState::Dead => {
                if self.state() != CreatureAnimStateKind::Knockdown {
                    self.transition_to(
                        CreatureAnimStateKind::Knockdown,
                        FleshLipsAnimClips::FALL_DEATH,
                        0.0,
                        None,
                        None,
                    );
                }
            }
        }
    }

    /// Synchronize Pyramid Head (`chr/red`, `enREDAnimeExec` `en_red.c`) animation from FSM state,
    /// selecting `OVERHEAD_EXECUTION` (`97..=216`, 120 frames so `SH2_ATTACK_LIST[51]` frames
    /// `67..=71` are reached) when `active_attack_id == Some(51)` (`RED_ATTACK_ID_CLEAVE_PC`).
    pub fn sync_pyramid_head_controller(&mut self, ctrl: &PyramidHeadController) {
        match ctrl.state {
            RedState::Stand | RedState::Confuse => {
                self.transition_to(
                    CreatureAnimStateKind::Idle,
                    PyramidHeadAnimClips::STAND,
                    0.0,
                    None,
                    None,
                );
            }
            RedState::Leave => match ctrl.sub_state {
                // `enREDCtrlBattleEnd` (`SLUS_202.28` `0x0015eeb0` / `sh2pc 0x004c0a70`):
                // sub 2 = swing counter-attack, sub 3 = cleave counter-attack, sub >= 4 = walk down stairs.
                2 => self.transition_to(
                    CreatureAnimStateKind::AttackPrimary,
                    PyramidHeadAnimClips::KNIFE_SWING,
                    0.0,
                    Some((
                        PyramidHeadAnimClips::ATTACK_HIT_START,
                        PyramidHeadAnimClips::ATTACK_HIT_END,
                    )),
                    None,
                ),
                3 => self.transition_to(
                    CreatureAnimStateKind::AttackSecondary,
                    PyramidHeadAnimClips::OVERHEAD_EXECUTION,
                    0.0,
                    Some((
                        PyramidHeadAnimClips::OVERHEAD_HIT_START,
                        PyramidHeadAnimClips::OVERHEAD_HIT_END,
                    )),
                    None,
                ),
                s if s >= 4 => self.transition_to(
                    CreatureAnimStateKind::Locomotion,
                    PyramidHeadAnimClips::WALK,
                    PyramidHeadAnimClips::WALK_ROOT_MOTION_PER_FRAME,
                    None,
                    None,
                ),
                _ => self.transition_to(
                    CreatureAnimStateKind::Idle,
                    PyramidHeadAnimClips::STAND,
                    0.0,
                    None,
                    None,
                ),
            },
            RedState::Wander | RedState::Chase | RedState::Hunt | RedState::Stairs => {
                self.transition_to(
                    CreatureAnimStateKind::Locomotion,
                    PyramidHeadAnimClips::WALK,
                    PyramidHeadAnimClips::WALK_ROOT_MOTION_PER_FRAME,
                    None,
                    None,
                );
            }
            RedState::Attack => {
                if ctrl.active_attack_id == Some(RED_ATTACK_ID_CLEAVE_PC) {
                    self.transition_to(
                        CreatureAnimStateKind::AttackSecondary,
                        PyramidHeadAnimClips::OVERHEAD_EXECUTION,
                        0.0,
                        Some((
                            PyramidHeadAnimClips::OVERHEAD_HIT_START,
                            PyramidHeadAnimClips::OVERHEAD_HIT_END,
                        )),
                        None,
                    );
                } else {
                    self.transition_to(
                        CreatureAnimStateKind::AttackPrimary,
                        PyramidHeadAnimClips::KNIFE_SWING,
                        0.0,
                        Some((
                            PyramidHeadAnimClips::ATTACK_HIT_START,
                            PyramidHeadAnimClips::ATTACK_HIT_END,
                        )),
                        None,
                    );
                }
            }
            RedState::Grab => {
                let clip = if ctrl.is_hugging_player {
                    PyramidHeadAnimClips::CHOKE_HOLD
                } else {
                    PyramidHeadAnimClips::CHOKE_LIFT
                };
                self.transition_to(
                    CreatureAnimStateKind::AttackSecondary,
                    clip,
                    0.0,
                    None,
                    None,
                );
            }
        }
    }

    /// Synchronize Twin Pyramid Head (`chr/oni`, `enONIAnimeExec` `en_oni.c`) animation from FSM state,
    /// using authentic `SLUS_202.28` `EnONIAnime` (`0x0034c690`) -> `oni_anim` (`0x00396ea0`) clips.
    pub fn sync_twin_pyramid_head(&mut self, ctrl: &TwinPyramidHeadController) {
        match ctrl.state {
            OniState::Wait | OniState::Confuse => {
                self.transition_to(
                    CreatureAnimStateKind::Idle,
                    TwinPyramidHeadAnimClips::STAND,
                    0.0,
                    None,
                    None,
                );
            }
            OniState::Suicide => {
                // `enONICtrlSuicide` (`SLUS_202.28` `0x0022ac80`): sub_state 0..=1 walks to
                // `ONI_SUICIDE_POINTS` in the center of `ru25`, then enters suicide pose.
                if ctrl.sub_state <= 1 {
                    self.transition_to(
                        CreatureAnimStateKind::Locomotion,
                        TwinPyramidHeadAnimClips::WALK,
                        TwinPyramidHeadAnimClips::WALK_ROOT_MOTION_PER_FRAME,
                        None,
                        None,
                    );
                } else {
                    self.transition_to(
                        CreatureAnimStateKind::Idle,
                        TwinPyramidHeadAnimClips::SUICIDE,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            OniState::Wander | OniState::Chase | OniState::BothAttack | OniState::Berserk => {
                self.transition_to(
                    CreatureAnimStateKind::Locomotion,
                    TwinPyramidHeadAnimClips::WALK,
                    TwinPyramidHeadAnimClips::WALK_ROOT_MOTION_PER_FRAME,
                    None,
                    None,
                );
            }
            OniState::Attack => {
                self.transition_to(
                    CreatureAnimStateKind::AttackPrimary,
                    TwinPyramidHeadAnimClips::SPEAR_THRUST,
                    0.0,
                    Some((
                        TwinPyramidHeadAnimClips::THRUST_HIT_START,
                        TwinPyramidHeadAnimClips::THRUST_HIT_END,
                    )),
                    None,
                );
            }
            OniState::Attack3 => match ctrl.sub_state {
                // `enONICtrlAttack3` (`SLUS_202.28` `0x0022a2f0`):
                // sub 0..=1 = wind-up (`SPIN_START`), sub 2 = spin (`SPIN_LOOP`), sub >= 3 = recovery (`SPIN_END`).
                0..=1 => self.transition_to(
                    CreatureAnimStateKind::AttackSecondary,
                    TwinPyramidHeadAnimClips::SPIN_START,
                    0.0,
                    None,
                    None,
                ),
                2 => self.transition_to(
                    CreatureAnimStateKind::AttackPrimary,
                    TwinPyramidHeadAnimClips::SPIN_LOOP,
                    0.0,
                    Some((
                        TwinPyramidHeadAnimClips::SPIN_HIT_START,
                        TwinPyramidHeadAnimClips::SPIN_HIT_END,
                    )),
                    None,
                ),
                _ => self.transition_to(
                    CreatureAnimStateKind::AttackSecondary,
                    TwinPyramidHeadAnimClips::SPIN_END,
                    0.0,
                    None,
                    None,
                ),
            },
            OniState::Damage => {
                if self.state() != CreatureAnimStateKind::Flinch {
                    self.transition_to(
                        CreatureAnimStateKind::Flinch,
                        TwinPyramidHeadAnimClips::DAMAGE,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            OniState::Dead => {
                if self.state() != CreatureAnimStateKind::Knockdown {
                    self.transition_to(
                        CreatureAnimStateKind::Knockdown,
                        TwinPyramidHeadAnimClips::DEAD,
                        0.0,
                        None,
                        None,
                    );
                }
            }
        }
    }

    /// Synchronize Mary / Maria Final Boss (`chr/bos`, `enBOSAnimeExec` `en_bos.c`) animation.
    pub fn sync_mary_boss(&mut self, ctrl: &MaryBossController) {
        match ctrl.state {
            BosState::Approach | BosState::Distance | BosState::Generate => {
                self.transition_to(
                    CreatureAnimStateKind::Locomotion,
                    MaryBossAnimClips::HOVER_IDLE,
                    MaryBossAnimClips::HOVER_ROOT_MOTION_PER_FRAME,
                    None,
                    None,
                );
            }
            BosState::Attack | BosState::Attack2 => {
                if ctrl.is_hugging_player {
                    self.transition_to(
                        CreatureAnimStateKind::AttackSecondary,
                        MaryBossAnimClips::CHOKE_HOLD,
                        0.0,
                        None,
                        None,
                    );
                } else {
                    self.transition_to(
                        CreatureAnimStateKind::AttackPrimary,
                        MaryBossAnimClips::LUNGE_CATCH,
                        0.0,
                        Some((
                            MaryBossAnimClips::ATTACK_HIT_START,
                            MaryBossAnimClips::ATTACK_HIT_END,
                        )),
                        None,
                    );
                }
            }
            BosState::Dead => {
                if self.state() != CreatureAnimStateKind::Knockdown {
                    let clip = if ctrl.is_phase2_floor {
                        MaryBossAnimClips::FLOOR_BODY
                    } else {
                        MaryBossAnimClips::DEATH_FALL
                    };
                    self.transition_to(CreatureAnimStateKind::Knockdown, clip, 0.0, None, None);
                }
            }
        }
    }

    /// Synchronize Eddie Boss (`chr/edb`, `enEDBAnimeExec` `en_edb.c`) animation from FSM state.
    pub fn sync_eddie(&mut self, ctrl: &EddieController) {
        match ctrl.state {
            EdbState::Hidden => {
                if ctrl.sub_state == 4 {
                    self.transition_to(
                        CreatureAnimStateKind::AttackSecondary,
                        EddieBossAnimClips::RELOAD_TURN,
                        0.0,
                        None,
                        None,
                    );
                } else if ctrl.sub_state == 1 {
                    self.transition_to(
                        CreatureAnimStateKind::Locomotion,
                        EddieBossAnimClips::RUN,
                        0.0,
                        None,
                        None,
                    );
                } else {
                    self.transition_to(
                        CreatureAnimStateKind::Idle,
                        EddieBossAnimClips::STAND,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            EdbState::Approach | EdbState::Search => {
                self.transition_to(
                    CreatureAnimStateKind::Locomotion,
                    EddieBossAnimClips::WALK,
                    0.0,
                    None,
                    None,
                );
            }
            EdbState::Away | EdbState::Escape | EdbState::Escape2 => {
                if ctrl.state == EdbState::Escape && ctrl.sub_state == 3 {
                    self.transition_to(
                        CreatureAnimStateKind::AttackSecondary,
                        EddieBossAnimClips::RELOAD_TURN,
                        0.0,
                        None,
                        None,
                    );
                } else {
                    self.transition_to(
                        CreatureAnimStateKind::Locomotion,
                        EddieBossAnimClips::RUN,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            EdbState::Shoot => match ctrl.sub_state {
                // `enEDBCtrlShoot` (`SLUS_202.28` `0x0014a920` / `sh2pc 0x004b34a0`):
                // sub 2 = aim (`AIM_STEP_LEFT`), sub 3 = fire (`SHOOT_REVOLVER`), sub >= 4 = reload (`RELOAD_TURN`).
                0..=2 => self.transition_to(
                    CreatureAnimStateKind::AttackSecondary,
                    EddieBossAnimClips::AIM_STEP_LEFT,
                    0.0,
                    None,
                    None,
                ),
                3 => self.transition_to(
                    CreatureAnimStateKind::AttackPrimary,
                    EddieBossAnimClips::SHOOT_REVOLVER,
                    0.0,
                    None,
                    None,
                ),
                _ => self.transition_to(
                    CreatureAnimStateKind::Flinch,
                    EddieBossAnimClips::RELOAD_TURN,
                    0.0,
                    None,
                    None,
                ),
            },
            EdbState::Punch => {
                if ctrl.sub_state <= 1 {
                    self.transition_to(
                        CreatureAnimStateKind::Locomotion,
                        EddieBossAnimClips::RUN,
                        0.0,
                        None,
                        None,
                    );
                } else {
                    self.transition_to(
                        CreatureAnimStateKind::AttackSecondary,
                        EddieBossAnimClips::MELEE_PUNCH,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            EdbState::Damage => {
                if self.state() != CreatureAnimStateKind::Flinch {
                    self.transition_to(
                        CreatureAnimStateKind::Flinch,
                        EddieBossAnimClips::DAMAGE_CLIPS[0],
                        0.0,
                        None,
                        None,
                    );
                }
            }
            EdbState::Dead => {
                if self.state() != CreatureAnimStateKind::Knockdown {
                    self.transition_to(
                        CreatureAnimStateKind::Knockdown,
                        EddieBossAnimClips::DAMAGE_CLIPS[0],
                        0.0,
                        None,
                        None,
                    );
                }
            }
        }
    }
}
