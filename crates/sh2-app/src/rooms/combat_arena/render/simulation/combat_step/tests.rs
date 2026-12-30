use super::{species_emits_hit_blood_splash, CombatSimScratch};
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

#[test]
fn sh2_506_combat_sim_scratch_clears_len_while_retaining_capacity() {
    let mut scratch = CombatSimScratch::default();
    scratch.triggered_sfx.push(11021);
    scratch.triggered_vol_sfx.push((11021, 0.9));
    scratch
        .triggered_enemy_sfx
        .push(sh2_core::ai::EnemySfxEvent::call(
            0x30d4,
            [0.0, 0.0, 0.0],
            1.0,
            true,
        ));
    scratch.residual_sfx.push(11027);
    scratch.residual_vol_sfx.push((11027, 0.8));
    scratch
        .residual_enemy_sfx
        .push(sh2_core::ai::EnemySfxEvent::call(
            0x30d5,
            [0.0, 0.0, 0.0],
            1.0,
            false,
        ));
    scratch.prev_enemy_states.push((100.0, false));
    scratch.newly_queued_hit_sfx.push((11030, 1.0));
    scratch.impact_handled_mask.push(true);

    let caps = (
        scratch.triggered_sfx.capacity(),
        scratch.triggered_vol_sfx.capacity(),
        scratch.triggered_enemy_sfx.capacity(),
        scratch.residual_sfx.capacity(),
        scratch.residual_vol_sfx.capacity(),
        scratch.residual_enemy_sfx.capacity(),
        scratch.prev_enemy_states.capacity(),
        scratch.newly_queued_hit_sfx.capacity(),
        scratch.impact_handled_mask.capacity(),
    );
    scratch.clear_for_step();

    assert!(scratch.triggered_sfx.is_empty());
    assert!(scratch.triggered_vol_sfx.is_empty());
    assert!(scratch.triggered_enemy_sfx.is_empty());
    assert!(scratch.residual_sfx.is_empty());
    assert!(scratch.residual_vol_sfx.is_empty());
    assert!(scratch.residual_enemy_sfx.is_empty());
    assert!(scratch.prev_enemy_states.is_empty());
    assert!(scratch.newly_queued_hit_sfx.is_empty());
    assert!(scratch.impact_handled_mask.is_empty());
    assert_eq!(scratch.triggered_sfx.capacity(), caps.0);
    assert_eq!(scratch.triggered_vol_sfx.capacity(), caps.1);
    assert_eq!(scratch.triggered_enemy_sfx.capacity(), caps.2);
    assert_eq!(scratch.residual_sfx.capacity(), caps.3);
    assert_eq!(scratch.residual_vol_sfx.capacity(), caps.4);
    assert_eq!(scratch.residual_enemy_sfx.capacity(), caps.5);
    assert_eq!(scratch.prev_enemy_states.capacity(), caps.6);
    assert_eq!(scratch.newly_queued_hit_sfx.capacity(), caps.7);
    assert_eq!(scratch.impact_handled_mask.capacity(), caps.8);
}
