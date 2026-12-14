//! Deterministic seeded combat & Maria companion soak tests across all 12 enemy species (`SH2-292`).
//!
//! Exercises:
//! 1. James solo (`WeaponGrip::Handgun` and `WeaponGrip::WoodenPlank`) vs all 12 `EnemySpecies`.
//! 2. James + companion Maria (`ai.maria.is_present = true`, `MariaCheckDamage` `0x002270d0`,
//!    `mar_muteki_set` `0x002249c0` `2.0 s` invulnerability) vs all 12 `EnemySpecies`.
//! 3. Playable *Born from a Wish* Maria (`WeaponGrip::MariaRevolver` and `WeaponGrip::MariaChineseCleaver`)
//!    vs all 12 `EnemySpecies`.
//! 4. Retail `.cld`-backed combat soak inside `ap30.cld` when retail assets are present on disk.

use sh2_assets::formats::cld::parse_cld;
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::campaign::soak_bot::{CombatSoakConfig, CombatSoakHarness, ALL_SOAK_ENEMY_SPECIES};
use sh2_core::collision::CollisionWorld;
use sh2_core::combat::WeaponGrip;

use super::retail_resolver_if_present;

#[test]
fn sh2_292_combat_soak_all_species_james_solo_and_deterministic() {
    let cfg = CombatSoakConfig {
        seed: 0x292C_0001,
        difficulty: DifficultyLevel::Normal,
        ticks_per_species: 150,
        is_playable_maria: false,
        spawn_companion_maria: false,
        weapon: WeaponGrip::Handgun,
        verify_damage_and_invuln: true,
        verify_grapple_escape: true,
    };

    let rep1 = CombatSoakHarness::run(&cfg, &ALL_SOAK_ENEMY_SPECIES, None);
    let rep2 = CombatSoakHarness::run(&cfg, &ALL_SOAK_ENEMY_SPECIES, None);

    assert!(
        rep1.is_clean(),
        "James solo combat soak failed: {:?}",
        rep1.results
            .iter()
            .filter(|r| r.failure_reason.is_some() || !r.all_transforms_finite)
            .collect::<Vec<_>>()
    );
    assert_eq!(rep1.results.len(), 12);
    // Standard grounded killable species that must register live Handgun hits
    // (excluding invincible Pyramid Head, hovering MaryBoss, grapple-rush Abstract Daddy,
    // and under-grating Mandarin).
    let standard_killable = [
        EnemySpecies::LyingFigure,
        EnemySpecies::Mannequin,
        EnemySpecies::Creeper,
        EnemySpecies::FleshLips,
        EnemySpecies::Eddie,
        EnemySpecies::Nurse,
    ];
    for r in &rep1.results {
        assert!(
            r.player_invuln_verified,
            "{:?} invuln not verified",
            r.species
        );
        assert!(
            r.grapple_escape_verified,
            "{:?} grapple escape not verified",
            r.species
        );
        if standard_killable.contains(&r.species) {
            assert!(
                r.damage_dealt_to_enemy > 0.0,
                "James Handgun soak must deal live damage to killable species {:?} (dealt={})",
                r.species,
                r.damage_dealt_to_enemy
            );
        }
    }
    assert_eq!(
        rep1, rep2,
        "Identical seeds must produce identical CombatSoakReport outputs"
    );
}

#[test]
fn sh2_292_combat_soak_all_species_with_companion_maria() {
    let cfg = CombatSoakConfig {
        seed: 0x292C_0002,
        difficulty: DifficultyLevel::Normal,
        ticks_per_species: 120,
        is_playable_maria: false,
        spawn_companion_maria: true,
        weapon: WeaponGrip::WoodenPlank,
        verify_damage_and_invuln: true,
        verify_grapple_escape: true,
    };

    let report = CombatSoakHarness::run(&cfg, &ALL_SOAK_ENEMY_SPECIES, None);
    assert!(report.companion_maria_present);
    assert!(
        report.is_clean(),
        "Companion Maria combat soak failed: {:?}",
        report
            .results
            .iter()
            .filter(|r| r.failure_reason.is_some() || !r.all_transforms_finite)
            .collect::<Vec<_>>()
    );
    for r in &report.results {
        assert!(
            r.player_invuln_verified && r.maria_invuln_verified && r.grapple_escape_verified,
            "{:?} failed combat/Maria invariant: {r:?}",
            r.species
        );
    }
}

#[test]
fn sh2_292_combat_soak_all_species_playable_bfw_maria() {
    for weapon in [WeaponGrip::MariaRevolver, WeaponGrip::MariaChineseCleaver] {
        let cfg = CombatSoakConfig {
            seed: 0x292C_0003,
            difficulty: DifficultyLevel::Normal,
            ticks_per_species: 120,
            is_playable_maria: true,
            spawn_companion_maria: false,
            weapon,
            verify_damage_and_invuln: true,
            verify_grapple_escape: true,
        };

        let report = CombatSoakHarness::run(&cfg, &ALL_SOAK_ENEMY_SPECIES, None);
        assert!(report.is_playable_maria);
        assert!(!report.companion_maria_present);
        assert!(
            report.is_clean(),
            "Playable BFaW Maria ({weapon:?}) combat soak failed: {:?}",
            report
                .results
                .iter()
                .filter(|r| r.failure_reason.is_some() || !r.all_transforms_finite)
                .collect::<Vec<_>>()
        );
        if weapon == WeaponGrip::MariaRevolver {
            for sp in [
                EnemySpecies::LyingFigure,
                EnemySpecies::Mannequin,
                EnemySpecies::Nurse,
            ] {
                let res = report
                    .results
                    .iter()
                    .find(|r| r.species == sp)
                    .expect("species present in report");
                assert!(
                    res.damage_dealt_to_enemy > 0.0,
                    "Playable Maria Revolver must deal live damage to {:?} (dealt={})",
                    sp,
                    res.damage_dealt_to_enemy
                );
            }
        }
    }
}

#[test]
fn sh2_292_combat_soak_with_retail_cld_collision_world() {
    let Some(resolver) = retail_resolver_if_present("bg/ap/ap30.cld") else {
        return;
    };
    let cld_path = resolver
        .resolve_file("bg/ap/ap30.cld")
        .expect("ap30.cld verified present");
    let bytes = std::fs::read(&cld_path).expect("read ap30.cld");
    let cld = parse_cld(&bytes).expect("parse ap30.cld");
    let world = CollisionWorld::from_cld(&cld);

    let cfg = CombatSoakConfig {
        seed: 0x292C_0004,
        difficulty: DifficultyLevel::Hard,
        ticks_per_species: 120,
        is_playable_maria: false,
        spawn_companion_maria: true,
        weapon: WeaponGrip::Handgun,
        verify_damage_and_invuln: true,
        verify_grapple_escape: true,
    };
    let indoor_species = [
        EnemySpecies::LyingFigure,
        EnemySpecies::Mannequin,
        EnemySpecies::Creeper,
        EnemySpecies::Nurse,
    ];
    let report = CombatSoakHarness::run(&cfg, &indoor_species, Some(&world));
    assert!(
        report.is_clean(),
        "Retail ap30.cld combat soak failed: {:?}",
        report.results
    );
}
