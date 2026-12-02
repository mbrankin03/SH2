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
    get_attack_spec, AttackDispatchKind, AttackSpec, WeaponGrip, SE_CHAINSAW_WALL_HIT,
    SE_GREAT_KNIFE_WALL_HIT, SE_PIPE_WALL_HIT, SE_PLANK_WALL_HIT,
};
use super::controller::{CombatController, CombatMode};
use super::debug_hitboxes::{
    push_debug_segment, tick_debug_segments, CombatDebugSegment, CombatDebugSegmentKind,
    COMBAT_DEBUG_SEGMENT_CAPACITY,
};
use super::enemy_attack::{dispatch_enemy_attack_ex, EnemyAttackGuardInput};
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

/// Complete combat arena controller managing player, unified [`AiSubsystem`], hit resolution,
/// enemy attack dispatch, targeting, and grapples.
#[derive(Debug, Clone)]
pub struct CombatArena {
    pub player: CombatController,
    /// Unified AI subsystem owning all active enemy actors (`enExecTask` `0x001413f0`).
    pub ai: AiSubsystem,
    pub player_position: Vec3,
    pub player_yaw: f32,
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
    /// Pending enemy attack SFX ID emitted by `shBattleAttackByEnemy*` (`0x00122310..0x00122eb0`).
    pub pending_enemy_sfx: Option<u32>,
    /// Live Pocket Radio power state (`DAT_011268ff` in `RadioNoise` `0x001ab300`), forwarded
    /// into [`AiSubsystem::update_filtered_with_collision`] / [`AiSubsystem::update_filtered`] (`SH2-167`).
    pub radio_enabled: bool,
    /// Live flashlight power state (`enCheckPlayerLight` `0x00142d80`), forwarded into
    /// [`AiSubsystem::update_filtered_with_collision`] / [`AiSubsystem::update_filtered`].
    /// Defaults to `true` for standalone Combat Arena compatibility; synced from
    /// `sim_core.scenario.flashlight_on` during campaign/exploration.
    pub flashlight_on: bool,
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
            pending_enemy_sfx: None,
            radio_enabled: true,
            flashlight_on: true,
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
        self.player.rebound_clip = None;
        self.player.rebound_source_attack_id = None;
        self.prev_blade_tip = None;
        self.attack_hit_registered = false;
        self.last_multi_hit_frame = None;
        self.aim_dir_override = None;
        self.locked_target_idx = None;
        self.grappling_enemy_idx = None;
        self.grapple_session = None;
        self.pending_enemy_sfx = None;
        self.ai.enemies.clear();
    }

    fn fill_target_candidates(&mut self) {
        self.scratch_target_candidates.clear();
        for (index, e) in self.ai.enemies.iter().enumerate() {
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
            let count = self.ai.enemies.len();
            for (index, (slot, e)) in buf[..count]
                .iter_mut()
                .zip(self.ai.enemies.iter())
                .enumerate()
            {
                *slot = TargetCandidate {
                    index,
                    position: e.position(),
                    is_downed: e.is_downed(),
                    is_dead: e.is_dead(),
                };
            }
            return find_near_deadly_target(self.player_position, &buf[..count], has_los);
        }
        let candidates: Vec<TargetCandidate> = self
            .ai
            .enemies
            .iter()
            .enumerate()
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
        let p_eye = self.player_position + Vec3::new(0.0, -1000.0, 0.0);
        self.find_stomp_target_with_los(|enemy_pos| {
            Self::has_clear_los(p_eye, enemy_pos + Vec3::new(0.0, -300.0, 0.0), collision)
        })
        .is_some()
    }

    /// Returns `true` if the segment `[from, to]` is unobstructed by `.cld` `Thru`-filtered geometry
    /// (`clCheckHitEyeVector`, `SLUS_202.28` `0x00139420`).
    #[inline]
    fn has_clear_los(from: Vec3, to: Vec3, collision: Option<&CollisionWorld>) -> bool {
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
    fn clamp_ray_to_walls(
        origin: Vec3,
        dir: Vec3,
        min_range: f32,
        max_range: f32,
        collision: Option<&CollisionWorld>,
    ) -> f32 {
        let Some(world) = collision else {
            return max_range;
        };
        let span = max_range - min_range;
        if span <= 0.0 {
            return max_range;
        }
        let seg_start = origin + dir * min_range;
        let seg_end = origin + dir * max_range;
        if let Some(hit) = world.check_hit_eyes(seg_start, seg_end, EyeRayMode::Thru, None, &[]) {
            (min_range + hit.t * span).clamp(min_range, max_range)
        } else {
            max_range
        }
    }

    /// Updates runtime auto-aim target lock & yaw turning (`upper_hold` `0x0021e120` L1034,
    /// `upper_attack` `0x0021ef50` L1343, `lower_kick` `0x0021f480` L1461) when not in modern
    /// free-aim camera mode.
    fn step_runtime_auto_aim(
        &mut self,
        collision: Option<&CollisionWorld>,
        isolated_idx: Option<usize>,
        dt: f32,
    ) {
        if self.free_aim_mode {
            self.locked_target_idx = None;
            return;
        }
        let p_eye = self.player_position + Vec3::new(0.0, -1000.0, 0.0);
        match self.player.mode {
            CombatMode::Stomp => {
                // `lower_kick` (`0x0021f480` L1461): turn toward the downed stomp target.
                let stomp_target = if let Some(only) = isolated_idx {
                    self.ai
                        .enemies
                        .get(only)
                        .filter(|e| e.is_downed() && !e.is_dead())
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
                let max_range = if let Some(atk) = self.player.active_attack {
                    atk.max_range.max(3000.0)
                } else if self.player.weapon.is_firearm() {
                    10000.0
                } else {
                    3000.0
                };
                let needs_acquire = match self.locked_target_idx {
                    None => true,
                    Some(idx) => {
                        isolated_idx.is_some_and(|only| only != idx)
                            || self.ai.enemies.get(idx).is_none_or(|e| e.is_dead())
                    }
                };
                if needs_acquire {
                    if let Some(only) = isolated_idx {
                        if let Some(e) = self.ai.enemies.get(only) {
                            let dist = (e.position() - self.player_position).length();
                            if !e.is_dead()
                                && dist <= max_range
                                && Self::has_clear_los(
                                    p_eye,
                                    e.position() + Vec3::new(0.0, -900.0, 0.0),
                                    collision,
                                )
                            {
                                self.locked_target_idx = Some(only);
                            }
                        }
                    } else {
                        self.acquire_auto_aim_target(max_range, |enemy_pos| {
                            Self::has_clear_los(
                                p_eye,
                                enemy_pos + Vec3::new(0.0, -900.0, 0.0),
                                collision,
                            )
                        });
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

    /// Smoothly rotate `player_yaw` toward the currently locked auto-aim target
    /// (`PlayerCheckAimingToEnemy`, `SLUS_202.28` `0x0021c7a0`).
    pub fn step_auto_aim_turn(&mut self, dt: f32) {
        if let Some(idx) = self.locked_target_idx {
            if let Some(enemy) = self.ai.enemies.get(idx) {
                if !enemy.is_dead() {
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

    /// Register button mashing or stick flicks to accelerate breakout.
    #[inline]
    pub fn register_grapple_struggle_input(&mut self, button_presses: u32) {
        if let Some(session) = &mut self.grapple_session {
            session.register_struggle_input(button_presses);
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

    /// Advance active grapple session lifecycle and maintain creature anchoring.
    pub fn process_grapple_lifecycle(&mut self, dt: f32) {
        if let Some(session) = &mut self.grapple_session {
            session.update(
                dt,
                &mut self.player,
                &mut self.ai.enemies,
                self.player_position,
                self.player_yaw,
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

    /// Execute simulation tick (60 Hz) routing all enemies through [`AiSubsystem`].
    pub fn tick(&mut self, ready_held: bool, action_pressed: bool, action_held: bool, dt: f32) {
        self.tick_with_collision(ready_held, action_pressed, action_held, None, dt);
    }

    /// Execute simulation tick (60 Hz) with optional `.cld` [`crate::collision::CollisionWorld`]
    /// floor probing for Mandarin grating checks.
    pub fn tick_with_collision(
        &mut self,
        ready_held: bool,
        action_pressed: bool,
        action_held: bool,
        collision: Option<&crate::collision::CollisionWorld>,
        dt: f32,
    ) {
        self.tick_with_collision_input(
            crate::combat::CombatInputSnapshot {
                ready_held,
                action_pressed,
                action_held,
                ..Default::default()
            },
            collision,
            dt,
        );
    }

    /// Execute simulation tick (60 Hz) with full [`crate::combat::CombatInputSnapshot`]
    /// (PS2 pressure, `R2` analog trigger, native split bindings, running override) and optional
    /// `.cld` collision probing (`SH2-83`).
    pub fn tick_with_collision_input(
        &mut self,
        mut input: crate::combat::CombatInputSnapshot,
        collision: Option<&crate::collision::CollisionWorld>,
        dt: f32,
    ) {
        tick_debug_segments(&mut self.debug_hit_segments, dt);
        input.has_downed_enemy_nearby = self.has_downed_enemy_at_feet_with_collision(collision);
        input.difficulty = self.ai.difficulty.as_index() as u8;
        self.player.handle_combat_inputs_ex(input, dt);
        self.step_runtime_auto_aim(collision, None, dt);

        self.step_active_attack_hits(None, collision);

        let is_in_grapple = self.grapple_session.is_some() || self.player.mode == CombatMode::Held;
        self.ai.update_filtered_with_collision(
            self.player_position,
            self.player_yaw,
            self.flashlight_on,
            input.is_running,
            self.radio_enabled,
            None,
            collision,
            dt,
        );

        for idx in 0..self.ai.enemies.len() {
            if !is_in_grapple {
                self.check_enemy_grapple_initiation(idx);
            }
            self.step_enemy_attack_dispatch(idx);
        }

        self.process_grapple_lifecycle(dt);
        self.resolve_character_separations();
    }

    /// Execute simulation tick isolating updates to only one active enemy index.
    pub fn tick_isolated(
        &mut self,
        ready_held: bool,
        action_pressed: bool,
        action_held: bool,
        dt: f32,
        active_enemy_idx: usize,
    ) {
        self.tick_isolated_input(
            crate::combat::CombatInputSnapshot {
                ready_held,
                action_pressed,
                action_held,
                ..Default::default()
            },
            dt,
            active_enemy_idx,
        );
    }

    /// Execute isolated-enemy simulation tick with full [`crate::combat::CombatInputSnapshot`] (`SH2-83`).
    pub fn tick_isolated_input(
        &mut self,
        mut input: crate::combat::CombatInputSnapshot,
        dt: f32,
        active_enemy_idx: usize,
    ) {
        tick_debug_segments(&mut self.debug_hit_segments, dt);
        if self.ai.enemies.is_empty() {
            return;
        }
        let isolated_idx = active_enemy_idx % self.ai.enemies.len();

        input.has_downed_enemy_nearby = {
            let e = &self.ai.enemies[isolated_idx];
            e.is_downed()
                && !e.is_dead()
                && (e.position() - self.player_position).length() <= STOMP_TARGET_MAX_DIST_MM
        };
        input.difficulty = self.ai.difficulty.as_index() as u8;

        self.player.handle_combat_inputs_ex(input, dt);
        self.step_runtime_auto_aim(None, Some(isolated_idx), dt);

        self.step_active_attack_hits(Some(isolated_idx), None);

        let is_in_grapple = self.grapple_session.is_some() || self.player.mode == CombatMode::Held;
        self.ai.update_filtered(
            self.player_position,
            self.player_yaw,
            self.flashlight_on,
            input.is_running,
            self.radio_enabled,
            Some(isolated_idx),
            dt,
        );

        if !is_in_grapple {
            self.check_enemy_grapple_initiation(isolated_idx);
        }
        self.step_enemy_attack_dispatch(isolated_idx);

        self.process_grapple_lifecycle(dt);
        self.resolve_single_enemy_player_separation(isolated_idx);
    }

    /// Dispatch an active enemy attack against James via `shBattleAttackByEnemy{Slash,Strike,Fog,Hug,Needle,Shot}`
    /// (`SLUS_202.28` `0x00122310..0x00122eb0`).
    fn step_enemy_attack_dispatch(&mut self, enemy_idx: usize) {
        if self.player.god_mode
            || self.player.mode == CombatMode::Held
            || self.player.mode == CombatMode::Dying
            || self.player.mode == CombatMode::Dead
            || self.player.invulnerability_timer > 0.0
        {
            return;
        }

        let Some(atk_id) = self.ai.enemies[enemy_idx].active_attack_id() else {
            return;
        };
        let Some(atk) = get_attack_spec(atk_id as usize) else {
            return;
        };

        let is_outdoor = self.ai.is_outdoor;
        let difficulty = self.ai.difficulty.as_index() as u8;
        let guard_input = EnemyAttackGuardInput {
            guard_triggered: self.player.last_guard_triggered,
            guard_held: self.player.last_guard_held,
            player_can_guard: self.player.can_guard(),
        };
        let rng_bits = self.rng.next_u32();
        let enemy = &mut self.ai.enemies[enemy_idx];
        let species = enemy.species();
        let e_pos = enemy.position();
        let e_yaw = enemy.yaw();
        let anim_frame = (enemy.anim().clip_time() * enemy.anim().current_clip().fps) as u8;

        let e_origin = e_pos + Vec3::new(0.0, -900.0, 0.0);
        let e_fwd = Vec3::new(e_yaw.sin(), 0.0, e_yaw.cos());
        if atk.kind == 4 {
            // `shBattleAttackByEnemyFog` (`SLUS_202.28` `0x00122950`): 5-ray expanding acid cone
            // (`3.6 * 500 = 1800 mm` outdoor, `1.8 * 500 = 900 mm` indoor).
            let max_fog_range = if is_outdoor { 1800.0 } else { 900.0 };
            let live_range =
                super::enemy_attack::enemy_fog_range_at_frame(atk, anim_frame, is_outdoor);
            let fog_range = if live_range > 0.0 {
                live_range
            } else {
                max_fog_range
            };
            for ray_dir in generate_hyper_spray_rays(e_fwd) {
                push_debug_segment(
                    &mut self.debug_hit_segments,
                    e_origin,
                    e_origin + ray_dir * fog_range,
                    CombatDebugSegmentKind::EnemyAttack,
                );
            }
        } else {
            push_debug_segment(
                &mut self.debug_hit_segments,
                e_origin,
                e_origin + e_fwd * atk.max_range,
                CombatDebugSegmentKind::EnemyAttack,
            );
        }

        let outcome = dispatch_enemy_attack_ex(
            species,
            atk,
            &mut enemy.attack_work,
            anim_frame,
            e_pos,
            e_yaw,
            self.player_position,
            self.player_yaw,
            &mut self.player.guard_state,
            guard_input,
            difficulty,
            is_outdoor,
            rng_bits,
        );

        if let Some(sfx) = outcome.sfx_id {
            self.pending_enemy_sfx = Some(sfx);
        }

        if outcome.hit_player {
            if outcome.is_hug {
                self.check_enemy_grapple_initiation(enemy_idx);
            } else if outcome.instant_kill {
                self.player.apply_instant_kill();
            } else if outcome.guarded {
                self.player.apply_guard_chip_damage(outcome.damage_ap);
            } else if outcome.damage_ap > 0.0 {
                self.player.apply_damage(outcome.damage_ap, outcome.is_fog);
            }
        }
    }

    /// Returns the active 3D aim direction: `aim_dir_override` (normalized, including OTS/FPS pitch)
    /// when set, otherwise horizontal `player_yaw` forward vector.
    #[inline]
    fn effective_aim_dir(&self) -> Vec3 {
        if let Some(dir) = self.aim_dir_override {
            let n = dir.normalize_or_zero();
            if n.length_squared() > 1e-6 {
                return n;
            }
        }
        Vec3::new(self.player_yaw.sin(), 0.0, self.player_yaw.cos())
    }

    fn step_active_attack_hits(
        &mut self,
        isolated_idx: Option<usize>,
        collision: Option<&CollisionWorld>,
    ) {
        if !matches!(
            self.player.mode,
            CombatMode::Swing | CombatMode::Shot | CombatMode::Stomp
        ) {
            self.attack_hit_registered = false;
            self.last_multi_hit_frame = None;
            self.prev_blade_tip = None;
            for enemy in &mut self.ai.enemies {
                enemy.stats_mut().reset_multi_hit_if_idle();
            }
            return;
        }

        let Some(atk) = self.player.active_attack else {
            self.attack_hit_registered = false;
            self.last_multi_hit_frame = None;
            self.prev_blade_tip = None;
            for enemy in &mut self.ai.enemies {
                enemy.stats_mut().reset_multi_hit_if_idle();
            }
            return;
        };

        // Reset per-attack hit state whenever a new chained attack begins (`Shot -> Shot` rapid
        // Handgun fire or `Swing -> Swing` melee combo) (`shBattleAttackHitCheckInit` `0x00123130`).
        if self.last_attack_sequence != self.player.attack_sequence {
            self.last_attack_sequence = self.player.attack_sequence;
            self.attack_hit_registered = false;
            self.last_multi_hit_frame = None;
            self.prev_blade_tip = None;
        }

        let hit_frame = self.player.anim_frame as u8;
        let in_window = hit_frame >= atk.first_hit_frame && hit_frame <= atk.last_hit_frame;

        match atk.dispatch_kind() {
            AttackDispatchKind::HumanFog => {
                // `shBattleAttackByHumanFog` (`0x00121a40`): evaluates on every active spray tick.
                if self.player.hyper_spray_charge > 0.0 {
                    self.resolve_attack_hits(&atk, hit_frame, isolated_idx, collision);
                }
            }
            AttackDispatchKind::GunshotTypeA | AttackDispatchKind::GunshotTypeB => {
                // `shBattleAttackByHumanGunshotTypeA/B` (`0x00120cf0` L456): locks on first active frame.
                if !self.attack_hit_registered && in_window {
                    self.attack_hit_registered = true;
                    self.resolve_attack_hits(&atk, hit_frame, isolated_idx, collision);
                }
            }
            AttackDispatchKind::HumanFight => {
                // `shBattleAttackByHumanFightType` (`0x00121370` L644-704):
                // Always compute and seed `prev_blade_tip` on EVERY tick (even before `first_hit_frame`),
                // and only set `attack_hit_registered = true` when a hit or rebound actually lands
                // (`shBattleGetResult` `0x001233a0` L1689, 1703).
                let aim_dir = self.effective_aim_dir();
                let (origin, dir) =
                    james_weapon_start_ray(&self.player_bone_pose, self.player_position, aim_dir);
                let curr_base = origin + dir * atk.min_range;
                let curr_tip = origin + dir * atk.max_range;

                if in_window {
                    if atk.is_multi_hit() {
                        if self.last_multi_hit_frame != Some(hit_frame) {
                            self.last_multi_hit_frame = Some(hit_frame);
                            let _ = self.resolve_melee_sweep(
                                &atk,
                                curr_base,
                                curr_tip,
                                hit_frame,
                                isolated_idx,
                                collision,
                            );
                        }
                    } else if !self.attack_hit_registered {
                        let landed = self.resolve_melee_sweep(
                            &atk,
                            curr_base,
                            curr_tip,
                            hit_frame,
                            isolated_idx,
                            collision,
                        );
                        if landed {
                            self.attack_hit_registered = true;
                        }
                    }
                }
                self.prev_blade_tip = Some(curr_tip);
            }
            AttackDispatchKind::HumanFinish => {
                // `shBattleAttackByHumanFinish` (`0x00121f40` L967-1001):
                // Always seed `prev_blade_tip` from foot bone when available; only lock on actual hit.
                let is_tramp = self.player.is_heavy_attack;
                let foot_ray = james_foot_ray(&self.player_bone_pose, is_tramp);
                if !self.attack_hit_registered && in_window {
                    let landed = self.resolve_finish_hit(&atk, foot_ray, isolated_idx, collision);
                    if landed {
                        self.attack_hit_registered = true;
                    }
                }
                if let Some((f_origin, f_dir)) = foot_ray {
                    self.prev_blade_tip = Some(f_origin + f_dir * atk.max_range);
                }
            }
            AttackDispatchKind::None | AttackDispatchKind::Enemy => {}
        }
    }

    fn resolve_single_enemy_player_separation(&mut self, idx: usize) {
        if self.player.mode == CombatMode::Held {
            return;
        }
        let enemy = &mut self.ai.enemies[idx];
        if enemy.is_dead()
            || enemy.is_downed()
            || matches!(
                enemy.controller,
                ActiveEnemy::LyingFigure(ref e) if e.state == ScuState::WaitCar
            )
        {
            return;
        }
        if matches!(
            enemy.species(),
            EnemySpecies::Creeper
                | EnemySpecies::FleshLips
                | EnemySpecies::Mandarin
                | EnemySpecies::MaryBoss
                | EnemySpecies::RoomInsect
        ) {
            return;
        }

        let e_pos = enemy.position();
        let dx = self.player_position.x - e_pos.x;
        let dz = self.player_position.z - e_pos.z;
        let dist_sq = dx * dx + dz * dz;

        // Authentic `enSetSize` (`0x001426e0`) body radius + James collision radius (200mm)
        let enemy_col_radius = enemy.size().radius;
        let min_dist = self.ai.player_radius_mm + enemy_col_radius;

        if dist_sq < min_dist * min_dist {
            let dist = dist_sq.sqrt();
            let (nx, nz) = if dist > 1e-4 {
                (dx / dist, dz / dist)
            } else {
                (1.0, 0.0)
            };
            let penetration = min_dist - dist;
            let (push_player, push_enemy) = match enemy.species() {
                EnemySpecies::PyramidHead
                | EnemySpecies::TwinPyramidHead
                | EnemySpecies::AbstractDaddy => (penetration, 0.0),
                _ => (penetration * 0.6, penetration * 0.4),
            };

            self.player_position.x += nx * push_player;
            self.player_position.z += nz * push_player;
            enemy.set_position(Vec3::new(
                e_pos.x - nx * push_enemy,
                e_pos.y,
                e_pos.z - nz * push_enemy,
            ));
        }
    }

    /// Resolve mutual character-to-enemy and enemy-to-enemy cylinder collision separations
    /// using authentic `enSetSize` (`0x001426e0`) radii.
    pub fn resolve_character_separations(&mut self) {
        for idx in 0..self.ai.enemies.len() {
            self.resolve_single_enemy_player_separation(idx);
        }

        let enemy_count = self.ai.enemies.len();
        for i in 0..enemy_count {
            if self.ai.enemies[i].is_dead()
                || self.ai.enemies[i].is_downed()
                || matches!(
                    self.ai.enemies[i].controller,
                    ActiveEnemy::LyingFigure(ref e) if e.state == ScuState::WaitCar
                )
                || matches!(
                    self.ai.enemies[i].species(),
                    EnemySpecies::Creeper
                        | EnemySpecies::FleshLips
                        | EnemySpecies::Mandarin
                        | EnemySpecies::MaryBoss
                        | EnemySpecies::RoomInsect
                )
            {
                continue;
            }

            for j in (i + 1)..enemy_count {
                if self.ai.enemies[j].is_dead()
                    || self.ai.enemies[j].is_downed()
                    || matches!(
                        self.ai.enemies[j].controller,
                        ActiveEnemy::LyingFigure(ref e) if e.state == ScuState::WaitCar
                    )
                    || matches!(
                        self.ai.enemies[j].species(),
                        EnemySpecies::Creeper
                            | EnemySpecies::FleshLips
                            | EnemySpecies::Mandarin
                            | EnemySpecies::MaryBoss
                            | EnemySpecies::RoomInsect
                    )
                {
                    continue;
                }

                let pi = self.ai.enemies[i].position();
                let pj = self.ai.enemies[j].position();
                let dx = pi.x - pj.x;
                let dz = pi.z - pj.z;
                let dist_sq = dx * dx + dz * dz;

                let min_dist = self.ai.enemies[i].size().radius + self.ai.enemies[j].size().radius;

                if dist_sq < min_dist * min_dist {
                    let dist = dist_sq.sqrt();
                    let (nx, nz) = if dist > 1e-4 {
                        (dx / dist, dz / dist)
                    } else {
                        (1.0, 0.0)
                    };
                    let half_pen = (min_dist - dist) * 0.5;

                    self.ai.enemies[i].set_position(Vec3::new(
                        pi.x + nx * half_pen,
                        pi.y,
                        pi.z + nz * half_pen,
                    ));
                    self.ai.enemies[j].set_position(Vec3::new(
                        pj.x - nx * half_pen,
                        pj.y,
                        pj.z - nz * half_pen,
                    ));
                }
            }
        }
    }

    /// Test active player firearm / Hyper Spray attack collision against enemies and `.cld` walls
    /// (`shBattleExecAttackQueue` `0x00123760`, `clCheckHitGunWeaponThrust` `0x00137c40`,
    /// `shBattleAttackByHumanFog` `0x00121a40`).
    fn resolve_attack_hits(
        &mut self,
        atk: &AttackSpec,
        _hit_frame: u8,
        isolated_idx: Option<usize>,
        collision: Option<&CollisionWorld>,
    ) {
        let aim_dir = self.effective_aim_dir();
        let (muzzle, mut ray_base_dir) = james_weapon_end_ray(
            self.player.weapon,
            &self.player_bone_pose,
            self.player_position,
            aim_dir,
            self.aim_dir_override.is_some(),
        );
        // Classic PS2 auto-aim vertical pitch (`PlayerCheckBothArmsAngle`, `SLUS_202.28` `0x00109260`,
        // `Chacter/m3_play.c:1584-1641`): when locked onto a living target in non-free-aim mode,
        // pitch the firearm/spray ray vertically toward the target's hitbox midpoint, clamped to
        // `±0.8` rad (`0x3f4ccccd`) for Hunting Rifle (`DAT_003c8408 == 3`) and `±1.0` rad
        // (`0x3f800000`) for Handgun/Shotgun/Hyper Spray, while preserving horizontal barrel yaw.
        if !self.free_aim_mode && self.aim_dir_override.is_none() {
            if let Some(target_idx) = self.locked_target_idx {
                if let Some(target) = self.ai.enemies.get(target_idx) {
                    if !target.is_dead() {
                        let hb = target.hitbox();
                        let target_y = 0.5 * (hb.top_y + hb.bottom_y);
                        let horiz_dist = (hb.center_x - muzzle.x)
                            .hypot(hb.center_z - muzzle.z)
                            .max(1.0);
                        let dy = target_y - muzzle.y;
                        let max_pitch = if self.player.weapon == WeaponGrip::HuntingRifle {
                            0.8_f32
                        } else {
                            1.0_f32
                        };
                        let pitch = dy.atan2(horiz_dist).clamp(-max_pitch, max_pitch);
                        let horiz_len = ray_base_dir.x.hypot(ray_base_dir.z);
                        if horiz_len > 1e-4 {
                            let hx = ray_base_dir.x / horiz_len;
                            let hz = ray_base_dir.z / horiz_len;
                            let cos_p = pitch.cos();
                            ray_base_dir = Vec3::new(hx * cos_p, pitch.sin(), hz * cos_p);
                        }
                    }
                }
            }
        }
        let dir_xz = [ray_base_dir.x, ray_base_dir.z];

        match atk.dispatch_kind() {
            AttackDispatchKind::GunshotTypeA => {
                let eff_max = Self::clamp_ray_to_walls(
                    muzzle,
                    ray_base_dir,
                    atk.min_range,
                    atk.max_range,
                    collision,
                );
                let mut hit_any = false;
                if atk.kind == 7 {
                    // `clCheckHitGunWeaponThrust` (`0x00137c40`): Hunting Rifle pierces all enemies
                    // along the ray up to the nearest `.cld` wall.
                    let mut hit_indices = [usize::MAX; 32];
                    let hit_count = self.find_all_ray_hits(
                        muzzle,
                        ray_base_dir,
                        atk.min_range,
                        eff_max,
                        isolated_idx,
                        &mut hit_indices,
                    );
                    hit_any = hit_count > 0;
                    for &hit_idx in &hit_indices[..hit_count] {
                        self.ai.apply_hit_to_enemy(hit_idx, atk, dir_xz);
                    }
                } else if let Some(hit_idx) = self.find_closest_ray_hit(
                    muzzle,
                    ray_base_dir,
                    atk.min_range,
                    eff_max,
                    isolated_idx,
                ) {
                    hit_any = true;
                    self.ai.apply_hit_to_enemy(hit_idx, atk, dir_xz);
                }
                push_debug_segment(
                    &mut self.debug_hit_segments,
                    muzzle + ray_base_dir * atk.min_range,
                    muzzle + ray_base_dir * eff_max,
                    if hit_any {
                        CombatDebugSegmentKind::PlayerHit
                    } else {
                        CombatDebugSegmentKind::PlayerMiss
                    },
                );
            }
            AttackDispatchKind::GunshotTypeB => {
                let rays = generate_shotgun_cone_rays(ray_base_dir, &mut self.rng);
                for pellet_dir in rays {
                    let eff_max = Self::clamp_ray_to_walls(
                        muzzle,
                        pellet_dir,
                        atk.min_range,
                        atk.max_range,
                        collision,
                    );
                    let hit_any = if let Some(hit_idx) = self.find_closest_ray_hit(
                        muzzle,
                        pellet_dir,
                        atk.min_range,
                        eff_max,
                        isolated_idx,
                    ) {
                        self.ai
                            .apply_hit_to_enemy(hit_idx, atk, [pellet_dir.x, pellet_dir.z]);
                        true
                    } else {
                        false
                    };
                    push_debug_segment(
                        &mut self.debug_hit_segments,
                        muzzle + pellet_dir * atk.min_range,
                        muzzle + pellet_dir * eff_max,
                        if hit_any {
                            CombatDebugSegmentKind::PlayerHit
                        } else {
                            CombatDebugSegmentKind::PlayerMiss
                        },
                    );
                }
            }
            AttackDispatchKind::HumanFog => {
                let (min_r, base_max_r) = hyper_spray_effective_range(
                    self.player.hyper_spray_charge,
                    atk.min_range,
                    atk.max_range,
                );
                if base_max_r <= 0.0 {
                    return;
                }
                let rays = generate_hyper_spray_rays(ray_base_dir);
                let color = self.player.hyper_spray_color;
                self.scratch_spray_hit_mask.clear();
                self.scratch_spray_hit_mask
                    .resize(self.ai.enemies.len(), false);

                let mut hit_indices = [usize::MAX; 32];
                for (ray_idx, ray_dir) in rays.into_iter().enumerate() {
                    // `shBattleAttackByHumanFog` (`0x00121a40` L863-864):
                    // After ray 0, `_max_range_1171` increments by `+150.0` mm for rays `1..5`.
                    let ray_max_r = if ray_idx == 0 {
                        base_max_r
                    } else {
                        base_max_r + 150.0
                    };
                    let eff_max =
                        Self::clamp_ray_to_walls(muzzle, ray_dir, min_r, ray_max_r, collision);
                    let hit_count = self.find_all_ray_hits(
                        muzzle,
                        ray_dir,
                        min_r,
                        eff_max,
                        isolated_idx,
                        &mut hit_indices,
                    );
                    push_debug_segment(
                        &mut self.debug_hit_segments,
                        muzzle + ray_dir * min_r,
                        muzzle + ray_dir * eff_max,
                        if hit_count > 0 {
                            CombatDebugSegmentKind::PlayerHit
                        } else {
                            CombatDebugSegmentKind::PlayerMiss
                        },
                    );
                    for &hit_idx in &hit_indices[..hit_count] {
                        if !self.scratch_spray_hit_mask[hit_idx] {
                            self.scratch_spray_hit_mask[hit_idx] = true;
                            self.ai.apply_hyper_spray_hit_to_enemy(hit_idx, atk, color);
                        }
                    }
                }
            }
            AttackDispatchKind::HumanFight
            | AttackDispatchKind::HumanFinish
            | AttackDispatchKind::None
            | AttackDispatchKind::Enemy => {}
        }
    }

    /// Evaluates the 5-ray `clswPerc` (`0x002a9980`) melee sword sweep (`clCheckHitSwordWeapon`
    /// `0x001363f0` / `clCheckHitSwordWeaponThrust` `0x001377c0`) against `.cld` walls and enemy
    /// cylinders, triggering `CombatMode::Rebound` per `Chacter/m3_play.c:1348-1429`.
    ///
    /// Returns `true` if any enemy hit or wall rebound occurred on this tick.
    fn resolve_melee_sweep(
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

        let mut hit_any_enemy = false;
        let mut hit_standing_enemy = false;
        let mut hit_wall = false;
        let mut hit_mask = [false; 32];

        for (seg_start, seg_end) in rays {
            let wall_t = collision
                .and_then(|w| w.check_hit_eyes(seg_start, seg_end, EyeRayMode::NoThru, None, &[]))
                .map(|h| h.t);

            let mut ray_hit_enemy = false;
            let mut closest_enemy: Option<(usize, f32)> = None;

            for (idx, enemy) in self.ai.enemies.iter().enumerate() {
                if isolated_idx.is_some_and(|only| only != idx) || enemy.is_dead() {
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
            } else if wall_t.is_some() {
                hit_wall = true;
                if !is_thrust {
                    break;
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

        // Authentic melee rebound (`Chacter/m3_play.c:1348-1429`):
        // Only active on Normal (`2`) or Hard (`3`) (`DAT_0122b384 == 2 || 3`).
        let diff = self.ai.difficulty.as_index();
        if diff >= 2 {
            match self.player.weapon {
                WeaponGrip::WoodenPlank | WeaponGrip::SteelPipe => {
                    if hit_standing_enemy {
                        // Plank/Pipe rebound on standing enemy hit (`(enemy.flags & 4) == 0`, Normal/Hard).
                        self.player.trigger_rebound(None);
                    } else if hit_wall && !is_last_hit_frame && diff >= 3 {
                        let sfx = if self.player.weapon == WeaponGrip::SteelPipe {
                            SE_PIPE_WALL_HIT
                        } else {
                            SE_PLANK_WALL_HIT
                        };
                        self.player.trigger_rebound(Some(sfx));
                    }
                }
                WeaponGrip::Chainsaw | WeaponGrip::GreatKnife
                    if hit_wall && !is_last_hit_frame && diff >= 3 =>
                {
                    let sfx = if self.player.weapon == WeaponGrip::Chainsaw {
                        SE_CHAINSAW_WALL_HIT
                    } else {
                        SE_GREAT_KNIFE_WALL_HIT
                    };
                    self.player.trigger_rebound(Some(sfx));
                }
                _ => {}
            }
        }

        hit_any_enemy || (hit_wall && !is_last_hit_frame)
    }

    /// Evaluates `shBattleAttackByHumanFinish` (`0x00121f40`) using `shGetJamesFootPos` (`0x00110b60`)
    /// 5-ray `clswPerc` sweep when foot bones are evaluated, or an elevated-floor-safe XZ + vertical
    /// tolerance check when running headless (fixing the `pos.y = 0.0` bug on elevated floors).
    ///
    /// Returns `true` if a downed enemy was struck.
    fn resolve_finish_hit(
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
                    if !enemy.is_downed() || enemy.is_dead() {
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
        let p_eye = self.player_position + Vec3::new(0.0, -1000.0, 0.0);

        for idx in 0..self.ai.enemies.len() {
            if isolated_idx.is_some_and(|only| only != idx) {
                continue;
            }
            let hit = {
                let enemy = &self.ai.enemies[idx];
                if !enemy.is_downed() || enemy.is_dead() {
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

    fn find_all_ray_hits(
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
            if isolated_idx.is_some_and(|only| only != idx) || enemy.is_dead() {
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

    fn find_closest_ray_hit(
        &self,
        origin: Vec3,
        dir: Vec3,
        min_range: f32,
        max_range: f32,
        isolated_idx: Option<usize>,
    ) -> Option<usize> {
        let mut closest: Option<(usize, f32)> = None;
        for (idx, enemy) in self.ai.enemies.iter().enumerate() {
            if isolated_idx.is_some_and(|only| only != idx) || enemy.is_dead() {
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
        closest.map(|(idx, _)| idx)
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
