use super::away_hidden::EdbTickCtx;
use super::*;

impl EddieController {
    /// Advance Eddie Boss AI by `dt` seconds without `.cld` walls (`enEDBCtrlAutomatic`
    /// `SLUS_202.28` `0x001496c0`).
    pub fn update(&mut self, target: &PerceivableTarget, difficulty: DifficultyLevel, dt: f32) {
        self.update_with_context(
            target,
            difficulty,
            AiWallSource::Slice(&[]),
            None,
            0.0,
            self.last_player_weapon,
            false,
            dt,
        );
    }

    /// Advance Eddie Boss AI by `dt` seconds with full `.cld` wall pathfinding, room forbidden
    /// areas, and live player weapon/aiming state (`enEDBCtrlAutomatic` `SLUS_202.28` `0x001496c0`
    /// / `sh2pc.exe` `0x004b4590`).
    #[allow(clippy::too_many_arguments)]
    pub fn update_with_context(
        &mut self,
        target: &PerceivableTarget,
        difficulty: DifficultyLevel,
        wall_source: AiWallSource<'_>,
        forbidden: Option<&RoomForbiddenAreas>,
        path_sway_sample: f32,
        player_weapon: WeaponGrip,
        player_is_aiming: bool,
        dt: f32,
    ) {
        let ticks = dt * 60.0;
        let idx = difficulty.as_index();
        self.speed_scale = (self.speed_scale + dt * 0.5).min(1.0);
        self.active_attack_id = None;
        self.radius_mm = 200.0;
        self.last_player_weapon = player_weapon;

        let dx = target.position.x - self.position.x;
        let dz = target.position.z - self.position.z;
        let dist = xz_dist(self.position, target.position);
        let player_dir = dx.atan2(dz);
        let see = self.can_see_player_with_walls(target.position, wall_source, forbidden);
        let cond = self.check_player_condition(target, player_weapon, player_is_aiming);
        let walk_spd = self.walk_speed(difficulty);
        let run_spd = self.run_speed(difficulty);
        let hp_pct = if self.stats.max_health > 0.0 {
            (self.stats.health / self.stats.max_health) * 100.0
        } else {
            0.0
        };
        let body_radius = self.radius_mm;
        let check_ray = |from: Vec3, to: Vec3| -> f32 {
            check_path_ray_with_source(from, to, body_radius, wall_source, forbidden)
        };

        // `enEDBAutoRecovery` (`SLUS 0x0014d950` / `sh2pc 0x004b0fc0`): runs across all 8 active
        // states (`Approach`, `Away`, `Hidden`, `Escape`, `Search`, `Shoot`, `Punch`, `Escape2`).
        if !matches!(self.state, EdbState::Damage | EdbState::Dead) {
            self.stats.update(dt);
        }

        let ctx = EdbTickCtx {
            target,
            idx,
            dist,
            player_dir,
            see,
            cond,
            walk_spd,
            run_spd,
            hp_pct,
            ticks,
            dt,
            path_sway_sample,
            player_weapon,
            has_walls: !wall_source.is_empty(),
        };

        match self.state {
            EdbState::Approach => {
                // `enEDBCtrlApproach` (`SLUS_202.28` `0x001497e0:268-277` / `sh2pc.exe`
                // `0x004b2600:1031-1042`): only enters `Shoot` when James equips a firearm
                // (`enCheckPlayerWeapon() != 0`) AND `((cond & 1) == 0 || (cond & 3) == 3)`.
                let aim_gate = (cond & 1) == 0 || (cond & 3) == 3;
                if see == 2 && aim_gate && Self::is_player_firearm(player_weapon) {
                    self.transition(EdbState::Shoot);
                    return;
                }
                if dist < 1000.0 {
                    self.transition(EdbState::Punch);
                    return;
                }
                if self.sub_state == 0 {
                    self.path.init(self.yaw);
                    self.sub_state = 1;
                }
                self.turn_towards(player_dir, EDB_TURN_STEP_RAD * ticks);
                self.position.x += self.yaw.sin() * walk_spd * dt;
                self.position.z += self.yaw.cos() * walk_spd * dt;
            }

            EdbState::Away => self.step_away(&ctx, &check_ray),

            EdbState::Hidden => self.step_hidden(&ctx, &check_ray),

            EdbState::Escape => match self.sub_state {
                0 => {
                    self.target_corner_idx = self.pick_unmarked_corner(target.position);
                    self.path.init(self.yaw);
                    self.timer_ticks = 60.0;
                    self.sub_state = 2;
                }
                2 => {
                    let corner = EDB_ROOM2_CORNERS[self.target_corner_idx];
                    if xz_dist(self.position, corner) < 150.0 {
                        self.set_mark(self.target_corner_idx as i8);
                        self.add_afford(idx);
                        if self.ammo == 0 {
                            self.cartridge_eject_fx_event = true;
                            self.anim_finished = false;
                            self.sub_state = 3;
                        } else if idx < 2 {
                            self.transition(EdbState::Hidden);
                        } else {
                            self.timer_ticks = (idx as f32) * 60.0 + 180.0;
                            self.sub_state = 6;
                        }
                        return;
                    }
                    let frame_ticks = (ticks.round() as i16).max(1);
                    self.path.set_path(
                        PathEnemyType::Eddie,
                        self.position,
                        corner,
                        path_sway_sample,
                        frame_ticks,
                        check_ray,
                    );
                    let diff = normalize_angle(self.path.target_angle - self.path.cur_angle);
                    let step = diff.clamp(-EDB_TURN_STEP_RAD * ticks, EDB_TURN_STEP_RAD * ticks);
                    self.path.cur_angle = normalize_angle(self.path.cur_angle + step);
                    self.yaw = self.path.cur_angle;
                    self.position.x += self.yaw.sin() * run_spd * dt;
                    self.position.z += self.yaw.cos() * run_spd * dt;
                    if see > 1 {
                        self.transition(EdbState::Punch);
                    }
                }
                3 => {
                    if self.anim_finished {
                        self.anim_finished = false;
                        self.ammo = 6;
                        self.timer_ticks = (idx as f32) * 60.0 + 180.0;
                        self.sub_state = 6;
                    }
                }
                _ => {
                    let aim_rot = EDB_TURN_STEP_RAD * EDB_AIM_ROT_MULT_PC[idx] * ticks;
                    self.turn_towards(player_dir, aim_rot);
                    self.timer_ticks -= ticks;
                    if see == 3 {
                        self.transition(EdbState::Punch);
                    } else if self.timer_ticks <= 0.0 || dist < 1500.0 {
                        self.afford = EDB_DEF_AFFORD[idx];
                        self.transition(if see < 1 {
                            EdbState::Search
                        } else {
                            EdbState::Punch
                        });
                    } else if see > 1 || (cond & 3) == 3 {
                        self.transition(EdbState::Shoot);
                    }
                }
            },

            EdbState::Search => {
                if self.sub_state == 0 {
                    self.path.init(self.yaw);
                    self.mark_ring = [-1, -1, -1];
                    self.sub_state = 1;
                }
                match see {
                    3 => self.transition(EdbState::Punch),
                    2 => self.transition(EdbState::Shoot),
                    1 if self.punch_count < EDB_PUNCH_LIMIT_PC[idx] => {
                        self.transition(EdbState::Punch)
                    }
                    0 if dist < 1500.0 => self.transition(EdbState::Punch),
                    _ => {
                        let frame_ticks = (ticks.round() as i16).max(1);
                        self.path.set_path(
                            PathEnemyType::Eddie,
                            self.position,
                            target.position,
                            path_sway_sample,
                            frame_ticks,
                            check_ray,
                        );
                        let diff = normalize_angle(self.path.target_angle - self.path.cur_angle);
                        let step =
                            diff.clamp(-EDB_TURN_STEP_RAD * ticks, EDB_TURN_STEP_RAD * ticks);
                        self.path.cur_angle = normalize_angle(self.path.cur_angle + step);
                        self.yaw = self.path.cur_angle;
                        self.position.x += self.yaw.sin() * 1000.0 * dt;
                        self.position.z += self.yaw.cos() * 1000.0 * dt;
                    }
                }
            }

            EdbState::Shoot => match self.sub_state {
                0 => {
                    self.anim_finished = false;
                    if self.ammo == 0 {
                        self.cartridge_eject_fx_event = true;
                        self.sub_state = 5;
                    } else {
                        self.add_afford(idx);
                        self.sub_state = 2;
                    }
                }
                2 => {
                    // Retail PC `0x004b34a0`: widens collision radius from 200 -> 250 mm while aiming.
                    self.radius_mm = 250.0;
                    let aim_rot = EDB_TURN_STEP_RAD * EDB_AIM_ROT_MULT_PC[idx] * ticks;
                    self.turn_towards(player_dir, aim_rot);
                    if self.anim_finished {
                        self.anim_finished = false;
                        self.ammo = self.ammo.saturating_sub(1);
                        self.punch_count = 0;
                        self.gun_fire_fx_event = true;
                        self.sub_state = 3;
                    }
                }
                3 => {
                    self.active_attack_id = Some(EDB_ATTACK_ID_SHOOT_PC);
                    if self.anim_finished {
                        self.anim_finished = false;
                        self.add_afford(idx);
                        if self.phase == 0 {
                            self.transition(EdbState::Approach);
                        } else if self.afford <= 0 || self.ammo == 0 || see < 2 {
                            // Retail PC `0x004b34a0`: low-HP hide threshold raised 20% -> 30%.
                            self.transition(if hp_pct < EDB_LOW_HP_HIDE_PCT_PC {
                                EdbState::Hidden
                            } else {
                                EdbState::Search
                            });
                        } else {
                            self.sub_state = 2;
                        }
                    }
                }
                _ => {
                    if self.anim_finished {
                        self.anim_finished = false;
                        self.ammo = 6;
                        self.sub_state = 0;
                    }
                }
            },

            EdbState::Punch => self.step_punch(&ctx, &check_ray),

            EdbState::Damage => {
                // `enEDBCtrlDamage` (`SLUS_202.28` `0x0014bfd0:1291-1318` / retail PC `sh2pc.exe`
                // `0x004b1910:0x004b19d0..0x004b1a59`):
                // - Room 1 alive on Normal+ (`idx > 1`):
                //   `Shotgun (2) | WoodenPlank (5)` -> `Shoot`,
                //   `SteelPipe (6) | Handgun (1)` -> `Punch`,
                //   otherwise -> `Away` (SLUS checked `2` and `6`; retail PC added `5` and `1`).
                // - Room 2 alive with `afford > 0` and `dist < 1500 mm`:
                //   retail PC `0x004b1a3b` counters `SteelPipe (6)` on Normal+ with `Shoot`.
                if self.anim_finished {
                    self.anim_finished = false;
                    if self.phase == 1 && self.stats.health <= 0.0 {
                        self.transition(EdbState::Dead);
                    } else if self.phase == 0 && self.stats.health <= 0.0 {
                        self.transition(EdbState::Escape2);
                    } else if self.phase == 0 {
                        if idx > 1
                            && matches!(
                                player_weapon,
                                WeaponGrip::Shotgun | WeaponGrip::WoodenPlank
                            )
                        {
                            self.transition(EdbState::Shoot);
                        } else if idx > 1
                            && matches!(player_weapon, WeaponGrip::SteelPipe | WeaponGrip::Handgun)
                        {
                            self.transition(EdbState::Punch);
                        } else {
                            self.transition(EdbState::Away);
                        }
                    } else if self.afford <= 0 {
                        self.transition(EdbState::Hidden);
                    } else if dist < 1500.0 {
                        if idx >= 2 && player_weapon == WeaponGrip::SteelPipe {
                            self.transition(EdbState::Shoot);
                        } else {
                            self.transition(EdbState::Punch);
                        }
                    } else {
                        self.transition(EdbState::Shoot);
                    }
                }
            }

            EdbState::Escape2 => {
                // `enEDBCtrlEscape2` (`SLUS 0x0014c2b0` / `sh2pc 0x004b4220`):
                // Runs to `EDB_ROOM1_DOOR_POS`, punching if James gets in melee (`see == 3`) or
                // aiming/shooting if James blocks the door (`dist(player, door) < 350 mm` on PC).
                let ddx = EDB_ROOM1_DOOR_POS.x - self.position.x;
                let ddz = EDB_ROOM1_DOOR_POS.z - self.position.z;
                let door_dist = xz_dist(self.position, EDB_ROOM1_DOOR_POS);
                let door_dir = ddx.atan2(ddz);
                let player_blocks_door = xz_dist(target.position, EDB_ROOM1_DOOR_POS) < 350.0;
                match self.sub_state {
                    2 => {
                        self.turn_towards(player_dir, EDB_TURN_STEP_RAD * ticks);
                        self.active_attack_id = Some(EDB_ATTACK_ID_PUNCH_PC);
                        if self.anim_finished {
                            self.anim_finished = false;
                            self.sub_state = 0;
                        }
                    }
                    3 => {
                        if self.anim_finished {
                            self.anim_finished = false;
                            self.ammo = 6;
                            self.sub_state = 0;
                        }
                    }
                    5 => {
                        let aim_rot = EDB_TURN_STEP_RAD * EDB_AIM_ROT_MULT_PC[idx] * ticks;
                        self.turn_towards(player_dir, aim_rot);
                        if self.anim_finished {
                            self.anim_finished = false;
                            self.ammo = self.ammo.saturating_sub(1);
                            self.gun_fire_fx_event = true;
                            self.sub_state = 6;
                        }
                    }
                    6 => {
                        self.active_attack_id = Some(EDB_ATTACK_ID_SHOOT_PC);
                        if self.anim_finished {
                            self.anim_finished = false;
                            self.sub_state = 0;
                        }
                    }
                    _ => {
                        if door_dist < 500.0
                            && normalize_angle(door_dir - self.yaw).abs() < FRAC_PI_2
                        {
                            self.room1_escaped_event = true;
                            return;
                        }
                        if see == 3 {
                            self.anim_finished = false;
                            self.sub_state = 2;
                            return;
                        }
                        if player_blocks_door && door_dist < 1500.0 {
                            self.anim_finished = false;
                            if self.ammo == 0 {
                                self.cartridge_eject_fx_event = true;
                                self.sub_state = 3;
                            } else {
                                self.sub_state = 5;
                            }
                            return;
                        }
                        self.turn_towards(door_dir, EDB_TURN_STEP_RAD * ticks);
                        self.position.x += self.yaw.sin() * 1400.0 * dt;
                        self.position.z += self.yaw.cos() * 1400.0 * dt;
                    }
                }
            }

            EdbState::Dead => {
                if self.sub_state == 0 {
                    // `enEDBCtrlDead` `0x0014c750`: timer `0x5a` = `90` ticks.
                    self.timer_ticks = 90.0;
                    self.sub_state = 1;
                }
                self.timer_ticks -= ticks;
                if self.timer_ticks <= 0.0 {
                    self.room2_dead_event = true;
                }
            }
        }
    }
}
