use super::*;

/// Post-hurt invulnerability duration in seconds (`SLUS_202.28` `_DAT_003c83d8 = 0x40000000` =
/// `2.0f` set on exiting `lower_st == 0x19` in `m3_play_2d.c:1648-1650` & `m3_play_3d.c:2685-2689`,
/// decremented by `_dtf` in `PlayerUpdateStatus` `0x0021c050` `m3_play_common.c:160-162`, and
/// checked by `shBattleNoDamageHumanJames` `0x00124d10` `sh_character_status.c:524`).
pub const PLAYER_POST_HURT_INVULN_SECS: f32 = 2.0;

/// Guard-recoil invulnerability duration in seconds (`SLUS_202.28` `lower_guard_2d` `0x00112f80`,
/// `m3_play_2d.c:965-976`: `DAT_003c8411 = 1` across the 8-frame @ 30 Hz guard recoil slide without
/// setting `_DAT_003c83d8`).
pub const GUARD_RECOIL_INVULN_SECS: f32 = 8.0 / 30.0;

impl CombatController {
    /// Transitions into `CombatMode::Rebound` on melee wall hit or Plank/Pipe standing-enemy hit
    /// (`Chacter/m3_play.c:1348-1429`, `2879-2995`), clamping the paired reverse clip's `end_frame`
    /// to the exact swing impact frame so James's arm reverses without teleporting.
    pub fn trigger_rebound(&mut self, wall_sfx: Option<u32>) {
        let impact_local_frame = self.anim_frame;
        let attack_id = self.active_attack.map(|a| a.id);
        let rebound_clip = resolve_rebound_clip_from_impact(
            self.weapon,
            attack_id,
            self.is_heavy_attack,
            self.shoulder_side,
            impact_local_frame,
        );
        self.last_attack_id = attack_id;
        self.rebound_source_attack_id = attack_id;
        self.rebound_clip = Some(rebound_clip);
        self.clip_length = rebound_clip.frame_count() as f32;
        self.anim_speed = (rebound_clip.fps.abs() * PS2_SPEED_UNIT_30FPS / PS2_BASE_FPS).max(1.0);
        self.anim_frame = 0.0;
        self.anim_ended = false;
        self.combo_requested = false;
        self.active_attack = None;
        self.mode = CombatMode::Rebound;
        if let Some(sfx) = wall_sfx {
            self.pending_sfx = Some(sfx);
        }
    }

    /// Returns `true` when the player's current [`CombatMode`] is eligible to Guard/Block
    /// (`DAT_003c7f50 < 0x14 && DAT_003c7f50 != 0x11` in `PlayerChectGuardSuccess` `0x001101d0` / `0x00534210`).
    #[inline]
    pub const fn can_guard(&self) -> bool {
        !matches!(
            self.mode,
            CombatMode::Hurt
                | CombatMode::Held
                | CombatMode::Dying
                | CombatMode::Dead
                | CombatMode::Stomp
        )
    }

    /// Evaluate Guard/Block against an incoming enemy attack (`PlayerChectGuardSuccess`,
    /// `SLUS_202.28` `0x001101d0` / `sh2pc.exe` `0x00534210`).
    #[allow(clippy::too_many_arguments)]
    pub fn try_guard_incoming_attack(
        &mut self,
        enemy_attack_active: bool,
        difficulty: u8,
        guard_triggered: bool,
        guard_held: bool,
        incoming_attack_id: u32,
        player_yaw: f32,
        attacker_yaw: f32,
    ) -> bool {
        let player_can_guard = self.can_guard();
        check_guard_success(
            &mut self.guard_state,
            enemy_attack_active,
            difficulty,
            guard_triggered,
            guard_held,
            player_can_guard,
            incoming_attack_id,
            player_yaw,
            attacker_yaw,
        )
    }

    /// Calculate low health red cross HUD alpha (authentic PC formula `0x476730`).
    /// If HP >= 50%, alpha is 0.0. Below 50%, alpha pulses smoothly between 0.1 and 1.0.
    pub fn update_low_health_alpha(&mut self, dt: f32) -> f32 {
        if self.health >= self.max_health * 0.5 {
            self.low_health_pulse = 1.0;
            return 0.0;
        }

        self.low_health_pulse += self.low_health_pulse_speed * dt * 30.0;
        if self.low_health_pulse < 0.1 {
            self.low_health_pulse = 0.1;
            self.low_health_pulse_speed = -self.low_health_pulse_speed;
        } else if self.low_health_pulse > 1.0 {
            self.low_health_pulse = 1.0;
            self.low_health_pulse_speed = -self.low_health_pulse_speed;
        }

        let fraction_lost = (self.max_health - self.health) / self.max_health;
        (fraction_lost * self.low_health_pulse).clamp(0.0, 1.0)
    }

    /// Advance gradual health recovery when a caller queues HP into `health_recovery_pool`.
    ///
    /// Note: in `SLUS_202.28` `PlayerCheckDamage` (`0x00108560`, `Chacter/m3_play.c:1431-1439`),
    /// item healing (`_DAT_003c83e4`) is added to `sh2jms + 0x164` in one frame; `health_recovery_pool`
    /// is retained as an optional smooth-recovery accumulator (`30.0` HP/s = `1.0` HP per 30 Hz tick).
    pub fn update_health_recovery(&mut self, dt: f32) {
        if self.health_recovery_pool <= 0.0 || self.health <= 0.0 {
            return;
        }
        let rate = 30.0 * dt; // 30 HP per second
        let step = rate.min(self.health_recovery_pool);
        self.health_recovery_pool -= step;
        self.health = (self.health + step).min(self.max_health);
        if self.health >= self.max_health {
            self.health_recovery_pool = 0.0;
        }
    }

    /// Transitions the player into [`CombatMode::Dying`] (`SLUS_202.28` `Chacter/m3_play.c:1453-1455`
    /// `DAT_003c8410 = 1`), clearing active actions, resetting `anim_ended = false`, applying the
    /// death collapse clip timing, queueing the death vocal SFX (`0x2b10` = `11024`), and emitting
    /// the retail fatal strike impact SE when applicable (`0x3ef8` for PH chop `51`, `0x3efa` for
    /// Twin PH spear thrust `55`, `PlayerCheckSoundUpper` `0x00284fd0:617-624` / `sh2pc.exe` `0x0054a1d0:6417-6424`).
    pub fn enter_dying_with_attack_id(&mut self, attack_id: Option<u32>, rand_val: u32) {
        self.clear_active_combat_action();
        self.mode = CombatMode::Dying;
        self.anim_frame = 0.0;
        self.anim_ended = false;
        self.apply_clip_timing();
        self.pending_sfx = Some(11024);
        self.pending_impact_sfx = attack_id.and_then(|id| {
            super::super::attack_list::resolve_player_damage_impact_sfx(id, true, rand_val)
        });
    }

    /// Transitions the player into [`CombatMode::Dying`] without an attack-specific impact SE.
    pub fn enter_dying(&mut self) {
        self.enter_dying_with_attack_id(None, 0);
    }

    /// Apply 10% Guard chip damage when `PlayerChectGuardSuccess` succeeds
    /// (`SLUS_202.28` `Chacter/m3_play.c:1440-1448`: `hp -= incoming * 0.1`, sets guard-recoil
    /// flag `0x200000` without entering full `CombatMode::Hurt` unless fatal; emits guard vocal
    /// `0x2b0c` + guard impact `0x2b3e` per `PlayerCheckSoundUpper` `0x00284fd0:575-577` /
    /// `sh2pc.exe` `FUN_0054a1d0:6378-6380`).
    pub fn apply_guard_chip_damage(&mut self, chip_ap: f32) {
        if self.god_mode
            || self.invulnerability_timer > 0.0
            || self.mode == CombatMode::Hurt
            || self.mode == CombatMode::Dead
            || self.mode == CombatMode::Dying
        {
            return;
        }
        self.health = (self.health - chip_ap).max(0.0);
        // `lower_guard_2d` (`0x00112f80`, `m3_play_2d.c:965-976`): guard recoil clears `DAT_003c8411`
        // after the 8-frame @ 30 Hz slide without setting `_DAT_003c83d8`.
        self.invulnerability_timer = GUARD_RECOIL_INVULN_SECS;
        if self.health <= 0.0 {
            self.enter_dying();
        } else {
            self.pending_sfx = Some(super::super::attack_list::SE_GUARD_RECOIL_VOCAL);
            self.pending_impact_sfx = Some(super::super::attack_list::SE_GUARD_RECOIL_IMPACT);
        }
    }

    /// Enforce Pyramid Head Great Knife overhead chop instant-kill (`shBattleDamageRevise`
    /// `SLUS_202.28` `0x001205a0` / `sh2pc.exe` `0x005434a0`: writes `0xbf800000` = `-1.0f` to
    /// player HP on retail attack `51` / proto `0x2d` and emits fatal impact `0x3ef8`).
    pub fn apply_instant_kill(&mut self) {
        if self.god_mode || self.mode == CombatMode::Dead || self.mode == CombatMode::Dying {
            return;
        }
        self.health = -1.0;
        self.enter_dying_with_attack_id(
            Some(super::super::enemy_attack::PH_OVERHEAD_CHOP_ATTACK_ID),
            0,
        );
    }

    /// Player receives unguarded enemy attack damage with retail `attack_id` & PRNG seed
    /// (`PlayerCheckDamage`, `SLUS_202.28` `0x00108560`, `Chacter/m3_play.c:1449-1467` &
    /// `PlayerCheckSoundUpper` `0x00284fd0:578-626` / `sh2pc.exe` `FUN_0054a1d0:6381-6427`).
    ///
    /// - Non-fatal vocal hurt grunt selects modulo `3` (`0x2b0c..=0x2b0e` = `11020..=11022`),
    ///   paired with the retail `attack_id` strike impact SE in `pending_impact_sfx`.
    /// - Fatal blows emit `0x2b10` (`11024`) + fatal impact SE (`0x3ef8` / `0x3efa`).
    pub fn apply_damage_with_attack_id(
        &mut self,
        ap: f32,
        _is_fog_spray: bool,
        attack_id: Option<u32>,
        rand_val: u32,
    ) {
        if self.god_mode
            || self.invulnerability_timer > 0.0
            || self.mode == CombatMode::Hurt
            || self.mode == CombatMode::Dead
            || self.mode == CombatMode::Dying
        {
            return;
        }

        self.health = (self.health - ap).max(0.0);
        // `shBattleNoDamageHumanJames` (`0x00124d10`): `DAT_003c8411 = 1` protects James while in
        // `CombatMode::Hurt` (`lower_st == 0x19`), and exiting `Hurt` arms the `2.0s`
        // `PLAYER_POST_HURT_INVULN_SECS` (`_DAT_003c83d8 = 0x40000000`, `m3_play_2d.c:1649`).
        self.invulnerability_timer = PLAYER_POST_HURT_INVULN_SECS;

        if self.health <= 0.0 {
            self.enter_dying_with_attack_id(attack_id, rand_val);
            return;
        }

        self.clear_active_combat_action();
        self.mode = CombatMode::Hurt;
        self.anim_frame = 0.0;
        self.anim_ended = false;
        self.apply_clip_timing();
        // `SLUS_202.28` `PlayerCheckSoundUpper` (`0x00284fd0:580-589`) / `sh2pc.exe`
        // `FUN_0054a1d0` (`0x0054a1d0:6383-6392`): `shRandI() % 3` -> `0x2b0c..=0x2b0e` (`11020..=11022`).
        self.pending_sfx = Some(11020 + (rand_val % 3));
        self.pending_impact_sfx = attack_id.and_then(|id| {
            super::super::attack_list::resolve_player_damage_impact_sfx(id, false, rand_val)
        });
    }

    /// Player receives unguarded enemy attack damage without an attack-specific impact SE.
    pub fn apply_damage(&mut self, ap: f32, is_fog_spray: bool) {
        let seed = self.health.max(0.0) as u32;
        self.apply_damage_with_attack_id(ap, is_fog_spray, None, seed);
    }

    /// Enemy initiates grab on player (`PlayerCheckHuggingAttack` `0x00110070` / `0x005340b0`).
    pub fn apply_grab(&mut self, meter: f32) {
        if self.god_mode || self.mode == CombatMode::Dead || self.mode == CombatMode::Dying {
            return;
        }
        self.clear_active_combat_action();
        self.mode = CombatMode::Held;
        self.struggle_meter = meter;
        self.anim_frame = 0.0;
    }

    /// Process struggle escape input during grab (`PlayerCheckHuggingButton`, `SLUS_202.28`
    /// `0x0021c360`, `sh2pc.exe` `FUN_00556970` `0x00556970`).
    ///
    /// Authentic 1:1 behavior:
    /// - Each triggered button/stick input subtracts `dt` (`shGetDT()`) from `struggle_meter`.
    /// - On Beginner difficulty (`is_beginner`, retail PC `DAT_01dbbff4 == '\0'` at `0x00556970`),
    ///   adds `1 * dt` passive drain per tick even with 0 presses.
    /// - On Easy/Normal/Hard (`!is_beginner`), there is **zero** passive decay when `button_press_count == 0`.
    pub fn process_struggle_inputs(&mut self, button_press_count: u32, dt: f32, is_beginner: bool) {
        if self.mode != CombatMode::Held {
            return;
        }

        let effective_presses = button_press_count.saturating_add(u32::from(is_beginner));
        if effective_presses > 0 {
            let drain = (effective_presses as f32) * dt;
            self.struggle_meter = (self.struggle_meter - drain).max(0.0);
        }

        if self.struggle_meter <= 0.0 {
            self.mode = CombatMode::Hurt;
            self.invulnerability_timer = PLAYER_POST_HURT_INVULN_SECS;
            self.anim_frame = 0.0;
            self.clip_length = 18.0;
        }
    }
}
