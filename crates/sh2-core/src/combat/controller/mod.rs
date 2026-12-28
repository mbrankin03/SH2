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
    ATK_PLANK_HEAVY, ATK_PLANK_LIGHT, ATK_SHOTGUN, ATK_STOMPS, QUICK_KICK_SFX_FRAME,
    SE_CHAINSAW_ATTACK_REV, SE_FIREARM_RELOAD, SE_HANDGUN_SHOT, SE_HYPER_SPRAY_SHOT,
    SE_KICK_STOMP_GRUNT, SE_KICK_STOMP_GRUNT_VOLUME, SE_MELEE_SWISH, SE_RIFLE_SHOT,
    SE_SHOTGUN_SHOT, TWO_FOOTED_STOMP_SFX_FRAME,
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

mod attacks;
mod damage;
pub use damage::{HurtRecoilState, FIRE_WALL_RECOIL_DURATION_SECS, FIRE_WALL_RECOIL_SPEED_MM_S};
mod input;
mod weapons;

pub use damage::{GUARD_RECOIL_INVULN_SECS, PLAYER_POST_HURT_INVULN_SECS};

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
    /// Whether the active playable character is Maria (`chr_id == 0x10e`, *Born from a Wish*)
    /// rather than James (`chr_id == 0x100`, `sh2pc.exe` `FUN_0052f670` `0x0052f9ca`).
    pub is_maria: bool,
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
    /// Active smooth recoil velocity state for `CombatMode::Hurt` (`FUN_005594b0` `0x005594b0`).
    pub hurt_recoil: Option<damage::HurtRecoilState>,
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
    /// True once [`SE_KICK_STOMP_GRUNT`] (`0x2b0d`) has fired during the active `CombatMode::Stomp`.
    pub stomp_sfx_fired: bool,
    /// Last vocal/action audio cue emitted by combat state machine (`uVar6` in `PlayerCheckSoundUpper`).
    pub pending_sfx: Option<u32>,
    /// Optional explicit playback volume accompanying [`Self::pending_sfx`] (e.g. `0.9` for `0x2b0d`).
    pub pending_sfx_volume: Option<f32>,
    /// Secondary strike impact audio cue emitted simultaneously with [`Self::pending_sfx`] on
    /// enemy-on-James damage or Guard recoil (`uVar2` in `SLUS_202.28` `PlayerCheckSoundUpper`
    /// `0x00284fd0:575-626` / `sh2pc.exe` `FUN_0054a1d0` `0x0054a1d0:6378-6427`).
    pub pending_impact_sfx: Option<u32>,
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
            is_maria,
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
            hurt_recoil: None,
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
            stomp_sfx_fired: false,
            pending_sfx: None,
            pending_sfx_volume: None,
            pending_impact_sfx: None,
            shotgun_pellets: SHOTGUN_PELLET_COUNT as u32,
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
