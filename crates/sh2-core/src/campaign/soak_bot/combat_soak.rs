//! Deterministic seeded combat & companion Maria soak harness (`SH2-292`).
//!
//! Exercises all 12 Silent Hill 2 enemy species (`EnemySpecies`) with:
//! - James (`CombatController::new(is_easy, false)`),
//! - Companion Maria (`ai.maria.is_present = true`, `MariaInitOnConnect` `0x00227e30`,
//!   `MariaCheckDamage` `0x002270d0` / `0x0052d630`, `mar_muteki_set` `0x002249c0`), and
//! - Playable *Born from a Wish* Maria (`CombatController::new(is_easy, true)` with
//!   `WeaponGrip::MariaRevolver` / `WeaponGrip::MariaChineseCleaver`).
//!
//! Ground truth touchpoints:
//! - `shBattleExecAttackQueue` (`SLUS_202.28` `0x00123760` / `sh2pc.exe` `0x00544f90`)
//! - `enExecTask` (`SLUS_202.28` `0x001413f0`)
//! - `PlayerCheckDamage` (`SLUS_202.28` `0x00108560`) & `PLAYER_POST_HURT_INVULN_SECS` (`2.0 s`)
//! - `PlayerCheckHuggingAttack` (`0x00110070` / `0x005340b0`) & `PlayerCheckHuggingButton` (`0x0021c360`)
//! - `Sh2Rng` (`sh2pc.exe` `0x00448810` / `0x00448830`).

use glam::Vec3;

use crate::ai::creatures::EnemySpecies;
use crate::ai::maria::{MariaMainState, MARIA_INVULN_SECS};
use crate::ai::sensory::DifficultyLevel;
use crate::campaign::golden_path::GOLDEN_PATH_DT_60HZ;
use crate::collision::CollisionWorld;
use crate::combat::controller::PLAYER_POST_HURT_INVULN_SECS;
use crate::combat::{
    CombatArena, CombatController, CombatInputSnapshot, CombatMode, CombatRng, WeaponGrip,
};
use crate::events::Sh2Rng;

use super::DEFAULT_SOAK_SEED;

/// All 12 Silent Hill 2 enemy species covered by [`CombatSoakHarness`] (`Enemy_List` `0x88d408`).
pub const ALL_SOAK_ENEMY_SPECIES: [EnemySpecies; 12] = [
    EnemySpecies::LyingFigure,
    EnemySpecies::Mannequin,
    EnemySpecies::Creeper,
    EnemySpecies::FleshLips,
    EnemySpecies::AbstractDaddy,
    EnemySpecies::Eddie,
    EnemySpecies::MaryBoss,
    EnemySpecies::Nurse,
    EnemySpecies::PyramidHead,
    EnemySpecies::TwinPyramidHead,
    EnemySpecies::Mandarin,
    EnemySpecies::RoomInsect,
];

/// Fixed 60 Hz struggle escape tick budget (`PlayerCheckHuggingButton` `0x0021c360`, `SH2-292`).
const GRAPPLE_ESCAPE_MAX_TICKS: usize = 90;

/// Configuration for [`CombatSoakHarness`] (`SH2-292`).
#[derive(Debug, Clone, PartialEq)]
pub struct CombatSoakConfig {
    /// Deterministic PRNG seed (`Sh2Rng` `0x00448810`).
    pub seed: u32,
    /// Action difficulty level (`DifficultyLevel`).
    pub difficulty: DifficultyLevel,
    /// Number of 60 Hz ticks to simulate per enemy species encounter.
    pub ticks_per_species: usize,
    /// `true` for playable *Born from a Wish* Maria, `false` for James.
    pub is_playable_maria: bool,
    /// When `true` (and `!is_playable_maria`), spawns companion Maria (`ai.maria.is_present = true`).
    pub spawn_companion_maria: bool,
    /// Weapon equipped by the player during the encounter.
    pub weapon: WeaponGrip,
    /// Verify `PlayerCheckDamage` (`0x00108560`) and `MariaCheckDamage` (`0x002270d0`) invulnerability windows.
    pub verify_damage_and_invuln: bool,
    /// Verify `PlayerCheckHuggingButton` (`0x0021c360`) grapple struggle escape without deadlock.
    pub verify_grapple_escape: bool,
}

impl Default for CombatSoakConfig {
    fn default() -> Self {
        Self {
            seed: DEFAULT_SOAK_SEED,
            difficulty: DifficultyLevel::Normal,
            ticks_per_species: 180,
            is_playable_maria: false,
            spawn_companion_maria: false,
            weapon: WeaponGrip::Handgun,
            verify_damage_and_invuln: true,
            verify_grapple_escape: true,
        }
    }
}

/// Per-species combat soak verification result (`SH2-292`).
#[derive(Debug, Clone, PartialEq)]
pub struct CombatSoakSpeciesResult {
    /// Enemy species exercised.
    pub species: EnemySpecies,
    /// Total 60 Hz ticks simulated in this encounter.
    pub ticks_executed: usize,
    /// Cumulative damage dealt to enemies of this species (HP).
    pub damage_dealt_to_enemy: f32,
    /// Whether the player took damage and observed an active `invulnerability_timer` window.
    pub player_invuln_verified: bool,
    /// Whether companion Maria took damage and observed an active `invuln_timer` window.
    pub maria_invuln_verified: bool,
    /// Whether grapple escape (`CombatMode::Held` -> `Hurt`/`Free`) completed cleanly.
    pub grapple_escape_verified: bool,
    /// Whether all player, enemy, and Maria positions/yaws/HP stayed strictly finite.
    pub all_transforms_finite: bool,
    /// Optional failure diagnostic message if any invariant failed.
    pub failure_reason: Option<String>,
}

/// Aggregate report across all species exercised by [`CombatSoakHarness`] (`SH2-292`).
#[derive(Debug, Clone, PartialEq)]
pub struct CombatSoakReport {
    /// Deterministic seed used for the combat soak (`Sh2Rng` `0x00448810`).
    pub seed: u32,
    /// Whether the player was playable *Born from a Wish* Maria.
    pub is_playable_maria: bool,
    /// Whether companion Maria was active (`ai.maria.is_present = true`).
    pub companion_maria_present: bool,
    /// Per-species encounter results.
    pub results: Vec<CombatSoakSpeciesResult>,
}

impl CombatSoakReport {
    /// Returns `true` when every species encounter stayed finite with zero failures.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        !self.results.is_empty()
            && self
                .results
                .iter()
                .all(|r| r.all_transforms_finite && r.failure_reason.is_none())
    }
}

/// Deterministic headless combat & companion Maria soak harness (`SH2-292`).
pub struct CombatSoakHarness;

impl CombatSoakHarness {
    /// Executes seeded combat encounters across `species_list` with optional `.cld` collision world.
    #[must_use]
    pub fn run(
        config: &CombatSoakConfig,
        species_list: &[EnemySpecies],
        collision: Option<&CollisionWorld>,
    ) -> CombatSoakReport {
        let mut rng = Sh2Rng::new(config.seed);
        let mut results = Vec::with_capacity(species_list.len());
        for &species in species_list {
            let sub_seed = (rng.next_i32() as u32) ^ (species as u32);
            results.push(Self::run_species(config, species, sub_seed, collision));
        }
        CombatSoakReport {
            seed: config.seed,
            is_playable_maria: config.is_playable_maria,
            companion_maria_present: config.spawn_companion_maria && !config.is_playable_maria,
            results,
        }
    }

    /// Executes one deterministic seeded combat encounter against `species`.
    fn run_species(
        config: &CombatSoakConfig,
        species: EnemySpecies,
        seed: u32,
        collision: Option<&CollisionWorld>,
    ) -> CombatSoakSpeciesResult {
        let mut rng = Sh2Rng::new(seed);
        let is_easy = matches!(
            config.difficulty,
            DifficultyLevel::Beginner | DifficultyLevel::Easy
        );
        let mut arena = CombatArena::new();
        arena.player = CombatController::new(is_easy, config.is_playable_maria);
        arena.player.equip_weapon(config.weapon);
        arena.player.loaded_rounds = [10, 6, 4, 6];
        arena.player.spare_rounds = [120, 60, 40, 60];
        arena.rng = CombatRng::new(seed);
        arena.ai.difficulty = config.difficulty;
        arena.ai.enemies.clear();
        arena.player_position = Vec3::ZERO;
        arena.player_yaw = 0.0;

        // Spawn target enemy at a deterministic range suited to the equipped weapon.
        let is_melee = matches!(
            config.weapon,
            WeaponGrip::WoodenPlank
                | WeaponGrip::SteelPipe
                | WeaponGrip::GreatKnife
                | WeaponGrip::Chainsaw
                | WeaponGrip::MariaChineseCleaver
        );
        let spawn_dist = if is_melee {
            850.0 + rng.next_f32() * 250.0
        } else {
            1400.0 + rng.next_f32() * 600.0
        };
        let spawn_y = if species == EnemySpecies::FleshLips {
            crate::ai::creatures::flesh_lips::IKE_ACTIVE_Y_MM
        } else {
            0.0
        };
        arena.ai.spawn_enemy(
            species,
            1,
            Vec3::new(0.0, spawn_y, spawn_dist),
            std::f32::consts::PI,
        );
        if species == EnemySpecies::TwinPyramidHead {
            arena.ai.spawn_enemy(
                species,
                2,
                Vec3::new(900.0, 0.0, spawn_dist + 200.0),
                std::f32::consts::PI,
            );
        }

        let companion_active = config.spawn_companion_maria && !config.is_playable_maria;
        if companion_active {
            arena.ai.maria.teleport_on_room_connect(
                arena.player_position,
                arena.player_yaw + std::f32::consts::PI,
            );
        }

        let initial_enemy_hp: f32 = arena
            .ai
            .enemies
            .iter()
            .map(|e| e.controller.health().max(0.0))
            .sum();
        let mut all_finite = true;
        let mut player_invuln_verified = false;
        let mut maria_invuln_verified = !companion_active;
        let mut grapple_escape_verified = !config.verify_grapple_escape;
        let mut failure_reason = None;
        let mut ticks_executed = 0usize;

        for tick in 0..config.ticks_per_species {
            ticks_executed += 1;

            // If grabbed during live combat, mash struggle inputs (`PlayerCheckHuggingButton` `0x0021c360`).
            if arena.player.mode == CombatMode::Held {
                arena
                    .player
                    .process_struggle_inputs(4, GOLDEN_PATH_DT_60HZ, is_easy);
                if arena.player.mode != CombatMode::Held {
                    grapple_escape_verified = true;
                }
            }

            // Aim toward the primary living enemy and fire/swing rhythmically.
            if let Some(target) = arena.ai.enemies.iter().find(|e| !e.is_dead()) {
                let d = target.position() - arena.player_position;
                arena.player_yaw = d.x.atan2(d.z);
            }

            let action_pulse = tick % 12 == 2;
            let guard_pulse = tick % 45 == 20;
            let input = CombatInputSnapshot {
                ready_held: true,
                action_pressed: action_pulse,
                action_held: action_pulse,
                guard_pressed: guard_pulse,
                guard_held: guard_pulse,
                is_running: false,
                ..Default::default()
            };

            arena.tick_with_collision_input(input, collision, GOLDEN_PATH_DT_60HZ);

            if arena.player.invulnerability_timer > 0.0 {
                player_invuln_verified = true;
            }
            if companion_active && arena.ai.maria.invuln_timer > 0.0 {
                maria_invuln_verified = true;
            }

            if !check_arena_finiteness(&arena) {
                all_finite = false;
                failure_reason = Some(format!(
                    "{species:?} produced non-finite transform/health at tick {tick}"
                ));
                break;
            }
        }

        let final_enemy_hp: f32 = arena
            .ai
            .enemies
            .iter()
            .map(|e| e.controller.health().max(0.0))
            .sum();
        let damage_dealt = (initial_enemy_hp - final_enemy_hp).max(0.0);

        // Deterministic verification of `PlayerCheckDamage` (`0x00108560`) invulnerability window.
        if failure_reason.is_none() && config.verify_damage_and_invuln {
            // Drain any active invulnerability/hurt state first.
            arena.player.invulnerability_timer = 0.0;
            arena.player.mode = CombatMode::Free;
            arena.player.health = arena.player.max_health;

            let hp_before = arena.player.health;
            arena.player.apply_damage(10.0, false);
            let hp_after_first = arena.player.health;
            let invuln_after_first = arena.player.invulnerability_timer;
            // Second immediate hit must be blocked by `PLAYER_POST_HURT_INVULN_SECS` (`2.0 s`).
            arena.player.apply_damage(10.0, false);
            let hp_after_second = arena.player.health;

            if (hp_before - hp_after_first - 10.0).abs() > 1e-3
                || (invuln_after_first - PLAYER_POST_HURT_INVULN_SECS).abs() > 1e-3
                || (hp_after_second - hp_after_first).abs() > 1e-3
            {
                failure_reason = Some(format!(
                    "{species:?} player invuln check failed (hp: {hp_before}->{hp_after_first}->{hp_after_second}, invuln={invuln_after_first})"
                ));
            } else {
                player_invuln_verified = true;
            }
        }

        // Deterministic verification of companion Maria `MariaCheckDamage` (`0x002270d0` /
        // `FUN_0052d630` `0x0052d630`) + `mar_muteki_set` (`0x002249c0` / `0x0052a60c`).
        if failure_reason.is_none() && companion_active && config.verify_damage_and_invuln {
            arena.ai.maria.invuln_timer = 0.0;
            arena.ai.maria.main_state = MariaMainState::Stand;
            let m_before = arena.ai.maria.health;
            arena.ai.maria.receive_damage(10.0, false);
            let m_after_first = arena.ai.maria.health;
            let m_invuln_during_dmg = arena.ai.maria.invuln_timer;
            // Immediate follow-up hit must be blocked while `main_state == Damaged`.
            arena.ai.maria.receive_damage(10.0, false);
            let m_after_second = arena.ai.maria.health;
            let events = arena.ai.maria.drain_damage_events();

            // Advance until the damage animation finishes so `mar_muteki_set` arms `invuln_timer`.
            for _ in 0..180 {
                if arena.ai.maria.main_state != MariaMainState::Damaged {
                    break;
                }
                arena.ai.maria.update(
                    arena.player_position,
                    arena.player_yaw,
                    &[],
                    GOLDEN_PATH_DT_60HZ,
                );
            }
            let m_invuln = arena.ai.maria.invuln_timer;
            let m_after_anim = arena.ai.maria.health;
            // Immediate hit during post-damage invulnerability must also be blocked.
            arena.ai.maria.receive_damage(10.0, false);
            let m_after_third = arena.ai.maria.health;

            if (m_before - m_after_first - 10.0).abs() > 1e-3
                || m_invuln_during_dmg != 0.0
                || (m_after_second - m_after_first).abs() > 1e-3
                || (m_invuln - MARIA_INVULN_SECS).abs() > 1e-3
                || (m_after_third - m_after_anim).abs() > 1e-3
                || events.is_empty()
            {
                failure_reason = Some(format!(
                    "{species:?} companion Maria invuln check failed (hp: {m_before}->{m_after_first}->{m_after_second}, post_anim={m_after_anim}->{m_after_third}, invuln_during={m_invuln_during_dmg}, invuln_after={m_invuln})"
                ));
            } else {
                maria_invuln_verified = true;
            }
        }

        // Deterministic verification of grapple struggle escape (`PlayerCheckHuggingButton` `0x0021c360`).
        if failure_reason.is_none() && config.verify_grapple_escape && !grapple_escape_verified {
            arena.player.mode = CombatMode::Free;
            arena.player.health = arena.player.max_health;
            arena.player.apply_grab(0.35);
            let mut escaped = false;
            for _ in 0..GRAPPLE_ESCAPE_MAX_TICKS {
                arena
                    .player
                    .process_struggle_inputs(2, GOLDEN_PATH_DT_60HZ, is_easy);
                if arena.player.mode != CombatMode::Held {
                    escaped = true;
                    break;
                }
            }
            if escaped && arena.player.invulnerability_timer > 0.0 {
                grapple_escape_verified = true;
            } else {
                failure_reason = Some(format!(
                    "{species:?} grapple escape deadlock (mode={:?}, meter={})",
                    arena.player.mode, arena.player.struggle_meter
                ));
            }
        }

        CombatSoakSpeciesResult {
            species,
            ticks_executed,
            damage_dealt_to_enemy: damage_dealt,
            player_invuln_verified,
            maria_invuln_verified,
            grapple_escape_verified,
            all_transforms_finite: all_finite && check_arena_finiteness(&arena),
            failure_reason,
        }
    }
}

/// Verifies every position, yaw, health, and timer inside `arena` is strictly finite.
fn check_arena_finiteness(arena: &CombatArena) -> bool {
    if !arena.player_position.is_finite()
        || !arena.player_yaw.is_finite()
        || !arena.player.health.is_finite()
        || !arena.player.invulnerability_timer.is_finite()
    {
        return false;
    }
    if arena.ai.maria.is_present
        && (!arena.ai.maria.position.is_finite()
            || !arena.ai.maria.yaw.is_finite()
            || !arena.ai.maria.health.is_finite()
            || !arena.ai.maria.invuln_timer.is_finite())
    {
        return false;
    }
    arena.ai.enemies.iter().all(|e| {
        e.position().is_finite() && e.yaw().is_finite() && e.controller.health().is_finite()
    })
}
