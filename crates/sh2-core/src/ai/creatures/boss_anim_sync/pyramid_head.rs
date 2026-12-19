//! Pyramid Head (`chr/red`, `en_red.c`) and Twin Pyramid Heads (`chr/oni`, `en_oni.c`)
//! 1:1 animation synchronization.

use crate::ai::creatures::anim::{
    CreatureAnimStateKind, CreatureAnimationController, PyramidHeadAnimClips,
    TwinPyramidHeadAnimClips,
};
use crate::ai::creatures::pyramid_head::{
    PyramidHeadController, RedState, RED_ATTACK_ID_CLEAVE_PC, RED_ATTACK_ID_SHOVE_PC,
};
use crate::ai::creatures::twin_pyramid_head::{OniState, TwinPyramidHeadController};

impl CreatureAnimationController {
    /// Synchronize Pyramid Head (`chr/red`, `enREDAnimeExec` `en_red.c`) animation from FSM state.
    pub fn sync_pyramid_head_controller(&mut self, ctrl: &PyramidHeadController) {
        if ctrl.is_event_actor {
            // `enREDCtrlEvent` (`SLUS 0x0015d8c0`): `variant == 0` (`ap50` behind bars) plays
            // `EnREDAnime[10]` (`aid 5311`, `324..=372`); `variant == 1` (roof) walks (`WALK`).
            let (kind, clip, rm) = if ctrl.work_variant == 1 {
                (
                    CreatureAnimStateKind::Locomotion,
                    PyramidHeadAnimClips::WALK,
                    PyramidHeadAnimClips::WALK_ROOT_MOTION_PER_FRAME,
                )
            } else {
                (
                    CreatureAnimStateKind::Idle,
                    PyramidHeadAnimClips::EVENT_IDLE_BARS,
                    0.0,
                )
            };
            self.transition_to(kind, clip, rm, None, None);
            return;
        }

        match ctrl.state {
            // `enREDCtrlOnlyWalk` (`0x0015f3a0`) maps `RedState::Stand` to `WALK` (`slot 1`).
            RedState::Wander
            | RedState::Chase
            | RedState::Hunt
            | RedState::Stairs
            | RedState::Stand => {
                self.transition_to(
                    CreatureAnimStateKind::Locomotion,
                    PyramidHeadAnimClips::WALK,
                    PyramidHeadAnimClips::WALK_ROOT_MOTION_PER_FRAME,
                    None,
                    None,
                );
            }
            RedState::Confuse => {
                // `enREDCtrlConfuse` (`0x0015eb40`): `sub_state 4|5` swings Great Knife at nearby
                // enemy (`slot 3`), otherwise holds `STAND` (`slot 2`).
                if matches!(ctrl.sub_state, 4 | 5) {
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
                } else {
                    self.transition_to(
                        CreatureAnimStateKind::Idle,
                        PyramidHeadAnimClips::STAND,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            RedState::Leave => {
                // `enREDCtrlBattleEnd` (`SLUS 0x0015eeb0` / `sh2pc 0x004c0a70`):
                // - `sub_state 0..=1`: stairwell guard idle (`STAND`, slot 2)
                // - `sub_state 2`: Great Knife swing counter (`KNIFE_SWING`, slot 3)
                // - `sub_state 3`: Great Knife overhead counter (`OVERHEAD_EXECUTION`, slot 4)
                // - `sub_state >= 4`: walking down stairwell waypoints (`WALK`, slot 1)
                match ctrl.sub_state {
                    0 | 1 => {
                        self.transition_to(
                            CreatureAnimStateKind::Idle,
                            PyramidHeadAnimClips::STAND,
                            0.0,
                            None,
                            None,
                        );
                    }
                    2 => {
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
                    3 => {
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
                    }
                    _ => {
                        self.transition_to(
                            CreatureAnimStateKind::Locomotion,
                            PyramidHeadAnimClips::WALK,
                            PyramidHeadAnimClips::WALK_ROOT_MOTION_PER_FRAME,
                            None,
                            None,
                        );
                    }
                }
            }
            RedState::Attack => match ctrl.active_attack_id {
                Some(RED_ATTACK_ID_CLEAVE_PC) => {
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
                }
                Some(RED_ATTACK_ID_SHOVE_PC) => {
                    self.transition_to(
                        CreatureAnimStateKind::AttackPrimary,
                        PyramidHeadAnimClips::SHOVE,
                        0.0,
                        Some((
                            PyramidHeadAnimClips::SHOVE_HIT_START,
                            PyramidHeadAnimClips::SHOVE_HIT_END,
                        )),
                        None,
                    );
                }
                _ => {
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
            },
            RedState::Grab => {
                // `enREDCtrlSeize` (`SLUS 0x0015e7d0` / `sh2pc 0x004c0530`):
                // - `sub_state 0..=1`: `SEIZE_REACH` (slot 6, `245..=255`, hit `253..=255`)
                // - `sub_state 2`: `CHOKE_LIFT` (slot 7, `256..=270` @ 15 fps)
                // - `sub_state 3`: `CHOKE_HOLD` (slot 8, `271..=294`)
                // - `sub_state >= 4`: `CHOKE_RELEASE` (slot 9, `295..=305`)
                match ctrl.sub_state {
                    2 => {
                        self.transition_to(
                            CreatureAnimStateKind::AttackSecondary,
                            PyramidHeadAnimClips::CHOKE_LIFT,
                            0.0,
                            None,
                            None,
                        );
                    }
                    3 => {
                        self.transition_to(
                            CreatureAnimStateKind::AttackSecondary,
                            PyramidHeadAnimClips::CHOKE_HOLD,
                            0.0,
                            None,
                            None,
                        );
                    }
                    4.. => {
                        self.transition_to(
                            CreatureAnimStateKind::Recovery,
                            PyramidHeadAnimClips::CHOKE_RELEASE,
                            0.0,
                            None,
                            None,
                        );
                    }
                    _ => {
                        self.transition_to(
                            CreatureAnimStateKind::AttackPrimary,
                            PyramidHeadAnimClips::SEIZE_REACH,
                            0.0,
                            Some((
                                PyramidHeadAnimClips::SEIZE_HIT_START,
                                PyramidHeadAnimClips::SEIZE_HIT_END,
                            )),
                            None,
                        );
                    }
                }
            }
        }
    }

    /// Synchronize Twin Pyramid Head (`chr/oni`, `enONIAnimeExec` `en_oni.c`) animation from FSM state.
    pub fn sync_twin_pyramid_head(&mut self, ctrl: &TwinPyramidHeadController) {
        match ctrl.state {
            OniState::Wander | OniState::Chase | OniState::BothAttack | OniState::Berserk => {
                self.transition_to(
                    CreatureAnimStateKind::Locomotion,
                    TwinPyramidHeadAnimClips::WALK,
                    TwinPyramidHeadAnimClips::WALK_ROOT_MOTION_PER_FRAME,
                    None,
                    None,
                );
            }
            OniState::Suicide => {
                // `enONICtrlSuicide` (`SLUS 0x0022ac80`):
                // - `sub_state <= 1`: march to `suicide_point[twin_idx]` (`WALK`, slot 1)
                // - `sub_state == 2`: anti-blocking spear thrust (`SPEAR_THRUST`, slot 3)
                // - `sub_state >= 3`: arrived & facing target (`STAND`, slot 2, `0..=17`)
                match ctrl.sub_state {
                    0 | 1 => {
                        self.transition_to(
                            CreatureAnimStateKind::Locomotion,
                            TwinPyramidHeadAnimClips::WALK,
                            TwinPyramidHeadAnimClips::WALK_ROOT_MOTION_PER_FRAME,
                            None,
                            None,
                        );
                    }
                    2 => {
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
                    _ => {
                        self.transition_to(
                            CreatureAnimStateKind::Idle,
                            TwinPyramidHeadAnimClips::STAND,
                            0.0,
                            None,
                            None,
                        );
                    }
                }
            }
            OniState::Wait => {
                self.transition_to(
                    CreatureAnimStateKind::Idle,
                    TwinPyramidHeadAnimClips::STAND,
                    0.0,
                    None,
                    None,
                );
            }
            OniState::Confuse => {
                if matches!(ctrl.sub_state, 4 | 5) {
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
                } else {
                    self.transition_to(
                        CreatureAnimStateKind::Idle,
                        TwinPyramidHeadAnimClips::STAND,
                        0.0,
                        None,
                        None,
                    );
                }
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
            OniState::Attack3 => {
                // `enONICtrlAttack3` (`SLUS 0x0022a2f0`):
                // `sub 0|1`: `SPIN_START` (223..=235), `sub 2`: `SPIN_LOOP` (236..=264), `sub 3`: `SPIN_END` (265..=277).
                match ctrl.sub_state {
                    0 | 1 => {
                        self.transition_to(
                            CreatureAnimStateKind::AttackSecondary,
                            TwinPyramidHeadAnimClips::SPIN_START,
                            0.0,
                            None,
                            None,
                        );
                    }
                    2 => {
                        self.transition_to(
                            CreatureAnimStateKind::AttackSecondary,
                            TwinPyramidHeadAnimClips::SPIN_LOOP,
                            0.0,
                            Some((
                                TwinPyramidHeadAnimClips::SPIN_HIT_START,
                                TwinPyramidHeadAnimClips::SPIN_HIT_END,
                            )),
                            None,
                        );
                    }
                    _ => {
                        self.transition_to(
                            CreatureAnimStateKind::AttackSecondary,
                            TwinPyramidHeadAnimClips::SPIN_END,
                            0.0,
                            None,
                            None,
                        );
                    }
                }
            }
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
