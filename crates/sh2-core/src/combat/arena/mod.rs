//! Combat arena orchestration wiring `CombatController`, unified `AiSubsystem`,
//! hitboxes, `shBattleAttackByEnemy*` dispatchers, auto-aim/LOS stomp targeting, and grapples.
//!
//! # Ground Truth & Binary References
//! - **`shBattleExecAttackQueue` (`SLUS_202.28` `0x00123760` / `sh2pc.exe` `0x00544f90`):**
//!   Dispatches player attacks (`GunshotTypeA`, `GunshotTypeB` 10-pellet 3D cone, `HumanFog`
//!   5-ray cone, `HumanFight` swept blade quad, `HumanFinish` stomp/kick) and enemy attacks
//!   (`shBattleAttackByEnemy{Slash,Strike,Fog,Hug,Needle,Shot}` `0x00122310..0x00122eb0`).
//! - **`enExecTask` (`SLUS_202.28` `0x001413f0`):** All enemy state machines, stats, hitback,
//!   sensory perception, sleep culling, and tribe alerts execute inside [`AiSubsystem`].
//! - **`shBattleGetTargetEnemy` (`0x00124390`), `shBattleChangeTargetEnemy` (`0x001244d0`),
//!   `shBattleGetNearDeadlyTargetEnemy` (`0x00124800`, `600.0` mm LOS-gated stomp).**

use super::attack_list::{
    get_attack_spec, AttackDispatchKind, AttackSpec, EnemyHitSoundQueue, WeaponGrip,
    SE_CHAINSAW_WALL_HIT, SE_GREAT_KNIFE_WALL_HIT, SE_PIPE_WALL_HIT, SE_PLANK_WALL_HIT,
};
use super::controller::{CombatController, CombatMode};
use super::debug_hitboxes::{
    push_debug_segment, tick_debug_segments, CombatDebugSegment, CombatDebugSegmentKind,
    COMBAT_DEBUG_SEGMENT_CAPACITY,
};
use super::enemy_attack::{dispatch_enemy_attack_with_radius, EnemyAttackGuardInput};
use super::grapple::GrappleSession;
use super::hitboxes::{
    generate_hyper_spray_rays, generate_shotgun_cone_rays, hyper_spray_effective_range, CombatRng,
};
use super::targeting::{
    aim_turn_toward_target, cycle_auto_aim_target, find_near_deadly_target, select_auto_aim_target,
    TargetCandidate, STOMP_TARGET_MAX_DIST_MM,
};
use super::weapon_ray::{
    generate_sword_sweep_rays, james_foot_ray, james_weapon_end_ray, james_weapon_start_ray,
    PlayerCombatBonePose,
};
use crate::ai::creatures::lying_figure::ScuState;
use crate::ai::creatures::EnemySpecies;
use crate::ai::{ActiveEnemy, AiSubsystem};
use crate::collision::{CollisionWorld, EyeRayMode};
use glam::Vec3;

mod hit_dispatch;
mod hit_resolution;
mod separation;
mod targeting;
mod tick;

/// Queued weapon-hit impact emitted whenever a player hit passes `enCheckDamage`
/// (`shBattleGetResult` `SLUS_202.28` `0x001233a0:1671`, `fStack_8 > 0.0`) so both HP-draining
/// bosses and endurance-only roaming Pyramid Head (`enREDSetDamage` `0x0015f480`) trigger
/// `shBattleSetSoundDamage` (`0x001207c0` / `sh2pc.exe` `FUN_005435c0` `0x005435c0`),
/// blood splashes, and wall-spark suppression.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerHitImpactEvent {
    /// Index in `CombatArena::ai.enemies`.
    pub enemy_idx: usize,
    /// Species of the struck enemy (`0x200..=0x20f`).
    pub species: EnemySpecies,
    /// Active weapon grip that struck the enemy.
    pub weapon: WeaponGrip,
    /// Whether the enemy was already dead before this hit landed.
    pub enemy_was_dead: bool,
    /// World-space impact position in PS2 mm.
    pub hit_pos_mm: Vec3,
    /// World-space horizontal ray direction `[dx, dz]`.
    pub hit_dir_xz: [f32; 2],
    /// Whether the strike was a firearm hit (`0.1 s` delayed `enSoundSetQueue` `0x00146d30`).
    pub is_firearm: bool,
}

/// Complete combat arena controller managing player, unified [`AiSubsystem`], hit resolution,
/// enemy attack dispatch, targeting, and grapples.
#[derive(Debug, Clone)]
pub struct CombatArena {
    pub player: CombatController,
    /// Unified AI subsystem owning all active enemy actors (`enExecTask` `0x001413f0`).
    pub ai: AiSubsystem,
    pub player_position: Vec3,
    pub player_yaw: f32,
    /// Persistent post-freefall pushback clamp counter (`chara + 0x104` / `sh2pc +0xf0`)
    /// threaded through `clCollectCharaALL` (`0x00132e20`) -> `clMakeWallHitCollectVector`
    /// (`0x001341a0` / `0x005254f0`).
    pub player_post_flag_timer: i32,
    pub attack_hit_registered: bool,
    /// Last `CombatController::attack_sequence` observed by [`Self::step_active_attack_hits`]
    /// so chained `Shot -> Shot` and `Swing -> Swing` attacks reset hit registration cleanly
    /// (`shBattleAttackHitCheckInit` `0x00123130`).
    last_attack_sequence: u32,
    /// Last 30 Hz animation frame evaluated for multi-hit attacks (Great Knife, Chainsaw, Cleaver).
    pub last_multi_hit_frame: Option<u8>,
    /// Previous frame melee weapon tip in world mm (`chara + 0x150` / `sh2pc +0x128` in `0x00121370`).
    pub prev_blade_tip: Option<Vec3>,
    /// Evaluated world-space weapon & foot bone transforms from `sh2-app`'s skeletal skinning pass
    /// (`shGetJamesWeaponPos` `0x00120220`, `shGetJamesFootPos` `0x00110b60`).
    pub player_bone_pose: PlayerCombatBonePose,
    /// Optional 3D unit aim direction override (including vertical pitch) used in modern OTS/FPS
    /// free-aim camera modes. When `None`, horizontal `player_yaw` (or bone direction) is used.
    pub aim_dir_override: Option<Vec3>,
    /// When `true` (modern OTS/FPS free-aim camera), PS2 auto-aim target lock & turning are disabled.
    pub free_aim_mode: bool,
    /// Deterministic PRNG for 3D cone Shotgun pellet spread (`0x00120f30`).
    pub rng: CombatRng,
    /// Currently locked auto-aim target index (`_DAT_003c83c4` in `PlayerGetTarget` `0x0010ffa0`).
    pub locked_target_idx: Option<usize>,
    /// Index of enemy currently holding James in a grapple lock (`0x533d00` / `0x4b7160`).
    pub grappling_enemy_idx: Option<usize>,
    /// Modular authentic PS2/PC grapple session state machine.
    pub grapple_session: Option<GrappleSession>,
    /// Pending spatialized enemy SFX events emitted by `AiSubsystem` (`enSoundCall` /
    /// `enSoundCall3D` / `SeCallPosChange` / `enSoundStop`) and `shBattleAttackByEnemy*`
    /// (`0x00122310..0x00122eb0`).
    pub pending_enemy_sfx: Vec<crate::ai::EnemySfxEvent>,
    /// Fixed 8-slot delayed firearm hit impact SFX queue (`enSoundSetQueue` `0x00146d30` /
    /// `sh2pc.exe` `0x004a82b0`, `0.1 s` delay so gunshots do not mask hit impact audio).
    pub delayed_hit_sfx_queue: EnemyHitSoundQueue,
    /// Explicit per-tick player firearm hit impacts consumed by `sh2-app` `combat_step.rs`
    /// (`shBattleGetResult` `0x001233a0` -> `shBattleSetSoundDamage` `0x001207c0`).
    pub pending_player_hit_impacts: Vec<PlayerHitImpactEvent>,
    /// Pending hitback impulses against Stage 37 (`ps193`) hanging meat carcasses
    /// `(meat_idx, dir_xz, impulse_sp, is_firearm)` drained each tick into
    /// `StageModelManager::apply_eddie_meat_impulse` and `SE_EDDIE_MEAT_HIT` (`0x4720`).
    pub pending_meat_impulses: Vec<(usize, [f32; 2], f32, bool)>,
    /// Heavy controller rumble triggered when a melee weapon strikes a solid wall on ANY difficulty
    /// (`SLUS_202.28` `shBattleGetResult` `0x001233a0`, `sh_character_battle.c:1687`: `DAT_003c8379 = 4`;
    /// `sh2pc.exe` `FUN_00544f90` `0x00544f90`, `sh2pc_00540000.c:3621`: `DAT_01fb8079 = 4`).
    pub wall_hit_rumble_pending: bool,
    /// True when the active melee wall strike hit an interactive/breakable event wall
    /// (`SLUS_202.28` `shBattleEventWallHitCheck` `0x00123a50` / `sh2pc.exe` `FUN_00545380`
    /// `0x00545380`: `*(short *)(hit_plane + 2) != 0`), enabling rebound + clank SFX on
    /// Beginner/Easy/Normal in retail PC (`sh2pc_00530000.c:2455,2475,2509`).
    pub event_wall_hit_active: bool,
    /// Live Pocket Radio power state (`DAT_011268ff` in `RadioNoise` `0x001ab300`), forwarded
    /// into [`AiSubsystem::update_filtered_with_collision`] / [`AiSubsystem::update_filtered`] (`SH2-167`).
    pub radio_enabled: bool,
    /// Live flashlight power state (`enCheckPlayerLight` `0x00142d80`), forwarded into
    /// [`AiSubsystem::update_filtered_with_collision`] / [`AiSubsystem::update_filtered`].
    /// Defaults to `true` for standalone Combat Arena compatibility; synced from
    /// `sim_core.scenario.flashlight_on` during campaign/exploration.
    pub flashlight_on: bool,
    /// Active room code (e.g. `"ap22"`, `"hp101"`) used by `sh2gfw_Check_CharaDarkOrBright`
    /// (`SLUS_202.28` `0x0012f6d0`) inside combat auto-aim targeting so enemies standing under
    /// bright static indoor lamps remain bright even when James's flashlight is OFF.
    pub active_room_code: String,
    /// Whether the player owns the Flashlight item (controls `AP_DrawEnvData[3]` Room 205
    /// fake spotlight suppression in `is_position_lit_by_room_lights`).
    pub has_flashlight_item: bool,
    /// Reusable scratch buffer for `HumanFog` 5-ray deduplication (zero heap allocation per tick).
    scratch_spray_hit_mask: Vec<bool>,
    /// Reusable scratch buffer for auto-aim target candidates (zero heap allocation per tick).
    scratch_target_candidates: Vec<TargetCandidate>,
    /// Active decaying 3D combat hit/miss/enemy attack segments for the `F2` debug hitbox overlay
    /// (`SLPM_123.45` `clDbgDrawHitPolygon` `0x00143440`).
    pub debug_hit_segments: Vec<CombatDebugSegment>,
}

impl Default for CombatArena {
    fn default() -> Self {
        Self::new()
    }
}

impl CombatArena {
    /// Initialize a combat test arena with all monsters and bosses spawned into [`AiSubsystem`]
    /// using authentic `SLUS_202.28` / `sh2pc.exe` stats and `enSetSize` collision radii.
    pub fn new() -> Self {
        let player = CombatController::new(false, false);
        let mut ai = AiSubsystem::default();

        // Section 1: Front Entry Courtyard (Z ~ 1500)
        ai.spawn_enemy(
            EnemySpecies::LyingFigure,
            1,
            Vec3::new(0.0, 0.0, 1500.0),
            0.0,
        );
        ai.spawn_enemy(
            EnemySpecies::Mannequin,
            2,
            Vec3::new(2200.0, 0.0, 1500.0),
            0.0,
        );
        ai.spawn_enemy(
            EnemySpecies::Creeper,
            8,
            Vec3::new(-2200.0, 0.0, 1500.0),
            0.0,
        );
        // Section 2: Middle Gallery & Grate Chambers (Z ~ 3600)
        ai.spawn_enemy(EnemySpecies::Nurse, 3, Vec3::new(-3000.0, 0.0, 3600.0), 0.0);
        ai.spawn_enemy(EnemySpecies::Mandarin, 7, Vec3::new(0.0, 0.0, 3600.0), 0.0);
        ai.spawn_enemy(
            EnemySpecies::FleshLips,
            6,
            Vec3::new(3000.0, 0.0, 3600.0),
            0.0,
        );
        // Section 3: Deep Boss Sanctuary (Z ~ 5800)
        ai.spawn_enemy(
            EnemySpecies::AbstractDaddy,
            5,
            Vec3::new(-2600.0, 0.0, 5800.0),
            0.0,
        );
        ai.spawn_enemy(
            EnemySpecies::PyramidHead,
            4,
            Vec3::new(0.0, 0.0, 5800.0),
            0.0,
        );
        ai.spawn_enemy(
            EnemySpecies::MaryBoss,
            9,
            Vec3::new(2600.0, 0.0, 5800.0),
            0.0,
        );

        Self {
            player,
            ai,
            player_position: Vec3::ZERO,
            player_yaw: 0.0,
            player_post_flag_timer: 0,
            attack_hit_registered: false,
            last_attack_sequence: 0,
            last_multi_hit_frame: None,
            prev_blade_tip: None,
            player_bone_pose: PlayerCombatBonePose::default(),
            aim_dir_override: None,
            free_aim_mode: false,
            rng: CombatRng::default(),
            locked_target_idx: None,
            grappling_enemy_idx: None,
            grapple_session: None,
            pending_enemy_sfx: Vec::with_capacity(64),
            delayed_hit_sfx_queue: EnemyHitSoundQueue::new(),
            pending_player_hit_impacts: Vec::new(),
            pending_meat_impulses: Vec::new(),
            wall_hit_rumble_pending: false,
            event_wall_hit_active: false,
            radio_enabled: true,
            flashlight_on: true,
            active_room_code: String::new(),
            has_flashlight_item: false,
            scratch_spray_hit_mask: Vec::with_capacity(32),
            scratch_target_candidates: Vec::with_capacity(32),
            debug_hit_segments: Vec::with_capacity(COMBAT_DEBUG_SEGMENT_CAPACITY),
        }
    }

    /// Resets live player combat/grapple/targeting/enemy state for a fresh campaign session or
    /// save-slot hydration (`SH2-226`).
    ///
    /// Restores player HP/max HP from the authoritative [`crate::scenario::ScenarioState`]
    /// snapshot (guarding corrupt/0-HP saves to `max_hp`), forces [`CombatMode::Free`], resets
    /// weapon/guard/spray/recovery/grapple timers, and clears active AI enemies so the stage
    /// loader respawns them cleanly.
    pub fn reset_for_session(&mut self, hp: f32, max_hp: f32, weapon: WeaponGrip) {
        let clamped_max = if max_hp.is_finite() && max_hp > 0.0 {
            max_hp
        } else {
            100.0
        };
        let clamped_hp = if hp.is_finite() && hp > 0.0 {
            hp.clamp(0.0, clamped_max)
        } else {
            clamped_max
        };
        self.player.clear_active_combat_action();
        self.player.weapon = weapon;
        self.player.shoulder_side = 0;
        self.player.max_health = clamped_max;
        self.player.health = clamped_hp;
        self.player.health_recovery_pool = 0.0;
        self.player.mode = CombatMode::Free;
        self.player.anim_frame = 0.0;
        self.player.anim_ended = false;
        self.player.charge_timer = -1.0;
        self.player.charge_is_stomp = false;
        self.player.combo_requested = false;
        self.player.handgun_rapid_chained = false;
        self.player.shot_discharged = false;
        self.player.hyper_spray_sfx_cooldown = 0.0;
        self.player.hyper_spray_sfx_played = false;
        self.player.hyper_spray_charge = super::HYPER_SPRAY_MAX_CHARGE_SECS;
        self.player.hyper_spray_shakes = super::HYPER_SPRAY_INITIAL_SHAKES;
        self.player.guard_state = super::targeting::GuardState::default();
        self.player.last_guard_triggered = false;
        self.player.last_guard_held = false;
        self.player.invulnerability_timer = 0.0;
        self.player.struggle_meter = 0.0;
        self.player.low_health_pulse = 1.0;
        self.player.muzzle_flash_timer = 0.0;
        self.player.pending_sfx = None;
        self.player.pending_impact_sfx = None;
        self.player.hurt_recoil = None;
        self.player.rebound_clip = None;
        self.player.rebound_source_attack_id = None;
        self.prev_blade_tip = None;
        self.player_post_flag_timer = 0;
        self.attack_hit_registered = false;
        self.last_multi_hit_frame = None;
        self.aim_dir_override = None;
        self.locked_target_idx = None;
        self.grappling_enemy_idx = None;
        self.grapple_session = None;
        self.pending_enemy_sfx.clear();
        self.delayed_hit_sfx_queue.clear();
        self.pending_player_hit_impacts.clear();
        self.pending_meat_impulses.clear();
        self.wall_hit_rumble_pending = false;
        self.event_wall_hit_active = false;
        self.ai.enemies.clear();
    }

    /// Query the authentic animation clip James should play if currently grappled.
    #[inline]
    pub fn active_grapple_player_clip(&self) -> Option<crate::animation::AnimationClip> {
        self.grapple_session
            .as_ref()
            .map(|s| s.active_player_clip())
    }

    /// Query the stage ANM overlay relative path James should sample from if currently grappled.
    #[inline]
    pub fn active_grapple_james_anm_overlay(&self) -> Option<&'static str> {
        self.grapple_session
            .as_ref()
            .and_then(|s| s.spec.james_anm_overlay)
    }

    /// Register button mashing or stick flicks to accelerate breakout (30 Hz legacy helper).
    #[inline]
    pub fn register_grapple_struggle_input(&mut self, button_presses: u32) {
        self.register_grapple_struggle_input_dt(button_presses, 1.0 / 30.0, false);
    }

    /// Register struggle inputs using explicit frame `dt` (`shGetDT()`, `SLUS_202.28` `0x0021c360`)
    /// and retail PC Beginner auto-drain (`sh2pc.exe` `FUN_00556970` `0x00556970`).
    #[inline]
    pub fn register_grapple_struggle_input_dt(
        &mut self,
        button_presses: u32,
        dt: f32,
        is_beginner: bool,
    ) {
        if let Some(session) = &mut self.grapple_session {
            session.register_struggle_input_with_difficulty(button_presses, dt, is_beginner);
            self.player.struggle_meter = session.struggle_gauge;
        }
    }

    /// Check if a specific enemy can initiate an authentic grapple attack on James.
    pub fn check_enemy_grapple_initiation(&mut self, enemy_idx: usize) -> bool {
        let is_god_mode = self.player.god_mode;
        let is_dying_or_dead =
            self.player.mode == CombatMode::Dead || self.player.mode == CombatMode::Dying;
        if is_god_mode || is_dying_or_dead || self.grapple_session.is_some() {
            return false;
        }

        let diff_idx = self.ai.difficulty.as_index();
        if let Some(enemy) = self.ai.enemies.get_mut(enemy_idx) {
            let player_p = self.player_position;
            if let Some(session) = GrappleSession::try_initiate(
                enemy_idx,
                enemy,
                &mut self.player,
                player_p,
                &mut self.player_yaw,
                diff_idx,
            ) {
                self.grappling_enemy_idx = Some(enemy_idx);
                self.grapple_session = Some(session);
                return true;
            }
        }
        false
    }

    /// Initiate a grapple session directly from a connected grab Strike/Hug hit
    /// (`PlayerCheckDamage` `SLUS_202.28` `0x00108560`, `m3_play.c:5011-5025`).
    pub fn initiate_grapple_from_hit(&mut self, enemy_idx: usize) -> bool {
        let is_god_mode = self.player.god_mode;
        let is_dying_or_dead =
            self.player.mode == CombatMode::Dead || self.player.mode == CombatMode::Dying;
        if is_god_mode || is_dying_or_dead || self.grapple_session.is_some() {
            return false;
        }

        let diff_idx = self.ai.difficulty.as_index();
        if let Some(enemy) = self.ai.enemies.get_mut(enemy_idx) {
            let player_p = self.player_position;
            if let Some(session) = GrappleSession::initiate_from_hit(
                enemy_idx,
                enemy,
                &mut self.player,
                player_p,
                &mut self.player_yaw,
                diff_idx,
            ) {
                self.grappling_enemy_idx = Some(enemy_idx);
                self.grapple_session = Some(session);
                return true;
            }
        }
        false
    }

    /// Advance active grapple session lifecycle and pull James into `PlayerCheckHuggedPos`
    /// clamped against `.cld` walls (`sh2pc_00550000.c:5004-5033`, `PlayerSetHeight` `0x00107aa0`).
    pub fn process_grapple_lifecycle(&mut self, collision: Option<&CollisionWorld>, dt: f32) {
        if let Some(session) = &mut self.grapple_session {
            session.update_with_player_transform_and_collision(
                dt,
                &mut self.player,
                &mut self.ai.enemies,
                &mut self.player_position,
                &mut self.player_yaw,
                collision,
            );
            self.grappling_enemy_idx = Some(session.enemy_idx);
            if session.is_finished() {
                self.grapple_session = None;
                self.grappling_enemy_idx = None;
            }
        } else {
            self.grappling_enemy_idx = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::CombatInputSnapshot;

    #[test]
    fn test_sh2_167_combat_arena_radio_enabled_gates_radio_evaluation() {
        let mut arena = CombatArena::new();
        arena.player_position = Vec3::new(0.0, 0.0, 1000.0);
        arena.radio_enabled = false;

        for _ in 0..120 {
            arena.tick_with_collision_input(CombatInputSnapshot::default(), None, 1.0 / 60.0);
        }
        assert!(
            !arena.ai.radio_output.is_active,
            "radio_enabled = false must suppress RadioNoise evaluation during tick_with_collision_input"
        );
        assert_eq!(arena.ai.radio_output.volume, 0.0);

        arena.radio_enabled = true;
        for _ in 0..120 {
            arena.tick_with_collision_input(CombatInputSnapshot::default(), None, 1.0 / 60.0);
        }
        assert!(arena.ai.radio_output.is_active);
        assert!(arena.ai.radio_output.volume > 0.0);
    }
}
