use super::*;

impl CombatArena {
    /// Returns the active 3D aim direction: `aim_dir_override` (normalized, including OTS/FPS pitch)
    /// when set, otherwise horizontal `player_yaw` forward vector.
    #[inline]
    pub(super) fn effective_aim_dir(&self) -> Vec3 {
        if let Some(dir) = self.aim_dir_override {
            let n = dir.normalize_or_zero();
            if n.length_squared() > 1e-6 {
                return n;
            }
        }
        Vec3::new(self.player_yaw.sin(), 0.0, self.player_yaw.cos())
    }

    pub(super) fn step_active_attack_hits(
        &mut self,
        isolated_idx: Option<usize>,
        collision: Option<&CollisionWorld>,
    ) {
        if !matches!(
            self.player.mode,
            CombatMode::Swing | CombatMode::Shot | CombatMode::Stomp
        ) {
            self.attack_hit_registered = false;
            self.last_multi_hit_frame = None;
            self.prev_blade_tip = None;
            for enemy in &mut self.ai.enemies {
                enemy.stats_mut().reset_multi_hit_if_idle();
            }
            return;
        }

        let Some(atk) = self.player.active_attack else {
            self.attack_hit_registered = false;
            self.last_multi_hit_frame = None;
            self.prev_blade_tip = None;
            for enemy in &mut self.ai.enemies {
                enemy.stats_mut().reset_multi_hit_if_idle();
            }
            return;
        };

        // Reset per-attack hit state whenever a new chained attack begins (`Shot -> Shot` rapid
        // Handgun fire or `Swing -> Swing` melee combo) (`shBattleAttackHitCheckInit` `0x00123130`).
        if self.last_attack_sequence != self.player.attack_sequence {
            self.last_attack_sequence = self.player.attack_sequence;
            self.attack_hit_registered = false;
            self.last_multi_hit_frame = None;
            self.prev_blade_tip = None;
        }

        let hit_frame = self.player.anim_frame as u8;
        let in_window = hit_frame >= atk.first_hit_frame && hit_frame <= atk.last_hit_frame;

        match atk.dispatch_kind() {
            AttackDispatchKind::HumanFog => {
                // `shBattleAttackByHumanFog` (`0x00121a40`): evaluates on every active spray tick.
                if self.player.hyper_spray_charge > 0.0 {
                    self.resolve_attack_hits(&atk, hit_frame, isolated_idx, collision);
                }
            }
            AttackDispatchKind::GunshotTypeA | AttackDispatchKind::GunshotTypeB => {
                // `shBattleAttackByHumanGunshotTypeA/B` (`0x00120cf0` L456): locks on first active frame.
                if !self.attack_hit_registered && in_window {
                    self.attack_hit_registered = true;
                    self.resolve_attack_hits(&atk, hit_frame, isolated_idx, collision);
                }
            }
            AttackDispatchKind::HumanFight => {
                // `shBattleAttackByHumanFightType` (`0x00121370` L644-704):
                // Always compute and seed `prev_blade_tip` on EVERY tick (even before `first_hit_frame`),
                // and only set `attack_hit_registered = true` when a hit or rebound actually lands
                // (`shBattleGetResult` `0x001233a0` L1689, 1703).
                let aim_dir = self.effective_aim_dir();
                let (origin, dir) =
                    james_weapon_start_ray(&self.player_bone_pose, self.player_position, aim_dir);
                let curr_base = origin + dir * atk.min_range;
                let curr_tip = origin + dir * atk.max_range;

                if in_window {
                    if atk.is_multi_hit() {
                        if self.last_multi_hit_frame != Some(hit_frame) {
                            self.last_multi_hit_frame = Some(hit_frame);
                            let _ = self.resolve_melee_sweep(
                                &atk,
                                curr_base,
                                curr_tip,
                                hit_frame,
                                isolated_idx,
                                collision,
                            );
                        }
                    } else if !self.attack_hit_registered {
                        let landed = self.resolve_melee_sweep(
                            &atk,
                            curr_base,
                            curr_tip,
                            hit_frame,
                            isolated_idx,
                            collision,
                        );
                        if landed {
                            self.attack_hit_registered = true;
                        }
                    }
                }
                self.prev_blade_tip = Some(curr_tip);
            }
            AttackDispatchKind::HumanFinish => {
                // `shBattleAttackByHumanFinish` (`0x00121f40` L967-1001):
                // Always seed `prev_blade_tip` from foot bone when available; only lock on actual hit.
                let is_tramp = self.player.is_heavy_attack;
                let foot_ray = james_foot_ray(&self.player_bone_pose, is_tramp);
                if !self.attack_hit_registered && in_window {
                    let landed = self.resolve_finish_hit(&atk, foot_ray, isolated_idx, collision);
                    if landed {
                        self.attack_hit_registered = true;
                    }
                }
                if let Some((f_origin, f_dir)) = foot_ray {
                    self.prev_blade_tip = Some(f_origin + f_dir * atk.max_range);
                }
            }
            AttackDispatchKind::None | AttackDispatchKind::Enemy => {}
        }
    }

    /// Test active player firearm / Hyper Spray attack collision against enemies and `.cld` walls
    /// (`shBattleExecAttackQueue` `0x00123760`, `clCheckHitGunWeaponThrust` `0x00137c40`,
    /// `shBattleAttackByHumanFog` `0x00121a40`).
    fn resolve_attack_hits(
        &mut self,
        atk: &AttackSpec,
        _hit_frame: u8,
        isolated_idx: Option<usize>,
        collision: Option<&CollisionWorld>,
    ) {
        let aim_dir = self.effective_aim_dir();
        let (muzzle, mut ray_base_dir) = james_weapon_end_ray(
            self.player.weapon,
            &self.player_bone_pose,
            self.player_position,
            aim_dir,
            self.aim_dir_override.is_some(),
        );
        // Classic PS2 auto-aim vertical pitch (`PlayerCheckBothArmsAngle`, `SLUS_202.28` `0x00109260`,
        // `Chacter/m3_play.c:1584-1641`): when locked onto a living target in non-free-aim mode,
        // pitch the firearm/spray ray vertically toward the target's hitbox midpoint, clamped to
        // `±0.8` rad (`0x3f4ccccd`) for Hunting Rifle (`DAT_003c8408 == 3`) and `±1.0` rad
        // (`0x3f800000`) for Handgun/Shotgun/Hyper Spray, while preserving horizontal barrel yaw.
        if !self.free_aim_mode && self.aim_dir_override.is_none() {
            if let Some(target_idx) = self.locked_target_idx {
                if let Some(target) = self.ai.enemies.get(target_idx) {
                    if !target.is_dead() {
                        let hb = target.hitbox();
                        let target_y = 0.5 * (hb.top_y + hb.bottom_y);
                        let horiz_dist = (hb.center_x - muzzle.x)
                            .hypot(hb.center_z - muzzle.z)
                            .max(1.0);
                        let dy = target_y - muzzle.y;
                        let max_pitch = if self.player.weapon == WeaponGrip::HuntingRifle {
                            0.8_f32
                        } else {
                            1.0_f32
                        };
                        let pitch = dy.atan2(horiz_dist).clamp(-max_pitch, max_pitch);
                        let horiz_len = ray_base_dir.x.hypot(ray_base_dir.z);
                        if horiz_len > 1e-4 {
                            let hx = ray_base_dir.x / horiz_len;
                            let hz = ray_base_dir.z / horiz_len;
                            let cos_p = pitch.cos();
                            ray_base_dir = Vec3::new(hx * cos_p, pitch.sin(), hz * cos_p);
                        }
                    }
                }
            }
        }
        let dir_xz = [ray_base_dir.x, ray_base_dir.z];

        match atk.dispatch_kind() {
            AttackDispatchKind::GunshotTypeA => {
                let mut eff_max = Self::clamp_ray_to_walls(
                    muzzle,
                    ray_base_dir,
                    atk.min_range,
                    atk.max_range,
                    collision,
                );
                let meat_hit =
                    crate::ai::creatures::eddie::tables::ray_nearest_eddie_meat_hit_indexed(
                        muzzle,
                        ray_base_dir,
                        atk.min_range,
                        eff_max,
                    );
                let mut hit_any = false;
                if atk.kind == 7 {
                    // `clCheckHitGunWeaponThrust` (`0x00137c40`): Hunting Rifle pierces all enemies
                    // and hanging meat carcasses along the ray up to the nearest `.cld` wall.
                    if let Some((meat_idx, _)) = meat_hit {
                        self.pending_meat_impulses
                            .push((meat_idx, dir_xz, atk.sp, true));
                        hit_any = true;
                    }
                    let mut hit_indices = [usize::MAX; 32];
                    let hit_count = self.find_all_ray_hits(
                        muzzle,
                        ray_base_dir,
                        atk.min_range,
                        eff_max,
                        isolated_idx,
                        &mut hit_indices,
                    );
                    if hit_count > 0 {
                        hit_any = true;
                    }
                    for &hit_idx in &hit_indices[..hit_count] {
                        self.dispatch_firearm_hit_to_enemy(hit_idx, atk, dir_xz);
                    }
                } else {
                    let enemy_hit = self.find_closest_ray_hit_with_dist(
                        muzzle,
                        ray_base_dir,
                        atk.min_range,
                        eff_max,
                        isolated_idx,
                    );
                    if let Some((meat_idx, meat_d)) = meat_hit {
                        if enemy_hit.is_none_or(|(_, ed)| meat_d < ed) {
                            eff_max = meat_d;
                            hit_any = true;
                            self.pending_meat_impulses
                                .push((meat_idx, dir_xz, atk.sp, true));
                        } else if let Some((hit_idx, _)) = enemy_hit {
                            hit_any = true;
                            self.dispatch_firearm_hit_to_enemy(hit_idx, atk, dir_xz);
                        }
                    } else if let Some((hit_idx, _)) = enemy_hit {
                        hit_any = true;
                        self.dispatch_firearm_hit_to_enemy(hit_idx, atk, dir_xz);
                    }
                }
                // Player firearm friendly fire against companion Maria (`FUN_0052d630` `0x0052d630` /
                // `MariaCheckDamage` `0x002270d0`: full `1.0x` damage; IDs `1, 2, 4, 6` latch fatal).
                if isolated_idx.is_none()
                    && self.ai.maria.is_present
                    && !self.ai.maria.is_dead()
                    && self
                        .ai
                        .maria
                        .hitbox()
                        .intersects_ray(muzzle, ray_base_dir, atk.min_range, eff_max)
                        .is_some()
                {
                    hit_any = true;
                    self.ai
                        .maria
                        .receive_damage_with_attack_id(atk.ap, atk.id as u16);
                }
                push_debug_segment(
                    &mut self.debug_hit_segments,
                    muzzle + ray_base_dir * atk.min_range,
                    muzzle + ray_base_dir * eff_max,
                    if hit_any {
                        CombatDebugSegmentKind::PlayerHit
                    } else {
                        CombatDebugSegmentKind::PlayerMiss
                    },
                );
            }
            AttackDispatchKind::GunshotTypeB => {
                let rays = generate_shotgun_cone_rays(ray_base_dir, &mut self.rng);
                let mut hit_meats_mask = [false; 11];
                for pellet_dir in rays {
                    let mut eff_max = Self::clamp_ray_to_walls(
                        muzzle,
                        pellet_dir,
                        atk.min_range,
                        atk.max_range,
                        collision,
                    );
                    let meat_hit =
                        crate::ai::creatures::eddie::tables::ray_nearest_eddie_meat_hit_indexed(
                            muzzle,
                            pellet_dir,
                            atk.min_range,
                            eff_max,
                        );
                    let enemy_hit = self.find_closest_ray_hit_with_dist(
                        muzzle,
                        pellet_dir,
                        atk.min_range,
                        eff_max,
                        isolated_idx,
                    );
                    let hit_any = if let Some((meat_idx, meat_d)) = meat_hit {
                        if enemy_hit.is_none_or(|(_, ed)| meat_d < ed) {
                            eff_max = meat_d;
                            if meat_idx < hit_meats_mask.len() && !hit_meats_mask[meat_idx] {
                                hit_meats_mask[meat_idx] = true;
                                self.pending_meat_impulses.push((
                                    meat_idx,
                                    [pellet_dir.x, pellet_dir.z],
                                    atk.sp,
                                    true,
                                ));
                            }
                            true
                        } else if let Some((hit_idx, _)) = enemy_hit {
                            self.dispatch_firearm_hit_to_enemy(
                                hit_idx,
                                atk,
                                [pellet_dir.x, pellet_dir.z],
                            );
                            true
                        } else {
                            false
                        }
                    } else if let Some((hit_idx, _)) = enemy_hit {
                        self.dispatch_firearm_hit_to_enemy(
                            hit_idx,
                            atk,
                            [pellet_dir.x, pellet_dir.z],
                        );
                        true
                    } else if isolated_idx.is_none()
                        && self.ai.maria.is_present
                        && !self.ai.maria.is_dead()
                        && self
                            .ai
                            .maria
                            .hitbox()
                            .intersects_ray(muzzle, pellet_dir, atk.min_range, eff_max)
                            .is_some()
                    {
                        self.ai
                            .maria
                            .receive_damage_with_attack_id(atk.ap, atk.id as u16);
                        true
                    } else {
                        false
                    };
                    push_debug_segment(
                        &mut self.debug_hit_segments,
                        muzzle + pellet_dir * atk.min_range,
                        muzzle + pellet_dir * eff_max,
                        if hit_any {
                            CombatDebugSegmentKind::PlayerHit
                        } else {
                            CombatDebugSegmentKind::PlayerMiss
                        },
                    );
                }
            }
            AttackDispatchKind::HumanFog => {
                let (min_r, base_max_r) = hyper_spray_effective_range(
                    self.player.hyper_spray_charge,
                    atk.min_range,
                    atk.max_range,
                );
                if base_max_r <= 0.0 {
                    return;
                }
                let rays = generate_hyper_spray_rays(ray_base_dir);
                let color = self.player.hyper_spray_color;
                self.scratch_spray_hit_mask.clear();
                self.scratch_spray_hit_mask
                    .resize(self.ai.enemies.len(), false);

                let mut hit_indices = [usize::MAX; 32];
                for (ray_idx, ray_dir) in rays.into_iter().enumerate() {
                    // `shBattleAttackByHumanFog` (`0x00121a40` L863-864):
                    // After ray 0, `_max_range_1171` increments by `+150.0` mm for rays `1..5`.
                    let ray_max_r = if ray_idx == 0 {
                        base_max_r
                    } else {
                        base_max_r + 150.0
                    };
                    let eff_max =
                        Self::clamp_ray_to_walls(muzzle, ray_dir, min_r, ray_max_r, collision);
                    let hit_count = self.find_all_ray_hits(
                        muzzle,
                        ray_dir,
                        min_r,
                        eff_max,
                        isolated_idx,
                        &mut hit_indices,
                    );
                    push_debug_segment(
                        &mut self.debug_hit_segments,
                        muzzle + ray_dir * min_r,
                        muzzle + ray_dir * eff_max,
                        if hit_count > 0 {
                            CombatDebugSegmentKind::PlayerHit
                        } else {
                            CombatDebugSegmentKind::PlayerMiss
                        },
                    );
                    for &hit_idx in &hit_indices[..hit_count] {
                        if !self.scratch_spray_hit_mask[hit_idx] {
                            self.scratch_spray_hit_mask[hit_idx] = true;
                            self.ai.apply_hyper_spray_hit_to_enemy(hit_idx, atk, color);
                        }
                    }
                }
            }
            AttackDispatchKind::HumanFight
            | AttackDispatchKind::HumanFinish
            | AttackDispatchKind::None
            | AttackDispatchKind::Enemy => {}
        }
    }

    /// Applies a player firearm hit to `hit_idx` and queues a [`PlayerHitImpactEvent`] when
    /// `enCheckDamage` accepts the hit (`shBattleGetResult` `SLUS_202.28` `0x001233a0:1671`),
    /// covering both boss HP drains and non-boss Pyramid Head endurance-only hits.
    fn dispatch_firearm_hit_to_enemy(
        &mut self,
        hit_idx: usize,
        atk: &AttackSpec,
        dir_xz: [f32; 2],
    ) {
        let Some((species, enemy_was_dead, enemy_pos)) = self
            .ai
            .enemies
            .get(hit_idx)
            .map(|e| (e.species(), e.is_dead(), e.position()))
        else {
            return;
        };
        self.ai.apply_hit_to_enemy(hit_idx, atk, dir_xz);
        let impact_applied = self
            .ai
            .enemies
            .get_mut(hit_idx)
            .is_some_and(crate::ai::EnemyActor::take_pending_player_hit);
        if impact_applied {
            self.pending_player_hit_impacts.push(PlayerHitImpactEvent {
                enemy_idx: hit_idx,
                species,
                weapon: self.player.weapon,
                enemy_was_dead,
                hit_pos_mm: enemy_pos + Vec3::new(0.0, -700.0, 0.0),
                hit_dir_xz: dir_xz,
                is_firearm: self.player.weapon.is_firearm(),
            });
        }
    }
}
