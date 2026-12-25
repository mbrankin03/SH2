//! Live 60 Hz boss encounter scenarios across all 6 Silent Hill 2 bosses:
//! Pyramid Head, Flesh Lips, Abstract Daddy, Eddie (Room 1 & 2), Twin Pyramid Heads, and Mary Boss.

use glam::Vec3;
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::{AiBossEvents, AiSubsystem};
use sh2_core::combat::{ATK_HUNTING_RIFLE, ATK_SHOTGUN};

use super::check_ai_invariants;
use super::report::CombatAuditEntry;

const DT: f32 = 1.0 / 60.0;

/// Runs all 6 boss encounter scenarios through the live `AiSubsystem` pipeline.
pub fn run_all_boss_scenarios() -> Vec<CombatAuditEntry> {
    vec![
        boss_pyramid_head_stairwell(),
        boss_flesh_lips_hospital(),
        boss_abstract_daddy_labyrinth(),
        boss_eddie_meat_locker(),
        boss_twin_pyramid_heads(),
        boss_mary_final_roof(),
    ]
}

fn merge_events(dst: &mut AiBossEvents, src: AiBossEvents) {
    dst.first_tunnel_scu_defeated |= src.first_tunnel_scu_defeated;
    dst.ph_battle_end_started |= src.ph_battle_end_started;
    dst.ph_battle_end_complete |= src.ph_battle_end_complete;
    dst.flesh_lips_battle_cleared |= src.flesh_lips_battle_cleared;
    dst.abstract_daddy_defeated |= src.abstract_daddy_defeated;
    dst.eddie_room1_escaped |= src.eddie_room1_escaped;
    dst.eddie_room2_dead |= src.eddie_room2_dead;
    dst.twin_ph_suicide_ready |= src.twin_ph_suicide_ready;
    dst.mary_phase1_cleared |= src.mary_phase1_cleared;
    dst.mary_ending_triggered |= src.mary_ending_triggered;
}

fn boss_pyramid_head_stairwell() -> CombatAuditEntry {
    let mut notes = Vec::new();
    let mut ai = AiSubsystem::default();
    ai.spawn_enemy(
        EnemySpecies::PyramidHead,
        100,
        Vec3::new(0.0, 0.0, 2600.0),
        std::f32::consts::PI,
    );
    let shotgun = &ATK_SHOTGUN;
    let mut events = AiBossEvents::default();
    let mut invariants_ok = true;
    let mut ticks = 0usize;

    for t in 0..14_000 {
        ai.update(Vec3::ZERO, 0.0, true, false, true, DT);
        ticks += 1;
        if !check_ai_invariants(&ai, &mut notes) {
            invariants_ok = false;
            break;
        }
        if t % 30 == 0 {
            ai.apply_hit_to_enemy(0, shotgun, [0.0, 1.0]);
        } else {
            ai.enemies[0].stats_mut().reset_multi_hit_if_idle();
        }
        merge_events(&mut events, ai.consume_boss_events());
        if events.ph_battle_end_started || events.ph_battle_end_complete {
            break;
        }
    }

    let goal_ok = events.ph_battle_end_started || events.ph_battle_end_complete;
    if !goal_ok {
        notes.push(
            "Pyramid Head never triggered stairwell retreat (ph_battle_end_started)".to_string(),
        );
    }
    CombatAuditEntry::new(
        "boss_pyramid_head",
        "Boss 1: Pyramid Head (Apartments Stairwell)",
        ticks,
        invariants_ok,
        goal_ok,
        notes,
    )
}

fn boss_flesh_lips_hospital() -> CombatAuditEntry {
    let mut notes = Vec::new();
    let mut ai = AiSubsystem::default();
    ai.spawn_enemy(
        EnemySpecies::FleshLips,
        200,
        Vec3::new(0.0, 0.0, 2000.0),
        std::f32::consts::PI,
    );
    let rifle = &ATK_HUNTING_RIFLE;
    let mut events = AiBossEvents::default();
    let mut invariants_ok = true;
    let mut ticks = 0usize;

    for t in 0..24_000 {
        ai.update(Vec3::ZERO, 0.0, true, false, true, DT);
        ticks += 1;
        if !check_ai_invariants(&ai, &mut notes) {
            invariants_ok = false;
            break;
        }
        if t % 15 == 0 && t >= 60 && ai.enemies[0].stats().health > 0.0 {
            ai.apply_hit_to_enemy(0, rifle, [0.0, 1.0]);
        } else {
            ai.enemies[0].stats_mut().reset_multi_hit_if_idle();
        }
        merge_events(&mut events, ai.consume_boss_events());
        if events.flesh_lips_battle_cleared {
            break;
        }
    }

    let goal_ok = events.flesh_lips_battle_cleared;
    if !goal_ok {
        notes.push(format!(
            "Flesh Lips did not emit flesh_lips_battle_cleared (hp={:.1})",
            ai.enemies[0].stats().health
        ));
    }
    CombatAuditEntry::new(
        "boss_flesh_lips",
        "Boss 2: Flesh Lips (Brookhaven Hospital)",
        ticks,
        invariants_ok,
        goal_ok,
        notes,
    )
}

fn boss_abstract_daddy_labyrinth() -> CombatAuditEntry {
    let mut notes = Vec::new();
    let mut ai = AiSubsystem::default();
    // Subtype 6 = Labyrinth boss encounter (`enPAPInitData` `SLUS 0x0015a060`: `is_boss = true`)
    ai.spawn_enemy_with_variant(
        EnemySpecies::AbstractDaddy,
        300,
        Vec3::new(0.0, 0.0, 2200.0),
        std::f32::consts::PI,
        sh2_core::ai::EnemySpawnVariant {
            is_dark_nurse: false,
            sub_type: 6,
            raw_kind: 0x204,
        },
    );
    let rifle = &ATK_HUNTING_RIFLE;
    let mut events = AiBossEvents::default();
    let mut invariants_ok = true;
    let mut ticks = 0usize;

    for t in 0..7200 {
        let e_pos = ai.enemies[0].position();
        let kite_player = Vec3::new(e_pos.x, 0.0, e_pos.z - 3000.0);
        ai.update(kite_player, 0.0, true, false, true, DT);
        ticks += 1;
        if !check_ai_invariants(&ai, &mut notes) {
            invariants_ok = false;
            break;
        }
        if t % 30 == 0 && !ai.enemies[0].is_downed() && ai.enemies[0].stats().health > 0.0 {
            ai.apply_hit_to_enemy(0, rifle, [0.0, 1.0]);
        } else {
            ai.enemies[0].stats_mut().reset_multi_hit_if_idle();
        }
        merge_events(&mut events, ai.consume_boss_events());
        if events.abstract_daddy_defeated {
            break;
        }
    }

    let goal_ok = events.abstract_daddy_defeated;
    if !goal_ok {
        let diag = match &ai.enemies[0].controller {
            sh2_core::ai::ActiveEnemy::AbstractDaddy(e) => format!(
                "state={:?} sub={} hp={:.1} end={:.1} multi={} anim_fin={}",
                e.state,
                e.sub_state,
                e.stats.health,
                e.stats.endurance,
                e.stats.multi_hit_count,
                e.anim_finished
            ),
            _ => String::new(),
        };
        notes.push(format!(
            "Abstract Daddy did not emit abstract_daddy_defeated ({diag})"
        ));
    }
    CombatAuditEntry::new(
        "boss_abstract_daddy",
        "Boss 3: Abstract Daddy (Labyrinth)",
        ticks,
        invariants_ok,
        goal_ok,
        notes,
    )
}

fn boss_eddie_meat_locker() -> CombatAuditEntry {
    let mut notes = Vec::new();
    let mut ai = AiSubsystem::default();
    // Subtype 6 = Room 2 lethal encounter (`enEDBInitData` `is_room2`)
    ai.spawn_enemy_with_variant(
        EnemySpecies::Eddie,
        400,
        Vec3::new(0.0, 0.0, 2800.0),
        std::f32::consts::PI,
        sh2_core::ai::EnemySpawnVariant {
            is_dark_nurse: false,
            sub_type: 6,
            raw_kind: 0x205,
        },
    );
    let rifle = &ATK_HUNTING_RIFLE;
    let mut events = AiBossEvents::default();
    let mut invariants_ok = true;
    let mut ticks = 0usize;

    for t in 0..36_000 {
        ai.update(Vec3::ZERO, 0.0, true, false, true, DT);
        ticks += 1;
        if !check_ai_invariants(&ai, &mut notes) {
            invariants_ok = false;
            break;
        }
        if t % 20 == 0 && ai.enemies[0].stats().health > 0.0 {
            ai.apply_hit_to_enemy(0, rifle, [0.0, 1.0]);
        } else {
            ai.enemies[0].stats_mut().reset_multi_hit_if_idle();
        }
        merge_events(&mut events, ai.consume_boss_events());
        if events.eddie_room2_dead {
            break;
        }
    }

    let goal_ok = events.eddie_room2_dead;
    if !goal_ok {
        notes.push(format!(
            "Eddie Room 2 did not emit eddie_room2_dead (hp={:.1})",
            ai.enemies[0].stats().health
        ));
    }
    CombatAuditEntry::new(
        "boss_eddie",
        "Boss 4: Eddie Dombrowski (Meat Locker)",
        ticks,
        invariants_ok,
        goal_ok,
        notes,
    )
}

fn boss_twin_pyramid_heads() -> CombatAuditEntry {
    let mut notes = Vec::new();
    let mut ai = AiSubsystem::default();
    ai.spawn_enemy(
        EnemySpecies::TwinPyramidHead,
        500,
        Vec3::new(-1200.0, 0.0, 2600.0),
        std::f32::consts::PI,
    );
    ai.spawn_enemy(
        EnemySpecies::TwinPyramidHead,
        501,
        Vec3::new(1200.0, 0.0, 2600.0),
        std::f32::consts::PI,
    );
    let rifle = &ATK_HUNTING_RIFLE;
    let mut events = AiBossEvents::default();
    let mut invariants_ok = true;
    let mut ticks = 0usize;

    for t in 0..24_000 {
        ai.update(Vec3::ZERO, 0.0, true, false, true, DT);
        ticks += 1;
        if !check_ai_invariants(&ai, &mut notes) {
            invariants_ok = false;
            break;
        }
        if t % 20 == 0 {
            if ai.enemies[0].stats().health > 0.0 {
                ai.apply_hit_to_enemy(0, rifle, [0.0, 1.0]);
            }
            if ai.enemies[1].stats().health > 0.0 {
                ai.apply_hit_to_enemy(1, rifle, [0.0, 1.0]);
            }
        } else {
            ai.enemies[0].stats_mut().reset_multi_hit_if_idle();
            ai.enemies[1].stats_mut().reset_multi_hit_if_idle();
        }
        merge_events(&mut events, ai.consume_boss_events());
        if events.twin_ph_suicide_ready {
            break;
        }
    }

    let goal_ok = events.twin_ph_suicide_ready;
    if !goal_ok {
        notes.push(format!(
            "Twin Pyramid Heads did not emit twin_ph_suicide_ready (hp0={:.1}, hp1={:.1})",
            ai.enemies[0].stats().health,
            ai.enemies[1].stats().health
        ));
    }
    CombatAuditEntry::new(
        "boss_twin_pyramid_heads",
        "Boss 5: Twin Pyramid Heads (Hotel Lobby)",
        ticks,
        invariants_ok,
        goal_ok,
        notes,
    )
}

fn boss_mary_final_roof() -> CombatAuditEntry {
    let mut notes = Vec::new();
    let mut ai = AiSubsystem::default();
    ai.spawn_enemy(
        EnemySpecies::MaryBoss,
        600,
        Vec3::new(0.0, 0.0, 3200.0),
        std::f32::consts::PI,
    );
    let rifle = &ATK_HUNTING_RIFLE;
    let mut events = AiBossEvents::default();
    let mut invariants_ok = true;
    let mut ticks = 0usize;

    for t in 0..36_000 {
        ai.update(Vec3::ZERO, 0.0, true, false, true, DT);
        ticks += 1;
        if !check_ai_invariants(&ai, &mut notes) {
            invariants_ok = false;
            break;
        }
        if t % 20 == 0 && ai.enemies[0].stats().health > 0.0 {
            ai.apply_hit_to_enemy(0, rifle, [0.0, 1.0]);
        } else {
            ai.enemies[0].stats_mut().reset_multi_hit_if_idle();
        }
        merge_events(&mut events, ai.consume_boss_events());
        if events.mary_phase1_cleared || events.mary_ending_triggered {
            break;
        }
    }

    let goal_ok = events.mary_phase1_cleared || events.mary_ending_triggered;
    if !goal_ok {
        notes.push(format!(
            "Mary/Maria Final Boss did not emit mary_phase1_cleared / mary_ending_triggered (hp={:.1})",
            ai.enemies[0].stats().health
        ));
    }
    CombatAuditEntry::new(
        "boss_mary_final",
        "Boss 6: Mary / Maria Final Boss (Hotel Roof)",
        ticks,
        invariants_ok,
        goal_ok,
        notes,
    )
}
