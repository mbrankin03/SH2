use super::*;
use crate::ai::sensory::is_lit_by_flashlight;
use crate::animation::head_tracking::{PlayerLookContext, PlayerSearchArea};
use crate::combat::targeting::MAX_TARGET_SLOTS;

/// Multiplier (`1.5`) applied to `look_radius_mm` (`*(player + 0x178)`) for illuminated/bright
/// targets in `shBattleCheckTargetMyArea` (`SLUS_202.28` `0x00123b20`,
/// `Chacter/sh_character_status.c:93`: `*(float *)(param_2 + 0x178) * 1.5 < fVar6`).
const BRIGHT_TARGET_LOOK_RADIUS_MULT: f32 = 1.5;

/// Evaluates whether an enemy body center lies within the player's PS2/PC target search spheres
/// (`SLUS_202.28` `shBattleCheckTargetChara` `0x00123f70` + `shBattleCheckTargetMyArea`
/// `0x00123b20`, `Chacter/sh_character_status.c:72-104, 175-199`; `sh2pc.exe` `FUN_0052f670` /
/// `FUN_005424a0` / `FUN_005426b0`):
/// - Forward look sphere centered at `player_pos.xz + forward * look_offset_mm`, `y = p_eye.y`
///   with radius `look_radius_mm`.
/// - Near feel sphere centered at `player_pos.xz + forward * feel_offset_mm`,
///   `y = player_pos.y - 450.0` (`PlayerSetHitColumn` `0x00108260`) with radius `feel_radius_mm`.
/// - Bright-target sphere (`sh2gfw_Check_CharaDarkOrBright` `0x0012f6d0` != 0): centered at
///   `feel_center` with radius `look_radius_mm * 1.5`.
#[inline]
pub(super) fn enemy_in_player_search_area(
    player_pos: Vec3,
    player_eye_y: f32,
    player_yaw: f32,
    enemy_center: Vec3,
    search: PlayerSearchArea,
    enemy_is_bright: bool,
) -> bool {
    let (sin_y, cos_y) = player_yaw.sin_cos();
    let look_center = Vec3::new(
        player_pos.x + sin_y * search.look_offset_mm,
        player_eye_y,
        player_pos.z + cos_y * search.look_offset_mm,
    );
    let feel_center = Vec3::new(
        player_pos.x + sin_y * search.feel_offset_mm,
        PlayerLookContext::body_center_y_from_feet(player_pos.y),
        player_pos.z + cos_y * search.feel_offset_mm,
    );
    let dist_look = (enemy_center - look_center).length();
    let dist_feel = (enemy_center - feel_center).length();
    dist_look <= search.look_radius_mm
        || dist_feel <= search.feel_radius_mm
        || (enemy_is_bright && dist_feel <= search.look_radius_mm * BRIGHT_TARGET_LOOK_RADIUS_MULT)
}

impl CombatArena {
    fn fill_target_candidates(&mut self) {
        self.scratch_target_candidates.clear();
        for (index, e) in self.ai.enemies.iter().enumerate() {
            if !e.is_subcharacter_targetable() {
                continue;
            }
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
            let mut count = 0usize;
            for (index, e) in self.ai.enemies.iter().enumerate() {
                if !e.is_subcharacter_targetable() {
                    continue;
                }
                buf[count] = TargetCandidate {
                    index,
                    position: e.position(),
                    is_downed: e.is_downed(),
                    is_dead: e.is_dead(),
                };
                count += 1;
            }
            return find_near_deadly_target(self.player_position, &buf[..count], has_los);
        }
        let candidates: Vec<TargetCandidate> = self
            .ai
            .enemies
            .iter()
            .enumerate()
            .filter(|(_, e)| e.is_subcharacter_targetable())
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
                        .filter(|e| e.is_subcharacter_targetable() && e.is_downed() && !e.is_dead())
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
                // Authentic PS2/PC `PlayerSetSearchArea` (`SLUS_202.28` `0x00108390`, `sh2pc.exe`
                // `FUN_0052f670`) + `shBattleCheckTargetChara` (`0x00123f70`) +
                // `shBattleGetTargetEnemy` (`0x00124390`).
                let is_night = self.ai.lighting.is_night();
                let search = PlayerSearchArea::for_player(
                    self.player.is_maria,
                    is_night,
                    self.flashlight_on,
                    self.ai.difficulty.to_action_difficulty(),
                );
                let needs_acquire = match self.locked_target_idx {
                    None => true,
                    Some(idx) => {
                        isolated_idx.is_some_and(|only| only != idx)
                            || self
                                .ai
                                .enemies
                                .get(idx)
                                .is_none_or(|e| !e.is_subcharacter_targetable() || e.is_dead())
                    }
                };
                if needs_acquire {
                    if let Some(only) = isolated_idx {
                        if let Some(e) = self.ai.enemies.get(only) {
                            let pos = e.position();
                            let hb = e.hitbox();
                            let los_target =
                                Vec3::new(pos.x, 0.5 * (hb.top_y + hb.bottom_y), pos.z);
                            let enemy_is_bright = !is_night
                                || is_lit_by_flashlight(
                                    pos,
                                    self.player_position,
                                    self.player_yaw,
                                    self.flashlight_on,
                                )
                                || (!self.active_room_code.is_empty()
                                    && crate::lighting::is_position_lit_by_room_lights(
                                        &self.active_room_code,
                                        is_night,
                                        pos,
                                        self.has_flashlight_item,
                                    ));
                            if e.is_subcharacter_targetable()
                                && !e.is_dead()
                                && enemy_in_player_search_area(
                                    self.player_position,
                                    p_eye.y,
                                    self.player_yaw,
                                    los_target,
                                    search,
                                    enemy_is_bright,
                                )
                                && Self::has_clear_los(p_eye, los_target, collision)
                            {
                                self.locked_target_idx = Some(only);
                            }
                        }
                    } else {
                        self.locked_target_idx = self.acquire_auto_aim_target_with_search_area(
                            search, is_night, p_eye, collision,
                        );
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

    /// Acquire the primary auto-aim target (`shBattleCheckTargetChara` `0x00123f70` ->
    /// `shBattleGetTargetEnemy` `0x00124390`) using the active [`PlayerSearchArea`] look/feel
    /// spheres (`PlayerSetSearchArea` `0x00108390` / `sh2pc.exe` `FUN_0052f670`), up to
    /// [`MAX_TARGET_SLOTS`] (`20`) distance-sorted candidates, and each enemy's `enSetHitColumn`
    /// (`0x001440c0`) `hitbox()` vertical midpoint for `.cld` LOS.
    fn acquire_auto_aim_target_with_search_area(
        &self,
        search: PlayerSearchArea,
        is_night: bool,
        p_eye: Vec3,
        collision: Option<&CollisionWorld>,
    ) -> Option<usize> {
        let mut slots: [(usize, f32, bool, Vec3); MAX_TARGET_SLOTS] =
            [(0, f32::INFINITY, false, Vec3::ZERO); MAX_TARGET_SLOTS];
        let mut count = 0usize;

        for (idx, e) in self.ai.enemies.iter().enumerate() {
            if !e.is_subcharacter_targetable() || e.is_dead() {
                continue;
            }
            let pos = e.position();
            let hb = e.hitbox();
            let los_target = Vec3::new(pos.x, 0.5 * (hb.top_y + hb.bottom_y), pos.z);
            let enemy_is_bright = !is_night
                || is_lit_by_flashlight(
                    pos,
                    self.player_position,
                    self.player_yaw,
                    self.flashlight_on,
                )
                || (!self.active_room_code.is_empty()
                    && crate::lighting::is_position_lit_by_room_lights(
                        &self.active_room_code,
                        is_night,
                        pos,
                        self.has_flashlight_item,
                    ));
            if !enemy_in_player_search_area(
                self.player_position,
                p_eye.y,
                self.player_yaw,
                los_target,
                search,
                enemy_is_bright,
            ) {
                continue;
            }
            if count >= MAX_TARGET_SLOTS {
                break;
            }
            let dist = (pos - self.player_position).length();
            slots[count] = (idx, dist, e.is_downed(), los_target);
            count += 1;
        }

        // Distance sort ascending (`shBattleCheckTargetChara` `0x00123f70`, `sh_character_status.c:201-211`).
        slots[..count].sort_by(|a, b| a.1.total_cmp(&b.1));

        // `shBattleGetTargetEnemy` (`0x00124390`, `sh_character_status.c:236-259`): nearest upright
        // enemy with clear LOS wins immediately; otherwise keep the nearest downed enemy with LOS.
        let mut fallback_downed: Option<usize> = None;
        for &(idx, _, is_downed, los_target) in &slots[..count] {
            if !Self::has_clear_los(p_eye, los_target, collision) {
                continue;
            }
            if !is_downed {
                return Some(idx);
            }
            if fallback_downed.is_none() {
                fallback_downed = Some(idx);
            }
        }
        fallback_downed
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

    #[cfg(test)]
    pub(crate) fn step_runtime_auto_aim_for_test(&mut self) {
        self.step_runtime_auto_aim(None, None, 1.0 / 60.0);
    }

    /// Smoothly rotate `player_yaw` toward the currently locked auto-aim target
    /// (`PlayerCheckAimingToEnemy`, `SLUS_202.28` `0x0021c7a0`).
    pub fn step_auto_aim_turn(&mut self, dt: f32) {
        if let Some(idx) = self.locked_target_idx {
            if let Some(enemy) = self.ai.enemies.get(idx) {
                if enemy.is_subcharacter_targetable() && !enemy.is_dead() {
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
