//! Eddie (`chr/edb`, `en_edb.c`) and Mary / Maria Final Boss (`chr/bos`, `en_bos.c`)
//! 1:1 animation synchronization.

use crate::ai::creatures::anim::{
    CreatureAnimStateKind, CreatureAnimationController, EddieBossAnimClips, MaryBossAnimClips,
};
use crate::ai::creatures::eddie::{EdbState, EddieController};
use crate::ai::creatures::mary::{BosState, MaryBossController};

impl CreatureAnimationController {
    /// Synchronize Mary / Maria Final Boss (`chr/bos`, `enBOSAnimeExec` `en_bos.c`) animation from FSM state.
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
            BosState::Attack => {
                // `enBOSCtrlAttack` (`SLUS 0x00140450`):
                // - `sub 0|1`: `LUNGE_CATCH` (slot 2, `59..=73`, hit `70..=73`)
                // - `sub 2`: `LIFT_CARRY` (slot 3, `74..=88` @ PC 22.5 fps)
                // - `sub 3`: `CHOKE_HOLD` (slot 4, `89..=112`)
                // - `sub >= 4`: `RELEASE` (slot 5, `113..=136`) if grabbed, else `MISS_RECOVERY` (slot 6, `137..=145`)
                match ctrl.sub_state {
                    2 => {
                        self.transition_to(
                            CreatureAnimStateKind::AttackSecondary,
                            MaryBossAnimClips::LIFT_CARRY,
                            0.0,
                            None,
                            None,
                        );
                    }
                    3 => {
                        self.transition_to(
                            CreatureAnimStateKind::AttackSecondary,
                            MaryBossAnimClips::CHOKE_HOLD,
                            0.0,
                            None,
                            None,
                        );
                    }
                    4.. => {
                        let clip = if ctrl.was_grab_hit {
                            MaryBossAnimClips::RELEASE
                        } else {
                            MaryBossAnimClips::MISS_RECOVERY
                        };
                        self.transition_to(CreatureAnimStateKind::Recovery, clip, 0.0, None, None);
                    }
                    _ => {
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
            }
            BosState::Attack2 => {
                // `enBOSCtrlAttack2` (`SLUS 0x00140720`):
                // Plays `TENTACLE_WHIP` (`slot 7`, `aid 5808`, `173..=196`, hit `180..=182` from `SH2_ATTACK_LIST[67]`).
                self.transition_to(
                    CreatureAnimStateKind::AttackSecondary,
                    MaryBossAnimClips::TENTACLE_WHIP,
                    0.0,
                    Some((
                        MaryBossAnimClips::TENTACLE_HIT_START,
                        MaryBossAnimClips::TENTACLE_HIT_END,
                    )),
                    None,
                );
            }
            BosState::Dead => {
                if ctrl.is_phase2_floor {
                    self.transition_to(
                        CreatureAnimStateKind::Knockdown,
                        MaryBossAnimClips::FLOOR_BODY,
                        0.0,
                        None,
                        None,
                    );
                } else if self.state() != CreatureAnimStateKind::Knockdown {
                    // `sh2pc 0x004b4ca0`: Phase 1 death plays `slot 8` (`aid 5807`, `146..=172`).
                    self.transition_to(
                        CreatureAnimStateKind::Knockdown,
                        MaryBossAnimClips::DEATH_FALL,
                        0.0,
                        None,
                        None,
                    );
                }
            }
        }
    }

    /// Synchronize Eddie Boss (`chr/edb`, `enEDBAnimeExec` `en_edb.c`) animation from FSM state.
    pub fn sync_eddie(&mut self, ctrl: &EddieController) {
        let turn_clip = if ctrl.turn_dir_left {
            EddieBossAnimClips::TURN_LEFT
        } else {
            EddieBossAnimClips::TURN_RIGHT
        };
        match ctrl.state {
            // `enEDBCtrlApproach`, `enEDBCtrlSearch`: `WALK` (`slot 2`, `10..=33`).
            EdbState::Approach | EdbState::Search => {
                self.transition_to(
                    CreatureAnimStateKind::Locomotion,
                    EddieBossAnimClips::WALK,
                    EddieBossAnimClips::WALK_ROOT_MOTION_PER_FRAME,
                    None,
                    None,
                );
            }
            // `enEDBCtrlAway` (`0x00149970`): `sub 2` plays `TURN_LEFT`/`TURN_RIGHT` (`slot 4`/`5`),
            // otherwise `WALK` (`slot 2`).
            EdbState::Away => {
                if ctrl.sub_state == 2 {
                    self.transition_to(CreatureAnimStateKind::Recovery, turn_clip, 0.0, None, None);
                } else {
                    self.transition_to(
                        CreatureAnimStateKind::Locomotion,
                        EddieBossAnimClips::WALK,
                        EddieBossAnimClips::WALK_ROOT_MOTION_PER_FRAME,
                        None,
                        None,
                    );
                }
            }
            EdbState::Hidden => match ctrl.sub_state {
                1 => {
                    self.transition_to(
                        CreatureAnimStateKind::Locomotion,
                        EddieBossAnimClips::RUN,
                        EddieBossAnimClips::RUN_ROOT_MOTION_PER_FRAME,
                        None,
                        None,
                    );
                }
                2 => {
                    self.transition_to(CreatureAnimStateKind::Recovery, turn_clip, 0.0, None, None);
                }
                4 => {
                    self.transition_to(
                        CreatureAnimStateKind::Recovery,
                        EddieBossAnimClips::RELOAD_TURN,
                        0.0,
                        None,
                        None,
                    );
                }
                _ => {
                    self.transition_to(
                        CreatureAnimStateKind::Idle,
                        EddieBossAnimClips::STAND,
                        0.0,
                        None,
                        None,
                    );
                }
            },
            EdbState::Escape => {
                // `enEDBCtrlEscape` (`SLUS 0x0014a4a0` / `sh2pc 0x004b2b90..0x004b3204`):
                // - `sub 1 | 4 | 5`: `TURN_LEFT` / `TURN_RIGHT` (`slot 4` / `5`), with
                //   `enEDBAnimeReset` force-restart on `sub 5` chained pivots (`0x004b3034`/`0x004b3064`)
                // - `sub 3`: `RELOAD_TURN` (`slot 9`)
                // - `sub 6`: `AIM_DRAW` (`slot 6`)
                // - otherwise: `RUN` (`slot 3`)
                match ctrl.sub_state {
                    1 | 4 | 5 => {
                        if ctrl.turn_restart_seq != self.eddie_turn_restart_seq {
                            self.eddie_turn_restart_seq = ctrl.turn_restart_seq;
                            self.restart_transition_to(
                                CreatureAnimStateKind::Recovery,
                                turn_clip,
                                0.0,
                                None,
                                None,
                            );
                        } else {
                            self.transition_to(
                                CreatureAnimStateKind::Recovery,
                                turn_clip,
                                0.0,
                                None,
                                None,
                            );
                        }
                    }
                    3 => {
                        self.transition_to(
                            CreatureAnimStateKind::Recovery,
                            EddieBossAnimClips::RELOAD_TURN,
                            0.0,
                            None,
                            None,
                        );
                    }
                    6 => {
                        self.transition_to(
                            CreatureAnimStateKind::AttackPrimary,
                            EddieBossAnimClips::AIM_DRAW,
                            0.0,
                            None,
                            None,
                        );
                    }
                    _ => {
                        self.transition_to(
                            CreatureAnimStateKind::Locomotion,
                            EddieBossAnimClips::RUN,
                            EddieBossAnimClips::RUN_ROOT_MOTION_PER_FRAME,
                            None,
                            None,
                        );
                    }
                }
            }
            EdbState::Escape2 => match ctrl.sub_state {
                2 => {
                    self.transition_to(
                        CreatureAnimStateKind::AttackSecondary,
                        EddieBossAnimClips::MELEE_PUNCH,
                        0.0,
                        Some((
                            EddieBossAnimClips::PUNCH_HIT_START,
                            EddieBossAnimClips::PUNCH_HIT_END,
                        )),
                        None,
                    );
                }
                3 => {
                    self.transition_to(
                        CreatureAnimStateKind::Recovery,
                        EddieBossAnimClips::RELOAD_TURN,
                        0.0,
                        None,
                        None,
                    );
                }
                5 => {
                    self.transition_to(
                        CreatureAnimStateKind::AttackPrimary,
                        EddieBossAnimClips::AIM_DRAW,
                        0.0,
                        None,
                        None,
                    );
                }
                6 => {
                    self.transition_to(
                        CreatureAnimStateKind::AttackPrimary,
                        EddieBossAnimClips::SHOOT_REVOLVER,
                        0.0,
                        Some((
                            EddieBossAnimClips::SHOOT_HIT_START,
                            EddieBossAnimClips::SHOOT_HIT_END,
                        )),
                        None,
                    );
                }
                _ => {
                    self.transition_to(
                        CreatureAnimStateKind::Locomotion,
                        EddieBossAnimClips::RUN,
                        EddieBossAnimClips::RUN_ROOT_MOTION_PER_FRAME,
                        None,
                        None,
                    );
                }
            },
            EdbState::Shoot => {
                // `enEDBCtrlShoot` (`SLUS 0x0014af50` / `sh2pc 0x004b34a0`):
                // - `sub 0..=2 | 4`: `AIM_DRAW` (`slot 6`, `aid 5906`, `98..=121`)
                // - `sub 3`: `SHOOT_REVOLVER` (`slot 7`, `aid 5907`, `122..=163`, hit `122..=123`)
                // - `sub 5`: `RELOAD_TURN` (`slot 9`, `aid 5909`, `197..=256`)
                // - `sub 6`: `STAND` (`slot 1`, `aid 5901`, `0..=9`, off-screen wait)
                // - `sub 7`: `TURN_LEFT` / `TURN_RIGHT` (`slot 4`/`5`, `aid 5904`/`5905`, in-place turn)
                match ctrl.sub_state {
                    0..=2 | 4 => {
                        self.transition_to(
                            CreatureAnimStateKind::AttackPrimary,
                            EddieBossAnimClips::AIM_DRAW,
                            0.0,
                            None,
                            None,
                        );
                    }
                    3 => {
                        self.transition_to(
                            CreatureAnimStateKind::AttackPrimary,
                            EddieBossAnimClips::SHOOT_REVOLVER,
                            0.0,
                            Some((
                                EddieBossAnimClips::SHOOT_HIT_START,
                                EddieBossAnimClips::SHOOT_HIT_END,
                            )),
                            None,
                        );
                    }
                    5 => {
                        self.transition_to(
                            CreatureAnimStateKind::Recovery,
                            EddieBossAnimClips::RELOAD_TURN,
                            0.0,
                            None,
                            None,
                        );
                    }
                    7 => {
                        self.transition_to(
                            CreatureAnimStateKind::Recovery,
                            turn_clip,
                            0.0,
                            None,
                            None,
                        );
                    }
                    _ => {
                        self.transition_to(
                            CreatureAnimStateKind::Idle,
                            EddieBossAnimClips::STAND,
                            0.0,
                            None,
                            None,
                        );
                    }
                }
            }
            EdbState::Punch => {
                // `enEDBCtrlPunch` (`SLUS 0x0014b6a0`):
                // - `sub 0|1`: `RUN` (`slot 3`)
                // - `sub 2`: `WALK` (`slot 2`, Chainsaw approach)
                // - `sub 3`: `MELEE_PUNCH` (`slot 8`, `aid 5908`, `164..=196`, hit `173..=175`)
                // - `sub 4`: `RELOAD_TURN` (`slot 9`)
                match ctrl.sub_state {
                    0 | 1 => {
                        self.transition_to(
                            CreatureAnimStateKind::Locomotion,
                            EddieBossAnimClips::RUN,
                            EddieBossAnimClips::RUN_ROOT_MOTION_PER_FRAME,
                            None,
                            None,
                        );
                    }
                    2 => {
                        self.transition_to(
                            CreatureAnimStateKind::Locomotion,
                            EddieBossAnimClips::WALK,
                            EddieBossAnimClips::WALK_ROOT_MOTION_PER_FRAME,
                            None,
                            None,
                        );
                    }
                    3 => {
                        self.transition_to(
                            CreatureAnimStateKind::AttackSecondary,
                            EddieBossAnimClips::MELEE_PUNCH,
                            0.0,
                            Some((
                                EddieBossAnimClips::PUNCH_HIT_START,
                                EddieBossAnimClips::PUNCH_HIT_END,
                            )),
                            None,
                        );
                    }
                    4 => {
                        self.transition_to(
                            CreatureAnimStateKind::Recovery,
                            EddieBossAnimClips::RELOAD_TURN,
                            0.0,
                            None,
                            None,
                        );
                    }
                    5 | 6 => {
                        self.transition_to(
                            CreatureAnimStateKind::Recovery,
                            turn_clip,
                            0.0,
                            None,
                            None,
                        );
                    }
                    _ => {
                        self.transition_to(
                            CreatureAnimStateKind::Locomotion,
                            EddieBossAnimClips::RUN,
                            EddieBossAnimClips::RUN_ROOT_MOTION_PER_FRAME,
                            None,
                            None,
                        );
                    }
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
                        EddieBossAnimClips::DAMAGE_CLIPS[8],
                        0.0,
                        None,
                        None,
                    );
                }
            }
        }
    }
}
