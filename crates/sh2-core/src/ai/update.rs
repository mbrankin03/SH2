use super::*;

impl AiSubsystem {
    /// Primary 60 Hz AI simulation update loop (`enExecTask` `SLUS_202.28` `0x001413f0`).
    pub fn update(
        &mut self,
        player_pos: Vec3,
        player_yaw: f32,
        is_flashlight_on: bool,
        is_running: bool,
        radio_enabled: bool,
        dt: f32,
    ) {
        self.update_filtered(
            player_pos,
            player_yaw,
            is_flashlight_on,
            is_running,
            radio_enabled,
            None,
            dt,
        );
    }

    /// Update AI simulation, optionally isolating execution to a single enemy index
    /// (used by the Combat Arena single-target test mode).
    #[allow(clippy::too_many_arguments)]
    pub fn update_filtered(
        &mut self,
        player_pos: Vec3,
        player_yaw: f32,
        is_flashlight_on: bool,
        is_running: bool,
        radio_enabled: bool,
        only_enemy_idx: Option<usize>,
        dt: f32,
    ) {
        self.update_filtered_with_collision(
            player_pos,
            player_yaw,
            is_flashlight_on,
            is_running,
            radio_enabled,
            only_enemy_idx,
            None,
            dt,
        );
    }

    /// Update AI simulation with optional `.cld` [`crate::collision::CollisionWorld`] floor probing
    /// (for Mandarin `enCheckFloor` grating checks) and cross-entity loopbacks.
    #[allow(clippy::too_many_arguments)]
    pub fn update_filtered_with_collision(
        &mut self,
        player_pos: Vec3,
        player_yaw: f32,
        is_flashlight_on: bool,
        is_running: bool,
        radio_enabled: bool,
        only_enemy_idx: Option<usize>,
        collision: Option<&crate::collision::CollisionWorld>,
        dt: f32,
    ) {
        // Collect active enemy positions for radio and companion awareness (zero-alloc scratch)
        self.scratch_hostile_positions.clear();
        for e in &self.enemies {
            if !e.is_dead() {
                self.scratch_hostile_positions.push(e.position());
            }
        }

        // 1. Update Maria companion (`MariaSetHeight` `0x00226760` + `MariaSetHitColumn` `0x00226910`)
        self.maria.update_with_collision(
            player_pos,
            player_yaw,
            &self.scratch_hostile_positions,
            collision,
            dt,
        );

        // 2. Target arbitration and enemy updates (`0x542ad0`)
        let player_target =
            PerceivableTarget::new(player_pos, player_yaw, is_flashlight_on, is_running);

        let maria_target =
            PerceivableTarget::new(self.maria.position, self.maria.yaw, false, false);

        // Pre-capture cross-entity snapshots into reusable scratch buffers (zero heap allocation).
        self.scratch_twin_snapshots.clear();
        self.scratch_flesh_lips_info.clear();
        self.scratch_mandarin_positions.clear();
        let mut insect_leader: Option<(u32, InsectState, Vec3)> = None;
        let mut has_alive_insects = false;

        for e in &self.enemies {
            match &e.controller {
                ActiveEnemy::TwinPyramidHead(t) => {
                    self.scratch_twin_snapshots
                        .push((t.id, t.snapshot(player_pos)));
                }
                ActiveEnemy::FleshLips(f) => {
                    // `enIKECountActive` (`SLUS_202.28` `0x00152b20`): counts only active
                    // Flesh Lips (`state != Wait && state != Dead`), NOT waiting ceiling spawns.
                    self.scratch_flesh_lips_info.push((
                        f.id,
                        !matches!(f.state, IkeState::Wait | IkeState::Dead),
                        matches!(f.state, IkeState::Attack | IkeState::Attack2),
                    ));
                }
                ActiveEnemy::Mandarin(m) if m.stats.health > 0.0 => {
                    self.scratch_mandarin_positions.push((m.id, m.position));
                }
                ActiveEnemy::RoomInsect(i) => {
                    if i.stats.health > 0.0 {
                        has_alive_insects = true;
                    }
                    if insect_leader.is_none()
                        && matches!(
                            i.state,
                            InsectState::Approach | InsectState::Attack | InsectState::Escape
                        )
                    {
                        insect_leader = Some((i.id, i.state, i.position));
                    }
                }
                _ => {}
            }
        }

        // Advance Mary hover sway (`shSway1f(-250.0, 0.1)` `enBOSMoveExec` `0x00140df0`).
        self.sway_phase += dt * 60.0 * 0.1;
        let mary_sway_y_sample = self.sway_phase.sin() * 250.0;
        let path_sway_sample = (self.sway_phase.sin() * 0.5).clamp(-0.5, 0.5);
        let has_collision_floors = collision.is_some_and(|c| c.all_floors().next().is_some());
        let walls = collision.map_or(&[][..], |c| c.walls.as_slice());

        // Update bit 0 of room forbidden-area flags (`enExecTask` `SLUS 0x001413f0`):
        // true when player is standing inside an active forbidden rectangle.
        self.forbidden_areas.flags.player_in_forbidden = self
            .forbidden_areas
            .rects
            .iter()
            .any(|r| r.contains_xz(player_pos));

        let mut mary_swarm_spawn: Option<(Vec3, f32)> = None;
        let mut force_moths_escape = false;
        let mut insects_despawn_all = false;
        self.scratch_pending_tribe_posts.clear();

        let twin_snapshots = &self.scratch_twin_snapshots;
        let flesh_lips_info = &self.scratch_flesh_lips_info;
        let mandarin_positions = &self.scratch_mandarin_positions;

        for idx in 0..self.enemies.len() {
            if only_enemy_idx.is_some_and(|only| only != idx) {
                continue;
            }

            self.rng_state = self
                .rng_state
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223);
            let rng_bits = self.rng_state;
            let attack_roll = Self::step_rng_f32(&mut self.rng_state);
            let repeat_attack_roll = Self::step_rng_f32(&mut self.rng_state);
            let enemy = &mut self.enemies[idx];
            enemy.record_prev_pose();

            // Outdoor sleep culling (`enCheckSleepIn` 15000mm / `enCheckSleepOut` 7500mm)
            let dist_to_player = (enemy.position() - player_pos).length();
            if enemy.is_sleeping {
                if en_check_sleep_out(dist_to_player, self.is_outdoor, true) {
                    enemy.is_sleeping = false;
                } else {
                    continue;
                }
            } else if en_check_sleep_in(dist_to_player, self.is_outdoor, enemy.is_dead(), true) {
                enemy.is_sleeping = true;
                continue;
            }

            // Drive loopback fields from EnemyActor animation & grapple state (`*(i32*)(work+0x14) == -1`, `enCheckHuggedPlayer`)
            // and feed fresh `shRandF()` rolls into `enSCUCtrlAttack` (`0x00162910`), `enMKNCtrlAttack`
            // (`0x00155620`), and `enNSECtrlAttack` (`0x001583a0`).
            let clip_finished = enemy.anim().is_clip_finished();
            let is_grappling = enemy.is_grappling_player;
            match &mut enemy.controller {
                ActiveEnemy::LyingFigure(e) => {
                    e.attack_roll = attack_roll;
                    e.repeat_attack_roll = repeat_attack_roll;
                    if e.state == ScuState::Down {
                        e.recovery_roll = Self::step_rng_f32(&mut self.rng_state);
                    }
                }
                ActiveEnemy::Mannequin(e) => {
                    e.anim_finished |= clip_finished;
                    e.attack_roll = attack_roll;
                    e.repeat_attack_roll = repeat_attack_roll;
                }
                ActiveEnemy::Nurse(e) => {
                    e.attack_roll = attack_roll;
                }
                ActiveEnemy::PyramidHead(e) => {
                    e.anim_finished |= clip_finished;
                    e.is_hugging_player = is_grappling;
                }
                ActiveEnemy::AbstractDaddy(e) => {
                    e.anim_finished |= clip_finished;
                    e.is_hugging_player = is_grappling;
                }
                ActiveEnemy::FleshLips(e) => {
                    e.anim_finished |= clip_finished;
                    e.is_hugging_player = is_grappling;
                }
                ActiveEnemy::Mandarin(e) => {
                    e.anim_finished |= clip_finished;
                }
                ActiveEnemy::Eddie(e) => {
                    e.anim_finished |= clip_finished;
                }
                ActiveEnemy::TwinPyramidHead(e) => {
                    e.anim_finished |= clip_finished;
                    e.spin_loop_rand_bits = rng_bits;
                }
                ActiveEnemy::MaryBoss(e) => {
                    e.anim_finished |= clip_finished;
                    e.is_hugging_player = is_grappling;
                    if is_grappling
                        && e.state == crate::ai::creatures::mary::BosState::Generate
                        && e.sub_state == 1
                    {
                        // `enBOSCtrlGenerate` (`SLUS 0x00140090:334-337`): advance `sub 1 -> sub 2`
                        // on moth-hug engagement so breaking free runs `sub 2 -> sub 3` + escape.
                        e.sub_state = 2;
                    }
                }
                _ => {}
            }

            // While grappling James, `GrappleSession` owns enemy anchoring & pose, while
            // `advance_grapple_anim_substate` progresses `GRAB_DESCEND` -> `GRAB_LATCH` ->
            // `CHOKE_HOLD` (and equivalent PH/AbstractDaddy/Mary clips) instead of freezing (`SH2-408`).
            if enemy.is_grappling_player {
                enemy.advance_grapple_anim_substate();
                enemy.tick_fallback_anim(dt);
                continue;
            }

            let target = if self
                .maria
                .should_enemy_target_maria(enemy.position(), player_pos)
            {
                &maria_target
            } else {
                &player_target
            };

            let tribe_id = match &enemy.controller {
                ActiveEnemy::LyingFigure(_) => Some(1),
                ActiveEnemy::Mannequin(_) => Some(2),
                ActiveEnemy::Creeper(_) => Some(3),
                _ => None,
            };
            let tribe_alert_pos = tribe_id
                .and_then(|tid| self.tribe_bus.query_nearest(tid, enemy.position()))
                .map(|a| a.position);

            let prev_scu_state = match &enemy.controller {
                ActiveEnemy::LyingFigure(e) => Some(e.state),
                _ => None,
            };
            let prev_mkn_state = match &enemy.controller {
                ActiveEnemy::Mannequin(e) => Some(e.state),
                _ => None,
            };
            let prev_tyu_state = match &enemy.controller {
                ActiveEnemy::Creeper(e) => Some(e.state),
                _ => None,
            };

            let mut ctx = EnemyUpdateContext {
                player_radius_mm: self.player_radius_mm,
                player_ammo_empty: self.player_ammo_empty,
                player_spraying: self.player_spraying,
                player_weapon: self.player_weapon,
                player_is_aiming: self.player_is_aiming,
                player_no_damage: self.player_no_damage,
                mary_sway_y_sample,
                walls,
                collision,
                forbidden_areas: (!self.forbidden_areas.rects.is_empty())
                    .then_some(&self.forbidden_areas),
                tribe_alert_pos,
                path_sway_sample,
                ..EnemyUpdateContext::default()
            };

            match &enemy.controller {
                ActiveEnemy::TwinPyramidHead(t) => {
                    ctx.twin_partner = twin_snapshots
                        .iter()
                        .find(|(id, _)| *id != t.id)
                        .map(|(_, snap)| *snap);
                }
                ActiveEnemy::FleshLips(f) => {
                    ctx.other_flesh_lips_alive = flesh_lips_info
                        .iter()
                        .filter(|(id, alive, _)| *id != f.id && *alive)
                        .count();
                    ctx.other_flesh_lips_attacking = flesh_lips_info
                        .iter()
                        .any(|(id, _, attacking)| *id != f.id && *attacking);
                }
                ActiveEnemy::Mandarin(m) => {
                    ctx.mandarin_near_other_turn = mandarin_positions
                        .iter()
                        .filter(|(id, _)| *id != m.id)
                        .find_map(|(_, pos)| m.check_near_other(*pos));
                    if has_collision_floors {
                        if let Some(world) = collision {
                            let probe = m.forward_grating_probe_pos();
                            let hit = world
                                .sample_floor_surface(probe.x, probe.z, probe.y, 1000.0, 2000.0);
                            // `enCheckFloor` (`0x00145a80`): returns `2` for material `9` or `0xb`, `0` for none, `1` for solid.
                            ctx.mandarin_over_grating =
                                hit.is_none_or(|h| matches!(h.raw_material & 0x0F, 9 | 11));
                        }
                    }
                }
                ActiveEnemy::MaryBoss(_) => {
                    ctx.insect_leader = insect_leader.map(|(_, st, pos)| (st, pos));
                }
                ActiveEnemy::RoomInsect(i) => {
                    ctx.insect_leader = insect_leader
                        .filter(|(id, _, _)| *id != i.id)
                        .map(|(_, st, pos)| (st, pos));
                }
                _ => {}
            }

            let prev_swing_token = enemy.attack_swing_token();
            enemy.feed_boss_root_motion();
            enemy
                .controller
                .update_with_context(target, self.lighting, self.difficulty, ctx, dt);
            enemy.step_hitback();
            // `SLUS_202.28` `enMoveExec` (`0x00143aa0`, `en_common.c:2145-2155`) ->
            // `enSetHitColumn` (`0x001440c0`, `en_common.c:2183-2335`): resolve grounded enemy
            // XZ movement and hitback against `.cld` walls & BG columns (cars/props).
            if let Some(world) = collision {
                if enemy.should_resolve_world_collision() {
                    let sz = enemy.size();
                    let col_cfg = crate::collision::CollisionConfig {
                        radius: sz.radius,
                        height: sz.height,
                        y_bottom_offset: enemy.world_collision_y_bottom_offset(),
                        ..crate::collision::CollisionConfig::default()
                    };
                    let desired_pos = enemy.position();
                    let resolved_pos = if enemy.should_snap_to_floor() {
                        world.resolve_character_movement(enemy.prev_position, desired_pos, &col_cfg)
                    } else {
                        world.resolve_character_movement_walls_only(
                            enemy.prev_position,
                            desired_pos,
                            &col_cfg,
                        )
                    };
                    enemy.set_position(resolved_pos);
                }
            }
            let curr_swing_token = enemy.attack_swing_token();
            if curr_swing_token.is_some() && curr_swing_token != prev_swing_token {
                // `enAttackStart` (`0x00142830`) -> `shBattleAttackHitCheckInit` (`0x00123130`):
                // reset per-swing hit-check state and restart attack clip on every swing start.
                enemy.on_attack_swing_start();
            }
            enemy.tick_fallback_anim(dt);

            // Post tribe communication alerts on aggro/wake transitions
            // (`enSetCommunication` `SLUS 0x00146d80`: SCU `en_scu.c:572` 4000mm/120t,
            // MKN `en_mkn.c:344,382` 1000mm/2t, TYU `en_tyu.c:821` 5000mm/300t).
            let dark_world = matches!(self.lighting, RoomLighting::NightLightOff);
            let is_outdoor = self.is_outdoor;
            let enemy_alive = !enemy.is_dead();
            match &mut enemy.controller {
                ActiveEnemy::LyingFigure(e) => {
                    if e.state == ScuState::Chase && prev_scu_state != Some(ScuState::Chase) {
                        self.scratch_pending_tribe_posts
                            .push((4000.0, 1, 1, e.position, 120));
                    }
                    if enemy_alive
                        && e.state == ScuState::Attack
                        && e.sub_state == 1
                        && e.anim.is_in_particle_window()
                    {
                        // `SLUS_202.28` `Enemy/en_scu.c` `enSCUAnimeExec` `0x001642f0` lines 1885–1904:
                        let origin = Vec3::new(
                            e.position.x,
                            e.position.y + crate::lighting::POISON_FOG_ORIGIN_Y_OFFSET_MM,
                            e.position.z,
                        );
                        let reach = if is_outdoor {
                            crate::lighting::POISON_FOG_REACH_OUTDOOR_MM
                        } else {
                            crate::lighting::POISON_FOG_REACH_INDOOR_MM
                        };
                        let (sy, cy) = e.yaw.sin_cos();
                        let aim_vel =
                            Vec3::new(sy * reach, (player_pos.y - e.position.y) * 0.5, cy * reach);
                        self.spray_emitter.spawn_poison_fog(
                            origin,
                            aim_vel,
                            dark_world,
                            is_flashlight_on,
                            true,
                        );
                    }
                }
                ActiveEnemy::Mannequin(e)
                    if prev_mkn_state == Some(MknState::Stay) && e.state != MknState::Stay =>
                {
                    self.scratch_pending_tribe_posts
                        .push((1000.0, 2, 1, e.position, 2));
                }
                ActiveEnemy::Creeper(e)
                    if e.state == TyuState::Attack && prev_tyu_state != Some(TyuState::Attack) =>
                {
                    self.scratch_pending_tribe_posts
                        .push((5000.0, 3, 1, e.position, 300));
                }
                ActiveEnemy::MaryBoss(m) => {
                    if m.force_moths_escape {
                        m.force_moths_escape = false;
                        force_moths_escape = true;
                    }
                    if m.moth_swarm_active && !has_alive_insects && mary_swarm_spawn.is_none() {
                        let to_player = player_pos - m.position;
                        let yaw = to_player.x.atan2(to_player.z);
                        mary_swarm_spawn = Some((m.position, yaw));
                    }
                }
                ActiveEnemy::RoomInsect(i) if i.despawn_all => {
                    insects_despawn_all = true;
                }
                _ => {}
            }
        }

        // Decay existing tribe alert TTLs (`enExecTask` `0x001413f0` lines 272–282), then post
        // newly emitted alerts so same-frame listeners can observe them on the next tick.
        self.tribe_bus.tick();
        for &(radius, tribe_id, msg_type, pos, ttl) in &self.scratch_pending_tribe_posts {
            self.tribe_bus.post(radius, tribe_id, msg_type, pos, ttl);
        }

        if force_moths_escape && !insects_despawn_all {
            for e in &mut self.enemies {
                if let ActiveEnemy::RoomInsect(i) = &mut e.controller {
                    if matches!(i.state, InsectState::Approach | InsectState::Attack) {
                        i.state = InsectState::Escape;
                        i.sub_state = 0;
                    }
                }
            }
        }
        if insects_despawn_all {
            self.enemies
                .retain(|e| !matches!(e.controller, ActiveEnemy::RoomInsect(_)));
            for e in &mut self.enemies {
                if let ActiveEnemy::MaryBoss(m) = &mut e.controller {
                    m.moth_swarm_active = false;
                }
            }
        } else if let Some((spawn_pos, spawn_yaw)) = mary_swarm_spawn {
            // `enBOSCtrlGenerate` (`0x00140090`): spawn RoomInsect swarm up to the 32-slot `enLocalWork` cap.
            let available_slots = 32usize.saturating_sub(self.enemies.len());
            for _ in 0..available_slots {
                let id = self.next_dynamic_id;
                self.next_dynamic_id = self.next_dynamic_id.wrapping_add(1);
                self.spawn_enemy(EnemySpecies::RoomInsect, id, spawn_pos, spawn_yaw);
            }
        }

        // Advance active Lying Figure poison-fog & Hyper Spray mist particles (`enEfctMovePoisonFog`
        // `0x0014eb70` / `enEfctMoveSpray` `0x0014fcb0`).
        self.spray_emitter.update(dt);

        // 3. Update Pocket Radio proximity static (`RadioNoise` `0x001ab300` & `enSetRadioVolume` `0x00143890`)
        self.step_radio_only(radio_enabled, player_pos, dt);

        // 4. Advance post-death enemy camera timers (`vcSetAllNpcDeadTimer` `SLUS_202.28` `0x001962a0`)
        self.step_camera_dead_timers(dt);
    }
}
