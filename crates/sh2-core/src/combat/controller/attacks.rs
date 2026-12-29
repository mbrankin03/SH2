use super::*;

impl CombatController {
    /// Explicitly dispatch a Steel Pipe forward lunge thrust (`ATK_PIPE_LUNGE` ID 18,
    /// `PlayerRequestAttack` `SLUS_202.28` `0x00110530` case 6 -> `0x05` / `PlayerCheckAttack` `0x0021c920` line 521).
    pub fn start_pipe_lunge(&mut self) {
        if self.weapon != WeaponGrip::SteelPipe {
            return;
        }
        self.mode = CombatMode::Swing;
        self.attack_sequence = self.attack_sequence.wrapping_add(1);
        self.anim_frame = 0.0;
        self.anim_ended = false;
        self.combo_requested = false;
        self.shot_discharged = false;
        self.is_heavy_attack = false;
        self.active_attack = Some(ATK_PIPE_LUNGE);
        self.apply_clip_timing();
        self.pending_sfx = Some(SE_MELEE_SWISH);
    }

    /// Fires James's kick/stomp exertion grunt (`0x2b0d` @ `0.9`) once per `CombatMode::Stomp`
    /// at clip-local frame `8` (Quick Kick) or frame `4` (Two-Footed Stomp)
    /// (`SLUS_202.28` `PlayerCheckSoundUpper` `0x00284fd0:654-658,812-823` / `sh2pc.exe`
    /// `FUN_0054a1d0` `0x0054a1d0:6461-6465,6635-6644`). Zero metallic clank SFX.
    pub(super) fn step_stomp_sfx(&mut self) {
        if self.stomp_sfx_fired {
            return;
        }
        let trigger_frame = if self.is_heavy_attack {
            TWO_FOOTED_STOMP_SFX_FRAME
        } else {
            QUICK_KICK_SFX_FRAME
        };
        if self.anim_frame >= trigger_frame {
            self.stomp_sfx_fired = true;
            self.pending_sfx = Some(SE_KICK_STOMP_GRUNT);
            self.pending_sfx_volume = Some(SE_KICK_STOMP_GRUNT_VOLUME);
        }
    }

    pub(super) fn start_stomp(&mut self, is_stomp: bool) {
        let kick_idx = self.weapon.kick_type();
        self.mode = CombatMode::Stomp;
        self.attack_sequence = self.attack_sequence.wrapping_add(1);
        self.anim_frame = 0.0;
        self.anim_ended = false;
        self.combo_requested = false;
        self.handgun_rapid_chained = false;
        // `shBattleAttackHitCheckInit` (`SLUS_202.28` `0x00123130` / `sh2pc.exe` `FUN_00544dd0`
        // `0x00544dd0`), invoked on Kick/Stomp entry in `PlayerCheckAttack` (`0x0021c920` L611 /
        // `FUN_00556d60` L3790), clears `*(chara + 0x140)` / `*(chara + 0x124)`.
        self.shot_discharged = false;
        self.is_heavy_attack = is_stomp;
        self.stomp_sfx_fired = false;

        if is_stomp {
            self.active_attack = Some(ATK_STOMPS[kick_idx]);
        } else {
            self.active_attack = Some(ATK_KICKS[kick_idx]);
        }
        self.apply_clip_timing();
        self.pending_sfx = None;
        self.pending_sfx_volume = None;
    }

    pub(super) fn start_melee_attack(
        &mut self,
        is_heavy: bool,
        is_combo: bool,
        is_running: bool,
        difficulty: u8,
    ) {
        self.mode = CombatMode::Swing;
        self.attack_sequence = self.attack_sequence.wrapping_add(1);
        self.anim_frame = 0.0;
        self.anim_ended = false;
        self.combo_requested = false;
        self.shot_discharged = false;
        self.is_heavy_attack = is_heavy;

        match self.weapon {
            WeaponGrip::WoodenPlank => {
                if is_heavy {
                    self.active_attack = Some(ATK_PLANK_HEAVY);
                } else if is_combo {
                    self.active_attack = Some(ATK_PLANK_COMBO);
                } else {
                    self.active_attack = Some(ATK_PLANK_LIGHT);
                }
                self.pending_sfx = Some(SE_MELEE_SWISH);
            }
            WeaponGrip::SteelPipe => {
                // `sh2pc.exe` `FUN_005343a0` (`0x005343a0` L1755-1762) + `PlayerCheckAttack` (`0x0021c920` L518-536):
                // - Hard (`difficulty >= 3`) + running -> Swing (`15`/`16`, request code `3`)
                // - Combo follow-up -> Swing / Combo (`15`/`16`)
                // - Heavy hold -> Overhead swing (`17`, request code `4`)
                // - Stationary light tap -> Pipe Lunge (`18`, request code `5`)
                if is_combo || (is_running && difficulty >= 3) {
                    self.is_heavy_attack = false;
                    self.active_attack = Some(if self.shoulder_side == 0 {
                        ATK_PIPE_SWING
                    } else {
                        ATK_PIPE_COMBO
                    });
                } else if is_heavy {
                    self.active_attack = Some(ATK_PIPE_OVERHEAD);
                } else {
                    self.active_attack = Some(ATK_PIPE_LUNGE);
                }
                self.pending_sfx = Some(SE_MELEE_SWISH);
            }
            WeaponGrip::GreatKnife => {
                // `PlayerCheckAttack` (`0x0021c920` case 8 L569-588):
                // Uses `DAT_003c840f` (`self.shoulder_side`) to alternate `19/20` (horizontal)
                // and `21/22` (overhead).
                if is_heavy {
                    self.active_attack = Some(if (self.shoulder_side & 1) == 0 {
                        ATK_GREAT_KNIFE_OVERHEAD_1
                    } else {
                        ATK_GREAT_KNIFE_OVERHEAD_2
                    });
                } else {
                    self.active_attack = Some(if (self.shoulder_side & 1) == 0 {
                        ATK_GREAT_KNIFE_SWING_1
                    } else {
                        ATK_GREAT_KNIFE_SWING_2
                    });
                }
                self.pending_sfx = Some(SE_MELEE_SWISH);
            }
            WeaponGrip::Chainsaw => {
                // `PlayerCheckAttack` (`0x0021c920` case 7 L546-554):
                // - Light swing: ID 23 (250 AP, 0..525 mm, frames 12..=27, multi-hit)
                // - Heavy thrust: ID 24 (300 AP, 0..525 mm, frames 6..=13, multi-hit)
                if is_heavy {
                    self.active_attack = Some(ATK_CHAINSAW_THRUST);
                } else {
                    self.active_attack = Some(ATK_CHAINSAW_LIGHT);
                }
                // Attack rev `0x2B25` (`SE_CHAINSAW_ATTACK_REV`) is routed through
                // `ChainsawSoundController` (`SH2-282`) and filtered by `is_continuous_weapon_sfx`.
                self.pending_sfx = Some(SE_CHAINSAW_ATTACK_REV);
            }
            WeaponGrip::MariaChineseCleaver => {
                // `sh2pc.exe` `sh2_attack_list[28..=30]` (`0x00629000`, multi-hit in `0x00543ec0`):
                // - Light: ID 28 (60 AP), Combo: ID 29 (35 AP), Heavy: ID 30 (60 AP)
                if is_heavy {
                    self.active_attack = Some(ATK_MARIA_CLEAVER_HEAVY);
                } else if is_combo {
                    self.active_attack = Some(ATK_MARIA_CLEAVER_COMBO);
                } else {
                    self.active_attack = Some(ATK_MARIA_CLEAVER_LIGHT);
                }
                self.pending_sfx = Some(SE_MELEE_SWISH);
            }
            _ => {
                self.active_attack = Some(ATK_PLANK_LIGHT);
                self.pending_sfx = Some(SE_MELEE_SWISH);
            }
        }
        self.apply_clip_timing();
    }

    pub(super) fn start_hyper_spray(&mut self, is_sustained: bool) {
        self.mode = CombatMode::Shot;
        self.attack_sequence = self.attack_sequence.wrapping_add(1);
        self.anim_frame = 0.0;
        self.anim_ended = false;
        self.combo_requested = false;
        self.shot_discharged = false;
        self.active_attack = Some(if is_sustained {
            ATK_HYPER_SPRAY_2
        } else {
            ATK_HYPER_SPRAY_1
        });
        self.apply_clip_timing();
        // `SLUS_202.28` `shBattleAttackByHumanFog` (`0x00121a40` L905-911): one-shot per burst
        // (`*(char *)(chara + 0x184)`) with `0.7 s` tap-debounce (`_DAT_003c8374`).
        if !self.hyper_spray_sfx_played {
            if self.hyper_spray_sfx_cooldown <= 0.0 {
                self.hyper_spray_sfx_cooldown = 0.7;
                self.pending_sfx = Some(SE_HYPER_SPRAY_SHOT);
            }
            self.hyper_spray_sfx_played = true;
        }
    }

    pub(super) fn start_firearm_shot(&mut self) {
        if self.loaded_ammo() == 0 {
            return;
        }

        self.mode = CombatMode::Shot;
        self.attack_sequence = self.attack_sequence.wrapping_add(1);
        self.anim_frame = 0.0;
        self.anim_ended = false;
        self.combo_requested = false;
        self.shot_discharged = false;

        match self.weapon {
            WeaponGrip::Handgun => {
                // `PlayerCheckAttack` (`0x0021c920` L410-418): first standing shot is `ID 1`
                // (`first_hit_frame = 15`), chained/subsequent shots while aiming are `ID 2`
                // (`first_hit_frame = 2`).
                self.active_attack = Some(if self.handgun_rapid_chained {
                    ATK_HANDGUN
                } else {
                    ATK_HANDGUN_STANDING
                });
                self.handgun_rapid_chained = true;
            }
            WeaponGrip::MariaRevolver => {
                self.active_attack = Some(if self.handgun_rapid_chained {
                    ATK_MARIA_REVOLVER_2
                } else {
                    ATK_MARIA_REVOLVER_1
                });
                self.handgun_rapid_chained = true;
            }
            WeaponGrip::Shotgun => {
                self.active_attack = Some(ATK_SHOTGUN);
            }
            WeaponGrip::HuntingRifle => {
                self.active_attack = Some(ATK_HUNTING_RIFLE);
            }
            _ => {}
        }
        self.apply_clip_timing();
    }

    pub(super) fn start_reload(&mut self) {
        self.mode = CombatMode::Reload;
        self.anim_frame = 0.0;
        self.anim_ended = false;
        self.combo_requested = false;
        self.handgun_rapid_chained = false;
        self.shot_discharged = false;
        self.reload_transferred = false;

        match self.weapon {
            WeaponGrip::Handgun | WeaponGrip::MariaRevolver => {
                self.reload_transfer_frame = 21.0;
            }
            WeaponGrip::Shotgun => {
                self.reload_transfer_frame = 12.0;
            }
            WeaponGrip::HuntingRifle => {
                self.reload_transfer_frame = 17.0;
            }
            WeaponGrip::HyperSpray => {
                // `sh2_attack_list[10]` standing shake clip; recharge transfer occurs
                // at frame `7` (`0x1fe` standing shake) in `upper_attack` (`0x0021ef50` L1399).
                self.reload_transfer_frame = 7.0;
            }
            _ => {}
        }
        self.apply_clip_timing();
    }
}
