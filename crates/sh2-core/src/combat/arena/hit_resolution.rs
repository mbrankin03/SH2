use super::*;

impl CombatArena {
    /// Evaluates the 5-ray `clswPerc` (`0x002a9980`) melee sword sweep (`clCheckHitSwordWeapon`
    /// `0x001363f0` / `clCheckHitSwordWeaponThrust` `0x001377c0`) against `.cld` walls and enemy
    /// cylinders, triggering `CombatMode::Rebound` per `Chacter/m3_play.c:1348-1429`.
    ///
    /// Returns `true` if any enemy hit or wall rebound occurred on this tick.
    pub(super) fn resolve_melee_sweep(
        &mut self,
        atk: &AttackSpec,
        curr_base: Vec3,
        curr_tip: Vec3,
        hit_frame: u8,
        isolated_idx: Option<usize>,
        collision: Option<&CollisionWorld>,
    ) -> bool {
        let prev_tip = self.prev_blade_tip.unwrap_or(curr_tip);
        let rays = generate_sword_sweep_rays(curr_base, curr_tip, curr_base, prev_tip);
        let aim_dir = self.effective_aim_dir();
        let dir_xz = [aim_dir.x, aim_dir.z];
        let is_thrust = atk.kind == 6; // Great Knife / Chainsaw (`clCheckHitSwordWeaponThrust`)
        let is_last_hit_frame = hit_frame == atk.last_hit_frame; // `DAT_003c8208` (`0x00121370` L682)

        // `SLUS_202.28` `shBattleInitAttackQueue` (`0x00123720`, `sh_character_battle.c:1729`) &
        // `shBattleGetResult` (`0x001233a0`, `sh_character_battle.c:1692-1698`): clear
        // `_sh2_battle_wall_hit` each sweep so static walls (`wall_id == 0`) never inherit a
        // prior interactive/event wall (`wall_id != 0`) hit.
        self.event_wall_hit_active = false;

        let mut hit_any_enemy = false;
        let mut hit_any_meat = false;
        let mut hit_standing_enemy = false;
        let mut hit_wall = false;
        let mut hit_mask = [false; 32];
        let mut meat_hit_mask = [false; 11];
        let meats = crate::ai::creatures::eddie::tables::eddie_meat_obstacles_for_pos(curr_base);

        for (seg_start, seg_end) in rays {
            let wall_hit = collision
                .and_then(|w| w.check_hit_eyes(seg_start, seg_end, EyeRayMode::NoThru, None, &[]));
            let wall_t = wall_hit.map(|h| h.t);

            let mut ray_hit_enemy = false;
            let mut closest_enemy: Option<(usize, f32)> = None;

            for (idx, enemy) in self.ai.enemies.iter().enumerate() {
                if isolated_idx.is_some_and(|only| only != idx)
                    || !enemy.is_subcharacter_targetable()
                    || enemy.is_dead()
                {
                    continue;
                }
                if let Some(t) = enemy.hitbox().intersects_segment_3d(seg_start, seg_end) {
                    if wall_t.is_some_and(|wt| wt < t) {
                        continue;
                    }
                    if is_thrust {
                        if idx < hit_mask.len() && !hit_mask[idx] {
                            hit_mask[idx] = true;
                            ray_hit_enemy = true;
                        }
                    } else if closest_enemy.is_none_or(|(_, bt)| t < bt) {
                        closest_enemy = Some((idx, t));
                    }
                }
            }

            if !is_thrust {
                if let Some((idx, _)) = closest_enemy {
                    if idx < hit_mask.len() && !hit_mask[idx] {
                        hit_mask[idx] = true;
                        ray_hit_enemy = true;
                    }
                }
            }

            if ray_hit_enemy {
                hit_any_enemy = true;
                if !is_thrust {
                    // `clCheckHitSwordWeapon` (`0x001363f0` L1704) stops on first hit ray.
                    break;
                }
            } else {
                // Stage 37 (`ps193`) hanging meat carcass melee hit (`enNIKCtrlMain` `0x0014ddd0`).
                if !meats.is_empty() {
                    for (m_idx, &m_pos) in meats.iter().enumerate() {
                        if m_idx < meat_hit_mask.len() && !meat_hit_mask[m_idx] {
                            let hb = crate::combat::hitboxes::CombatHitbox::new_y_range(
                                m_pos,
                                crate::ai::creatures::eddie::tables::NIK_MEAT_RADIUS_MM,
                                -crate::ai::creatures::eddie::tables::NIK_MEAT_HEIGHT_MM,
                                0.0,
                            );
                            if hb
                                .intersects_segment_3d(seg_start, seg_end)
                                .is_some_and(|t| wall_t.is_none_or(|wt| t <= wt))
                            {
                                meat_hit_mask[m_idx] = true;
                                hit_any_meat = true;
                                self.pending_meat_impulses
                                    .push((m_idx, dir_xz, atk.sp, false));
                            }
                        }
                    }
                }
                if let Some(wh) = wall_hit {
                    hit_wall = true;
                    // `SLUS_202.28` `shBattleGetResult` (`0x001233a0`, `sh_character_battle.c:1692`) &
                    // `sh2pc.exe` `FUN_00544f90` (`0x00544f90`, `sh2pc_00540000.c:3627`):
                    // `*(short *)(hit_plane + 2) != 0` sets `_sh2_battle_wall_hit` (`FUN_00545380`),
                    // enabling interactive/event wall rebound + clank SFX on all action difficulties.
                    if wh.wall_id != 0 {
                        self.event_wall_hit_active = true;
                    }
                    if !is_thrust {
                        break;
                    }
                }
            }
        }

        let seg_kind = if hit_any_enemy {
            CombatDebugSegmentKind::PlayerHit
        } else {
            CombatDebugSegmentKind::PlayerMiss
        };
        for (seg_start, seg_end) in rays {
            push_debug_segment(&mut self.debug_hit_segments, seg_start, seg_end, seg_kind);
        }

        for (idx, &was_hit) in hit_mask.iter().enumerate() {
            if was_hit && idx < self.ai.enemies.len() {
                if !self.ai.enemies[idx].is_downed() {
                    hit_standing_enemy = true;
                }
                self.ai.apply_hit_to_enemy(idx, atk, dir_xz);
            }
        }

        // Player melee friendly fire against companion Maria (`FUN_0052d630` `0x0052d630` /
        // `MariaCheckDamage` `0x002270d0`: `0.1x` for `8..0x1f`, stomp `0x1f..=0x29` ignored,
        // Great Knife `0x13..=0x16` instant-fatal).
        if isolated_idx.is_none() && self.ai.maria.is_present && !self.ai.maria.is_dead() {
            let maria_hb = self.ai.maria.hitbox();
            let hit_maria = rays.iter().any(|&(seg_start, seg_end)| {
                let wall_t = collision
                    .and_then(|w| {
                        w.check_hit_eyes(seg_start, seg_end, EyeRayMode::NoThru, None, &[])
                    })
                    .map(|h| h.t);
                maria_hb
                    .intersects_segment_3d(seg_start, seg_end)
                    .is_some_and(|t| wall_t.is_none_or(|wt| t <= wt))
            });
            if hit_maria {
                self.ai
                    .maria
                    .receive_damage_with_attack_id(atk.ap, atk.id as u16);
            }
        }

        // `SLUS_202.28` `shBattleGetResult` (`0x001233a0`, `sh_character_battle.c:1682-1700`) &
        // `sh2pc.exe` `FUN_00544f90` (`0x00544f90`, `sh2pc_00540000.c:3609-3634`):
        // Solid melee wall contact (`case 2/3` on `!is_last_hit_frame`) triggers heavy controller
        // rumble (`DAT_003c8379 = 4` / `DAT_01fb8079 = 4`) on ALL action difficulties.
        let is_solid_melee = matches!(
            self.player.weapon,
            WeaponGrip::WoodenPlank
                | WeaponGrip::SteelPipe
                | WeaponGrip::Chainsaw
                | WeaponGrip::GreatKnife
                | WeaponGrip::MariaChineseCleaver
        );
        if hit_wall && !is_last_hit_frame && is_solid_melee {
            self.wall_hit_rumble_pending = true;
        }

        // Authentic melee rebound (`SLUS_202.28` `m3_play.c:1348-1429` & `sh2pc.exe` `0x005355b6`,
        // `sh2pc_00530000.c:2444-2525`):
        // - Standing enemy rebound (Plank/Pipe): Normal (`2`) or Hard (`3`).
        // - Static wall rebound + clank SFX: Hard (`3`), OR any difficulty on an interactive/event
        //   wall (`sh2pc.exe` `FUN_00545380 != 0.0`, `event_wall_hit_active`).
        let diff = self.ai.difficulty.as_index();
        let wall_rebound_allowed =
            hit_wall && !is_last_hit_frame && (diff >= 3 || self.event_wall_hit_active);
        match self.player.weapon {
            WeaponGrip::WoodenPlank | WeaponGrip::SteelPipe => {
                if diff >= 2 && hit_standing_enemy {
                    // Plank/Pipe rebound on standing enemy hit (`(enemy.flags & 4) == 0`, Normal/Hard).
                    self.player.trigger_rebound(None);
                } else if wall_rebound_allowed {
                    let sfx = if self.player.weapon == WeaponGrip::SteelPipe {
                        SE_PIPE_WALL_HIT
                    } else {
                        SE_PLANK_WALL_HIT
                    };
                    self.player.trigger_rebound(Some(sfx));
                }
            }
            WeaponGrip::Chainsaw | WeaponGrip::GreatKnife | WeaponGrip::MariaChineseCleaver
                if wall_rebound_allowed =>
            {
                let sfx = match self.player.weapon {
                    WeaponGrip::Chainsaw => SE_CHAINSAW_WALL_HIT,
                    WeaponGrip::GreatKnife => SE_GREAT_KNIFE_WALL_HIT,
                    WeaponGrip::MariaChineseCleaver => {
                        super::super::attack_list::SE_CLEAVER_WALL_HIT
                    }
                    _ => unreachable!(),
                };
                self.player.trigger_rebound(Some(sfx));
            }
            _ => {}
        }

        hit_any_enemy || hit_any_meat || (hit_wall && !is_last_hit_frame)
    }

    /// Evaluates `shBattleAttackByHumanFinish` (`0x00121f40`) using `shGetJamesFootPos` (`0x00110b60`)
    /// 5-ray `clswPerc` sweep when foot bones are evaluated, or an elevated-floor-safe XZ + vertical
    /// tolerance check when running headless (fixing the `pos.y = 0.0` bug on elevated floors).
    ///
    /// Returns `true` if a downed enemy was struck.
    pub(super) fn resolve_finish_hit(
        &mut self,
        atk: &AttackSpec,
        foot_ray: Option<(Vec3, Vec3)>,
        isolated_idx: Option<usize>,
        collision: Option<&CollisionWorld>,
    ) -> bool {
        let forward = Vec3::new(self.player_yaw.sin(), 0.0, self.player_yaw.cos());
        let dir_xz = [forward.x, forward.z];
        let mut hit_any = false;

        if let Some((f_origin, f_dir)) = foot_ray {
            let curr_base = f_origin + f_dir * atk.min_range;
            let curr_tip = f_origin + f_dir * atk.max_range;
            let prev_tip = self.prev_blade_tip.unwrap_or(curr_tip);
            let rays = generate_sword_sweep_rays(curr_base, curr_tip, curr_base, prev_tip);

            for idx in 0..self.ai.enemies.len() {
                if isolated_idx.is_some_and(|only| only != idx) {
                    continue;
                }
                let hit = {
                    let enemy = &self.ai.enemies[idx];
                    if !enemy.is_subcharacter_targetable() || !enemy.is_downed() || enemy.is_dead()
                    {
                        false
                    } else {
                        let hb = enemy.hitbox();
                        rays.iter().any(|&(s, e)| {
                            let wall_t = collision
                                .and_then(|w| w.check_hit_eyes(s, e, EyeRayMode::NoThru, None, &[]))
                                .map(|h| h.t);
                            hb.intersects_segment_3d(s, e)
                                .is_some_and(|t| wall_t.is_none_or(|wt| t <= wt))
                        })
                    }
                };
                if hit {
                    self.ai.apply_hit_to_enemy(idx, atk, dir_xz);
                    hit_any = true;
                }
            }
            let seg_kind = if hit_any {
                CombatDebugSegmentKind::PlayerHit
            } else {
                CombatDebugSegmentKind::PlayerMiss
            };
            for (s, e) in rays {
                push_debug_segment(&mut self.debug_hit_segments, s, e, seg_kind);
            }
            return hit_any;
        }

        // Headless fallback (no evaluated foot bones): compare XZ distance + vertical tolerance
        // preserving both `player_position.y` and `enemy.position().y` on elevated/basement floors.
        let feet_x = self.player_position.x + forward.x * 250.0;
        let feet_z = self.player_position.z + forward.z * 250.0;
        let player_y = self.player_position.y;
        let p_eye = self.player_position
            + Vec3::new(0.0, crate::combat::FALLBACK_WEAPON_CHEST_Y_OFFSET_MM, 0.0);

        for idx in 0..self.ai.enemies.len() {
            if isolated_idx.is_some_and(|only| only != idx) {
                continue;
            }
            let hit = {
                let enemy = &self.ai.enemies[idx];
                if !enemy.is_subcharacter_targetable() || !enemy.is_downed() || enemy.is_dead() {
                    false
                } else {
                    let pos = enemy.position();
                    let dx = pos.x - feet_x;
                    let dz = pos.z - feet_z;
                    let dist_xz = (dx * dx + dz * dz).sqrt();
                    let dy = (pos.y - player_y).abs();
                    let reach = enemy.size().battle_radius(enemy.species(), true) + atk.max_range;
                    dist_xz <= reach
                        && dy <= 400.0
                        && Self::has_clear_los(p_eye, pos + Vec3::new(0.0, -300.0, 0.0), collision)
                }
            };
            if hit {
                self.ai.apply_hit_to_enemy(idx, atk, dir_xz);
                hit_any = true;
            }
        }
        let seg_kind = if hit_any {
            CombatDebugSegmentKind::PlayerHit
        } else {
            CombatDebugSegmentKind::PlayerMiss
        };
        let half = atk.max_range.max(150.0);
        let center = Vec3::new(feet_x, player_y - 150.0, feet_z);
        push_debug_segment(
            &mut self.debug_hit_segments,
            center - Vec3::new(half, 0.0, 0.0),
            center + Vec3::new(half, 0.0, 0.0),
            seg_kind,
        );
        push_debug_segment(
            &mut self.debug_hit_segments,
            center - Vec3::new(0.0, 0.0, half),
            center + Vec3::new(0.0, 0.0, half),
            seg_kind,
        );
        hit_any
    }

    pub(super) fn find_all_ray_hits(
        &self,
        origin: Vec3,
        dir: Vec3,
        min_range: f32,
        max_range: f32,
        isolated_idx: Option<usize>,
        out: &mut [usize],
    ) -> usize {
        let mut count = 0usize;
        for (idx, enemy) in self.ai.enemies.iter().enumerate() {
            if count >= out.len() {
                break;
            }
            if isolated_idx.is_some_and(|only| only != idx)
                || !enemy.is_subcharacter_targetable()
                || enemy.is_dead()
            {
                continue;
            }
            if enemy
                .hitbox()
                .intersects_ray(origin, dir, min_range, max_range)
                .is_some()
            {
                out[count] = idx;
                count += 1;
            }
        }
        count
    }

    pub(super) fn find_closest_ray_hit_with_dist(
        &self,
        origin: Vec3,
        dir: Vec3,
        min_range: f32,
        max_range: f32,
        isolated_idx: Option<usize>,
    ) -> Option<(usize, f32)> {
        let mut closest: Option<(usize, f32)> = None;
        for (idx, enemy) in self.ai.enemies.iter().enumerate() {
            if isolated_idx.is_some_and(|only| only != idx)
                || !enemy.is_subcharacter_targetable()
                || enemy.is_dead()
            {
                continue;
            }
            if let Some(t) = enemy
                .hitbox()
                .intersects_ray(origin, dir, min_range, max_range)
            {
                if closest.is_none_or(|(_, best_t)| t < best_t) {
                    closest = Some((idx, t));
                }
            }
        }
        closest
    }
}
