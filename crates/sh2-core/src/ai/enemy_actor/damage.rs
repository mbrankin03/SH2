use super::*;

impl EnemyActor {
    /// Apply a player weapon hit using authentic `enCheckDamage` (`0x001423a0`) +
    /// `enReduceHP` (`0x00142200`) + `enSetHitBack` (`0x00142630`).
    pub fn receive_hit(&mut self, atk: &AttackSpec, attack_dir_xz: [f32; 2]) {
        let _ = self.receive_hit_with_overflow(atk, attack_dir_xz);
    }

    /// Apply a player weapon hit and return `(twin_id, overflow_damage)` when a
    /// [`ActiveEnemy::TwinPyramidHead`] overflows HP below `0.0` (`enONISetDamage` `0x0022b370` /
    /// `sh2pc 0x004bc8b0`: `(-next_hp) * 0.75` transferred to partner).
    ///
    /// Uses `DifficultyLevel::Normal` and a deterministic mid-range roll (`0.5`); prefer
    /// [`Self::receive_hit_with_overflow_and_rng`] when difficulty and RNG state are available.
    pub fn receive_hit_with_overflow(
        &mut self,
        atk: &AttackSpec,
        attack_dir_xz: [f32; 2],
    ) -> Option<(u32, f32)> {
        self.receive_hit_with_overflow_and_rng(atk, attack_dir_xz, DifficultyLevel::Normal, 0.5)
    }

    /// Apply a player weapon hit with explicit difficulty (for exact `SetDownTime` tables) and
    /// deterministic RNG roll (`0.0..1.0` for `endurance < 100.0` probabilistic knockdown in
    /// `en{SCU,MKN,NSE}CtrlDamage` `0x00162bf0`, `0x001558a0`, `0x00158750`).
    ///
    /// All 6 bosses (`PyramidHead`, `TwinPyramidHead`, `FleshLips`, `AbstractDaddy`, `Eddie`,
    /// `MaryBoss`) are intercepted by `super::boss_damage::try_receive_boss_hit`; the remainder
    /// handles regular non-boss enemies (`LyingFigure`, `Mannequin`, `Nurse`, `Creeper`,
    /// `Mandarin`, `RoomInsect`).
    pub fn receive_hit_with_overflow_and_rng(
        &mut self,
        atk: &AttackSpec,
        attack_dir_xz: [f32; 2],
        difficulty: DifficultyLevel,
        knockdown_roll: f32,
    ) -> Option<(u32, f32)> {
        if let Some(boss_overflow) = super::boss_damage::try_receive_boss_hit(
            self,
            atk,
            attack_dir_xz,
            difficulty,
            knockdown_roll,
        ) {
            return boss_overflow;
        }
        if self.is_dead()
            || matches!(&self.controller, ActiveEnemy::LyingFigure(e) if e.is_event_actor)
        {
            return None;
        }
        let species = self.species();
        let was_downed = self.is_downed();
        let scaled_ap =
            self.stats_mut()
                .check_damage(species, atk.id as u16, atk.ap, was_downed, None)?;
        if scaled_ap > 0.0 {
            self.pending_player_hit_applied = true;
        }
        let proto_atk = normalize_attack_id_for_reaction(atk.id);

        // `enARMCtrlDamage` (`SLUS_202.28` `0x0023a000`, `en_arm.c:386-442`):
        // Route directly into `MandarinController::receive_hit` so Mandarin plays its directional
        // flinch clip in `ArmState::Damage` (`sub_state = 1`) before transitioning to `ArmState::Dead`
        // on clip finish (`en_arm.c:407-430`) rather than jumping straight to `Dead`.
        if let ActiveEnemy::Mandarin(e) = &mut self.controller {
            let was_damage = e.state == ArmState::Damage;
            e.receive_hit(scaled_ap);
            self.attack_work.init();
            self.maria_attack_work.init();
            if atk.sp > 0.0 && !matches!(proto_atk, 0x12 | 0x17 | 0x18) {
                e.stats.set_hit_back(attack_dir_xz, atk.sp);
            }
            if !was_damage {
                let rel_angle = relative_hit_angle_rad(attack_dir_xz, e.yaw);
                self.apply_reaction_clip(EnemyReactionKind::Flinch, atk.id, rel_angle);
            }
            return None;
        }

        self.attack_work.init();
        self.maria_attack_work.init();
        self.stats_mut().reduce_hp(scaled_ap);
        if atk.sp > 0.0 {
            self.stats_mut().set_hit_back(attack_dir_xz, atk.sp);
        }
        // `enGetDamageMotion` (`0x00145c40` L3183–3224) & `enGetDownMotion` (`0x00145f00` L3250–3254):
        // Pipe Stab (`0x12`) and Chainsaw (`0x17`/`0x18`) zero `work+0x50` (`hitback_speed`).
        if matches!(proto_atk, 0x12 | 0x17 | 0x18) {
            self.stats_mut().hitback_speed = 0.0;
        }

        // `enCheckInstantDeath` (`sh2pc.exe` `0x004a6330`): retail finish kicks/stomps `31..=40`
        // (`0x1f..=0x28`, shifted +6 from proto `0x19..=0x22`) finish downed enemies immediately.
        let is_instant_death_finish =
            was_downed && ((31..=40).contains(&atk.id) || atk.ap >= 9999.0);
        let rel_angle = relative_hit_angle_rad(attack_dir_xz, self.yaw());
        let hp_depleted = self.stats().health <= 0.0 || is_instant_death_finish;
        // `SLUS_202.28` `enSCUCtrlDamage` (`0x00162bf0`, `en_scu.c:1241-1255`),
        // `enMKNCtrlDamage` (`0x001558a0`, `en_mkn.c:1147-1193`), and
        // `enNSECtrlDamage` (`0x00158750`, `en_nse.c:559-601`):
        // Standing regular enemies (`LyingFigure`, `Mannequin`, `Nurse`) always fall into `Down`
        // (writhing on the floor, stompable) when `health <= 0.0` instead of dying upright.
        // They only transition to `Dying` when already `Down` (`was_downed`) and hit with
        // `health <= 0.0` (e.g., Stomp/Kick finisher `31..=40` or ground shot/strike), or on
        // `Beginner` down-timer expiry.
        let requires_down_before_death = matches!(
            species,
            EnemySpecies::LyingFigure | EnemySpecies::Mannequin | EnemySpecies::Nurse
        );
        if hp_depleted && (was_downed || !requires_down_before_death) {
            self.stats_mut().health = 0.0;
            self.stats_mut().endurance = 0.0;
            self.stats_mut().down_timer = 0.0;
            let reaction = if was_downed {
                EnemyReactionKind::Death
            } else {
                EnemyReactionKind::KnockdownFall
            };
            self.apply_post_damage_state_with_reaction(true, true, reaction, atk.id, rel_angle);
        } else if hp_depleted {
            self.stats_mut().health = 0.0;
            self.stats_mut().endurance = 0.0;
            let down_secs = self.down_time_seconds(difficulty);
            self.stats_mut().down_timer = down_secs;
            self.apply_post_damage_state_with_reaction(
                false,
                true,
                EnemyReactionKind::KnockdownFall,
                atk.id,
                rel_angle,
            );
        } else if was_downed {
            // `SLUS_202.28` `enSCUCtrlDown` (`0x00163010`, `en_scu.c:1397-1400, 1544-1549`):
            // hitting a living downed Lying Figure enters `sub_state = 3` with a `90`-tick
            // (`0x5a` = `1.5s`) recovery timer before standing up (or dying on Beginner).
            if let ActiveEnemy::LyingFigure(e) = &mut self.controller {
                e.stats.down_timer =
                    crate::ai::creatures::lying_figure::SCU_DOWNED_HIT_RECOVERY_TICKS / 60.0;
            }
            self.apply_post_damage_state_with_reaction(
                false,
                true,
                EnemyReactionKind::DownedHit,
                atk.id,
                rel_angle,
            );
            if let ActiveEnemy::LyingFigure(e) = &mut self.controller {
                e.sub_state = 3;
            }
        } else if self.stats().should_knockdown(knockdown_roll) {
            let down_secs = self.down_time_seconds(difficulty);
            self.stats_mut().down_timer = down_secs;
            self.apply_post_damage_state_with_reaction(
                false,
                true,
                EnemyReactionKind::KnockdownFall,
                atk.id,
                rel_angle,
            );
        } else {
            // `enSCUCtrlDamage` (`0x00162bf0`, `en_scu.c:1259`), `enMKNCtrlDamage` (`0x001558a0`,
            // `en_mkn.c:1159`), `enNSECtrlDamage` (`0x00158750`, `en_nse.c:567`): flinch exits on
            // `*(int *)(work + 0x14) == -1 && hitback_speed == 0.0` (exact clip duration).
            let clip = self.apply_post_damage_state_with_reaction(
                false,
                false,
                EnemyReactionKind::Flinch,
                atk.id,
                rel_angle,
            );
            self.stats_mut().flinch_timer = clip.duration_seconds();
        }
        None
    }

    /// Apply Hyper Spray aerosol hit (`enCheckDamage` `0x001423a0` + `enCheckSpray` `0x001425a0`).
    ///
    /// Uses live `difficulty` for authentic `en*SetDownTime` knockdown durations and propagates
    /// `atk.id` (`8`/`9`) into `apply_post_damage_state` so `enCheckSpray` (`0x001425a0`) /
    /// reaction clip selection sees the true Hyper Spray attack ID.
    pub fn receive_hyper_spray_hit(
        &mut self,
        atk: &AttackSpec,
        color: HyperSprayColor,
        difficulty: DifficultyLevel,
    ) -> bool {
        if let Some(handled) =
            super::boss_damage::try_receive_boss_hyper_spray(self, atk, color, difficulty)
        {
            return handled;
        }
        if self.is_dead() {
            return false;
        }
        let species = self.species();
        let was_downed = self.is_downed();
        let Some(scaled_ap) =
            self.stats_mut()
                .check_damage(species, atk.id as u16, atk.ap, was_downed, Some(color))
        else {
            return false;
        };

        self.attack_work.init();
        self.maria_attack_work.init();
        // `enTYUCtrlDown` (`0x00166330` L858-862): any Hyper Spray hit (`enCheckSpray` `0x001425a0`)
        // zeroes Creeper HP immediately (entering the `300`-tick death countdown or wall/ceiling fall).
        // All 6 bosses are already handled by `boss_damage::try_receive_boss_hyper_spray`.
        if color.is_lethal_to_regular_enemies() || species == EnemySpecies::Creeper {
            self.stats_mut().health = 0.0;
            self.stats_mut().endurance = 0.0;
            self.apply_post_damage_state(true, true, atk.id);
        } else {
            self.stats_mut().reduce_hp(scaled_ap);
            if self.stats().health <= 0.0 {
                self.apply_post_damage_state(true, true, atk.id);
            } else if !self.apply_confuse_state() {
                if self.stats().endurance <= 0.0 {
                    let down_secs = self.down_time_seconds(difficulty);
                    self.stats_mut().down_timer = down_secs;
                    self.apply_post_damage_state(false, true, atk.id);
                } else {
                    let clip = self.apply_post_damage_state(false, false, atk.id);
                    self.stats_mut().flinch_timer = clip.duration_seconds();
                }
            }
        }
        true
    }

    /// Transition the inner regular-enemy controller into its `en*CtrlConfuse` state on Hyper
    /// Spray hit (`enCheckSpray` `0x001425a0`: `en_scu.c:1297`, `en_mkn.c:1196`, `en_nse.c:604`).
    ///
    /// Boss Hyper Spray handling lives exclusively in
    /// [`super::boss_damage::try_receive_boss_hyper_spray`] before this helper is called: only
    /// Abstract Daddy (`en_pap.c:261`), Pyramid Head (`en_red.c:300`), and Twin Pyramid Head
    /// (`en_oni.c:369`) enter `Confuse`; Flesh Lips kills outright (`en_ike.c:840-846`), Eddie
    /// slows (`0x3f000000` = `0.5`) and ends phase 1 at `spray_power > 1` (`en_edb.c:1810-1816`),
    /// and Mary Boss has no `enCheckSpray`/`enGetSprayPower` in `SLUS_202.28` (Green Phase 1 kill
    /// is `sh2pc.exe` `0x004b4d90`).
    ///
    /// Returns `true` if the species has a dedicated `Confuse` state, or `false` otherwise.
    fn apply_confuse_state(&mut self) -> bool {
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
    fn apply_post_damage_state_with_reaction(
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
