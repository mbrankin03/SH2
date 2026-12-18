use super::*;

impl CombatArena {
    fn fill_target_candidates(&mut self) {
        self.scratch_target_candidates.clear();
        for (index, e) in self.ai.enemies.iter().enumerate() {
            self.scratch_target_candidates.push(TargetCandidate {
                index,
                position: e.position(),
                is_downed: e.is_downed(),
                is_dead: e.is_dead(),
            });
        }
    }

    /// Find the nearest downed enemy eligible for stomp/kick (`shBattleGetNearDeadlyTargetEnemy`,
    /// `SLUS_202.28` `0x00124800`, `600.0` mm max distance + caller-supplied LOS predicate).
    pub fn find_stomp_target_with_los<F>(&self, has_los: F) -> Option<usize>
    where
        F: FnMut(Vec3) -> bool,
    {
        const STACK_CAP: usize = 32;
        if self.ai.enemies.len() <= STACK_CAP {
            let mut buf = [TargetCandidate {
                index: 0,
                position: Vec3::ZERO,
                is_downed: false,
                is_dead: true,
            }; STACK_CAP];
            let count = self.ai.enemies.len();
            for (index, (slot, e)) in buf[..count]
                .iter_mut()
                .zip(self.ai.enemies.iter())
                .enumerate()
            {
                *slot = TargetCandidate {
                    index,
                    position: e.position(),
                    is_downed: e.is_downed(),
                    is_dead: e.is_dead(),
                };
            }
            return find_near_deadly_target(self.player_position, &buf[..count], has_los);
        }
        let candidates: Vec<TargetCandidate> = self
            .ai
            .enemies
            .iter()
            .enumerate()
            .map(|(index, e)| TargetCandidate {
                index,
                position: e.position(),
                is_downed: e.is_downed(),
                is_dead: e.is_dead(),
            })
            .collect();
        find_near_deadly_target(self.player_position, &candidates, has_los)
    }

    /// Check if any enemy is currently downed within `600.0` mm (`shBattleGetNearDeadlyTargetEnemy`
    /// `0x00124800`) assuming unobstructed arena LOS (zero heap allocations per tick).
    pub fn has_downed_enemy_at_feet(&self) -> bool {
        self.has_downed_enemy_at_feet_with_collision(None)
    }

    /// Check if any enemy is currently downed within `600.0` mm with `.cld` wall LOS validation
    /// (`shBattleGetNearDeadlyTargetEnemy` `0x00124800` -> `clCheckHitEyes`).
    pub fn has_downed_enemy_at_feet_with_collision(
        &self,
        collision: Option<&CollisionWorld>,
    ) -> bool {
        let p_eye = self.player_position
            + Vec3::new(0.0, crate::combat::FALLBACK_WEAPON_CHEST_Y_OFFSET_MM, 0.0);
        self.find_stomp_target_with_los(|enemy_pos| {
            Self::has_clear_los(p_eye, enemy_pos + Vec3::new(0.0, -300.0, 0.0), collision)
        })
        .is_some()
    }

    /// Returns `true` if the segment `[from, to]` is unobstructed by `.cld` `Thru`-filtered geometry
    /// (`clCheckHitEyeVector`, `SLUS_202.28` `0x00139420`).
    #[inline]
    pub(super) fn has_clear_los(from: Vec3, to: Vec3, collision: Option<&CollisionWorld>) -> bool {
        let Some(world) = collision else {
            return true;
        };
        world
            .check_hit_eyes(from, to, EyeRayMode::Thru, None, &[])
            .is_none()
    }

    /// Clamps a ray `[origin + dir * min_range, origin + dir * max_range]` to the nearest `.cld`
    /// wall hit (`clCheckHitGunWeapon` -> `clCheckHitEyeVector` `0x00136570`).
    #[inline]
    pub(super) fn clamp_ray_to_walls(
        origin: Vec3,
        dir: Vec3,
        min_range: f32,
        max_range: f32,
        collision: Option<&CollisionWorld>,
    ) -> f32 {
        let span = max_range - min_range;
        if span <= 0.0 {
            return max_range;
        }
        let mut clamped = if let Some(world) = collision {
            let seg_start = origin + dir * min_range;
            let seg_end = origin + dir * max_range;
            if let Some(hit) = world.check_hit_eyes(seg_start, seg_end, EyeRayMode::Thru, None, &[])
            {
                (min_range + hit.t * span).clamp(min_range, max_range)
            } else {
                max_range
            }
        } else {
            max_range
        };
        // `enNIKInitData` (`0x0014dd40`): `ps193` hanging meat slabs also block player bullets.
        if let Some(meat_dist) =
            crate::ai::creatures::eddie::ray_nearest_eddie_meat_hit(origin, dir, min_range, clamped)
        {
            clamped = clamped.min(meat_dist);
        }
        clamped
    }

    /// Updates runtime auto-aim target lock & yaw turning (`upper_hold` `0x0021e120` L1034,
    /// `upper_attack` `0x0021ef50` L1343, `lower_kick` `0x0021f480` L1461) when not in modern
    /// free-aim camera mode.
    pub(super) fn step_runtime_auto_aim(
        &mut self,
        collision: Option<&CollisionWorld>,
        isolated_idx: Option<usize>,
        dt: f32,
    ) {
        if self.free_aim_mode {
            self.locked_target_idx = None;
            return;
        }
        let p_eye = self.player_position
            + Vec3::new(0.0, crate::combat::FALLBACK_WEAPON_CHEST_Y_OFFSET_MM, 0.0);
        match self.player.mode {
            CombatMode::Stomp => {
                // `lower_kick` (`0x0021f480` L1461): turn toward the downed stomp target.
                let stomp_target = if let Some(only) = isolated_idx {
                    self.ai
                        .enemies
                        .get(only)
                        .filter(|e| e.is_downed() && !e.is_dead())
                        .map(|_| only)
                } else {
                    self.find_stomp_target_with_los(|enemy_pos| {
                        Self::has_clear_los(
                            p_eye,
                            enemy_pos + Vec3::new(0.0, -300.0, 0.0),
                            collision,
                        )
                    })
                };
                if stomp_target.is_some() {
                    self.locked_target_idx = stomp_target;
                    self.step_auto_aim_turn(dt);
                }
            }
            CombatMode::Raise | CombatMode::Ready | CombatMode::Swing | CombatMode::Shot => {
                let max_range = if let Some(atk) = self.player.active_attack {
                    atk.max_range.max(3000.0)
                } else if self.player.weapon.is_firearm() {
                    10000.0
                } else {
                    3000.0
                };
                let needs_acquire = match self.locked_target_idx {
                    None => true,
                    Some(idx) => {
                        isolated_idx.is_some_and(|only| only != idx)
                            || self.ai.enemies.get(idx).is_none_or(|e| e.is_dead())
                    }
                };
                if needs_acquire {
                    if let Some(only) = isolated_idx {
                        if let Some(e) = self.ai.enemies.get(only) {
                            let dist = (e.position() - self.player_position).length();
                            let hb = e.hitbox();
                            let los_target = Vec3::new(
                                e.position().x,
                                0.5 * (hb.top_y + hb.bottom_y),
                                e.position().z,
                            );
                            if !e.is_dead()
                                && dist <= max_range
                                && Self::has_clear_los(p_eye, los_target, collision)
                            {
                                self.locked_target_idx = Some(only);
                            }
                        }
                    } else {
                        // Use each enemy's actual vertical hitbox midpoint (`FleshLips` hangs at
                        // `y = -1640..=-990` mm -> `-1315` mm; adding `-900` to `pos.y` would
                        // aim at `-2540` mm above the ceiling and fail LOS!).
                        self.acquire_auto_aim_target(max_range, |enemy_pos| {
                            let target_y = if enemy_pos.y < -1000.0 {
                                enemy_pos.y + 325.0
                            } else {
                                enemy_pos.y - 900.0
                            };
                            Self::has_clear_los(
                                p_eye,
                                Vec3::new(enemy_pos.x, target_y, enemy_pos.z),
                                collision,
                            )
                        });
                    }
                }
                self.step_auto_aim_turn(dt);
            }
            CombatMode::Free
            | CombatMode::Lower
            | CombatMode::Hurt
            | CombatMode::Dying
            | CombatMode::Dead => {
                self.locked_target_idx = None;
            }
            CombatMode::Recover | CombatMode::Rebound | CombatMode::Reload | CombatMode::Held => {}
        }
    }

    /// Acquire the primary auto-aim target (`shBattleGetTargetEnemy`, `0x00124390`).
    pub fn acquire_auto_aim_target<F>(&mut self, max_range: f32, has_los: F) -> Option<usize>
    where
        F: FnMut(Vec3) -> bool,
    {
        self.fill_target_candidates();
        let target = select_auto_aim_target(
            self.player_position,
            &self.scratch_target_candidates,
            max_range,
            has_los,
        );
        self.locked_target_idx = target;
        target
    }

    /// Cycle auto-aim target left (`-1`) or right (`+1`) (`shBattleChangeTargetEnemy`, `0x001244d0`).
    pub fn cycle_auto_aim_target<F>(
        &mut self,
        direction: i8,
        max_range: f32,
        has_los: F,
    ) -> Option<usize>
    where
        F: FnMut(Vec3) -> bool,
    {
        self.fill_target_candidates();
        let next = cycle_auto_aim_target(
            self.player_position,
            self.player_yaw,
            self.locked_target_idx,
            direction,
            &self.scratch_target_candidates,
            max_range,
            has_los,
        );
        if next.is_some() {
            self.locked_target_idx = next;
        }
        next
    }

    /// Smoothly rotate `player_yaw` toward the currently locked auto-aim target
    /// (`PlayerCheckAimingToEnemy`, `SLUS_202.28` `0x0021c7a0`).
    pub fn step_auto_aim_turn(&mut self, dt: f32) {
        if let Some(idx) = self.locked_target_idx {
            if let Some(enemy) = self.ai.enemies.get(idx) {
                if !enemy.is_dead() {
                    self.player_yaw = aim_turn_toward_target(
                        self.player_position,
                        self.player_yaw,
                        enemy.position(),
                        dt,
                    );
                    return;
                }
            }
            self.locked_target_idx = None;
        }
    }
}
