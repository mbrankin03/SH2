//! Active Grapple Session State Machine, Button Mashing, and Lifecycle Management.
//!
//! Ground truth decompiled from `prototype_extracted/SLUS_202.28`:
//! - `PlayerCheckHuggingAttack` (`0x00110070`): Initializes grab state machine and `hugging_gauge`
//! - `PlayerCheckHuggingButton` (`0x0021c360`): Escape gauge draining via button mashing and stick flicks
//! - `shBattleHuggedHuman` (`0x00124db0`): Validates hold status and triggers breakout recoil

use super::anchor::compute_creature_grapple_transform;
use super::tables::{get_grapple_spec_for_attack, BestiaryId, GrappleSpec};
use crate::ai::creatures::anim::CreatureAnimStateKind;
use crate::ai::EnemyActor;
use crate::animation::AnimationClip;
use crate::combat::controller::PLAYER_POST_HURT_INVULN_SECS;
use crate::combat::{CombatController, CombatMode};
use glam::Vec3;

/// Lifecycle phases of an active creature grapple.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrapplePhase {
    /// Initial coupling handshake; positions and orientations snapping into place.
    Latching,
    /// Sustained hold loop: creature executes hold animation, James executes struggle animation,
    /// damage-over-time is applied, and button mashing drains the struggle meter.
    Holding,
    /// James has overpowered the hold (gauge <= 0) and executes breakout release push (`aid 130`).
    BreakingOut,
    /// Session has completed or was prematurely interrupted (e.g. enemy flinched/died); ready for cleanup.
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
    /// Timer tracking playback of the breakout release push animation (`aid 130`).
    pub breakout_timer: f32,
    /// Lockstep animation counter synchronized between James and the enemy.
    pub anime_counter: f32,
    /// Total elapsed seconds since the grapple began.
    pub elapsed_time: f32,
}

impl GrappleSession {
    /// Attempt to initiate a grapple session between James and an attacking enemy.
    ///
    /// Validates distance, attack status, and species capability before binding.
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

        // Gate initial grab latch on `SH2_ATTACK_LIST[strike_id]` active hit window
        // (`shBattleAttackByEnemyStrike` `SLUS_202.28` `0x00122550`, e.g. Flesh Lips `60`
        // frames `28..=31`, Pyramid Head `53` frames `8..=10`, Mary `65` frames `11..=14`,
        // Abstract Daddy `63` frames `0..=19`) instead of latching on frame 0 (`SH2-408`).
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
            enemy_idx, species, spec, enemy, player, dx, dz, player_yaw, difficulty,
        )
    }

    /// Initiate a grapple session directly after `shBattleAttackByEnemyStrike` (`0x00122550`) or
    /// `shBattleAttackByEnemyHug` (`0x00122b90`) has already verified hit-cylinder contact
    /// (`PlayerCheckDamage` `SLUS_202.28` `0x00108560`, `m3_play.c:5011-5025`).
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
            enemy_idx, species, spec, enemy, player, dx, dz, player_yaw, difficulty,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn bind_session(
        enemy_idx: usize,
        species: BestiaryId,
        spec: GrappleSpec,
        enemy: &mut EnemyActor,
        player: &mut CombatController,
        dx: f32,
        dz: f32,
        player_yaw: &mut f32,
        difficulty: usize,
    ) -> Option<Self> {
        if player.mode == CombatMode::Held || player.invulnerability_timer > 0.0 {
            return None;
        }

        // Initialize struggle duration from authentic PS2 hurihodoki_timer
        let duration = spec.breakout_duration(difficulty);

        // Bind enemy and player into grapple state
        enemy.is_grappling_player = true;
        player.mode = CombatMode::Held;
        player.struggle_meter = duration;

        // Snap James to face the grabbing assailant (1:1 with authentic PS2 orientation)
        *player_yaw = dx.atan2(dz);

        Some(Self {
            enemy_idx,
            species,
            spec,
            phase: GrapplePhase::Latching,
            struggle_gauge: duration,
            initial_gauge: duration,
            breakout_timer: 0.0,
            anime_counter: 0.0,
            elapsed_time: 0.0,
        })
    }

    /// Register player struggle button presses or stick flicks (`PlayerCheckHuggingButton`,
    /// `SLUS_202.28` `0x0021c360`) assuming a 30 Hz PS2 frame step (`1.0 / 30.0` s).
    pub fn register_struggle_input(&mut self, button_presses: u32) {
        self.register_struggle_input_dt(button_presses, 1.0 / 30.0);
    }

    /// Register player struggle button presses or stick flicks using explicit frame `dt`
    /// (`PlayerCheckHuggingButton`, `SLUS_202.28` `0x0021c360`: each trigger subtracts `shGetDT()`).
    pub fn register_struggle_input_dt(&mut self, button_presses: u32, dt: f32) {
        self.register_struggle_input_with_difficulty(button_presses, dt, false);
    }

    /// Register player struggle inputs with explicit frame `dt` (`shGetDT()`) and Beginner
    /// difficulty auto-drain (`sh2pc.exe` `FUN_00556970` `0x00556970`: `DAT_01dbbff4 == '\0'`
    /// adds `1 * dt` passive drain per tick even when `button_presses == 0`).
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

    /// Advance the grapple session by `dt` seconds and pull James smoothly into the authentic
    /// `PlayerCheckHuggedPos` (`SLUS_202.28` `0x0021bdc0`, `m3_play_common.c:54-100`) anchor
    /// relative to the grabbing enemy (`PS2_HUGGING_POS[5]` at `0x0034c200`, slew `500.0 mm/s`).
    pub fn update_with_player_transform(
        &mut self,
        dt: f32,
        player: &mut CombatController,
        enemies: &mut [EnemyActor],
        player_pos: &mut Vec3,
        player_yaw: &mut f32,
    ) {
        if self.phase == GrapplePhase::Latching || self.phase == GrapplePhase::Holding {
            if let Some(enemy) = enemies.get(self.enemy_idx) {
                if BestiaryId::from_species(enemy.species()) == Some(self.species) {
                    let h = match self.species {
                        BestiaryId::FleshLips => super::tables::PS2_HUGGING_POS[0],
                        BestiaryId::PyramidHead => super::tables::PS2_HUGGING_POS[1],
                        BestiaryId::AbstractDaddy => super::tables::PS2_HUGGING_POS[2],
                        BestiaryId::MaryBoss => super::tables::PS2_HUGGING_POS[4],
                        _ => [0.0; 4],
                    };
                    let e_pos = enemy.position();
                    let e_yaw = enemy.yaw();
                    let (sin_e, cos_e) = e_yaw.sin_cos();
                    let target_x = e_pos.x + h[0] * cos_e + h[2] * sin_e;
                    let target_y = e_pos.y + h[1];
                    let target_z = e_pos.z - h[0] * sin_e + h[2] * cos_e;
                    let step = 500.0 * dt;
                    let close = |target: f32, cur: f32| -> f32 {
                        let d = target - cur;
                        if d.abs() <= step {
                            target
                        } else {
                            cur + d.signum() * step
                        }
                    };
                    player_pos.x = close(target_x, player_pos.x);
                    player_pos.y = close(target_y, player_pos.y);
                    player_pos.z = close(target_z, player_pos.z);
                    // `PlayerCheckHuggedPos` `0x0021bdc0` L89: face enemy (`enemy.yaw + PI`).
                    let mut target_yaw = e_yaw + std::f32::consts::PI;
                    while target_yaw > std::f32::consts::PI {
                        target_yaw -= std::f32::consts::TAU;
                    }
                    while target_yaw < -std::f32::consts::PI {
                        target_yaw += std::f32::consts::TAU;
                    }
                    let mut dyaw = target_yaw - *player_yaw;
                    while dyaw > std::f32::consts::PI {
                        dyaw -= std::f32::consts::TAU;
                    }
                    while dyaw < -std::f32::consts::PI {
                        dyaw += std::f32::consts::TAU;
                    }
                    let yaw_step = std::f32::consts::TAU * dt;
                    *player_yaw += dyaw.clamp(-yaw_step, yaw_step);
                }
            }
        }
        self.update_inner(dt, player, enemies, *player_pos, *player_yaw, false);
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

        // Validate enemy existence and status
        let enemy = match enemies.get_mut(self.enemy_idx) {
            Some(e) if BestiaryId::from_species(e.species()) == Some(self.species) => e,
            _ => {
                // Enemy array modified or enemy despawned: abort immediately to prevent ghost holds
                self.terminate(player, None);
                return;
            }
        };

        // If player broke free via external struggle input handler (e.g. player.mode != Held), trigger recoil
        if player.mode != CombatMode::Held
            && player.mode != CombatMode::Dying
            && player.mode != CombatMode::Dead
        {
            self.trigger_breakout_recoil(player, enemy, player_yaw);
            return;
        }

        // If enemy died, got knocked down, or was externally flinched from damage during the hold, release James immediately
        if enemy.is_dead()
            || enemy.is_downed()
            || (self.phase != GrapplePhase::BreakingOut && enemy.stats().flinch_timer > 0.0)
        {
            self.terminate(player, Some(enemy));
            return;
        }

        self.elapsed_time += dt;
        self.anime_counter += dt * 30.0; // 30Hz anime counter

        // Maintain horizontal physical anchoring coupling (PlayerCheckHuggedPos) during latch and hold.
        // Preserve authentic PS2 vertical elevation for ceiling/hover bosses (`FleshLips` `-1640 mm`
        // `enIKEInitData` `0x00150b50`, `MaryBoss` rooftop hover `0x007b1388`) so they never drop
        // into the floor (`player_pos.y = 0.0`) during or after a grapple (`SH2-385`).
        if self.phase == GrapplePhase::Latching || self.phase == GrapplePhase::Holding {
            if move_enemy_instead_of_player {
                let (creature_pos, creature_yaw) =
                    compute_creature_grapple_transform(self.species, player_pos, player_yaw);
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
                self.phase = GrapplePhase::Holding;
            }
            GrapplePhase::Holding => {
                enemy.advance_grapple_anim_substate();
                // Synchronize struggle gauge with player struggle meter if it was modified externally.
                // Authentic `PlayerCheckHuggingButton` (0x0021c360): ZERO passive time decay —
                // `struggle_gauge` only decreases when button/stick triggers are pressed.
                if player.struggle_meter < self.struggle_gauge {
                    self.struggle_gauge = player.struggle_meter;
                }
                player.struggle_meter = self.struggle_gauge;

                // Apply authentic PS2 gripping damage over time (respecting `god_mode`)
                if !player.god_mode {
                    player.health = (player.health - self.spec.hold_dps * dt).max(0.0);
                }

                if player.health <= 0.0 {
                    self.terminate(player, Some(enemy));
                    player.enter_dying();
                    return;
                }

                // Check for breakout: transition to BreakingOut phase where James executes shove (aid 130)
                if self.struggle_gauge <= 0.0 {
                    self.phase = GrapplePhase::BreakingOut;
                    self.breakout_timer = 0.0;

                    // Release creature grab binding and push creature back with recoil flinch
                    // (`en{SCU,MKN,NSE}CtrlDamage` `0x00162bf0`/`0x001558a0`/`0x00158750`: 15 frames
                    // @ 30 Hz = `0.5s` headless fallback stagger window when `.anm` end is absent).
                    enemy.set_attacking(false);
                    enemy.stats_mut().flinch_timer = 0.5;

                    let backward = Vec3::new(player_yaw.sin(), 0.0, player_yaw.cos());
                    let pushed = enemy.position() + backward * 250.0;
                    enemy.set_position(pushed);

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
                // Play full breakout clip duration from `JamesStageClips::*_RELEASE`
                // (`crates/sh2-core/src/animation/tables.rs`, `15.0 fps`), without an arbitrary cap.
                let breakout_duration = self.spec.james_breakout_clip.duration_seconds();
                if self.breakout_timer >= breakout_duration {
                    self.terminate(player, Some(enemy));
                }
            }
            GrapplePhase::Terminated => {}
        }
    }

    /// Trigger authentic PS2 recoil pushback on the creature and start breakout.
    pub fn trigger_breakout_recoil(
        &mut self,
        player: &mut CombatController,
        enemy: &mut EnemyActor,
        player_yaw: f32,
    ) {
        self.phase = GrapplePhase::Terminated;

        enemy.set_attacking(false);
        enemy.stats_mut().flinch_timer = 0.5;

        // Authentic PS2 recoil: push creature backward away from James
        let backward = Vec3::new(player_yaw.sin(), 0.0, player_yaw.cos());
        let pushed = enemy.position() + backward * 250.0;
        enemy.set_position(pushed);

        if let Some(recoil_clip) = self.spec.creature_breakout_clip {
            enemy.anim_mut().transition_to(
                CreatureAnimStateKind::Flinch,
                recoil_clip,
                0.0,
                None,
                None,
            );
        }

        // `m3_play_2d.c:1648-1650`: exiting `lower_st == 0x19` sets `_DAT_003c83d8 = 2.0f`.
        if player.mode == CombatMode::Held {
            player.mode = CombatMode::Hurt;
            player.struggle_meter = 0.0;
            player.invulnerability_timer = PLAYER_POST_HURT_INVULN_SECS;
            player.anim_frame = 0.0;
            player.clip_length = 18.0;
        }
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
            // `m3_play_2d.c:1648-1650` & `shBattleNoDamageHumanJames` `0x00124d10`:
            // post-grapple invulnerability (`_DAT_003c83d8 = 2.0f`).
            player.invulnerability_timer = PLAYER_POST_HURT_INVULN_SECS;
        }
    }

    /// Retrieve the authentic animation clip James should play right now based on active phase.
    #[inline]
    pub fn active_player_clip(&self) -> AnimationClip {
        match self.phase {
            GrapplePhase::Latching | GrapplePhase::Holding => self.spec.james_struggle_clip,
            GrapplePhase::BreakingOut => self.spec.james_breakout_clip,
            GrapplePhase::Terminated => self.spec.james_breakout_clip,
        }
    }

    /// Returns true if the session is fully finished and ready to be dropped.
    #[inline]
    pub fn is_finished(&self) -> bool {
        self.phase == GrapplePhase::Terminated
    }
}
