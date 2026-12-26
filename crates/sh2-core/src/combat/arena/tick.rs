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
            self.drain_enemy_wake_sfx(idx);
            if !is_in_grapple {
                self.check_enemy_grapple_initiation(idx);
            }
            self.step_enemy_attack_dispatch(idx);
        }

        self.process_grapple_lifecycle(dt);
        self.resolve_character_separations();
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
        self.ai.update_filtered(
            self.player_position,
            self.player_yaw,
            self.flashlight_on,
            input.is_running,
            self.radio_enabled,
            Some(isolated_idx),
            dt,
        );

        self.drain_enemy_wake_sfx(isolated_idx);
        if !is_in_grapple {
            self.check_enemy_grapple_initiation(isolated_idx);
        }
        self.step_enemy_attack_dispatch(isolated_idx);

        self.process_grapple_lifecycle(dt);
        self.resolve_single_enemy_player_separation(isolated_idx);
    }

    /// Drains any one-shot wake SFX (`enMKNCtrlMannequin2` `0x00153e40`, `0x30d9..=0x30dc`)
    /// queued by `self.ai.enemies[idx]` into [`Self::pending_enemy_sfx`].
    fn drain_enemy_wake_sfx(&mut self, idx: usize) {
        if let crate::ai::ActiveEnemy::Mannequin(mkn) = &mut self.ai.enemies[idx].controller {
            if let Some(sfx) = mkn.pending_wake_sfx.take() {
                self.pending_enemy_sfx = Some(sfx);
            }
        }
    }

    /// Dispatch an active enemy attack against James via `shBattleAttackByEnemy{Slash,Strike,Fog,Hug,Needle,Shot}`
    /// (`SLUS_202.28` `0x00122310..0x00122eb0`).
    fn step_enemy_attack_dispatch(&mut self, enemy_idx: usize) {
        if self.player.god_mode
            || self.player.mode == CombatMode::Held
            || self.player.mode == CombatMode::Dying
            || self.player.mode == CombatMode::Dead
            || self.player.invulnerability_timer > 0.0
        {
            return;
        }

        let Some(atk_id) = self.ai.enemies[enemy_idx].active_attack_id() else {
            return;
        };
        let Some(atk) = get_attack_spec(atk_id as usize) else {
            return;
        };

        let is_outdoor = self.ai.is_outdoor;
        let difficulty = self.ai.difficulty.as_index() as u8;
        let guard_input = EnemyAttackGuardInput {
            guard_triggered: self.player.last_guard_triggered,
            guard_held: self.player.last_guard_held,
            player_can_guard: self.player.can_guard(),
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
        let outcome = dispatch_enemy_attack_with_radius(
            species,
            atk,
            &mut enemy.attack_work,
            anim_frame,
            e_pos,
            e_yaw,
            self.player_position,
            self.player_yaw,
            &mut self.player.guard_state,
            guard_input,
            difficulty,
            is_outdoor,
            rng_bits,
            bone_mats,
            enemy_radius,
        );

        if let Some(sfx) = outcome.sfx_id {
            self.pending_enemy_sfx = Some(sfx);
        }

        if outcome.hit_player {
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
                    self.ai.maria.receive_damage(dmg, false);
                }
            }
        }
    }

    fn resolve_single_enemy_player_separation(&mut self, idx: usize) {
        if self.player.mode == CombatMode::Held {
            return;
        }
        let enemy = &mut self.ai.enemies[idx];
        if enemy.is_dead()
            || enemy.is_downed()
            || matches!(
                enemy.controller,
                ActiveEnemy::LyingFigure(ref e) if e.state == ScuState::WaitCar
            )
        {
            return;
        }
        if matches!(
            enemy.species(),
            EnemySpecies::Creeper
                | EnemySpecies::FleshLips
                | EnemySpecies::Mandarin
                | EnemySpecies::MaryBoss
                | EnemySpecies::RoomInsect
        ) {
            return;
        }

        let e_pos = enemy.position();
        let dx = self.player_position.x - e_pos.x;
        let dz = self.player_position.z - e_pos.z;
        let dist_sq = dx * dx + dz * dz;

        // Authentic `enSetSize` (`0x001426e0`) body radius + James collision radius (200mm)
        let enemy_col_radius = enemy.size().radius;
        let min_dist = self.ai.player_radius_mm + enemy_col_radius;

        if dist_sq < min_dist * min_dist {
            let dist = dist_sq.sqrt();
            let (nx, nz) = if dist > 1e-4 {
                (dx / dist, dz / dist)
            } else {
                (1.0, 0.0)
            };
            let penetration = min_dist - dist;
            let (push_player, push_enemy) = match enemy.species() {
                EnemySpecies::PyramidHead
                | EnemySpecies::TwinPyramidHead
                | EnemySpecies::AbstractDaddy => (penetration, 0.0),
                _ => (penetration * 0.6, penetration * 0.4),
            };

            self.player_position.x += nx * push_player;
            self.player_position.z += nz * push_player;
            enemy.set_position(Vec3::new(
                e_pos.x - nx * push_enemy,
                e_pos.y,
                e_pos.z - nz * push_enemy,
            ));
        }
    }

    /// Resolve mutual character-to-enemy and enemy-to-enemy cylinder collision separations
    /// using authentic `enSetSize` (`0x001426e0`) radii.
    pub fn resolve_character_separations(&mut self) {
        for idx in 0..self.ai.enemies.len() {
            self.resolve_single_enemy_player_separation(idx);
        }

        // `enNIKInitData` (`SLUS_202.28` `0x0014dd40` / `nik_pos_data` `0x002a9d80`):
        // Push James and grounded actors cleanly around the 11 hanging meat cylinders (`r = 200 mm`)
        // in `ps193` (Eddie Boss Room 2).
        let meats = crate::ai::creatures::eddie::eddie_meat_obstacles_for_pos(self.player_position);
        if !meats.is_empty() {
            let player_min =
                self.ai.player_radius_mm + crate::ai::creatures::eddie::NIK_MEAT_RADIUS_MM;
            for &meat in meats {
                let dx = self.player_position.x - meat.x;
                let dz = self.player_position.z - meat.z;
                let dist_sq = dx * dx + dz * dz;
                if dist_sq < player_min * player_min {
                    let dist = dist_sq.sqrt();
                    let (nx, nz) = if dist > 1e-4 {
                        (dx / dist, dz / dist)
                    } else {
                        (1.0, 0.0)
                    };
                    let pen = player_min - dist;
                    self.player_position.x += nx * pen;
                    self.player_position.z += nz * pen;
                }
            }
            for enemy in &mut self.ai.enemies {
                if enemy.is_dead() || !enemy.should_resolve_world_collision() {
                    continue;
                }
                let e_min = enemy.size().radius + crate::ai::creatures::eddie::NIK_MEAT_RADIUS_MM;
                let mut e_pos = enemy.position();
                let mut moved = false;
                for &meat in meats {
                    let dx = e_pos.x - meat.x;
                    let dz = e_pos.z - meat.z;
                    let dist_sq = dx * dx + dz * dz;
                    if dist_sq < e_min * e_min {
                        let dist = dist_sq.sqrt();
                        let (nx, nz) = if dist > 1e-4 {
                            (dx / dist, dz / dist)
                        } else {
                            (1.0, 0.0)
                        };
                        let pen = e_min - dist;
                        e_pos.x += nx * pen;
                        e_pos.z += nz * pen;
                        moved = true;
                    }
                }
                if moved {
                    enemy.set_position(e_pos);
                }
            }
        }

        // James-to-Maria cylinder separation & bump detection (`MariaTouchJamesCheck` `0x00226190`,
        // `MariaInitOnConnect` `0x00227e30`: `MARIA_COL_RADIUS_MM = 150.0`).
        if self.ai.maria.is_present && !self.ai.maria.is_dead() {
            let dx = self.ai.maria.position.x - self.player_position.x;
            let dz = self.ai.maria.position.z - self.player_position.z;
            let dist_sq = dx * dx + dz * dz;
            let min_dist = self.ai.player_radius_mm + crate::ai::maria::MARIA_COL_RADIUS_MM;
            if dist_sq < min_dist * min_dist {
                let dist = dist_sq.sqrt();
                let (nx, nz) = if dist > 1e-4 {
                    (dx / dist, dz / dist)
                } else {
                    (1.0, 0.0)
                };
                let penetration = min_dist - dist;
                self.ai.maria.position.x += nx * penetration;
                self.ai.maria.position.z += nz * penetration;
                self.ai.maria.bumped_this_tick = true;
            }
        }

        let enemy_count = self.ai.enemies.len();
        for i in 0..enemy_count {
            if self.ai.enemies[i].is_dead()
                || self.ai.enemies[i].is_downed()
                || matches!(
                    self.ai.enemies[i].controller,
                    ActiveEnemy::LyingFigure(ref e) if e.state == ScuState::WaitCar
                )
                || matches!(
                    self.ai.enemies[i].species(),
                    EnemySpecies::Creeper
                        | EnemySpecies::FleshLips
                        | EnemySpecies::Mandarin
                        | EnemySpecies::MaryBoss
                        | EnemySpecies::RoomInsect
                )
            {
                continue;
            }

            for j in (i + 1)..enemy_count {
                if self.ai.enemies[j].is_dead()
                    || self.ai.enemies[j].is_downed()
                    || matches!(
                        self.ai.enemies[j].controller,
                        ActiveEnemy::LyingFigure(ref e) if e.state == ScuState::WaitCar
                    )
                    || matches!(
                        self.ai.enemies[j].species(),
                        EnemySpecies::Creeper
                            | EnemySpecies::FleshLips
                            | EnemySpecies::Mandarin
                            | EnemySpecies::MaryBoss
                            | EnemySpecies::RoomInsect
                    )
                {
                    continue;
                }

                let pi = self.ai.enemies[i].position();
                let pj = self.ai.enemies[j].position();
                let dx = pi.x - pj.x;
                let dz = pi.z - pj.z;
                let dist_sq = dx * dx + dz * dz;

                let min_dist = self.ai.enemies[i].size().radius + self.ai.enemies[j].size().radius;

                if dist_sq < min_dist * min_dist {
                    let dist = dist_sq.sqrt();
                    let (nx, nz) = if dist > 1e-4 {
                        (dx / dist, dz / dist)
                    } else {
                        (1.0, 0.0)
                    };
                    let half_pen = (min_dist - dist) * 0.5;

                    self.ai.enemies[i].set_position(Vec3::new(
                        pi.x + nx * half_pen,
                        pi.y,
                        pi.z + nz * half_pen,
                    ));
                    self.ai.enemies[j].set_position(Vec3::new(
                        pj.x - nx * half_pen,
                        pj.y,
                        pj.z - nz * half_pen,
                    ));
                }
            }
        }
    }
}
