//! Flesh Lips (`chr/ike`, `en_ike.c`), Abstract Daddy (`chr/pap`, `en_pap.c`), and
//! Mandarin (`chr/arm`, `en_arm.c`) 1:1 animation synchronization.

use crate::ai::creatures::abstract_daddy::{AbstractDaddyController, PapState};
use crate::ai::creatures::anim::{
    AbstractDaddyAnimClips, CreatureAnimStateKind, CreatureAnimationController, FleshLipsAnimClips,
    MandarinAnimClips,
};
use crate::ai::creatures::flesh_lips::{FleshLipsController, IkeState};
use crate::ai::creatures::mandarin::{ArmState, MandarinController};

impl CreatureAnimationController {
    /// Synchronize Abstract Daddy (`chr/pap`, `enPAPAnimeExec` `en_pap.c`) animation from FSM state.
    pub fn sync_abstract_daddy(&mut self, ctrl: &AbstractDaddyController) {
        if ctrl.is_event_actor {
            // `enPAPInitData` (`SLUS 0x0015a060` L87): `sub_type == 0x0d` plays `slot 0x19` (`FLOOR_WRITHE`).
            self.transition_to(
                CreatureAnimStateKind::Knockdown,
                AbstractDaddyAnimClips::FLOOR_WRITHE,
                0.0,
                None,
                None,
            );
            return;
        }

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
                // `enPAPCtrlAttack` (`SLUS 0x0015b160` / `sh2pc 0x004b75f0`):
                // - `sub 0|1`: `LUNGE_GRAB` (`0x1c`, `50..=69`) or `REAR_LUNGE_GRAB` (`0x1f`, `622..=641`)
                // - `sub 2`: `STRUGGLE_HOLD` (`0x03`, `70..=93`) or `REAR_STRUGGLE_HOLD` (`0x04`, `642..=665`)
                // - `sub >= 3`: `STRUGGLE_RELEASE` (`0x1d`, `94..=113`) or `REAR_STRUGGLE_RELEASE` (`0x20`, `666..=685`)
                if ctrl.sub_state == 2 {
                    let clip = if ctrl.is_rear_grab {
                        AbstractDaddyAnimClips::REAR_STRUGGLE_HOLD
                    } else {
                        AbstractDaddyAnimClips::STRUGGLE_HOLD
                    };
                    self.transition_to(
                        CreatureAnimStateKind::AttackSecondary,
                        clip,
                        0.0,
                        None,
                        None,
                    );
                } else if ctrl.sub_state >= 3 {
                    let clip = if ctrl.is_rear_grab {
                        AbstractDaddyAnimClips::REAR_STRUGGLE_RELEASE
                    } else {
                        AbstractDaddyAnimClips::STRUGGLE_RELEASE
                    };
                    self.transition_to(CreatureAnimStateKind::Recovery, clip, 0.0, None, None);
                } else {
                    let clip = if ctrl.is_rear_grab {
                        AbstractDaddyAnimClips::REAR_LUNGE_GRAB
                    } else {
                        AbstractDaddyAnimClips::LUNGE_GRAB
                    };
                    let hit = if ctrl.is_rear_grab {
                        (clip.start_frame, clip.end_frame)
                    } else {
                        (
                            AbstractDaddyAnimClips::ATTACK_HIT_START,
                            AbstractDaddyAnimClips::ATTACK_HIT_END,
                        )
                    };
                    self.transition_to(
                        CreatureAnimStateKind::AttackPrimary,
                        clip,
                        0.0,
                        Some(hit),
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
            PapState::Confuse => {
                self.transition_to(
                    CreatureAnimStateKind::Idle,
                    AbstractDaddyAnimClips::STAND,
                    0.0,
                    None,
                    None,
                );
            }
            PapState::Down => {
                // `enPAPCtrlDown` (`SLUS 0x0015baf0`): `sub_state == 2` plays `slot 0x17` (`GET_UP` `522..=554`).
                if ctrl.sub_state == 2 {
                    self.transition_to(
                        CreatureAnimStateKind::Recovery,
                        AbstractDaddyAnimClips::GET_UP,
                        0.0,
                        None,
                        None,
                    );
                } else if self.state() != CreatureAnimStateKind::Knockdown {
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
        }
    }

    /// Synchronize Mandarin (`chr/arm`, `enARMAnimeExec` `en_arm.c`) animation from FSM state.
    pub fn sync_mandarin(&mut self, ctrl: &MandarinController) {
        match ctrl.state {
            ArmState::Wander | ArmState::Turn => {
                if ctrl.active_hand.is_none() {
                    // `enARMInitData` (`SLUS 0x002396b0:58`): initial hanging idle (`EnARMAnime[1]`, `0..=48`).
                    self.transition_to(
                        CreatureAnimStateKind::Idle,
                        MandarinAnimClips::HANG_IDLE,
                        0.0,
                        None,
                        None,
                    );
                } else if ctrl.active_attack_id.is_some() {
                    // `enARMCtrlWander` (`0x00239a00:262`) & `enARMCtrlTurn` (`0x00239d50:328`):
                    // alternates left (`EnARMAnime[4]` `83..=99`) and right (`EnARMAnime[5]` `100..=116`).
                    if ctrl.active_hand == Some(1) {
                        self.transition_to(
                            CreatureAnimStateKind::AttackSecondary,
                            MandarinAnimClips::TENTACLE_STRIKE_RIGHT,
                            MandarinAnimClips::CRAWL_RIGHT_ROOT_MOTION_PER_FRAME,
                            Some((
                                MandarinAnimClips::ATTACK_RIGHT_HIT_START,
                                MandarinAnimClips::ATTACK_RIGHT_HIT_END,
                            )),
                            None,
                        );
                    } else {
                        self.transition_to(
                            CreatureAnimStateKind::AttackPrimary,
                            MandarinAnimClips::TENTACLE_STRIKE,
                            MandarinAnimClips::CRAWL_ROOT_MOTION_PER_FRAME,
                            Some((
                                MandarinAnimClips::ATTACK_HIT_START,
                                MandarinAnimClips::ATTACK_HIT_END,
                            )),
                            None,
                        );
                    }
                } else {
                    // `enARMCtrlWander` (`0x00239a00:259`) & `enARMCtrlTurn` (`0x00239d50:332`):
                    // alternates non-looping left (`EnARMAnime[2]` `49..=65`) and right
                    // (`EnARMAnime[3]` `66..=82`) hand-over-hand crawl steps.
                    let (clip, root_motion) = if ctrl.active_hand == Some(1) {
                        (
                            MandarinAnimClips::CRAWL_RIGHT,
                            MandarinAnimClips::CRAWL_RIGHT_ROOT_MOTION_PER_FRAME,
                        )
                    } else {
                        (
                            MandarinAnimClips::CRAWL,
                            MandarinAnimClips::CRAWL_ROOT_MOTION_PER_FRAME,
                        )
                    };
                    self.transition_to(
                        CreatureAnimStateKind::Locomotion,
                        clip,
                        root_motion,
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
            // `enIKECtrlWait`/`Appearance`/`Move`/`Chase`/`Kick`/`Swing`: all use `slot 0x01` (`aid 5601`, `0..=22`).
            IkeState::Wait => {
                self.transition_to(
                    CreatureAnimStateKind::Idle,
                    FleshLipsAnimClips::HANG_IDLE,
                    0.0,
                    None,
                    None,
                );
            }
            IkeState::Appearance
            | IkeState::Move
            | IkeState::Chase
            | IkeState::Kick
            | IkeState::Swing => {
                self.transition_to(
                    CreatureAnimStateKind::Locomotion,
                    FleshLipsAnimClips::GLIDE_ADVANCE,
                    FleshLipsAnimClips::SWING_ROOT_MOTION_PER_FRAME,
                    None,
                    None,
                );
            }
            IkeState::Attack => {
                // `enIKECtrlAttack` (`SLUS 0x00151f70`):
                // - `sub 0|1`: `GRAB_DESCEND` (slot 2, `23..=54`, hit `51..=54`)
                // - `sub 2`: `GRAB_LATCH` (slot 3, `55..=69` @ 15 fps)
                // - `sub 3`: `CHOKE_HOLD` (slot 4, `87..=110`)
                // - `sub 4`: `RELEASE` (slot 5, `111..=125`) if breakout, else `GRAB_WHIFF` (slot 6, `71..=86`)
                match ctrl.sub_state {
                    2 => {
                        self.transition_to(
                            CreatureAnimStateKind::AttackSecondary,
                            FleshLipsAnimClips::GRAB_LATCH,
                            0.0,
                            None,
                            None,
                        );
                    }
                    3 => {
                        self.transition_to(
                            CreatureAnimStateKind::AttackSecondary,
                            FleshLipsAnimClips::CHOKE_HOLD,
                            0.0,
                            None,
                            None,
                        );
                    }
                    4.. => {
                        let clip = if ctrl.was_grab_hit {
                            FleshLipsAnimClips::RELEASE
                        } else {
                            FleshLipsAnimClips::GRAB_WHIFF
                        };
                        self.transition_to(CreatureAnimStateKind::Recovery, clip, 0.0, None, None);
                    }
                    _ => {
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
            }
            IkeState::Attack2 => {
                // `enIKECtrlAttack2` (`SLUS 0x00152300` / `sh2pc 0x004b9b30`):
                // Plays `KICK_THRASH` (`slot 7`, `aid 5619`, `466..=493`, hit `477..=480`).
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
            IkeState::TakePlayer => {
                self.transition_to(
                    CreatureAnimStateKind::AttackSecondary,
                    FleshLipsAnimClips::CHOKE_HOLD,
                    0.0,
                    None,
                    None,
                );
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
                // `enIKECtrlDead` (`SLUS 0x001528d0` / `sh2pc 0x004b9df0`):
                // `sub 0..=2` glides to ceiling rail edge (`GLIDE_ADVANCE`); `sub >= 3` plays `FALL_DEATH`.
                if ctrl.sub_state < 3 {
                    self.transition_to(
                        CreatureAnimStateKind::Locomotion,
                        FleshLipsAnimClips::GLIDE_ADVANCE,
                        FleshLipsAnimClips::SWING_ROOT_MOTION_PER_FRAME,
                        None,
                        None,
                    );
                } else if self.state() != CreatureAnimStateKind::Knockdown {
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
}
