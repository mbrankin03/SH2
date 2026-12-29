//! Active Grapple Session State Machine, Button Mashing, and Lifecycle Management.
//!
//! Ground truth decompiled from `prototype_extracted/SLUS_202.28` and retail `sh2pc.exe`:
//! - `PlayerCheckHuggingAttack` (`0x00110070` / `sh2pc 0x005340b0`): Initializes grab state machine
//! - `PlayerCheckHuggingButton` (`0x0021c360`): Escape gauge draining via button mashing
//! - `PlayerCheckHuggedPos` (`0x0021bdc0` / `sh2pc 0x005565d0`): Per-boss slew + wall containment
//! - `PlayerSetHitColumn` -> `PlayerSetHeight` (`0x00108260:1160` / `0x00107aa0`): Breakout grounding
//! - `shBattleHuggedHuman` (`0x00124db0`): Validates hold status and triggers breakout recoil

use super::anchor::{
    apply_player_hugged_slew, compute_creature_grapple_transform_ex, compute_grapple_is_rear,
    ground_player_on_breakout,
};
use super::tables::{get_grapple_spec_for_attack, BestiaryId, GrappleSpec};
use crate::ai::creatures::anim::CreatureAnimStateKind;
use crate::ai::EnemyActor;
use crate::animation::{AnimationClip, JamesStageClips};
use crate::collision::CollisionWorld;
use crate::combat::controller::PLAYER_POST_HURT_INVULN_SECS;
use crate::combat::{CombatController, CombatMode};
use glam::Vec3;

/// Lifecycle phases of an active creature grapple.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrapplePhase {
    /// Initial coupling handshake playing `james_grab_clip` (`0x4e3d`/`0x4e46`/`0x4e4a`/`0x4e52`/`0x4e58`).
    Latching,
    /// Sustained hold loop: creature executes hold animation, James executes struggle animation,
    /// damage-over-time is applied, and button mashing drains the struggle meter.
    Holding,
    /// James has overpowered the hold (gauge <= 0) and executes the grounded breakout release clip.
    BreakingOut,
    /// Session has completed or was prematurely interrupted; ready for cleanup.
    Terminated,
}

/// An active grapple session governing coupling, animations, damage, and escape mechanics.
#[derive(Debug, Clone, PartialEq)]
pub struct GrappleSession {
    /// Index into the combat arena's enemy array.
    pub enemy_idx: usize,
    /// Enemy bestiary identifier.
    pub species: BestiaryId,
    /// Static behavioral specification for this creature's grapple.
    pub spec: GrappleSpec,
    /// Current phase in the grapple lifecycle.
    pub phase: GrapplePhase,
    /// Remaining breakout struggle time (in seconds).
    pub struggle_gauge: f32,
    /// Initial breakout duration (used to calculate progress percentage: 0.0 to 1.0).
    pub initial_gauge: f32,
    /// Elapsed time inside [`GrapplePhase::Latching`] playing `james_grab_clip`.
    pub latch_timer: f32,
    /// Timer tracking playback of the breakout release clip.
    pub breakout_timer: f32,
    /// Lockstep animation counter synchronized between James and the enemy.
    pub anime_counter: f32,
    /// Total elapsed seconds since the grapple began.
    pub elapsed_time: f32,
    /// James's floor elevation captured at grab start (fallback for `PlayerSetHeight` when headless).
    pub pre_grapple_y: f32,
    /// True for Abstract Daddy rear grabs (`DAT_003c8414` / `DAT_01fb811b`,
    /// `SLUS_202.28` `m3_play.c:785-802` / `sh2pc.exe` `sh2pc_00530000.c:2208-2232`).
    pub is_rear: bool,
}

impl GrappleSession {
    /// Attempt to initiate a grapple session between James and an attacking enemy.
    pub fn try_initiate(
        enemy_idx: usize,
        enemy: &mut EnemyActor,
        player: &mut CombatController,
        player_pos: Vec3,
        player_yaw: &mut f32,
        difficulty: usize,
    ) -> Option<Self> {
        let species = BestiaryId::from_species(enemy.species())?;
        let active_atk = enemy.active_attack_id();
        let spec = *get_grapple_spec_for_attack(species, active_atk)?;
        if !matches!(active_atk, Some(id) if id == spec.strike_id || id == spec.hug_id) {
            return None;
        }
        if !enemy.is_attacking()
            || enemy.is_dead()
            || enemy.is_downed()
            || enemy.stats().flinch_timer > 0.0
        {
            return None;
        }
        if active_atk == Some(spec.strike_id) {
            if let Some(atk) = crate::combat::attack_list::get_attack_spec(spec.strike_id as usize)
            {
                let anim_frame = (enemy.anim().clip_time() * enemy.anim().current_clip().fps) as u8;
                if anim_frame < atk.first_hit_frame || anim_frame > atk.last_hit_frame {
                    return None;
                }
            }
        }
        let e_pos = enemy.position();
        let dx = e_pos.x - player_pos.x;
        let dz = e_pos.z - player_pos.z;
        let dist = (dx * dx + dz * dz).sqrt();
        if !dist.is_finite() || dist > spec.grab_range {
            return None;
        }
        Self::bind_session(
            enemy_idx,
            species,
            spec,
            enemy,
            player,
            player_pos.y,
            dx,
            dz,
            player_yaw,
            difficulty,
        )
    }

    /// Initiate a grapple session directly after `shBattleAttackByEnemyStrike` (`0x00122550`) or
    /// `shBattleAttackByEnemyHug` (`0x00122b90`) has already verified hit-cylinder contact.
    pub fn initiate_from_hit(
        enemy_idx: usize,
        enemy: &mut EnemyActor,
        player: &mut CombatController,
        player_pos: Vec3,
        player_yaw: &mut f32,
        difficulty: usize,
    ) -> Option<Self> {
        let species = BestiaryId::from_species(enemy.species())?;
        let active_atk = enemy.active_attack_id();
        let spec = *get_grapple_spec_for_attack(species, active_atk)?;
        if enemy.is_dead() || enemy.is_downed() || enemy.stats().flinch_timer > 0.0 {
            return None;
        }
        let e_pos = enemy.position();
        let dx = e_pos.x - player_pos.x;
        let dz = e_pos.z - player_pos.z;
        Self::bind_session(
            enemy_idx,
            species,
            spec,
            enemy,
            player,
            player_pos.y,
            dx,
            dz,
            player_yaw,
            difficulty,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn bind_session(
        enemy_idx: usize,
        species: BestiaryId,
        spec: GrappleSpec,
        enemy: &mut EnemyActor,
        player: &mut CombatController,
        player_y: f32,
        dx: f32,
        dz: f32,
        player_yaw: &mut f32,
        difficulty: usize,
    ) -> Option<Self> {
        if player.mode == CombatMode::Held || player.invulnerability_timer > 0.0 {
            return None;
        }
        let duration = spec.breakout_duration(difficulty);
        let is_rear = compute_grapple_is_rear(species, enemy.yaw(), *player_yaw);
        enemy.is_grappling_player = true;
        player.mode = CombatMode::Held;
        player.struggle_meter = duration;
        *player_yaw = if is_rear { enemy.yaw() } else { dx.atan2(dz) };

        Some(Self {
            enemy_idx,
            species,
            spec,
            phase: GrapplePhase::Latching,
            struggle_gauge: duration,
            initial_gauge: duration,
            latch_timer: 0.0,
            breakout_timer: 0.0,
            anime_counter: 0.0,
            elapsed_time: 0.0,
            pre_grapple_y: player_y,
            is_rear,
        })
    }

    /// Register player struggle button presses assuming a 30 Hz PS2 frame step (`1.0 / 30.0` s).
    pub fn register_struggle_input(&mut self, button_presses: u32) {
        self.register_struggle_input_dt(button_presses, 1.0 / 30.0);
    }

    /// Register player struggle button presses using explicit frame `dt` (`shGetDT()`).
    pub fn register_struggle_input_dt(&mut self, button_presses: u32, dt: f32) {
        self.register_struggle_input_with_difficulty(button_presses, dt, false);
    }

    /// Register player struggle inputs with explicit frame `dt` and Beginner auto-drain
    /// (`sh2pc.exe` `FUN_00556970` `0x00556970`).
    pub fn register_struggle_input_with_difficulty(
        &mut self,
        button_presses: u32,
        dt: f32,
        is_beginner: bool,
    ) {
        if self.phase == GrapplePhase::Holding || self.phase == GrapplePhase::Latching {
            let effective = button_presses.saturating_add(u32::from(is_beginner));
            if effective > 0 {
                let shave_amount = (effective as f32) * dt;
                self.struggle_gauge = (self.struggle_gauge - shave_amount).max(0.0);
            }
        }
    }

    /// Advance the grapple session by `dt` seconds without `.cld` wall clamping.
    pub fn update_with_player_transform(
        &mut self,
        dt: f32,
        player: &mut CombatController,
        enemies: &mut [EnemyActor],
        player_pos: &mut Vec3,
        player_yaw: &mut f32,
    ) {
        self.update_with_player_transform_and_collision(
            dt, player, enemies, player_pos, player_yaw, None,
        );
    }

    /// Advance the grapple session by `dt` seconds with per-boss `PlayerCheckHuggedPos` slew
    /// (`sh2pc_00550000.c:5004-5033`), `.cld` wall clamping, and immediate `PlayerSetHeight`
    /// breakout grounding (`0x00108260:1160` / `0x00107aa0`).
    pub fn update_with_player_transform_and_collision(
        &mut self,
        dt: f32,
        player: &mut CombatController,
        enemies: &mut [EnemyActor],
        player_pos: &mut Vec3,
        player_yaw: &mut f32,
        collision: Option<&CollisionWorld>,
    ) {
        let prev_phase = self.phase;
        if self.phase == GrapplePhase::Latching || self.phase == GrapplePhase::Holding {
            if let Some(enemy) = enemies.get(self.enemy_idx) {
                if BestiaryId::from_species(enemy.species()) == Some(self.species) {
                    apply_player_hugged_slew(
                        self.species,
                        self.spec.hug_id,
                        self.is_rear,
                        enemy.position(),
                        enemy.yaw(),
                        player_pos,
                        player_yaw,
                        collision,
                        dt,
                    );
                }
            }
        }
        self.update_inner(dt, player, enemies, *player_pos, *player_yaw, false);
        if matches!(prev_phase, GrapplePhase::Latching | GrapplePhase::Holding)
            && matches!(
                self.phase,
                GrapplePhase::BreakingOut | GrapplePhase::Terminated
            )
        {
            ground_player_on_breakout(player_pos, self.pre_grapple_y, collision);
        }
    }

    /// Advance the grapple session by `dt` seconds (legacy signature used by headless unit tests).
    pub fn update(
        &mut self,
        dt: f32,
        player: &mut CombatController,
        enemies: &mut [EnemyActor],
        player_pos: Vec3,
        player_yaw: f32,
    ) {
        self.update_inner(dt, player, enemies, player_pos, player_yaw, true);
    }

    fn update_inner(
        &mut self,
        dt: f32,
        player: &mut CombatController,
        enemies: &mut [EnemyActor],
        player_pos: Vec3,
        player_yaw: f32,
        move_enemy_instead_of_player: bool,
    ) {
        if self.phase == GrapplePhase::Terminated {
            return;
        }
        let enemy = match enemies.get_mut(self.enemy_idx) {
            Some(e) if BestiaryId::from_species(e.species()) == Some(self.species) => e,
            _ => {
                self.terminate(player, None);
                return;
            }
        };
        if player.mode != CombatMode::Held
            && player.mode != CombatMode::Dying
            && player.mode != CombatMode::Dead
        {
            self.trigger_breakout_recoil(player, enemy, player_yaw);
            return;
        }
        if enemy.is_dead()
            || enemy.is_downed()
            || (self.phase != GrapplePhase::BreakingOut && enemy.stats().flinch_timer > 0.0)
        {
            self.terminate(player, Some(enemy));
            return;
        }

        self.elapsed_time += dt;
        self.anime_counter += dt * 30.0;

        if self.phase == GrapplePhase::Latching || self.phase == GrapplePhase::Holding {
            if move_enemy_instead_of_player {
                let (creature_pos, creature_yaw) = compute_creature_grapple_transform_ex(
                    self.species,
                    self.is_rear,
                    player_pos,
                    player_yaw,
                );
                let keep_y = match enemy.species() {
                    crate::ai::creatures::EnemySpecies::FleshLips
                    | crate::ai::creatures::EnemySpecies::MaryBoss => enemy.position().y,
                    _ => player_pos.y,
                };
                enemy.set_position(Vec3::new(creature_pos.x, keep_y, creature_pos.z));
                enemy.set_yaw(creature_yaw);
            }
            enemy.is_grappling_player = true;
        }

        match self.phase {
            GrapplePhase::Latching => {
                enemy.advance_grapple_anim_substate();
                self.latch_timer += dt;
                if self.latch_timer >= self.spec.james_grab_clip.duration_seconds() {
                    self.phase = GrapplePhase::Holding;
                }
            }
            GrapplePhase::Holding => {
                enemy.advance_grapple_anim_substate();
                if player.struggle_meter < self.struggle_gauge {
                    self.struggle_gauge = player.struggle_meter;
                }
                player.struggle_meter = self.struggle_gauge;

                if !player.god_mode {
                    player.health = (player.health - self.spec.hold_dps * dt).max(0.0);
                }
                if player.health <= 0.0 {
                    self.terminate(player, Some(enemy));
                    player.enter_dying();
                    return;
                }
                if self.struggle_gauge <= 0.0 {
                    self.phase = GrapplePhase::BreakingOut;
                    self.breakout_timer = 0.0;
                    // Release enemy grab binding without teleporting it (`sh2pc.exe` uses enemy
                    // release clip motion + flinch timer; zero fabricated 250 mm teleport).
                    enemy.set_attacking(false);
                    enemy.stats_mut().flinch_timer = self.breakout_flinch_secs();
                    if let Some(recoil_clip) = self.spec.creature_breakout_clip {
                        enemy.anim_mut().transition_to(
                            CreatureAnimStateKind::Flinch,
                            recoil_clip,
                            0.0,
                            None,
                            None,
                        );
                    }
                }
            }
            GrapplePhase::BreakingOut => {
                self.breakout_timer += dt;
                let breakout_duration = self.spec.james_breakout_clip.duration_seconds();
                if self.breakout_timer >= breakout_duration {
                    self.terminate(player, Some(enemy));
                }
            }
            GrapplePhase::Terminated => {}
        }
    }

    /// Trigger authentic PS2 recoil flinch on the creature and release James.
    pub fn trigger_breakout_recoil(
        &mut self,
        player: &mut CombatController,
        enemy: &mut EnemyActor,
        _player_yaw: f32,
    ) {
        self.phase = GrapplePhase::Terminated;
        enemy.set_attacking(false);
        enemy.stats_mut().flinch_timer = self.breakout_flinch_secs();
        if let Some(recoil_clip) = self.spec.creature_breakout_clip {
            enemy.anim_mut().transition_to(
                CreatureAnimStateKind::Flinch,
                recoil_clip,
                0.0,
                None,
                None,
            );
        }
        if player.mode == CombatMode::Held {
            let clip = self.active_player_clip();
            player.mode = CombatMode::Hurt;
            player.struggle_meter = 0.0;
            player.invulnerability_timer = PLAYER_POST_HURT_INVULN_SECS;
            player.anim_frame = 0.0;
            player.anim_ended = false;
            player.clip_length = clip.frame_count() as f32;
            player.anim_speed = if clip.fps.abs() > 0.0 {
                (clip.fps.abs() / crate::animation::PS2_BASE_FPS)
                    * crate::animation::PS2_SPEED_UNIT_30FPS
            } else {
                crate::animation::PS2_SPEED_UNIT_30FPS
            };
        }
    }

    /// Return the creature breakout flinch duration in seconds derived from `creature_breakout_clip`
    /// (`enCheckAnimeEnd()` / `*(int *)(work + 0x14) == -1` in `en{IKE,PAP,RED,BOS}CtrlDamage`).
    #[inline]
    fn breakout_flinch_secs(&self) -> f32 {
        self.spec
            .creature_breakout_clip
            .map_or(0.0, |clip| clip.duration_seconds())
    }

    /// Terminate the grapple session and restore both characters cleanly with zero state leaks.
    pub fn terminate(&mut self, player: &mut CombatController, enemy: Option<&mut EnemyActor>) {
        self.phase = GrapplePhase::Terminated;
        if let Some(e) = enemy {
            e.set_attacking(false);
        }
        if player.mode == CombatMode::Held {
            player.mode = CombatMode::Free;
            player.struggle_meter = 0.0;
            player.invulnerability_timer = PLAYER_POST_HURT_INVULN_SECS;
        }
    }

    /// Retrieve the authentic animation clip James should play right now based on active phase.
    #[inline]
    pub fn active_player_clip(&self) -> AnimationClip {
        if self.species == BestiaryId::AbstractDaddy && self.is_rear {
            return match self.phase {
                GrapplePhase::Latching => JamesStageClips::ABSTRACT_DADDY_BACK_GRAB,
                GrapplePhase::Holding => JamesStageClips::ABSTRACT_DADDY_BACK_LOOP,
                GrapplePhase::BreakingOut | GrapplePhase::Terminated => {
                    JamesStageClips::ABSTRACT_DADDY_BACK_RELEASE
                }
            };
        }
        match self.phase {
            GrapplePhase::Latching => self.spec.james_grab_clip,
            GrapplePhase::Holding => self.spec.james_struggle_clip,
            GrapplePhase::BreakingOut | GrapplePhase::Terminated => self.spec.james_breakout_clip,
        }
    }

    /// Returns true if the session is fully finished and ready to be dropped.
    #[inline]
    pub fn is_finished(&self) -> bool {
        self.phase == GrapplePhase::Terminated
    }
}
