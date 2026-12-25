//! Core combat, auto-aim, weapon hitboxes, stomp finishers, and grapple scenarios.

use glam::Vec3;
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::AiSubsystem;
use sh2_core::combat::{
    compute_creature_grapple_transform, compute_grapple_coupling, cycle_auto_aim_target,
    generate_shotgun_cone_rays, select_auto_aim_target, BestiaryId, CombatRng, TargetCandidate,
    ATK_HANDGUN, ATK_PIPE_SWING, ATK_PLANK_LIGHT, ATK_SHOTGUN, ATK_STOMPS, SHOTGUN_PELLET_COUNT,
    SPEC_ABSTRACT_DADDY, SPEC_FLESH_LIPS, SPEC_MARY_BOSS, SPEC_MARY_MOTH_SWARM, SPEC_PYRAMID_HEAD,
};

use super::report::CombatAuditEntry;

const DT: f32 = 1.0 / 60.0;

/// Runs all non-boss core combat and grapple scenarios.
pub fn run_core_combat_scenarios() -> Vec<CombatAuditEntry> {
    vec![
        scenario_auto_aim_and_cycling(),
        scenario_handgun_knockdown_and_stomp(),
        scenario_shotgun_and_melee_invariants(),
        scenario_grapple_coupling_and_breakout(),
    ]
}

fn check_ai_invariants(ai: &AiSubsystem, notes: &mut Vec<String>) -> bool {
    for e in &ai.enemies {
        if !e.position().is_finite() || !e.yaw().is_finite() || !e.stats().health.is_finite() {
            notes.push(format!("non-finite enemy state for {:?}", e.species()));
            return false;
        }
        if !matches!(e.species(), EnemySpecies::RoomInsect)
            && e.is_attacking() != e.active_attack_id().is_some()
        {
            notes.push(format!(
                "is_attacking() desynced from active_attack_id() for {:?}",
                e.species()
            ));
            return false;
        }
    }
    true
}

fn scenario_auto_aim_and_cycling() -> CombatAuditEntry {
    let mut notes = Vec::new();
    let player_pos = Vec3::new(0.0, 0.0, 0.0);
    let player_yaw = 0.0f32;
    let candidates = vec![
        TargetCandidate {
            index: 0,
            position: Vec3::new(0.0, 0.0, 2200.0),
            is_dead: false,
            is_downed: false,
        },
        TargetCandidate {
            index: 1,
            position: Vec3::new(800.0, 0.0, 3200.0),
            is_dead: false,
            is_downed: false,
        },
        TargetCandidate {
            index: 2,
            position: Vec3::new(-900.0, 0.0, 4100.0),
            is_dead: true,
            is_downed: false,
        },
    ];

    let first = select_auto_aim_target(player_pos, &candidates, 6000.0, |_| true);
    let second = cycle_auto_aim_target(
        player_pos,
        player_yaw,
        first,
        1,
        &candidates,
        6000.0,
        |_| true,
    );

    let ok = first == Some(0) && second == Some(1);
    if !ok {
        notes.push(format!(
            "auto-aim lock/cycle mismatch: first={first:?}, second={second:?}"
        ));
    }

    CombatAuditEntry::new(
        "combat_auto_aim_cycle",
        "Auto-Aim Lock-On & Target Cycling",
        1,
        ok,
        ok,
        notes,
    )
}

fn scenario_handgun_knockdown_and_stomp() -> CombatAuditEntry {
    let mut notes = Vec::new();
    let mut ai = AiSubsystem::default();
    let player_pos = Vec3::new(0.0, 0.0, 0.0);
    ai.spawn_enemy(
        EnemySpecies::LyingFigure,
        1,
        Vec3::new(0.0, 0.0, 1800.0),
        std::f32::consts::PI,
    );

    let handgun = &ATK_HANDGUN;
    let stomp = &ATK_STOMPS[0];
    let mut invariants_ok = true;
    let mut ticks = 0usize;
    let mut killed = false;

    for t in 0..900 {
        ai.update(player_pos, 0.0, true, false, true, DT);
        ticks += 1;
        if !check_ai_invariants(&ai, &mut notes) {
            invariants_ok = false;
            break;
        }
        if t % 18 == 0 && !ai.enemies[0].is_dead() {
            let atk = if ai.enemies[0].is_downed() {
                stomp
            } else {
                handgun
            };
            ai.apply_hit_to_enemy(0, atk, [0.0, 1.0]);
        }
        if ai.enemies[0].is_dead() {
            killed = true;
            break;
        }
    }

    if !killed {
        notes.push(format!(
            "Lying Figure survived 900 ticks of handgun+stomp (hp={:.1})",
            ai.enemies[0].stats().health
        ));
    }

    CombatAuditEntry::new(
        "combat_handgun_stomp",
        "Handgun Knockdown & Stomp Finisher",
        ticks,
        invariants_ok,
        killed,
        notes,
    )
}

fn scenario_shotgun_and_melee_invariants() -> CombatAuditEntry {
    let mut notes = Vec::new();
    let mut rng = CombatRng::new(0xC0B47);
    let rays = generate_shotgun_cone_rays(Vec3::Z, &mut rng);
    if rays.len() != SHOTGUN_PELLET_COUNT
        || !rays
            .iter()
            .all(|d| d.is_finite() && d.length_squared() > 0.5)
    {
        notes.push(format!("invalid shotgun cone rays (count={})", rays.len()));
    }

    let mut ai = AiSubsystem::default();
    let player_pos = Vec3::ZERO;
    ai.spawn_enemy(
        EnemySpecies::Mannequin,
        10,
        Vec3::new(0.0, 0.0, 1200.0),
        std::f32::consts::PI,
    );
    ai.spawn_enemy(
        EnemySpecies::Nurse,
        11,
        Vec3::new(600.0, 0.0, 1400.0),
        std::f32::consts::PI,
    );

    let shotgun = &ATK_SHOTGUN;
    let plank = &ATK_PLANK_LIGHT;
    let pipe = &ATK_PIPE_SWING;
    let stomp = &ATK_STOMPS[0];
    let mut invariants_ok = true;
    let mut ticks = 0usize;

    for t in 0..1800 {
        ai.update(player_pos, 0.0, true, false, true, DT);
        ticks += 1;
        if !check_ai_invariants(&ai, &mut notes) {
            invariants_ok = false;
            break;
        }
        if t % 15 == 0 {
            if !ai.enemies[0].is_dead() {
                let atk = if ai.enemies[0].is_downed() {
                    stomp
                } else if t % 30 == 0 {
                    plank
                } else {
                    pipe
                };
                ai.apply_hit_to_enemy(0, atk, [0.0, 1.0]);
            }
            if !ai.enemies[1].is_dead() {
                let atk = if ai.enemies[1].is_downed() {
                    stomp
                } else {
                    shotgun
                };
                ai.apply_hit_to_enemy(1, atk, [0.0, 1.0]);
            }
        }
        if ai.enemies.iter().all(|e| e.is_dead()) {
            break;
        }
    }

    let all_dead = ai.enemies.iter().all(|e| e.is_dead());
    if !all_dead {
        notes.push("Mannequin/Nurse survived shotgun + melee sweep".to_string());
    }

    CombatAuditEntry::new(
        "combat_shotgun_melee",
        "Shotgun Cone + Melee Hitback (Mannequin & Nurse)",
        ticks,
        invariants_ok,
        all_dead && notes.is_empty(),
        notes,
    )
}

fn scenario_grapple_coupling_and_breakout() -> CombatAuditEntry {
    let mut notes = Vec::new();
    let specs = [
        ("PyramidHead", BestiaryId::PyramidHead, SPEC_PYRAMID_HEAD),
        ("FleshLips", BestiaryId::FleshLips, SPEC_FLESH_LIPS),
        (
            "AbstractDaddy",
            BestiaryId::AbstractDaddy,
            SPEC_ABSTRACT_DADDY,
        ),
        ("MaryBoss", BestiaryId::MaryBoss, SPEC_MARY_BOSS),
        ("MaryMothSwarm", BestiaryId::MaryBoss, SPEC_MARY_MOTH_SWARM),
    ];

    let mut all_ok = true;
    for (name, bestiary, spec) in specs {
        let (c_pos, c_yaw) = compute_grapple_coupling(
            Vec3::new(1000.0, 0.0, 2000.0),
            0.75,
            spec.anchor_offset,
            spec.facing_mode,
        );
        let (pos, yaw) =
            compute_creature_grapple_transform(bestiary, Vec3::new(1000.0, 0.0, 2000.0), 0.75);
        if !(c_pos.is_finite() && c_yaw.is_finite() && pos.is_finite() && yaw.is_finite()) {
            notes.push(format!("non-finite grapple transform for {name}"));
            all_ok = false;
        }
        for diff in 0..=2usize {
            let dur = spec.breakout_duration(diff);
            if !dur.is_finite() || dur <= 0.0 {
                notes.push(format!(
                    "invalid breakout duration {dur} for {name} diff={diff}"
                ));
                all_ok = false;
            }
        }
    }

    CombatAuditEntry::new(
        "combat_grapple_specs",
        "All 5 Grapple Coupling & Breakout Specs",
        specs.len() * 3,
        all_ok,
        all_ok,
        notes,
    )
}
