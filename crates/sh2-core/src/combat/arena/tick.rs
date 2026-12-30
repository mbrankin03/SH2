use super::*;

impl CombatArena {
    /// Execute simulation tick (60 Hz) routing all enemies through [`AiSubsystem`].
    pub fn tick(&mut self, ready_held: bool, action_pressed: bool, action_held: bool, dt: f32) {
        self.tick_with_collision(ready_held, action_pressed, action_held, None, dt);
    }

    /// Execute simulation tick (60 Hz) with optional `.cld` [`crate::collision::CollisionWorld`]
    /// floor probing for Mandarin grating checks.
    pub fn tick_with_collision(
        &mut self,
        ready_held: bool,
        action_pressed: bool,
        action_held: bool,
        collision: Option<&crate::collision::CollisionWorld>,
        dt: f32,
    ) {
        self.tick_with_collision_input(
            crate::combat::CombatInputSnapshot {
                ready_held,
                action_pressed,
                action_held,
                ..Default::default()
            },
            collision,
            dt,
        );
    }

    /// Execute simulation tick (60 Hz) with full [`crate::combat::CombatInputSnapshot`]
    /// (PS2 pressure, `R2` analog trigger, native split bindings, running override) and optional
    /// `.cld` collision probing (`SH2-83`).
    pub fn tick_with_collision_input(
        &mut self,
        mut input: crate::combat::CombatInputSnapshot,
        collision: Option<&crate::collision::CollisionWorld>,
        dt: f32,
    ) {
        tick_debug_segments(&mut self.debug_hit_segments, dt);
        input.has_downed_enemy_nearby = self.has_downed_enemy_at_feet_with_collision(collision);
        input.difficulty = self.ai.difficulty.as_index() as u8;
        self.player.handle_combat_inputs_ex(input, dt);
        self.step_runtime_auto_aim(collision, None, dt);

        self.step_active_attack_hits(None, collision);

        let is_in_grapple = self.grapple_session.is_some() || self.player.mode == CombatMode::Held;
        self.ai.player_weapon = self.player.weapon;
        self.ai.player_is_aiming = input.ready_held
            || matches!(
                self.player.mode,
                CombatMode::Raise
                    | CombatMode::Ready
                    | CombatMode::Shot
                    | CombatMode::Swing
                    | CombatMode::Reload
            );
        self.ai.player_spraying =
            self.player.weapon == WeaponGrip::HyperSpray && self.player.mode == CombatMode::Shot;
        // `enCheckNoDamageHuman` (`0x001427e0`) -> `shBattleNoDamageHumanJames` (`0x00124d10`):
        // enemies must not initiate attacks/grabs while James is hurt, held, dying/dead, or invulnerable.
        self.ai.player_no_damage = matches!(
            self.player.mode,
            CombatMode::Hurt | CombatMode::Held | CombatMode::Dying | CombatMode::Dead
        ) || self.player.invulnerability_timer > 0.0;
        self.ai.player_melee_swinging =
            self.player.weapon.is_melee() && self.player.mode == CombatMode::Swing;
        self.ai.update_filtered_with_collision(
            self.player_position,
            self.player_yaw,
            self.flashlight_on,
            input.is_running,
            self.radio_enabled,
            None,
            collision,
            dt,
        );

        for idx in 0..self.ai.enemies.len() {
            if !is_in_grapple {
                self.check_enemy_grapple_initiation(idx);
            }
            self.step_enemy_attack_dispatch(idx, collision);
        }
        self.pending_enemy_sfx
            .append(&mut self.ai.pending_sfx_events);

        self.process_grapple_lifecycle(collision, dt);
        self.resolve_character_separations_with_collision(collision);
    }

    /// Execute simulation tick isolating updates to only one active enemy index.
    pub fn tick_isolated(
        &mut self,
        ready_held: bool,
        action_pressed: bool,
        action_held: bool,
        dt: f32,
        active_enemy_idx: usize,
    ) {
        self.tick_isolated_input(
            crate::combat::CombatInputSnapshot {
                ready_held,
                action_pressed,
                action_held,
                ..Default::default()
            },
            dt,
            active_enemy_idx,
        );
    }

    /// Execute isolated-enemy simulation tick with full [`crate::combat::CombatInputSnapshot`] (`SH2-83`).
    pub fn tick_isolated_input(
        &mut self,
        mut input: crate::combat::CombatInputSnapshot,
        dt: f32,
        active_enemy_idx: usize,
    ) {
        tick_debug_segments(&mut self.debug_hit_segments, dt);
        if self.ai.enemies.is_empty() {
            return;
        }
        let isolated_idx = active_enemy_idx % self.ai.enemies.len();

        input.has_downed_enemy_nearby = {
            let e = &self.ai.enemies[isolated_idx];
            e.is_downed()
                && !e.is_dead()
                && (e.position() - self.player_position).length() <= STOMP_TARGET_MAX_DIST_MM
        };
        input.difficulty = self.ai.difficulty.as_index() as u8;

        self.player.handle_combat_inputs_ex(input, dt);
        self.step_runtime_auto_aim(None, Some(isolated_idx), dt);

        self.step_active_attack_hits(Some(isolated_idx), None);

        let is_in_grapple = self.grapple_session.is_some() || self.player.mode == CombatMode::Held;
        self.ai.player_weapon = self.player.weapon;
        self.ai.player_is_aiming = input.ready_held
            || matches!(
                self.player.mode,
                CombatMode::Raise
                    | CombatMode::Ready
                    | CombatMode::Shot
                    | CombatMode::Swing
                    | CombatMode::Reload
            );
        self.ai.player_spraying =
            self.player.weapon == WeaponGrip::HyperSpray && self.player.mode == CombatMode::Shot;
        self.ai.player_no_damage = matches!(
            self.player.mode,
            CombatMode::Hurt | CombatMode::Held | CombatMode::Dying | CombatMode::Dead
        ) || self.player.invulnerability_timer > 0.0;
        self.ai.player_melee_swinging =
            self.player.weapon.is_melee() && self.player.mode == CombatMode::Swing;
        self.ai.update_filtered(
            self.player_position,
            self.player_yaw,
            self.flashlight_on,
            input.is_running,
            self.radio_enabled,
            Some(isolated_idx),
            dt,
        );

        if !is_in_grapple {
            self.check_enemy_grapple_initiation(isolated_idx);
        }
        self.step_enemy_attack_dispatch(isolated_idx, None);
        self.pending_enemy_sfx
            .append(&mut self.ai.pending_sfx_events);

        self.process_grapple_lifecycle(None, dt);
        self.resolve_single_enemy_player_separation(isolated_idx, None);
    }

    /// Dispatch an active enemy attack against James via `shBattleAttackByEnemy{Slash,Strike,Fog,Hug,Needle,Shot}`
    /// (`SLUS_202.28` `0x00122310..0x00122eb0`).
    fn step_enemy_attack_dispatch(&mut self, enemy_idx: usize, collision: Option<&CollisionWorld>) {
        // Always evaluate enemy attack SFX/VFX (`shBattleAttackByEnemyShot` `SLUS_202.28`
        // `0x00122eb0` / `sh2pc.exe` `0x00544c20`) even while `shBattleNoDamageHumanJames`
        // (`0x00124d10`) is active (`CombatMode::Hurt | Held | Dying | Dead` or
        // `invulnerability_timer > 0.0`, matching `self.ai.player_no_damage` above).
        let player_can_take_damage = !(self.player.god_mode
            || matches!(
                self.player.mode,
                CombatMode::Hurt | CombatMode::Held | CombatMode::Dying | CombatMode::Dead
            )
            || self.player.invulnerability_timer > 0.0);

        let Some(atk_id) = self.ai.enemies[enemy_idx].active_attack_id() else {
            return;
        };
        let Some(atk) = get_attack_spec(atk_id as usize) else {
            return;
        };

        let is_outdoor = self.ai.is_outdoor;
        let difficulty = self.ai.difficulty.as_index() as u8;
        // Gate `check_guard_success` (`guard_armed` mutation) on `player_can_take_damage` so
        // `self.player.guard_state` is not mutated while James is invulnerable/hurt/held/dead.
        let guard_input = if player_can_take_damage {
            EnemyAttackGuardInput {
                guard_triggered: self.player.last_guard_triggered,
                guard_held: self.player.last_guard_held,
                player_can_guard: self.player.can_guard(),
            }
        } else {
            EnemyAttackGuardInput::default()
        };
        let rng_bits = self.rng.next_u32();
        let enemy = &mut self.ai.enemies[enemy_idx];
        let species = enemy.species();
        let e_pos = enemy.position();
        let e_yaw = enemy.yaw();
        let enemy_radius = Some(enemy.size().radius);
        let anim_frame = (enemy.anim().clip_time() * enemy.anim().current_clip().fps) as u8;

        let e_origin = e_pos + Vec3::new(0.0, -900.0, 0.0);
        let e_fwd = Vec3::new(e_yaw.sin(), 0.0, e_yaw.cos());
        if atk.kind == 4 {
            // `shBattleAttackByEnemyFog` (`SLUS_202.28` `0x00122950`): 5-ray expanding acid cone
            // (`3.6 * 500 = 1800 mm` outdoor, `1.8 * 500 = 900 mm` indoor).
            let max_fog_range = if is_outdoor { 1800.0 } else { 900.0 };
            let live_range =
                crate::combat::enemy_attack::enemy_fog_range_at_frame(atk, anim_frame, is_outdoor);
            let fog_range = if live_range > 0.0 {
                live_range
            } else {
                max_fog_range
            };
            for ray_dir in generate_hyper_spray_rays(e_fwd) {
                push_debug_segment(
                    &mut self.debug_hit_segments,
                    e_origin,
                    e_origin + ray_dir * fog_range,
                    CombatDebugSegmentKind::EnemyAttack,
                );
            }
        } else {
            push_debug_segment(
                &mut self.debug_hit_segments,
                e_origin,
                e_origin + e_fwd * atk.max_range,
                CombatDebugSegmentKind::EnemyAttack,
            );
        }

        let bone_mats =
            (!enemy.world_bone_matrices.is_empty()).then_some(enemy.world_bone_matrices.as_slice());
        let mut ignored_guard = crate::combat::GuardState::default();
        let player_guard = if player_can_take_damage {
            &mut self.player.guard_state
        } else {
            &mut ignored_guard
        };
        let outcome = dispatch_enemy_attack_with_radius(
            species,
            atk,
            &mut enemy.attack_work,
            anim_frame,
            e_pos,
            e_yaw,
            self.player_position,
            self.player_yaw,
            player_guard,
            guard_input,
            difficulty,
            is_outdoor,
            rng_bits,
            bone_mats,
            enemy_radius,
        );

        if let Some(sfx) = outcome.sfx_id {
            // `shBattleAttackByEnemy{Slash,Strike,Fog,Needle,Shot}` (`SLUS_202.28`
            // `0x00122310..0x00122eb0` / `sh2pc.exe` `0x00544c20`): emit from `&fStack_70`
            // (`outcome.sfx_pos`, e.g. bone `0x1f` `(208, -26, -68)` world muzzle for Eddie);
            // Eddie gunshot `0x4719` passes `flags = 1` (`is_3d: true`).
            let sfx_pos = outcome.sfx_pos.unwrap_or(e_pos);
            let is_3d = sfx == 0x4719;
            self.pending_enemy_sfx.push(crate::ai::EnemySfxEvent::call(
                sfx,
                sfx_pos.to_array(),
                1.0,
                is_3d,
            ));
        }

        // Pyramid Head Great Knife solid-wall clang (`enREDAnimeExec` `SLUS 0x0015fcf0:1320-1325`
        // / `sh2pc 0x004bee60:5345-5353`): slots `3 | 4` (`atk.id 50 | 51`) emit `0x3eeb` @ `1.0`
        // once per swing when the active blade ray hits a solid wall (`chara+0x140 == 2`).
        if species == EnemySpecies::PyramidHead
            && matches!(atk.id, 50 | 51)
            && !enemy.sound.red_clang_fired
            && anim_frame >= atk.first_hit_frame
            && anim_frame <= atk.last_hit_frame
        {
            if let Some(world) = collision {
                // Match `dispatch_enemy_attack_with_radius` (`shGetEnemyREDAttackPos` `0x0011ccd0`):
                // use bone `0x24` world ray when present; otherwise extend by the `+500.0 mm` blade-bone tip.
                let (clang_origin, clang_dir, reach) = bone_mats
                    .and_then(|mats| {
                        crate::combat::enemy_attack_origin::compute_enemy_attack_start_pos(
                            species,
                            atk.id,
                            0,
                            e_pos,
                            e_yaw,
                            self.player_position,
                            |idx| mats.get(idx).copied(),
                        )
                    })
                    .map_or((e_origin, e_fwd, atk.max_range + 500.0), |r| {
                        (r.origin, r.dir, atk.max_range)
                    });
                if world
                    .check_hit_eyes(
                        clang_origin,
                        clang_origin + clang_dir * reach,
                        EyeRayMode::NoThru,
                        None,
                        &[],
                    )
                    .is_some()
                {
                    enemy.sound.red_clang_fired = true;
                    self.pending_enemy_sfx.push(crate::ai::EnemySfxEvent::call(
                        crate::ai::sfx::SE_RED_KNIFE_CLANG,
                        e_pos.to_array(),
                        1.0,
                        false,
                    ));
                }
            }
        }

        if outcome.hit_player && player_can_take_damage {
            if outcome.is_hug {
                if outcome.damage_ap > 0.0 && !self.player.god_mode {
                    self.player.health = (self.player.health - outcome.damage_ap).max(0.0);
                }
                if self.player.health <= 0.0 && !self.player.god_mode {
                    self.player
                        .enter_dying_with_attack_id(Some(atk.id), rng_bits);
                } else {
                    self.initiate_grapple_from_hit(enemy_idx);
                }
            } else if outcome.instant_kill {
                self.player.apply_instant_kill();
            } else if outcome.guarded {
                self.player.apply_guard_chip_damage(outcome.damage_ap);
            } else if outcome.damage_ap > 0.0 {
                self.player.apply_damage_with_attack_id(
                    outcome.damage_ap,
                    outcome.is_fog,
                    Some(atk.id),
                    rng_bits,
                );
            }
        }

        // Dispatch active enemy attacks against companion Maria (`MariaCheckDamage` `SLUS_202.28`
        // `0x002270d0`), using persistent `enemy.maria_attack_work` so swept `Strike`/`Hug`
        // attacks retain `prev_weapon_tip` across consecutive ticks with independent `hit_already`.
        if self.ai.maria.is_present && !self.ai.maria.is_dead() && self.ai.maria.invuln_timer <= 0.0
        {
            let mut maria_guard = crate::combat::GuardState::default();
            let maria_enemy = &mut self.ai.enemies[enemy_idx];
            let maria_bones = (!maria_enemy.world_bone_matrices.is_empty())
                .then_some(maria_enemy.world_bone_matrices.as_slice());
            let maria_outcome = dispatch_enemy_attack_with_radius(
                species,
                atk,
                &mut maria_enemy.maria_attack_work,
                anim_frame,
                e_pos,
                e_yaw,
                self.ai.maria.position,
                self.ai.maria.yaw,
                &mut maria_guard,
                EnemyAttackGuardInput::default(),
                difficulty,
                is_outdoor,
                rng_bits,
                maria_bones,
                enemy_radius,
            );
            if maria_outcome.hit_player {
                let dmg = if maria_outcome.instant_kill {
                    self.ai.maria.max_health
                } else {
                    maria_outcome.damage_ap.max(atk.ap)
                };
                if dmg > 0.0 {
                    self.ai
                        .maria
                        .receive_damage_with_attack_id(dmg, atk.id as u16);
                }
            }
        }
    }
}
