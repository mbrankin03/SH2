use super::*;

impl CombatController {
    /// Initiate weapon attack logic based on player input and target environment.
    pub fn handle_combat_inputs(
        &mut self,
        ready_held: bool,
        action_pressed: bool,
        action_held: bool,
        has_downed_enemy_nearby: bool,
        dt: f32,
    ) {
        self.handle_combat_inputs_ex(
            CombatInputSnapshot {
                ready_held,
                action_pressed,
                action_held,
                has_downed_enemy_nearby,
                ..CombatInputSnapshot::default()
            },
            dt,
        );
    }

    /// Extended combat input handler supporting PS2 analog pressure (`0xC0 < p`),
    /// SH2:EE tap/hold (`0.2s`), running light-attack override (`0x005343a0`), and
    /// Native zero-latency split bindings / `R2` trigger thresholds (`SH2-83`).
    pub fn handle_combat_inputs_ex(&mut self, input: CombatInputSnapshot, dt: f32) {
        let ready_held = input.ready_held;
        let action_pressed = input.action_pressed;
        let action_held = input.action_held;
        let has_downed_enemy_nearby = input.has_downed_enemy_nearby;
        self.last_guard_triggered = input.guard_pressed;
        self.last_guard_held = input.guard_held;
        self.pending_sfx = None;

        if self.invulnerability_timer > 0.0 {
            self.invulnerability_timer = (self.invulnerability_timer - dt).max(0.0);
        }
        if self.muzzle_flash_timer > 0.0 {
            self.muzzle_flash_timer = (self.muzzle_flash_timer - dt).max(0.0);
        }
        if self.hyper_spray_sfx_cooldown > 0.0 {
            self.hyper_spray_sfx_cooldown = (self.hyper_spray_sfx_cooldown - dt).max(0.0);
        }

        // Advance animation frame if in active combat clip
        if self.mode != CombatMode::Free
            && self.mode != CombatMode::Ready
            && self.mode != CombatMode::Held
        {
            self.anim_frame += dt * 30.0 * (self.anim_speed / 2048.0);
            if self.anim_frame >= self.clip_length {
                self.anim_frame = self.clip_length;
                self.anim_ended = true;
            }
        }

        match self.mode {
            CombatMode::Free => {
                self.handgun_rapid_chained = false;
                // `PlayerCheckAttack` (`SLUS_202.28` `0x0021c920` L393–400, 603–623):
                // When a downed enemy is nearby (`_DAT_003c83fc != 0`), Kick/Stomp dispatches
                // directly from `Free` stance without requiring `ready_held` (`0x10000000` is
                // only required for normal weapon attacks on L401).
                if has_downed_enemy_nearby {
                    if self.combat_input_mode == CombatInputMode::NativeZeroLatency
                        && (input.native_light_pressed || input.native_heavy_pressed)
                    {
                        self.charge_timer = -1.0;
                        self.start_stomp(input.native_heavy_pressed);
                        return;
                    }
                    if action_pressed {
                        let pressure_threshold =
                            if self.combat_input_mode == CombatInputMode::NativeZeroLatency {
                                (self.r2_heavy_pressure_threshold * 255.0)
                                    .round()
                                    .clamp(1.0, 255.0) as u8
                            } else {
                                PS2_PRESSURE_HEAVY_THRESHOLD
                            };
                        let pressure_is_heavy =
                            input.attack_pressure.map(|p| p >= pressure_threshold);
                        if let Some(is_heavy) = pressure_is_heavy {
                            if self.combat_input_mode != CombatInputMode::Sh2eeTapHold {
                                self.charge_timer = -1.0;
                                self.start_stomp(is_heavy);
                                return;
                            }
                        }
                        if self.enable_hold_to_stomp
                            && self.combat_input_mode != CombatInputMode::Ps2Pressure
                        {
                            self.charge_timer = 0.0;
                            self.charge_is_stomp = true;
                            return;
                        } else {
                            self.charge_timer = -1.0;
                            self.start_stomp(pressure_is_heavy.unwrap_or(true));
                            return;
                        }
                    } else if self.charge_timer >= 0.0 {
                        self.charge_timer += dt;
                        let threshold_reached = self.charge_timer >= HOLD_TIMER_THRESHOLD;
                        let button_released = !action_held;
                        if threshold_reached || button_released {
                            let is_hold = threshold_reached || action_held;
                            self.charge_timer = -1.0;
                            self.start_stomp(is_hold);
                        }
                        return;
                    }
                } else {
                    self.charge_timer = -1.0;
                }

                // `PlayerCheckAttack` (`SLUS_202.28` `0x0021c920`, `Chacter/m3_play_common.c:393-401`):
                // Weapon ready/attack (`0x10000000`) requires an equipped weapon (`DAT_003c840c != '\0'`).
                // Unarmed `ready_held` stays in `CombatMode::Free` (downed stomp/kick dispatches above).
                if ready_held && self.weapon != WeaponGrip::None {
                    self.mode = CombatMode::Raise;
                    self.anim_frame = 0.0;
                    self.anim_ended = false;
                    self.apply_clip_timing();
                }
            }
            CombatMode::Raise => {
                if self.weapon == WeaponGrip::None {
                    self.handgun_rapid_chained = false;
                    self.mode = CombatMode::Free;
                } else if !ready_held {
                    self.handgun_rapid_chained = false;
                    self.mode = CombatMode::Lower;
                    self.anim_frame = 0.0;
                    self.anim_ended = false;
                    self.apply_clip_timing();
                } else if self.anim_ended {
                    self.mode = CombatMode::Ready;
                }
            }
            CombatMode::Ready => {
                if self.weapon == WeaponGrip::None {
                    self.charge_timer = -1.0;
                    self.handgun_rapid_chained = false;
                    self.mode = CombatMode::Free;
                    return;
                }
                if !ready_held {
                    self.charge_timer = -1.0;
                    self.handgun_rapid_chained = false;
                    self.mode = CombatMode::Lower;
                    self.anim_frame = 0.0;
                    self.anim_ended = false;
                    self.apply_clip_timing();
                    return;
                }

                // 1. Native zero-latency split bindings (0 ms frame-0 dispatch when enabled)
                if self.combat_input_mode == CombatInputMode::NativeZeroLatency
                    && (input.native_light_pressed || input.native_heavy_pressed)
                {
                    let want_heavy = input.native_heavy_pressed;
                    // `PlayerCheckAttack` (`0x0021c920` L393-400, 603-623) allows Kick/Stomp with ALL weapons.
                    if has_downed_enemy_nearby {
                        self.start_stomp(want_heavy);
                        return;
                    } else if self.weapon.is_melee() {
                        let force_light = input.is_running
                            && matches!(
                                self.weapon,
                                WeaponGrip::WoodenPlank | WeaponGrip::MariaChineseCleaver
                            );
                        self.start_melee_attack(
                            want_heavy && !force_light,
                            false,
                            input.is_running,
                            input.difficulty,
                        );
                        return;
                    }
                }

                if action_pressed {
                    // Pressure threshold check (`sh2pc.exe` `0x005343a0` / `0x005345c0`: `0xC0 < pressure`)
                    let pressure_threshold =
                        if self.combat_input_mode == CombatInputMode::NativeZeroLatency {
                            (self.r2_heavy_pressure_threshold * 255.0)
                                .round()
                                .clamp(1.0, 255.0) as u8
                        } else {
                            PS2_PRESSURE_HEAVY_THRESHOLD
                        };
                    let pressure_is_heavy = input.attack_pressure.map(|p| p >= pressure_threshold);

                    // `PlayerCheckAttack` (`0x0021c920` L393-400, 603-623): downed enemy nearby
                    // (`_DAT_003c83fc != 0`) triggers Kick/Stomp regardless of equipped weapon.
                    if has_downed_enemy_nearby {
                        if let Some(is_heavy) = pressure_is_heavy {
                            if self.combat_input_mode != CombatInputMode::Sh2eeTapHold {
                                self.start_stomp(is_heavy);
                                return;
                            }
                        }
                        if self.enable_hold_to_stomp
                            && self.combat_input_mode != CombatInputMode::Ps2Pressure
                        {
                            self.charge_timer = 0.0;
                            self.charge_is_stomp = true;
                        } else {
                            self.start_stomp(pressure_is_heavy.unwrap_or(true));
                        }
                    } else if self.weapon == WeaponGrip::HyperSpray {
                        if self.hyper_spray_charge > 0.0 {
                            self.start_hyper_spray(false);
                        } else if self.hyper_spray_shakes > 0 {
                            self.start_reload();
                        }
                    } else if self.weapon.is_melee() {
                        let force_light = input.is_running
                            && matches!(
                                self.weapon,
                                WeaponGrip::WoodenPlank | WeaponGrip::MariaChineseCleaver
                            );
                        if force_light {
                            self.start_melee_attack(
                                false,
                                false,
                                input.is_running,
                                input.difficulty,
                            );
                        } else if let Some(is_heavy) = pressure_is_heavy {
                            if self.combat_input_mode != CombatInputMode::Sh2eeTapHold {
                                self.start_melee_attack(
                                    is_heavy,
                                    false,
                                    input.is_running,
                                    input.difficulty,
                                );
                                return;
                            }
                            if self.enable_swap_light_heavy {
                                self.charge_timer = 0.0;
                                self.charge_is_stomp = false;
                            } else {
                                self.start_melee_attack(
                                    is_heavy,
                                    false,
                                    input.is_running,
                                    input.difficulty,
                                );
                            }
                        } else if self.enable_swap_light_heavy
                            && self.combat_input_mode != CombatInputMode::Ps2Pressure
                        {
                            self.charge_timer = 0.0;
                            self.charge_is_stomp = false;
                        } else {
                            self.start_melee_attack(
                                true,
                                false,
                                input.is_running,
                                input.difficulty,
                            );
                        }
                    } else if self.weapon.is_firearm() {
                        if self.loaded_ammo() > 0 {
                            self.start_firearm_shot();
                        } else if self.spare_ammo() > 0 {
                            self.start_reload();
                        } else {
                            self.pending_sfx = self.weapon.dry_fire_sfx();
                        }
                    }
                } else if self.charge_timer >= 0.0 {
                    self.charge_timer += dt;
                    let threshold_reached = self.charge_timer >= HOLD_TIMER_THRESHOLD;
                    let button_released = !action_held;

                    if threshold_reached || button_released {
                        let is_hold = threshold_reached || action_held;
                        self.charge_timer = -1.0;

                        if self.charge_is_stomp {
                            self.start_stomp(is_hold);
                        } else {
                            let force_light = input.is_running
                                && matches!(
                                    self.weapon,
                                    WeaponGrip::WoodenPlank | WeaponGrip::MariaChineseCleaver
                                );
                            self.start_melee_attack(
                                is_hold && !force_light,
                                false,
                                input.is_running,
                                input.difficulty,
                            );
                        }
                    }
                }
            }
            CombatMode::Swing => {
                // `upper_attack` (`0x0021ef50` L1355-1361): gate combo request on
                // `shBattleRequestNextAttackIsOk` (`0x001231a0` / `0x00544e70`).
                if action_pressed && !self.combo_requested {
                    if let Some(atk) = self.active_attack {
                        if request_next_attack_is_ok(atk.id, self.anim_frame as u16, false) {
                            self.combo_requested = true;
                        }
                    }
                }
                if self.anim_ended {
                    self.active_attack = None;
                    if self.combo_requested && ready_held {
                        self.combo_requested = false;
                        self.shoulder_side ^= 1;
                        self.start_melee_attack(false, true, input.is_running, input.difficulty);
                    } else if matches!(
                        self.weapon,
                        WeaponGrip::WoodenPlank
                            | WeaponGrip::SteelPipe
                            | WeaponGrip::MariaChineseCleaver
                    ) {
                        self.combo_requested = false;
                        self.mode = CombatMode::Recover;
                        self.anim_frame = 0.0;
                        self.anim_ended = false;
                        self.apply_clip_timing();
                    } else {
                        // Great Knife & Chainsaw have no Recover clip; alternate Great Knife
                        // shoulder stance (`upper_attack` `0x0021ef50` L1384-1391).
                        self.combo_requested = false;
                        if self.weapon == WeaponGrip::GreatKnife {
                            self.shoulder_side ^= 1;
                        }
                        self.mode = if ready_held {
                            CombatMode::Ready
                        } else {
                            CombatMode::Free
                        };
                    }
                }
            }
            CombatMode::Recover => {
                // Authentic follow-through recovery (`upper_attack` `0x0021ef50`): no frame-0 cancel.
                if self.anim_ended {
                    self.shoulder_side ^= 1;
                    self.mode = if ready_held {
                        CombatMode::Ready
                    } else {
                        CombatMode::Free
                    };
                }
            }
            CombatMode::Rebound => {
                // `shBattleRequestNextAttackIsOk` (`0x001231a0` L1610 / `0x00544e70` L3546):
                // Plank/Pipe/Cleaver light attacks may buffer a combo while rebounding (`speed < 0`).
                if action_pressed && !self.combo_requested {
                    if let Some(source_atk_id) =
                        self.rebound_source_attack_id.or(self.last_attack_id)
                    {
                        if request_next_attack_is_ok(source_atk_id, self.anim_frame as u16, true) {
                            self.combo_requested = true;
                        }
                    }
                }
                if self.anim_ended {
                    self.rebound_clip = None;
                    self.rebound_source_attack_id = None;
                    if self.combo_requested && ready_held {
                        self.combo_requested = false;
                        self.shoulder_side ^= 1;
                        self.start_melee_attack(false, true, input.is_running, input.difficulty);
                    } else {
                        self.combo_requested = false;
                        self.mode = if ready_held {
                            CombatMode::Ready
                        } else {
                            CombatMode::Free
                        };
                    }
                }
            }
            CombatMode::Shot => {
                if self.weapon == WeaponGrip::HyperSpray {
                    // Drain Hyper Spray charge by dt (`shBattleAttackByHumanFog` `0x00121a40` L913).
                    // SFX `0x2b27` (`voice.afs[37]`, 3.5 s) is gated once per burst by
                    // `hyper_spray_sfx_played` (`*(char *)(chara + 0x184)` L905-911), reset on
                    // spray release (`param_2 == 10 || 11` L827-828) — NOT re-fired every 0.7 s.
                    self.hyper_spray_charge = (self.hyper_spray_charge - dt).max(0.0);
                    if self.anim_ended {
                        if action_held && ready_held && self.hyper_spray_charge > 0.0 {
                            self.start_hyper_spray(true);
                        } else {
                            self.active_attack = None;
                            self.shot_discharged = false; // `upper_attack` `0x0021ef50` L1392
                            self.hyper_spray_sfx_played = false;
                            self.mode = if ready_held {
                                CombatMode::Ready
                            } else {
                                CombatMode::Free
                            };
                        }
                    }
                } else {
                    // Firearm discharge occurs on `first_hit_frame` (`shBattleAttackByHumanGunshotTypeA/B`
                    // `0x00120cf0` L439-469 / `0x00120f30` L541-593), NOT frame 0.
                    if let Some(atk) = self.active_attack {
                        if !self.shot_discharged && self.anim_frame >= atk.first_hit_frame as f32 {
                            self.shot_discharged = true;
                            self.consume_ammo();
                            // 2 frames @ 30 Hz muzzle flash VFX (`shBattleAttackByHumanGunshotTypeA`
                            // `SLUS_202.28` `0x00120cf0`).
                            self.muzzle_flash_timer = 2.0 / 30.0;
                            self.pending_sfx = Some(match self.weapon {
                                WeaponGrip::Handgun | WeaponGrip::MariaRevolver => SE_HANDGUN_SHOT,
                                WeaponGrip::Shotgun => SE_SHOTGUN_SHOT,
                                WeaponGrip::HuntingRifle => SE_RIFLE_SHOT,
                                _ => SE_HANDGUN_SHOT,
                            });
                        }
                        // Queue follow-up shot only inside `shBattleRequestNextAttackIsOk` (`0x00544e70`).
                        if action_pressed
                            && ready_held
                            && !self.combo_requested
                            && self.loaded_ammo() > 0
                            && request_next_attack_is_ok(atk.id, self.anim_frame as u16, false)
                        {
                            self.combo_requested = true;
                        }
                    }
                    if self.anim_ended {
                        self.active_attack = None;
                        if self.combo_requested && ready_held && self.loaded_ammo() > 0 {
                            self.combo_requested = false;
                            self.start_firearm_shot();
                        } else {
                            self.combo_requested = false;
                            self.shot_discharged = false; // `upper_attack` `0x0021ef50` L1392; `0x00120cf0` L470 / `0x005439b0` L2643
                            self.mode = if ready_held {
                                CombatMode::Ready
                            } else {
                                CombatMode::Free
                            };
                        }
                    }
                }
            }
            CombatMode::Reload => {
                self.handgun_rapid_chained = false;
                if !self.reload_transferred && self.anim_frame >= self.reload_transfer_frame {
                    self.reload_transferred = true;
                    self.execute_reload();
                    self.pending_sfx = Some(SE_FIREARM_RELOAD);
                }
                if self.anim_ended {
                    self.mode = if ready_held {
                        CombatMode::Ready
                    } else {
                        CombatMode::Free
                    };
                }
            }
            CombatMode::Stomp => {
                self.handgun_rapid_chained = false;
                self.step_stomp_sfx();
                if self.anim_ended {
                    self.active_attack = None;
                    self.mode = if ready_held && self.weapon != WeaponGrip::None {
                        CombatMode::Ready
                    } else {
                        CombatMode::Free
                    };
                }
            }
            CombatMode::Lower => {
                if self.anim_ended {
                    self.clear_active_combat_action();
                    self.mode = CombatMode::Free;
                }
            }
            CombatMode::Hurt => {
                if self.anim_ended {
                    self.clear_active_combat_action();
                    self.hurt_recoil = None;
                    self.mode = CombatMode::Free;
                    // `m3_play_2d.c:1646-1650` & `m3_play_3d.c:2685-2689`: exiting `lower_st == 0x19`
                    // clears `DAT_003c8411` and sets `_DAT_003c83d8 = 2.0f` (`0x40000000`).
                    self.invulnerability_timer = super::damage::PLAYER_POST_HURT_INVULN_SECS;
                }
            }
            CombatMode::Dying => {
                if self.anim_ended {
                    self.mode = CombatMode::Dead;
                }
            }
            CombatMode::Dead | CombatMode::Held => {}
        }
    }
}
