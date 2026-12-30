//! Post-damage FSM synchronization and `en*CtrlConfuse` state transitions for [`EnemyActor`].
//!
//! Extracted from `damage.rs` so both modules stay cohesive and well below the 500 LOC target.

use super::*;

impl EnemyActor {
    /// Transition the inner regular-enemy controller into its `en*CtrlConfuse` state on Hyper
    /// Spray hit (`enCheckSpray` `0x001425a0`: `en_scu.c:1297`, `en_mkn.c:1196`, `en_nse.c:604`).
    ///
    /// Boss Hyper Spray handling lives exclusively in
    /// [`super::boss_damage::try_receive_boss_hyper_spray`] before this helper is called: only
    /// Abstract Daddy (`en_pap.c:261`), Pyramid Head (`en_red.c:300`), and Twin Pyramid Head
    /// (`en_oni.c:369`) enter `Confuse`; Flesh Lips kills outright (`en_ike.c:840-846`), Eddie
    /// slows to `0.1` (`0x3dcccccd`) in Room 2 on Purple (`-1`), ends Room 1 on Purple (`-1`) or
    /// Green (`2`), and kills Room 2 on Green (`2`) (`sh2pc.exe` `FUN_004b0c60` `0x004b0c60`,
    /// `0x004b0c81..0x004b0cd5`; `SLUS_202.28` `en_edb.c:1810-1816` used `0.5` and `spray_power > 1`),
    /// and Mary Boss has no `enCheckSpray`/`enGetSprayPower` in `SLUS_202.28` (Green Phase 1 kill
    /// is `sh2pc.exe` `0x004b4d90`).
    ///
    /// Returns `true` if the species has a dedicated `Confuse` state, or `false` otherwise.
    pub(super) fn apply_confuse_state(&mut self) -> bool {
        match &mut self.controller {
            ActiveEnemy::LyingFigure(e) => {
                e.state = ScuState::Confuse;
                e.sub_state = 0;
                e.stats.flinch_timer = 0.0;
                e.anim.sync_lying_figure(e.state);
                true
            }
            ActiveEnemy::Mannequin(e) => {
                e.state = MknState::Confuse;
                e.sub_state = 0;
                e.stats.flinch_timer = 0.0;
                e.anim.sync_mannequin(e.state, e.is_kick_next);
                true
            }
            ActiveEnemy::Nurse(e) => {
                e.state = NseState::Confuse;
                e.sub_state = 0;
                e.stats.flinch_timer = 0.0;
                e.anim.sync_nurse(e.state);
                true
            }
            ActiveEnemy::Creeper(_) | ActiveEnemy::Mandarin(_) | ActiveEnemy::RoomInsect(_) => {
                false
            }
            // Intercepted by `boss_damage::try_receive_boss_hyper_spray`.
            ActiveEnemy::AbstractDaddy(_)
            | ActiveEnemy::PyramidHead(_)
            | ActiveEnemy::TwinPyramidHead(_)
            | ActiveEnemy::FleshLips(_)
            | ActiveEnemy::Eddie(_)
            | ActiveEnemy::MaryBoss(_) => false,
        }
    }

    /// Synchronize inner controller FSM state after taking damage/knockdown/death.
    ///
    /// Returns the resolved reaction [`crate::animation::AnimationClip`] so callers can derive
    /// clip-accurate timers (e.g., `flinch_timer`).
    pub(super) fn apply_post_damage_state(
        &mut self,
        dead: bool,
        downed: bool,
        retail_attack_id: u32,
    ) -> crate::animation::AnimationClip {
        let reaction = if dead {
            EnemyReactionKind::Death
        } else if downed {
            EnemyReactionKind::KnockdownFall
        } else {
            EnemyReactionKind::Flinch
        };
        self.apply_post_damage_state_with_reaction(dead, downed, reaction, retail_attack_id, 0.0)
    }

    /// Restart the exact directional `SLUS_202.28` / `sh2pc.exe` reaction animation clip without
    /// mutating inner FSM state (used by [`super::boss_damage`] after calling each boss's own
    /// 1:1 `receive_hit` handler).
    ///
    /// Returns the resolved reaction [`crate::animation::AnimationClip`].
    pub(super) fn apply_reaction_clip(
        &mut self,
        reaction: EnemyReactionKind,
        retail_attack_id: u32,
        rel_angle_rad: f32,
    ) -> crate::animation::AnimationClip {
        let species = self.species();
        let (clip, next_lie_dir) = resolve_enemy_reaction_clip(
            species,
            reaction,
            retail_attack_id,
            rel_angle_rad,
            self.lie_dir,
        );
        self.lie_dir = next_lie_dir;
        let target_anim_state = match reaction {
            EnemyReactionKind::Flinch => CreatureAnimStateKind::Flinch,
            EnemyReactionKind::KnockdownFall
            | EnemyReactionKind::FloorWrithe
            | EnemyReactionKind::DownedHit
            | EnemyReactionKind::Death => CreatureAnimStateKind::Knockdown,
            EnemyReactionKind::Recovery => CreatureAnimStateKind::Recovery,
        };
        self.anim_mut()
            .restart_transition_to(target_anim_state, clip, 0.0, None, None);
        clip
    }

    /// Synchronize inner controller FSM state AND restart the exact directional
    /// `SLUS_202.28` / `sh2pc.exe` reaction animation clip (`enGetDamageMotion` `0x00145c40` /
    /// `enGetDownMotion` `0x00145f00` / `en*AnimeReset`) across all 12 enemy species (`SH2-216`).
    ///
    /// Returns the resolved reaction [`crate::animation::AnimationClip`].
    pub(super) fn apply_post_damage_state_with_reaction(
        &mut self,
        dead: bool,
        downed: bool,
        reaction: EnemyReactionKind,
        retail_attack_id: u32,
        rel_angle_rad: f32,
    ) -> crate::animation::AnimationClip {
        let species = self.species();
        let (clip, next_lie_dir) = resolve_enemy_reaction_clip(
            species,
            reaction,
            retail_attack_id,
            rel_angle_rad,
            self.lie_dir,
        );
        self.lie_dir = next_lie_dir;
        self.on_damage_applied(dead, downed, retail_attack_id, next_lie_dir);

        let target_anim_state = match reaction {
            EnemyReactionKind::Flinch => CreatureAnimStateKind::Flinch,
            EnemyReactionKind::KnockdownFall
            | EnemyReactionKind::FloorWrithe
            | EnemyReactionKind::DownedHit
            | EnemyReactionKind::Death => CreatureAnimStateKind::Knockdown,
            EnemyReactionKind::Recovery => CreatureAnimStateKind::Recovery,
        };
        self.anim_mut()
            .restart_transition_to(target_anim_state, clip, 0.0, None, None);
        clip
    }

    /// Per-species post-damage state hook for regular non-boss enemies
    /// (`en{SCU,MKN,NSE,TYU,ARM}CtrlDamage`, `en_scu.c:1287-1288`).
    ///
    /// Boss damage FSM transitions (`PyramidHead`, `TwinPyramidHead`, `FleshLips`, `AbstractDaddy`,
    /// `Eddie`, `MaryBoss`) are handled exclusively by [`super::boss_damage`] and never routed
    /// through this helper.
    fn on_damage_applied(
        &mut self,
        dead: bool,
        downed: bool,
        retail_attack_id: u32,
        next_lie_dir: u8,
    ) {
        match &mut self.controller {
            ActiveEnemy::LyingFigure(e) => {
                e.state = if dead {
                    if e.is_first_tunnel_scu {
                        e.first_tunnel_defeated_event = true;
                    }
                    ScuState::Dying
                } else if downed {
                    ScuState::Down
                } else {
                    ScuState::Damage
                };
                e.sub_state = 0;
                e.is_crawling = false;
                e.lie_face_up = next_lie_dir == 1;
            }
            ActiveEnemy::Mannequin(e) => {
                e.state = if dead {
                    MknState::Dying
                } else if downed {
                    MknState::Down
                } else {
                    MknState::Damage
                };
                e.sub_state = 0;
                e.lie_face_up = next_lie_dir == 1;
            }
            ActiveEnemy::Nurse(e) => {
                e.state = if dead {
                    NseState::Dying
                } else if downed {
                    NseState::Down
                } else {
                    NseState::Damage
                };
                e.sub_state = 0;
                e.lie_face_up = next_lie_dir == 1;
            }
            ActiveEnemy::Creeper(e) => {
                // `enTYUCtrlDown` (`SLUS_202.28` `0x00166330`) + `enCheckInstantDeath`
                // (`0x001426a0` / `sh2pc.exe` `0x004a6330`): retail finish kicks/stomps `31..=40`
                // kill immediately; all other hits preserve wall/ceiling falls (`sub_state = -1/-2`),
                // `TYU_DOWN_TIME_TICKS` on `endurance <= 0`, and `300`-tick death countdown (`sub_state = 2`).
                let instant_death = (31..=40).contains(&retail_attack_id);
                e.apply_post_damage_fsm(instant_death);
            }
            ActiveEnemy::Mandarin(e) => {
                e.state = if dead {
                    ArmState::Dead
                } else {
                    ArmState::Damage
                };
                e.sub_state = 0;
                e.anim_finished = false;
                e.active_attack_id = None;
                e.active_hand = None;
            }
            ActiveEnemy::RoomInsect(_) => {}
            // Boss damage FSM transitions live exclusively in `super::boss_damage`.
            ActiveEnemy::AbstractDaddy(_)
            | ActiveEnemy::FleshLips(_)
            | ActiveEnemy::Eddie(_)
            | ActiveEnemy::MaryBoss(_)
            | ActiveEnemy::TwinPyramidHead(_)
            | ActiveEnemy::PyramidHead(_) => {}
        }
    }
}
