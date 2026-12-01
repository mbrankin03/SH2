//! Player combat state machine (`CombatController` & `CombatMode`).
//!
//! # Ground Truth & Binary References
//! - **`PlayerRequestAttack` (`SLUS_202.28` `0x00110530` / `sh2pc.exe` `0x005343a0`):**
//!   Weapon attack request dispatch (Firearm dry-fire SFX `11030`/`11052`/`11049`, Plank light/heavy,
//!   Steel Pipe lunge/overhead/swing, Great Knife horizontal/overhead, Chainsaw swing/thrust,
//!   Hyper Spray burst/sustain, Maria Revolver, Maria Chinese Cleaver).
//! - **`PlayerCheckAttack` (`SLUS_202.28` `0x0021c920`):**
//!   Maps weapon grip + request code to `sh2_attack_list` IDs (`1..=40`).
//! - **`upper_attack` (`SLUS_202.28` `0x0021ef50` lines 1422–1427):**
//!   Hyper Spray shake recharge (`DAT_003c8416` starts at `200`, decrements by 1 per shake,
//!   sets charge to `(shake_count * 20.0) / 200.0`).
//! - **`PlayerCheckHuggingButton` (`SLUS_202.28` `0x0021c360`):**
//!   Grapple escape gauge drains ONLY on triggered button/stick inputs (`presses * dt`), with
//!   **zero** passive time decay.
//! - **`PlayerChectGuardSuccess` (`SLUS_202.28` `0x001101d0` / `sh2pc.exe` `0x00534210`):**
//!   Guard/Block evaluation gated by difficulty, attack ID, player mode, and facing angle.

use super::attack_list::{
    AttackSpec, HyperSprayColor, WeaponGrip, ATK_CHAINSAW_LIGHT, ATK_CHAINSAW_THRUST,
    ATK_GREAT_KNIFE_OVERHEAD_1, ATK_GREAT_KNIFE_OVERHEAD_2, ATK_GREAT_KNIFE_SWING_1,
    ATK_GREAT_KNIFE_SWING_2, ATK_HANDGUN, ATK_HANDGUN_STANDING, ATK_HUNTING_RIFLE,
    ATK_HYPER_SPRAY_1, ATK_HYPER_SPRAY_2, ATK_KICKS, ATK_MARIA_CLEAVER_COMBO,
    ATK_MARIA_CLEAVER_HEAVY, ATK_MARIA_CLEAVER_LIGHT, ATK_MARIA_REVOLVER_1, ATK_MARIA_REVOLVER_2,
    ATK_PIPE_COMBO, ATK_PIPE_LUNGE, ATK_PIPE_OVERHEAD, ATK_PIPE_SWING, ATK_PLANK_COMBO,
    ATK_PLANK_HEAVY, ATK_PLANK_LIGHT, ATK_SHOTGUN, ATK_STOMPS, SE_CHAINSAW_ATTACK,
    SE_FIREARM_RELOAD, SE_HANDGUN_SHOT, SE_HYPER_SPRAY_SHOT, SE_MELEE_SWISH, SE_PIPE_OR_FINISH,
    SE_RIFLE_SHOT, SE_SHOTGUN_SHOT,
};
use super::combo_gate::{request_next_attack_is_ok, resolve_combat_clip_timing};
use super::hitboxes::{
    HYPER_SPRAY_INITIAL_SHAKES, HYPER_SPRAY_MAX_CHARGE_SECS, SHOTGUN_PELLET_COUNT,
};
use super::targeting::{check_guard_success, GuardState};
use crate::animation::{
    resolve_rebound_clip_from_impact, AnimationClip, PS2_BASE_FPS, PS2_SPEED_UNIT_30FPS,
};
use crate::config::{CombatInputMode, ControlOptions, PS2_HEAVY_PRESSURE_THRESHOLD_NORM};

/// Current combat posture / action mode of the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CombatMode {
    #[default]
    Free, // Normal locomotion / unready
    Raise,   // Raising weapon to aim posture
    Ready,   // Aiming / ready to attack
    Swing,   // Melee attack in progress
    Rebound, // Melee attack hit rebound recoil
    Recover, // Melee attack follow-through recovery
    Lower,   // Lowering weapon back to free
    Shot,    // Gun discharging (or Hyper Spray spraying)
    Reload,  // Gun reloading / Hyper Spray shaking animation
    Stomp,   // Stomping / kicking downed enemy
    Hurt,    // Taking damage / flinching
    Held,    // Grabbed by enemy (struggling)
    Dying,   // Dying scream / collapse
    Dead,    // Fully dead
}

/// Attack button tap-versus-hold timing threshold in seconds
/// (Enhanced Edition `HoldToStomp` and `SwapLightHeavyAttack`).
pub const HOLD_TIMER_THRESHOLD: f32 = 0.2;

/// Minimum PS2/PC DualShock 2 button pressure (`0xC1 = 193`, i.e., `0xC0 < bVar4`)
/// required to trigger Heavy melee swings and Two-Footed Stomps in `sh2pc.exe`
/// `FUN_005343a0` (`0x005343a0`) and `FUN_005345c0` (`0x005345c0`).
pub const PS2_PRESSURE_HEAVY_THRESHOLD: u8 = 0xC1;

/// Per-tick combat input snapshot supporting Vanilla PS2 pressure, SH2:EE tap/hold,
/// and Native zero-latency split bindings / `R2` analog trigger thresholds (`SH2-83`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CombatInputSnapshot {
    /// Weapon ready / aim button held (`R2` / `R1`).
    pub ready_held: bool,
    /// Primary attack button rising edge this tick.
    pub action_pressed: bool,
    /// Primary attack button currently held.
    pub action_held: bool,
    /// Whether a downed enemy is within stomp/kick range (`_DAT_003c83fc != 0`).
    pub has_downed_enemy_nearby: bool,
    /// Whether the player is currently running (`param_2 != 0` in `PlayerRequestAttack` `0x00110530` / `0x005343a0`).
    /// Forces light swing on `WoodenPlank` and `MariaChineseCleaver`.
    pub is_running: bool,
    /// Optional PS2 analog button pressure (`0..=255`) or `R2` trigger pressure (`r2 * 255.0`).
    pub attack_pressure: Option<u8>,
    /// Native zero-latency dedicated Light Attack / Quick Kick pulse (`CombatInputMode::NativeZeroLatency`).
    pub native_light_pressed: bool,
    /// Native zero-latency dedicated Heavy Attack / Two-Footed Stomp pulse (`CombatInputMode::NativeZeroLatency`).
    pub native_heavy_pressed: bool,
    /// Guard/Block button rising-edge trigger this tick (`shPadTrigger` in `PlayerChectGuardSuccess` `0x001101d0`).
    pub guard_pressed: bool,
    /// Guard/Block button currently held (`shPadPress` in `PlayerChectGuardSuccess` `0x001101d0`).
    pub guard_held: bool,
    /// Active battle difficulty (`0` = Beginner, `1` = Easy, `2` = Normal, `3` = Hard;
    /// `DAT_01dbbff4` in `sh2pc.exe` `FUN_005343a0` `0x005343a0` for Hard Steel Pipe running override).
    pub difficulty: u8,
}

/// Desired linear volumes (`Some(vol)` = play/update tracked loop, `None` = `shSdSeStop`)
/// for the three PS2 `voice.afs` continuous weapon SFX streams (`SLUS_202.28`
/// `Chacter/m3_play_efect.c:976-1009`, `Chacter/m3_play.c:2636, 2966`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ContinuousWeaponSfxState {
    /// `0x2b24` (`voice.afs[17]`): Chainsaw start + idle engine loop (`0.7`).
    pub chainsaw_idle_vol: Option<f32>,
    /// `0x2b25` (`voice.afs[16]`): Chainsaw attack rev loop (`0.7`).
    pub chainsaw_attack_vol: Option<f32>,
    /// `0x2b27` (`voice.afs[37]`): Hyper Spray aerosol hiss (`0.5`, tapering below `10.0 s`).
    pub hyper_spray_vol: Option<f32>,
}

/// Player combat state machine and inventory ammunition tracking.
#[derive(Debug, Clone)]
pub struct CombatController {
    /// Equipped weapon.
    pub weapon: WeaponGrip,
    /// Weapon shoulder side (0 = right shoulder, 1 = left shoulder).
    pub shoulder_side: usize,
    /// Current combat action mode.
    pub mode: CombatMode,
    /// Current animation frame within active combat clip (30 Hz frames).
    pub anim_frame: f32,
    /// Total duration/length of current combat animation clip in 30 Hz frames.
    pub clip_length: f32,
    /// Speed of animation playback in PS2 fixed-point scale (2048 = 1.0x / 30fps).
    pub anim_speed: f32,
    /// Whether the current animation clip reached its end.
    pub anim_ended: bool,
    /// Active attack specification being executed.
    pub active_attack: Option<AttackSpec>,
    /// Monotonic counter incremented on every new attack start (`shBattleAttackHitCheckInit`
    /// `0x00123130`, `PlayerCheckAttack` `0x0021c920` L402) so chained `Shot -> Shot` and
    /// `Swing -> Swing` combos always reset hit registration cleanly.
    pub attack_sequence: u32,
    /// Whether the active attack was a heavy strike.
    pub is_heavy_attack: bool,
    /// Whether attack button is currently being charged for tap vs hold choice.
    pub charge_timer: f32,
    /// Whether pending charge choice is a stomp/kick (true) or melee light/heavy (false).
    pub charge_is_stomp: bool,
    /// Buffered attack chain / combo request.
    pub combo_requested: bool,
    /// Whether Handgun / Maria Revolver is already in rapid-chain stance (`DAT_003c840f` in
    /// `PlayerCheckAttack` `0x0021c920` L410–418): first shot uses `ID 1`/`25` (`first_hit_frame = 15`),
    /// follow-up shots while aiming use `ID 2`/`26` (`first_hit_frame = 2`).
    pub handgun_rapid_chained: bool,
    /// Whether the active firearm shot has discharged its round, muzzle flash, and SFX on
    /// `first_hit_frame` (`*(u32 *)(chara + 0x140)` in `shBattleAttackByHumanGunshotTypeA/B` `0x00120cf0`).
    pub shot_discharged: bool,
    /// Cooldown timer (seconds) gating Hyper Spray hiss SFX (`_DAT_003c8374 = 0.7` in
    /// `shBattleAttackByHumanFog` `0x00121a40` L906–909).
    pub hyper_spray_sfx_cooldown: f32,
    /// One-shot per-burst Hyper Spray SFX latch (`*(char *)(chara + 0x184)` in
    /// `SLUS_202.28` `shBattleAttackByHumanFog` `0x00121a40` L828, L905–911): set when
    /// `0x2b27` (`splay_at_48`, 3.5 s) starts and cleared only when the spray burst ends.
    pub hyper_spray_sfx_played: bool,
    /// Last active attack ID (preserved into `CombatMode::Rebound` for `request_next_attack_is_ok`).
    pub last_attack_id: Option<u32>,
    /// Impact-clamped reverse rebound clip active during `CombatMode::Rebound`
    /// (`SLUS_202.28` `Chacter/m3_play.c:2879-2995`).
    pub rebound_clip: Option<AnimationClip>,
    /// Source `sh2_attack_list` ID of the swing that triggered `CombatMode::Rebound`
    /// (`shBattleRequestNextAttackIsOk` `0x001231a0` L1610).
    pub rebound_source_attack_id: Option<u32>,
    /// Rounds currently loaded in firearms `[Handgun, Shotgun, Rifle, MariaRevolver]`.
    pub loaded_rounds: [u32; 4],
    /// Spare inventory rounds `[Handgun, Shotgun, Rifle, MariaRevolver]`.
    pub spare_rounds: [u32; 4],
    /// Frame at which rounds transfer during reload cycle.
    pub reload_transfer_frame: f32,
    /// Whether rounds have transferred during this reload.
    pub reload_transferred: bool,
    /// Remaining Hyper Spray pressurized charge in seconds (`0.0..=20.0`, `_DAT_003c83ec`).
    pub hyper_spray_charge: f32,
    /// Remaining Hyper Spray canister shakes (`0..=200`, `DAT_003c8416` in `0x0021ef50`).
    pub hyper_spray_shakes: u8,
    /// Unlocked Hyper Spray color/power tier (`DAT_0122b319` in `GameSaveSprayPower` `0x00290c20`).
    pub hyper_spray_color: HyperSprayColor,
    /// Persistent Guard/Block latch state (`DAT_003c83b7` / `DAT_01fb80b7`).
    pub guard_state: GuardState,
    /// Rising-edge Guard/Block trigger captured from the most recent [`CombatInputSnapshot`]
    /// (`shPadTrigger` in `PlayerChectGuardSuccess` `0x001101d0`).
    pub last_guard_triggered: bool,
    /// Held Guard/Block state captured from the most recent [`CombatInputSnapshot`]
    /// (`shPadPress` in `PlayerChectGuardSuccess` `0x001101d0`).
    pub last_guard_held: bool,
    /// Player current health (max 100.0 James Normal/Hard, 200.0 Easy; 80.0/160.0 Maria).
    pub health: f32,
    pub max_health: f32,
    /// Gradual health recovery pool from healing items.
    pub health_recovery_pool: f32,
    /// Temporary invulnerability timer after getting hit (seconds).
    pub invulnerability_timer: f32,
    /// Grab struggle counter meter (`_DAT_003c83d0`, in seconds).
    pub struggle_meter: f32,
    /// Low health red cross flashing pulse timer (0.0..1.0).
    pub low_health_pulse: f32,
    pub low_health_pulse_speed: f32,
    /// God mode cheat (blows take no damage).
    pub god_mode: bool,
    /// Muzzle flash duration timer (seconds).
    pub muzzle_flash_timer: f32,
    /// Enable Hold-To-Stomp (Enhanced Edition option).
    pub enable_hold_to_stomp: bool,
    /// Enable Swap-Light-Heavy-Attack (Enhanced Edition option).
    pub enable_swap_light_heavy: bool,
    /// Active melee/stomp dispatch mode (`Ps2Pressure`, `Sh2eeTapHold`, `NativeZeroLatency`) (`SH2-83`).
    pub combat_input_mode: CombatInputMode,
    /// Normalized `R2` trigger threshold (`0.0..=1.0`, default `193.0 / 255.0`) (`SH2-83`).
    pub r2_heavy_pressure_threshold: f32,
    /// Last audio cue emitted by combat state machine.
    pub pending_sfx: Option<u32>,
    /// Shotgun ray pellets count (`10` in `shBattleAttackByHumanGunshotTypeB` `0x00120f30`).
    pub shotgun_pellets: u32,
}

impl Default for CombatController {
    fn default() -> Self {
        Self::new(false, false)
    }
}

impl CombatController {
    /// Create new combat controller.
    /// `is_easy_diff`: whether action difficulty is Beginner or Easy.
    /// `is_maria`: whether active player is Maria.
    pub fn new(is_easy_diff: bool, is_maria: bool) -> Self {
        let max_hp = if is_maria {
            if is_easy_diff {
                160.0
            } else {
                80.0
            }
        } else if is_easy_diff {
            200.0
        } else {
            100.0
        };

        Self {
            weapon: if is_maria {
                WeaponGrip::MariaChineseCleaver
            } else {
                WeaponGrip::WoodenPlank
            },
            shoulder_side: 0,
            mode: CombatMode::Free,
            anim_frame: 0.0,
            clip_length: 30.0,
            anim_speed: 2048.0,
            anim_ended: false,
            active_attack: None,
            attack_sequence: 0,
            is_heavy_attack: false,
            charge_timer: -1.0,
            charge_is_stomp: false,
            combo_requested: false,
            handgun_rapid_chained: false,
            shot_discharged: false,
            hyper_spray_sfx_cooldown: 0.0,
            hyper_spray_sfx_played: false,
            last_attack_id: None,
            rebound_clip: None,
            rebound_source_attack_id: None,
            loaded_rounds: [10, 6, 4, 10],
            spare_rounds: [30, 18, 12, 30],
            reload_transfer_frame: 21.0,
            reload_transferred: false,
            hyper_spray_charge: HYPER_SPRAY_MAX_CHARGE_SECS,
            hyper_spray_shakes: HYPER_SPRAY_INITIAL_SHAKES,
            hyper_spray_color: HyperSprayColor::White,
            guard_state: GuardState::default(),
            last_guard_triggered: false,
            last_guard_held: false,
            health: max_hp,
            max_health: max_hp,
            health_recovery_pool: 0.0,
            invulnerability_timer: 0.0,
            struggle_meter: 0.0,
            low_health_pulse: 1.0,
            low_health_pulse_speed: -0.03,
            god_mode: false,
            muzzle_flash_timer: 0.0,
            enable_hold_to_stomp: true,
            enable_swap_light_heavy: true,
            combat_input_mode: CombatInputMode::Sh2eeTapHold,
            r2_heavy_pressure_threshold: PS2_HEAVY_PRESSURE_THRESHOLD_NORM,
            pending_sfx: None,
            shotgun_pellets: SHOTGUN_PELLET_COUNT as u32,
        }
    }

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
    fn apply_clip_timing(&mut self) {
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

    /// Advance gradual health recovery from first aid / health drinks (`recover_update`).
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

    /// Apply 10% Guard chip damage when `PlayerChectGuardSuccess` succeeds
    /// (`SLUS_202.28` `Chacter/m3_play.c:1440-1448`: `hp -= incoming * 0.1`, sets guard-recoil
    /// flag `0x200000` without entering full `CombatMode::Hurt` unless fatal).
    pub fn apply_guard_chip_damage(&mut self, chip_ap: f32) {
        if self.god_mode
            || self.invulnerability_timer > 0.0
            || self.mode == CombatMode::Dead
            || self.mode == CombatMode::Dying
        {
            return;
        }
        self.health = (self.health - chip_ap).max(0.0);
        self.invulnerability_timer = 1.0;
        if self.health <= 0.0 {
            self.clear_active_combat_action();
            self.mode = CombatMode::Dying;
            self.anim_frame = 0.0;
            self.anim_ended = false;
            self.apply_clip_timing();
            self.pending_sfx = Some(11024);
        }
    }

    /// Enforce Pyramid Head Great Knife overhead chop instant-kill (`shBattleDamageRevise`
    /// `SLUS_202.28` `0x001205a0` / `sh2pc.exe` `0x005434a0`: writes `0xbf800000` = `-1.0f` to
    /// player HP on retail attack `51` / proto `0x2d`).
    pub fn apply_instant_kill(&mut self) {
        if self.god_mode || self.mode == CombatMode::Dead || self.mode == CombatMode::Dying {
            return;
        }
        self.clear_active_combat_action();
        self.health = -1.0;
        self.mode = CombatMode::Dying;
        self.anim_frame = 0.0;
        self.anim_ended = false;
        self.apply_clip_timing();
        self.pending_sfx = Some(11024);
    }

    /// Player receives unguarded enemy attack damage (`PlayerCheckDamage`, `SLUS_202.28` `0x00108560`,
    /// `Chacter/m3_play.c:1449-1467` & `Chacter/m3_play_2d.c:1359-1368`).
    ///
    /// On PS2, any unguarded nonzero enemy damage (including Lying Figure `0x24` acid spray) sets
    /// `0x2000000` -> `lower_st_set(0x19)` (`CombatMode::Hurt`) unless fatal (`Dying`).
    pub fn apply_damage(&mut self, ap: f32, _is_fog_spray: bool) {
        if self.god_mode
            || self.invulnerability_timer > 0.0
            || self.mode == CombatMode::Dead
            || self.mode == CombatMode::Dying
        {
            return;
        }

        self.health = (self.health - ap).max(0.0);
        self.invulnerability_timer = 1.0;

        if self.health <= 0.0 {
            self.clear_active_combat_action();
            self.mode = CombatMode::Dying;
            self.anim_frame = 0.0;
            self.anim_ended = false;
            self.apply_clip_timing();
            self.pending_sfx = Some(11024);
            return;
        }

        self.clear_active_combat_action();
        self.mode = CombatMode::Hurt;
        self.anim_frame = 0.0;
        self.anim_ended = false;
        self.apply_clip_timing();
        self.pending_sfx = Some(11020 + (self.health as u32 % 4));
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

    /// Process struggle escape input during grab (`PlayerCheckHuggingButton`, `SLUS_202.28` `0x0021c360`).
    ///
    /// Authentic 1:1 behavior: each triggered button/stick input subtracts `dt` (`shGetDT()`) from
    /// `struggle_meter`. There is **zero** passive decay when `button_press_count == 0`.
    pub fn process_struggle_inputs(
        &mut self,
        button_press_count: u32,
        dt: f32,
        _is_beginner: bool,
    ) {
        if self.mode != CombatMode::Held {
            return;
        }

        if button_press_count > 0 {
            let drain_from_presses = (button_press_count as f32) * dt;
            self.struggle_meter = (self.struggle_meter - drain_from_presses).max(0.0);
        }

        if self.struggle_meter <= 0.0 {
            self.mode = CombatMode::Hurt;
            self.invulnerability_timer = 1.0;
            self.anim_frame = 0.0;
            self.clip_length = 18.0;
        }
    }

    /// Synchronizes combat input mode, tap/hold toggles, and `R2` threshold from [`ControlOptions`] (`SH2-83`).
    pub fn apply_control_options(&mut self, opts: &ControlOptions) {
        self.combat_input_mode = opts.combat_input_mode;
        self.r2_heavy_pressure_threshold = opts.r2_heavy_pressure_threshold.clamp(0.05, 1.0);
        match opts.combat_input_mode {
            CombatInputMode::Ps2Pressure => {
                self.enable_hold_to_stomp = false;
                self.enable_swap_light_heavy = false;
            }
            CombatInputMode::Sh2eeTapHold | CombatInputMode::NativeZeroLatency => {
                self.enable_hold_to_stomp = true;
                self.enable_swap_light_heavy = true;
            }
        }
    }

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

                if ready_held {
                    if self.weapon == WeaponGrip::None {
                        self.mode = CombatMode::Ready;
                    } else {
                        self.mode = CombatMode::Raise;
                        self.anim_frame = 0.0;
                        self.anim_ended = false;
                        self.apply_clip_timing();
                    }
                }
            }
            CombatMode::Raise => {
                if !ready_held {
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
                if !ready_held {
                    self.charge_timer = -1.0;
                    self.handgun_rapid_chained = false;
                    if self.weapon == WeaponGrip::None {
                        self.mode = CombatMode::Free;
                    } else {
                        self.mode = CombatMode::Lower;
                        self.anim_frame = 0.0;
                        self.anim_ended = false;
                        self.apply_clip_timing();
                    }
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
                            self.muzzle_flash_timer = 0.06;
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
                if self.anim_ended {
                    self.active_attack = None;
                    self.mode = if ready_held {
                        CombatMode::Ready
                    } else {
                        CombatMode::Free
                    };
                }
            }
            CombatMode::Lower | CombatMode::Hurt => {
                if self.anim_ended {
                    self.clear_active_combat_action();
                    self.mode = CombatMode::Free;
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
        self.is_heavy_attack = false;
        self.active_attack = Some(ATK_PIPE_LUNGE);
        self.apply_clip_timing();
        self.pending_sfx = Some(SE_PIPE_OR_FINISH);
    }

    fn start_stomp(&mut self, is_stomp: bool) {
        let kick_idx = self.weapon.kick_type();
        self.mode = CombatMode::Stomp;
        self.attack_sequence = self.attack_sequence.wrapping_add(1);
        self.anim_frame = 0.0;
        self.anim_ended = false;
        self.combo_requested = false;
        self.handgun_rapid_chained = false;
        self.is_heavy_attack = is_stomp;

        if is_stomp {
            self.active_attack = Some(ATK_STOMPS[kick_idx]);
        } else {
            self.active_attack = Some(ATK_KICKS[kick_idx]);
        }
        self.apply_clip_timing();
        self.pending_sfx = Some(SE_PIPE_OR_FINISH);
    }

    fn start_melee_attack(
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
                self.pending_sfx = Some(SE_CHAINSAW_ATTACK);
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

    fn start_hyper_spray(&mut self, is_sustained: bool) {
        self.mode = CombatMode::Shot;
        self.attack_sequence = self.attack_sequence.wrapping_add(1);
        self.anim_frame = 0.0;
        self.anim_ended = false;
        self.combo_requested = false;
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

    fn start_firearm_shot(&mut self) {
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

    fn start_reload(&mut self) {
        self.mode = CombatMode::Reload;
        self.anim_frame = 0.0;
        self.anim_ended = false;
        self.combo_requested = false;
        self.handgun_rapid_chained = false;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fog_spray_flinches_player_1_to_1_per_player_check_damage() {
        let mut ctrl = CombatController::new(false, false);
        ctrl.weapon = WeaponGrip::WoodenPlank;
        ctrl.mode = CombatMode::Swing;
        ctrl.active_attack = Some(ATK_PLANK_LIGHT);
        let initial_hp = ctrl.health;

        ctrl.apply_damage(10.0, true);
        assert_eq!(ctrl.mode, CombatMode::Hurt);
        assert!(ctrl.active_attack.is_none());
        assert!((ctrl.health - (initial_hp - 10.0)).abs() < 1e-4);
        assert!(ctrl.pending_sfx.is_some());
    }
}
