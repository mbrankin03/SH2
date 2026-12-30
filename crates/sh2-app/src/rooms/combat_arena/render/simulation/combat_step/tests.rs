use super::species_emits_hit_blood_splash;
use sh2_core::ai::creatures::EnemySpecies;

#[test]
fn sh2_451_blood_splash_suppressed_for_pyramid_head_and_twin_ph() {
    assert!(!species_emits_hit_blood_splash(EnemySpecies::PyramidHead));
    assert!(!species_emits_hit_blood_splash(
        EnemySpecies::TwinPyramidHead
    ));
    assert!(species_emits_hit_blood_splash(EnemySpecies::LyingFigure));
    assert!(species_emits_hit_blood_splash(EnemySpecies::Mannequin));
    assert!(species_emits_hit_blood_splash(EnemySpecies::Nurse));
    assert!(species_emits_hit_blood_splash(EnemySpecies::FleshLips));
    assert!(species_emits_hit_blood_splash(EnemySpecies::AbstractDaddy));
    assert!(species_emits_hit_blood_splash(EnemySpecies::Eddie));
    assert!(species_emits_hit_blood_splash(EnemySpecies::MaryBoss));
}
