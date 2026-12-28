use super::*;

impl CombatController {
    /// Index into gun ammo arrays for a weapon grip.
    fn gun_index(grip: WeaponGrip) -> Option<usize> {
        match grip {
            WeaponGrip::Handgun => Some(0),
            WeaponGrip::Shotgun => Some(1),
            WeaponGrip::HuntingRifle => Some(2),
            WeaponGrip::MariaRevolver => Some(3),
            _ => None,
        }
    }

    /// Rounds currently in magazine.
    pub fn loaded_ammo(&self) -> u32 {
        Self::gun_index(self.weapon).map_or(0, |idx| self.loaded_rounds[idx])
    }

    /// Spare ammo available.
    pub fn spare_ammo(&self) -> u32 {
        Self::gun_index(self.weapon).map_or(0, |idx| self.spare_rounds[idx])
    }

    /// Consume one round from active firearm. Returns true if round was fired.
    pub fn consume_ammo(&mut self) -> bool {
        if let Some(idx) = Self::gun_index(self.weapon) {
            if self.loaded_rounds[idx] > 0 {
                self.loaded_rounds[idx] -= 1;
                return true;
            }
        }
        false
    }

    /// Perform ammo transfer for reload from combat reserve (`spare_rounds`), or Hyper Spray
    /// canister shake recharge (`m3_play_common.c` `0x0021ef50` lines 1422–1427).
    pub fn execute_reload(&mut self) -> u32 {
        if self.weapon == WeaponGrip::HyperSpray {
            self.shake_hyper_spray();
            return 0;
        }
        if let Some(idx) = Self::gun_index(self.weapon) {
            let cap = self.weapon.magazine_capacity();
            let needed = cap.saturating_sub(self.loaded_rounds[idx]);
            let transfer = needed.min(self.spare_rounds[idx]);
            self.loaded_rounds[idx] += transfer;
            self.spare_rounds[idx] -= transfer;
            return transfer;
        }
        0
    }

    /// Shake the Hyper Spray canister to recharge pressure (`upper_attack`, `SLUS_202.28`
    /// `0x0021ef50` lines 1422–1427).
    ///
    /// Decrements `hyper_spray_shakes` by 1 (saturating at `0`) and recomputes
    /// `hyper_spray_charge = (hyper_spray_shakes as f32 * 20.0) / 200.0`.
    pub fn shake_hyper_spray(&mut self) -> f32 {
        if self.hyper_spray_shakes != 0 {
            self.hyper_spray_shakes -= 1;
        }
        self.hyper_spray_charge = (self.hyper_spray_shakes as f32 * HYPER_SPRAY_MAX_CHARGE_SECS)
            / (HYPER_SPRAY_INITIAL_SHAKES as f32);
        self.hyper_spray_charge
    }

    /// Directly loads up to `available_rounds` from the inventory into `grip`'s magazine
    /// without altering the currently equipped weapon or touching `spare_rounds`.
    pub fn load_magazine_rounds(&mut self, grip: WeaponGrip, available_rounds: u32) -> u32 {
        let Some(idx) = Self::gun_index(grip) else {
            return 0;
        };
        let cap = grip.magazine_capacity();
        let needed = cap.saturating_sub(self.loaded_rounds[idx]);
        let loaded = needed.min(available_rounds);
        self.loaded_rounds[idx] += loaded;
        loaded
    }

    /// Maps a Director's Cut inventory item ID (`ITEM_CATALOG` `sh2pc.exe` `0x892640`) to `WeaponGrip`.
    pub const fn weapon_grip_from_item_id(item_id: u8) -> Option<WeaponGrip> {
        match item_id {
            4 => Some(WeaponGrip::Handgun),
            6 => Some(WeaponGrip::Shotgun),
            8 => Some(WeaponGrip::HuntingRifle),
            10 => Some(WeaponGrip::MariaRevolver),
            12 => Some(WeaponGrip::HyperSpray),
            13 => Some(WeaponGrip::WoodenPlank),
            14 => Some(WeaponGrip::SteelPipe),
            15 => Some(WeaponGrip::GreatKnife),
            16 => Some(WeaponGrip::Chainsaw),
            17 => Some(WeaponGrip::MariaChineseCleaver),
            _ => None,
        }
    }

    /// Maps a `WeaponGrip` back to its canonical Director's Cut inventory item ID.
    pub const fn weapon_grip_to_item_id(grip: WeaponGrip) -> Option<u8> {
        match grip {
            WeaponGrip::None => None,
            WeaponGrip::Handgun => Some(4),
            WeaponGrip::Shotgun => Some(6),
            WeaponGrip::HuntingRifle => Some(8),
            WeaponGrip::MariaRevolver => Some(10),
            WeaponGrip::HyperSpray => Some(12),
            WeaponGrip::WoodenPlank => Some(13),
            WeaponGrip::SteelPipe => Some(14),
            WeaponGrip::GreatKnife => Some(15),
            WeaponGrip::Chainsaw => Some(16),
            WeaponGrip::MariaChineseCleaver => Some(17),
        }
    }

    /// Clears any in-flight attack, buffered combo, charge timer, rapid-chain flag, firearm
    /// discharge latch, and active rebound clip when an action is interrupted (damage, grab,
    /// death, or weapon switch).
    pub fn clear_active_combat_action(&mut self) {
        self.active_attack = None;
        self.combo_requested = false;
        self.charge_timer = -1.0;
        self.handgun_rapid_chained = false;
        self.shot_discharged = false;
        self.hyper_spray_sfx_played = false;
        self.rebound_clip = None;
        self.rebound_source_attack_id = None;
        self.stomp_sfx_fired = false;
    }

    /// Returns `true` when the player's current combat posture/action locks lower-body locomotion
    /// (`SLUS_202.28` `Chacter/m3_play_common.c`: `lower_hold` `0x0021dc00`, `lower_attack`
    /// `0x0021e7e0`, `lower_kick` `0x0021f480`, `lower_damage` `0x0021f700`).
    ///
    /// - Always locked: `Stomp`, `Hurt`, `Held`, `Dying`, `Dead`, `Reload`, `Rebound`, `Recover`.
    /// - `Swing` / `Shot`: locked for stationary/heavy weapons (`Shotgun`, `HuntingRifle`,
    ///   `GreatKnife`, `Chainsaw`) and heavy `WoodenPlank` / `SteelPipe` overhead swings;
    ///   allows walking/running during `Raise`, `Ready`, `Lower`, Handgun/Revolver/HyperSpray
    ///   `Shot`, and light `WoodenPlank` / `SteelPipe` / `MariaChineseCleaver` swings.
    #[inline]
    pub const fn locks_locomotion(&self) -> bool {
        match self.mode {
            CombatMode::Stomp
            | CombatMode::Hurt
            | CombatMode::Held
            | CombatMode::Dying
            | CombatMode::Dead
            | CombatMode::Reload
            | CombatMode::Rebound
            | CombatMode::Recover => true,
            CombatMode::Swing | CombatMode::Shot => {
                matches!(
                    self.weapon,
                    WeaponGrip::Shotgun
                        | WeaponGrip::HuntingRifle
                        | WeaponGrip::GreatKnife
                        | WeaponGrip::Chainsaw
                ) || (self.is_heavy_attack
                    && matches!(self.weapon, WeaponGrip::WoodenPlank | WeaponGrip::SteelPipe))
            }
            CombatMode::Free | CombatMode::Raise | CombatMode::Ready | CombatMode::Lower => false,
        }
    }

    /// Returns `true` when the equipped weapon hard-disables running/dashing
    /// (`SLUS_202.28` `Chacter/m3_play.c:554-559`: `if (DAT_003c8408 == '\b') { DAT_003c820d = 0; }`,
    /// where `8` = `WeaponGrip::GreatKnife`).
    #[inline]
    pub const fn prevents_running(&self) -> bool {
        matches!(self.weapon, WeaponGrip::GreatKnife)
    }

    /// Evaluates the 1:1 PS2 continuous `voice.afs` weapon loop volumes (`Some(vol)` = active,
    /// `None` = `shSdSeStop`) for Chainsaw (`0x2b24` start/idle, `0x2b25` attack rev) and
    /// Hyper Spray (`0x2b27` aerosol hiss) (`SLUS_202.28` `Chacter/m3_play_efect.c:976-1009`,
    /// `Chacter/m3_play.c:2636, 2966`).
    #[must_use]
    pub fn continuous_weapon_sfx(&self) -> ContinuousWeaponSfxState {
        let chainsaw_idle_vol = if self.weapon == WeaponGrip::Chainsaw
            && matches!(
                self.mode,
                CombatMode::Raise
                    | CombatMode::Ready
                    | CombatMode::Swing
                    | CombatMode::Rebound
                    | CombatMode::Recover
            ) {
            Some(0.7)
        } else {
            None
        };
        let chainsaw_attack_vol =
            if self.weapon == WeaponGrip::Chainsaw && self.mode == CombatMode::Swing {
                Some(0.7)
            } else {
                None
            };
        let hyper_spray_vol = if self.weapon == WeaponGrip::HyperSpray
            && self.mode == CombatMode::Shot
            && self.hyper_spray_charge > 0.0
        {
            let vol = if self.hyper_spray_charge < 10.0 {
                self.hyper_spray_charge * 0.5 * 0.1
            } else {
                0.5
            };
            Some(vol)
        } else {
            None
        };
        ContinuousWeaponSfxState {
            chainsaw_idle_vol,
            chainsaw_attack_vol,
            hyper_spray_vol,
        }
    }

    /// Equip specified weapon during active gameplay (blocked only while grappled, dying, or dead).
    pub fn equip_weapon(&mut self, weapon: WeaponGrip) {
        if matches!(
            self.mode,
            CombatMode::Held | CombatMode::Dying | CombatMode::Dead
        ) {
            return;
        }
        let keep_ready = self.mode == CombatMode::Ready && weapon != WeaponGrip::None;
        self.weapon = weapon;
        self.mode = if keep_ready {
            CombatMode::Ready
        } else {
            CombatMode::Free
        };
        self.anim_frame = 0.0;
        self.anim_ended = false;
        self.clear_active_combat_action();
    }

    /// Equips or unequips a weapon from the Status / Inventory menu (`SLUS_202.28`
    /// `Item/otn_itemmain.c` `weapon_command_main` `0x001d15e0`).
    ///
    /// Always resets combat posture to [`CombatMode::Free`] (clearing any in-flight swing,
    /// raise/lower, rebound, recover, reload, stomp, or hurt state) so returning from Inventory
    /// starts cleanly with the newly equipped weapon. Returns `false` only if the player is
    /// grappled, dying, or dead.
    pub fn equip_weapon_from_inventory(&mut self, weapon: WeaponGrip) -> bool {
        if matches!(
            self.mode,
            CombatMode::Held | CombatMode::Dying | CombatMode::Dead
        ) {
            return false;
        }
        self.weapon = weapon;
        self.mode = CombatMode::Free;
        self.anim_frame = 0.0;
        self.anim_ended = false;
        self.clear_active_combat_action();
        true
    }

    /// Applies exact `_AnimeInfo` `(clip_length, anim_speed)` timing from
    /// [`resolve_combat_clip_timing`] for the current `(weapon, mode, active_attack, is_heavy, shoulder_side)`.
    pub(super) fn apply_clip_timing(&mut self) {
        let (len, speed) = resolve_combat_clip_timing(
            self.weapon,
            self.mode,
            self.active_attack.map(|a| a.id),
            self.is_heavy_attack,
            self.shoulder_side,
        );
        self.clip_length = len;
        self.anim_speed = speed;
    }
}
