use super::clips::{
    LyingFigureAnimClips, MannequinAnimClips, MariaAnimClips, NurseAnimClips, PyramidHeadAnimClips,
};
use super::{CreatureAnimStateKind, CreatureAnimationController};
use crate::ai::creatures::lying_figure::ScuState;
use crate::ai::creatures::mannequin::MknState;
use crate::ai::creatures::nurse::NseState;
use crate::ai::maria::MariaState;

impl CreatureAnimationController {
    /// Synchronize controller state from Lying Figure FSM state (`ScuState`).
    pub fn sync_lying_figure(&mut self, state: ScuState) {
        self.sync_lying_figure_with_sub(state, 1);
    }

    /// Synchronize Lying Figure animation with `sub_state` awareness (`enSCUCtrlAttack` `0x00162910`
    /// hesitation `sub_state == 2` -> `STAND`, `enSCUCtrlDown` `0x00163010` get-up `sub_state == 2`
    /// preserves `Recovery`).
    pub fn sync_lying_figure_with_sub(&mut self, state: ScuState, sub_state: u8) {
        match state {
            ScuState::Precaution => {
                // `enSCUCtrlPrecaution` (`SLUS_202.28` `0x00160fe0`, `en_scu.c:501`):
                // `enSCUAnimeReset(work, 2)` -> `EnSCUAnime[2]` (`scu_anim[1]` `aid 5001`, STAND).
                self.transition_to(
                    CreatureAnimStateKind::Idle,
                    LyingFigureAnimClips::STAND,
                    0.0,
                    None,
                    None,
                );
            }
            ScuState::Wander | ScuState::Backward => {
                self.transition_to(
                    CreatureAnimStateKind::Locomotion,
                    LyingFigureAnimClips::WALK,
                    LyingFigureAnimClips::WALK_ROOT_MOTION_PER_FRAME,
                    None,
                    None,
                );
            }
            ScuState::Chase => {
                self.transition_to(
                    CreatureAnimStateKind::Locomotion,
                    LyingFigureAnimClips::WALK,
                    LyingFigureAnimClips::WALK_ROOT_MOTION_PER_FRAME,
                    None,
                    None,
                );
            }
            ScuState::Crawl => {
                self.transition_to(
                    CreatureAnimStateKind::ProneCrawl,
                    LyingFigureAnimClips::PRONE_CRAWL,
                    LyingFigureAnimClips::CRAWL_ROOT_MOTION_PER_FRAME,
                    None,
                    None,
                );
            }
            ScuState::Attack => {
                if sub_state == 2 {
                    self.transition_to(
                        CreatureAnimStateKind::Idle,
                        LyingFigureAnimClips::STAND,
                        0.0,
                        None,
                        None,
                    );
                } else if self.state_kind != CreatureAnimStateKind::AttackPrimary {
                    self.transition_to(
                        CreatureAnimStateKind::AttackPrimary,
                        LyingFigureAnimClips::ACID_SPRAY,
                        0.0,
                        Some((
                            LyingFigureAnimClips::ACID_SPRAY_DAMAGE_FRAME_START,
                            LyingFigureAnimClips::ACID_SPRAY_DAMAGE_FRAME_END,
                        )),
                        Some((
                            LyingFigureAnimClips::ACID_SPRAY_SPAWN_FRAME_START,
                            LyingFigureAnimClips::ACID_SPRAY_SPAWN_FRAME_END,
                        )),
                    );
                }
            }
            ScuState::Damage => {
                if self.state_kind != CreatureAnimStateKind::Flinch {
                    self.transition_to(
                        CreatureAnimStateKind::Flinch,
                        LyingFigureAnimClips::FLINCH,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            ScuState::Down => {
                if sub_state == 2 {
                    if self.state_kind != CreatureAnimStateKind::Recovery {
                        self.transition_to(
                            CreatureAnimStateKind::Recovery,
                            LyingFigureAnimClips::RECOVERY,
                            0.0,
                            None,
                            None,
                        );
                    }
                } else if self.state_kind != CreatureAnimStateKind::Knockdown {
                    self.transition_to(
                        CreatureAnimStateKind::Knockdown,
                        LyingFigureAnimClips::KNOCKDOWN,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            ScuState::Dying => {
                if self.state_kind != CreatureAnimStateKind::Knockdown {
                    self.transition_to(
                        CreatureAnimStateKind::Knockdown,
                        LyingFigureAnimClips::DEAD,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            ScuState::WaitCar => {
                // `enSCUCtrlWaitCar` (`SLUS_202.28` `0x00161b20`, `en_scu.c:825`):
                // `enSCUAnimeSet(param_1, 0x18)` plays the prone face-down loop (`WRITHING`,
                // frames `675..=689`) while hiding underneath a parked vehicle (`SH2-228`).
                if self.state_kind != CreatureAnimStateKind::Knockdown
                    || self.current_clip != LyingFigureAnimClips::WRITHING
                {
                    self.transition_to(
                        CreatureAnimStateKind::Knockdown,
                        LyingFigureAnimClips::WRITHING,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            ScuState::Ambush | ScuState::Confuse => {
                self.transition_to(
                    CreatureAnimStateKind::Idle,
                    LyingFigureAnimClips::STAND,
                    0.0,
                    None,
                    None,
                );
            }
        }
    }

    /// Synchronize controller state from Mannequin FSM state (`MknState`).
    pub fn sync_mannequin(&mut self, state: MknState, is_kick_next: bool) {
        self.sync_mannequin_with_sub(state, 1, is_kick_next);
    }

    /// Synchronize Mannequin animation with `sub_state` awareness (`enMKNCtrlAttack` `0x00155620`
    /// hesitation `sub_state == 2` -> `STAY`, `enMKNCtrlDown` `0x00155e70` get-up `sub_state == 2`
    /// preserves `Recovery`).
    pub fn sync_mannequin_with_sub(&mut self, state: MknState, sub_state: u8, is_kick_next: bool) {
        match state {
            MknState::Stay => {
                self.transition_to(
                    CreatureAnimStateKind::Idle,
                    MannequinAnimClips::STAY,
                    0.0,
                    None,
                    None,
                );
            }
            MknState::Precaution => {
                // `enMKNCtrlPrecaution` (`SLUS_202.28` `0x00155040`, `en_mkn.c:874` entry
                // `enMKNAnimeSet(work, 2)` and `en_mkn.c:890` repeat `enMKNAnimeReset(work, 2)`):
                // `EnMKNAnime[2]` (`mkn_anim[1]` `aid 5101`, STAY).
                self.transition_to(
                    CreatureAnimStateKind::Idle,
                    MannequinAnimClips::STAY,
                    0.0,
                    None,
                    None,
                );
            }
            MknState::Wander | MknState::Chase | MknState::Circle => {
                self.transition_to(
                    CreatureAnimStateKind::Locomotion,
                    MannequinAnimClips::WALK,
                    MannequinAnimClips::WALK_ROOT_MOTION_PER_FRAME,
                    None,
                    None,
                );
            }
            MknState::Attack => {
                if sub_state == 2 {
                    self.transition_to(
                        CreatureAnimStateKind::Idle,
                        MannequinAnimClips::STAY,
                        0.0,
                        None,
                        None,
                    );
                } else if is_kick_next {
                    if self.state_kind != CreatureAnimStateKind::AttackSecondary {
                        self.transition_to(
                            CreatureAnimStateKind::AttackSecondary,
                            MannequinAnimClips::KICK,
                            0.0,
                            Some((
                                MannequinAnimClips::KICK_HIT_START,
                                MannequinAnimClips::KICK_HIT_END,
                            )),
                            None,
                        );
                    }
                } else if self.state_kind != CreatureAnimStateKind::AttackPrimary {
                    self.transition_to(
                        CreatureAnimStateKind::AttackPrimary,
                        MannequinAnimClips::ARM_SWING,
                        0.0,
                        Some((
                            MannequinAnimClips::ARM_SWING_HIT_START,
                            MannequinAnimClips::ARM_SWING_HIT_END,
                        )),
                        None,
                    );
                }
            }
            MknState::Damage => {
                if self.state_kind != CreatureAnimStateKind::Flinch {
                    self.transition_to(
                        CreatureAnimStateKind::Flinch,
                        MannequinAnimClips::FLINCH,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            MknState::Down => {
                if sub_state == 2 {
                    if self.state_kind != CreatureAnimStateKind::Recovery {
                        self.transition_to(
                            CreatureAnimStateKind::Recovery,
                            MannequinAnimClips::RECOVERY,
                            0.0,
                            None,
                            None,
                        );
                    }
                } else if self.state_kind != CreatureAnimStateKind::Knockdown {
                    self.transition_to(
                        CreatureAnimStateKind::Knockdown,
                        MannequinAnimClips::KNOCKDOWN,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            MknState::Dying => {
                if self.state_kind != CreatureAnimStateKind::Knockdown {
                    self.transition_to(
                        CreatureAnimStateKind::Knockdown,
                        MannequinAnimClips::DEAD,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            MknState::Event => {
                // `enMKNCtrlMannequin2` (`SLUS_202.28` `0x00153e40`, `en_mkn.c:435,453`):
                // - `sub_state 0|1`: prone face-up static frame (`slot 0x1b`, `aid 5133`, `355..=355`).
                // - `sub_state 2`: non-looping stand-up (`slot 0x17`, `aid 5121`, `471..=514`).
                if sub_state >= 2 {
                    if self.state_kind != CreatureAnimStateKind::Recovery {
                        self.transition_to(
                            CreatureAnimStateKind::Recovery,
                            crate::ai::creatures::reaction_tables::mkn_clip_for_slot(0x17),
                            0.0,
                            None,
                            None,
                        );
                    }
                } else if self.state_kind != CreatureAnimStateKind::Knockdown {
                    self.transition_to(
                        CreatureAnimStateKind::Knockdown,
                        crate::ai::creatures::reaction_tables::mkn_clip_for_slot(0x1b),
                        0.0,
                        None,
                        None,
                    );
                }
            }
            MknState::Fall | MknState::Fall2 => {
                // `enMKNInitData` (`0x00153410` L129,138), `enMKNCtrlWaitFall` (`0x00154010`
                // L500,566,576), `enMKNCtrlWaitJump` (`0x00154590` L625,668,678):
                // - `sub_state 0|1`: `slot 0x1c` (`aid 5129`, `694..=708`, airborne fall/jump).
                // - `sub_state 2`: `slot 0x1d` (`aid 5130`, `709..=715`, landing impact).
                // - `sub_state >= 3`: `slot 0x17` (`aid 5121`, `471..=514`, stand-up recovery).
                let (state_kind, slot) = match sub_state {
                    0 | 1 => (CreatureAnimStateKind::Knockdown, 0x1c),
                    2 => (CreatureAnimStateKind::Knockdown, 0x1d),
                    _ => (CreatureAnimStateKind::Recovery, 0x17),
                };
                self.transition_to(
                    state_kind,
                    crate::ai::creatures::reaction_tables::mkn_clip_for_slot(slot),
                    0.0,
                    None,
                    None,
                );
            }
            MknState::Confuse => {
                self.transition_to(
                    CreatureAnimStateKind::Idle,
                    MannequinAnimClips::STAY,
                    0.0,
                    None,
                    None,
                );
            }
        }
    }

    /// Synchronize controller state from Bubble Head Nurse FSM state (`NseState`).
    pub fn sync_nurse(&mut self, state: NseState) {
        self.sync_nurse_with_sub(state, 1);
    }

    /// Synchronize Bubble Head Nurse animation with `sub_state` awareness (`enNSECtrlAttack`
    /// `0x001583a0` hesitation `sub_state == 2` -> `STAND`, `enNSECtrlDown` `0x00158ad0` get-up
    /// `sub_state == 2` preserves `Recovery`).
    pub fn sync_nurse_with_sub(&mut self, state: NseState, sub_state: u8) {
        match state {
            NseState::Precaution => {
                // `enNSECtrlPrecaution` (`SLUS_202.28` `0x00157fd0`, `en_nse.c:359`):
                // `enNSEAnimeSet(work, 2)` -> `EnNSEAnime[2]` (`nse_anim[1]` `aid 5501`, STAND).
                self.transition_to(
                    CreatureAnimStateKind::Idle,
                    NurseAnimClips::STAND,
                    0.0,
                    None,
                    None,
                );
            }
            NseState::Wander | NseState::Chase => {
                self.transition_to(
                    CreatureAnimStateKind::Locomotion,
                    NurseAnimClips::TWITCH_WALK,
                    NurseAnimClips::WALK_ROOT_MOTION_PER_FRAME,
                    None,
                    None,
                );
            }
            NseState::Attack => {
                if sub_state == 2 {
                    self.transition_to(
                        CreatureAnimStateKind::Idle,
                        NurseAnimClips::STAND,
                        0.0,
                        None,
                        None,
                    );
                } else if !matches!(
                    self.state_kind,
                    CreatureAnimStateKind::AttackPrimary | CreatureAnimStateKind::AttackSecondary
                ) {
                    self.transition_to(
                        CreatureAnimStateKind::AttackPrimary,
                        NurseAnimClips::PIPE_SWING,
                        0.0,
                        Some((
                            NurseAnimClips::PIPE_SWING_HIT_START,
                            NurseAnimClips::PIPE_SWING_HIT_END,
                        )),
                        None,
                    );
                }
            }
            NseState::Damage => {
                if self.state_kind != CreatureAnimStateKind::Flinch {
                    self.transition_to(
                        CreatureAnimStateKind::Flinch,
                        NurseAnimClips::FLINCH,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            NseState::Down => {
                if sub_state == 2 {
                    if self.state_kind != CreatureAnimStateKind::Recovery {
                        self.transition_to(
                            CreatureAnimStateKind::Recovery,
                            NurseAnimClips::RECOVERY,
                            0.0,
                            None,
                            None,
                        );
                    }
                } else if self.state_kind != CreatureAnimStateKind::Knockdown {
                    self.transition_to(
                        CreatureAnimStateKind::Knockdown,
                        NurseAnimClips::KNOCKDOWN,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            NseState::Dying => {
                if self.state_kind != CreatureAnimStateKind::Knockdown {
                    self.transition_to(
                        CreatureAnimStateKind::Knockdown,
                        NurseAnimClips::DEAD,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            NseState::Confuse => {
                self.transition_to(
                    CreatureAnimStateKind::Idle,
                    NurseAnimClips::STAND,
                    0.0,
                    None,
                    None,
                );
            }
        }
    }

    /// Synchronize controller state from Maria companion state (`MariaState`).
    pub fn sync_maria(&mut self, state: MariaState) {
        match state {
            MariaState::Stand => {
                self.transition_to(
                    CreatureAnimStateKind::Idle,
                    MariaAnimClips::STAND,
                    0.0,
                    None,
                    None,
                );
            }
            MariaState::Walk => {
                self.transition_to(
                    CreatureAnimStateKind::Locomotion,
                    MariaAnimClips::WALK,
                    MariaAnimClips::WALK_ROOT_MOTION_PER_FRAME,
                    None,
                    None,
                );
            }
            MariaState::Run => {
                self.transition_to(
                    CreatureAnimStateKind::Locomotion,
                    MariaAnimClips::RUN,
                    MariaAnimClips::RUN_ROOT_MOTION_PER_FRAME,
                    None,
                    None,
                );
            }
            MariaState::Panic => {
                self.transition_to(
                    CreatureAnimStateKind::Cower,
                    MariaAnimClips::COWER_PANIC,
                    0.0,
                    None,
                    None,
                );
            }
            MariaState::Downed | MariaState::Dead => {
                self.transition_to(
                    CreatureAnimStateKind::Knockdown,
                    MariaAnimClips::FLINCH_DOWNED,
                    0.0,
                    None,
                    None,
                );
            }
        }
    }

    /// Synchronize controller state from Pyramid Head FSM state (`RedState`).
    pub fn sync_pyramid_head(&mut self, state: crate::ai::creatures::pyramid_head::RedState) {
        use crate::ai::creatures::pyramid_head::RedState;
        match state {
            RedState::Stand | RedState::Confuse | RedState::Leave => {
                self.transition_to(
                    CreatureAnimStateKind::Idle,
                    PyramidHeadAnimClips::STAND,
                    0.0,
                    None,
                    None,
                );
            }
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
            RedState::Grab => {
                self.transition_to(
                    CreatureAnimStateKind::AttackSecondary,
                    PyramidHeadAnimClips::CHOKE_HOLD,
                    0.0,
                    None,
                    None,
                );
            }
        }
    }
}
