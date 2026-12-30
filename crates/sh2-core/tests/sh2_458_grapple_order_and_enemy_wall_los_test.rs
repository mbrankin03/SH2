//! End-to-end live-pipeline verification for `SH2-458`:
//! - Removal of fabricated pre-dispatch 2D grapple cylinder bypass (`CombatArena::tick_with_collision_input`)
//! - Authentic `clBattleCheckExec` (`SLUS_202.28` `0x001352a0` / `sh2pc.exe` `0x00528210`) `.cld`
//!   wall occlusion (`NoThru` 5-ray `clswPerc` + Hard-difficulty sweep continuation vs `Thru` rays)
//! - Non-bone attack origin resolution (`MaryBoss` moth swarm `68` and `LyingFigure` `42`) when
//!   `bone_world_matrices` is `None`.

use glam::Vec3;
use sh2_assets::{CldFile, WallSegment};
use sh2_core::ai::creatures::insects::InsectState;
use sh2_core::ai::creatures::mary::{BosState, BOS_ATTACK_ID_MOTH_GRAB_PC};
use sh2_core::ai::creatures::pyramid_head::{RedState, RED_ATTACK_ID_SWING_PC};
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::ai::sfx::SE_RED_KNIFE_CLANG;
use sh2_core::ai::ActiveEnemy;
use sh2_core::collision::CollisionWorld;
use sh2_core::combat::attack_list::get_attack_spec;
use sh2_core::combat::enemy_attack::{
    dispatch_enemy_attack_with_radius, EnemyAttackGuardInput, EnemyAttackOutcome, EnemyAttackWork,
};
use sh2_core::combat::grapple::{GrapplePhase, GrappleSession};
use sh2_core::combat::targeting::GuardState;
use sh2_core::combat::{CombatArena, CombatInputSnapshot, CombatMode};

const DT_30HZ: f32 = 1.0 / 30.0;

fn wall_world(x0: f32, x1: f32, z: f32, material: u32) -> CollisionWorld {
    let mut cld = CldFile::default();
    // Push both windings so the `.cld` wall blocks rays from either side (`clCheckSubLineToPlane`).
    cld.walls.push(WallSegment::new(
        [x0, z],
        [x1, z],
        -3000.0,
        200.0,
        1,
        material,
    ));
    cld.walls.push(WallSegment::new(
        [x1, z],
        [x0, z],
        -3000.0,
        200.0,
        1,
        material,
    ));
    CollisionWorld::from_cld(&cld)
}

fn spawn_single_boss_arena(species: EnemySpecies, pos: Vec3, yaw: f32) -> CombatArena {
    let mut arena = CombatArena::new();
    arena.ai.enemies.clear();
    arena.ai.difficulty = DifficultyLevel::Normal;
    arena.player_position = Vec3::ZERO;
    arena.player_yaw = 0.0;
    arena.ai.spawn_enemy(species, 1, pos, yaw);
    arena
}

fn setup_mary_moth_swarm_arena(mary_pos: Vec3) -> CombatArena {
    let mut arena = spawn_single_boss_arena(EnemySpecies::MaryBoss, mary_pos, std::f32::consts::PI);
    // Spawn a RoomInsect leader in `InsectState::Attack` so `enBOSCtrlGenerate` (`0x00140090`)
    // emits `BOS_ATTACK_ID_MOTH_GRAB_PC` (`68`) through the live AI update pipeline.
    arena.ai.spawn_enemy(
        EnemySpecies::RoomInsect,
        2,
        Vec3::new(0.0, -900.0, 0.0),
        0.0,
    );
    if let ActiveEnemy::MaryBoss(ref mut m) = arena.ai.enemies[0].controller {
        m.state = BosState::Generate;
        m.sub_state = 1;
        m.moth_swarm_active = true;
        m.active_attack_id = Some(BOS_ATTACK_ID_MOTH_GRAB_PC);
    }
    if let ActiveEnemy::RoomInsect(ref mut ins) = arena.ai.enemies[1].controller {
        ins.state = InsectState::Attack;
    }
    arena
}

#[allow(clippy::too_many_arguments)]
fn eval_dispatch_case(
    species: EnemySpecies,
    atk_id: usize,
    frame: u8,
    enemy_pos: Vec3,
    target_pos: Vec3,
    prev_tip: Vec3,
    difficulty: u8,
    collision: Option<&CollisionWorld>,
) -> EnemyAttackOutcome {
    let atk = get_attack_spec(atk_id).unwrap();
    let mut guard = GuardState::default();
    let mut work = EnemyAttackWork {
        prev_weapon_tip: Some(prev_tip),
        ..EnemyAttackWork::default()
    };
    dispatch_enemy_attack_with_radius(
        species,
        atk,
        &mut work,
        frame,
        enemy_pos,
        std::f32::consts::PI,
        target_pos,
        0.0,
        &mut guard,
        EnemyAttackGuardInput::default(),
        difficulty,
        true,
        0,
        None,
        None,
        collision,
    )
}

#[test]
fn test_sh2_458_all_five_grabs_deduct_initial_ap_and_kill_when_lethal() {
    let melee_cases = [
        (
            EnemySpecies::PyramidHead,
            Vec3::new(0.0, 0.0, 200.0),
            10.0,
            "PH 53",
        ),
        (
            EnemySpecies::FleshLips,
            Vec3::new(0.0, -1500.0, 200.0),
            7.0,
            "FleshLips 60",
        ),
        (
            EnemySpecies::AbstractDaddy,
            Vec3::new(0.0, 0.0, 350.0),
            10.0,
            "AbstractDaddy 63",
        ),
        (
            EnemySpecies::MaryBoss,
            Vec3::new(0.0, -1000.0, 250.0),
            10.0,
            "MaryTentacle 65",
        ),
    ];

    for (species, pos, expected_ap, label) in melee_cases {
        // 1. Non-lethal: deducts exact initial strike AP before latching into Held.
        let mut arena = spawn_single_boss_arena(species, pos, std::f32::consts::PI);
        arena.ai.enemies[0].set_attacking(true);
        for _ in 0..90 {
            arena.tick_with_collision_input(CombatInputSnapshot::default(), None, DT_30HZ);
            if arena.player.mode == CombatMode::Held {
                break;
            }
        }
        assert_eq!(arena.player.mode, CombatMode::Held, "{label} must latch");
        assert!(arena.grapple_session.is_some(), "{label} session expected");
        assert!(
            (arena.player.health - (100.0 - expected_ap)).abs() < 1e-3,
            "{label} must deduct {expected_ap} AP before latching, got hp={}",
            arena.player.health
        );

        // 2. Lethal (`hp <= atk.ap`): kills James (`Dying`), zero immortal grapple latch!
        let mut lethal = spawn_single_boss_arena(species, pos, std::f32::consts::PI);
        lethal.player.health = expected_ap;
        lethal.ai.enemies[0].set_attacking(true);
        for _ in 0..90 {
            lethal.tick_with_collision_input(CombatInputSnapshot::default(), None, DT_30HZ);
            if lethal.player.mode == CombatMode::Dying {
                break;
            }
        }
        assert_eq!(
            lethal.player.mode,
            CombatMode::Dying,
            "{label} must kill at hp={expected_ap}"
        );
        assert_eq!(lethal.player.health, 0.0);
        assert!(lethal.grapple_session.is_none());
    }

    // 5th grab: Mary Moth Swarm (`68`, `1.0 AP`) lethal at 4000 mm.
    let mut moth_lethal = setup_mary_moth_swarm_arena(Vec3::new(0.0, -1000.0, 4000.0));
    moth_lethal.player.health = 1.0;
    for _ in 0..10 {
        moth_lethal.tick_with_collision_input(CombatInputSnapshot::default(), None, DT_30HZ);
        if moth_lethal.player.mode == CombatMode::Dying {
            break;
        }
    }
    assert_eq!(moth_lethal.player.mode, CombatMode::Dying);
    assert_eq!(moth_lethal.player.health, 0.0);
    assert!(moth_lethal.grapple_session.is_none());

    // `GrappleSession::bind_session` must reject `Hurt | Dying | Dead`.
    let mut guard_arena = spawn_single_boss_arena(
        EnemySpecies::AbstractDaddy,
        Vec3::new(0.0, 0.0, 350.0),
        std::f32::consts::PI,
    );
    guard_arena.ai.enemies[0].set_attacking(true);
    for blocked_mode in [CombatMode::Hurt, CombatMode::Dying, CombatMode::Dead] {
        guard_arena.player.mode = blocked_mode;
        let mut yaw = 0.0;
        assert!(
            GrappleSession::initiate_from_hit(
                0,
                &mut guard_arena.ai.enemies[0],
                &mut guard_arena.player,
                Vec3::ZERO,
                &mut yaw,
                2,
            )
            .is_none(),
            "bind_session must reject {blocked_mode:?}"
        );
    }
}

#[test]
fn test_sh2_458_rear_facing_boss_within_grab_range_never_latches_or_damages() {
    let rear_cases = [
        (EnemySpecies::PyramidHead, Vec3::new(0.0, 0.0, 200.0)),
        (EnemySpecies::FleshLips, Vec3::new(0.0, -1500.0, 200.0)),
        (EnemySpecies::AbstractDaddy, Vec3::new(0.0, 0.0, 350.0)),
        (EnemySpecies::MaryBoss, Vec3::new(0.0, -1000.0, 250.0)),
    ];

    for (species, pos) in rear_cases {
        // Boss at `z > 0` facing `+Z` (`yaw = 0.0`, 180° away from James at `z = 0`).
        let mut arena = spawn_single_boss_arena(species, pos, 0.0);
        arena.ai.enemies[0].set_attacking(true);
        for _ in 0..45 {
            arena.ai.enemies[0].set_yaw(0.0);
            arena.tick_with_collision_input(CombatInputSnapshot::default(), None, DT_30HZ);
        }
        assert_eq!(
            arena.player.mode,
            CombatMode::Free,
            "{species:?} facing away must not latch"
        );
        assert!(arena.grapple_session.is_none());
        assert_eq!(arena.player.health, 100.0);
    }
}

#[test]
fn test_sh2_458_solid_wall_blocks_all_enemy_attacks_for_james_and_maria_and_fires_ph_clang() {
    // Wall at `z = 250.0` is strictly outside James's `200.0 mm` cylinder (`z in [-200, +200]`).
    let wall = wall_world(-2000.0, 2000.0, 250.0, 0);

    // 1. Live pipeline: PH Great Knife `Slash` (`50`) blocked for James & Maria,
    //    AND emits `SE_RED_KNIFE_CLANG` (`0x3eeb`) once via `outcome.hit_wall`.
    let mut ph_arena = spawn_single_boss_arena(
        EnemySpecies::PyramidHead,
        Vec3::new(0.0, 0.0, 700.0),
        std::f32::consts::PI,
    );
    ph_arena.ai.maria.is_present = true;
    ph_arena.ai.maria.position = Vec3::new(0.0, 0.0, -400.0);
    let maria_hp_before = ph_arena.ai.maria.health;
    if let ActiveEnemy::PyramidHead(ref mut red) = ph_arena.ai.enemies[0].controller {
        red.state = RedState::Attack;
        red.sub_state = 1;
        red.active_attack_id = Some(RED_ATTACK_ID_SWING_PC);
    }
    for _ in 0..40 {
        ph_arena.ai.enemies[0].set_position(Vec3::new(0.0, 0.0, 700.0));
        ph_arena.tick_with_collision_input(CombatInputSnapshot::default(), Some(&wall), DT_30HZ);
    }
    assert_eq!(
        ph_arena.player.health, 100.0,
        "Solid wall must block PH Slash against James"
    );
    assert_eq!(
        ph_arena.ai.maria.health, maria_hp_before,
        "Solid wall must block PH Slash against Maria"
    );
    let clang_count = ph_arena
        .pending_enemy_sfx
        .iter()
        .filter(|e| e.se_id == SE_RED_KNIFE_CLANG)
        .count();
    assert_eq!(
        clang_count, 1,
        "PH Great Knife wall hit must emit SE_RED_KNIFE_CLANG (0x3eeb) once"
    );

    // 2. Live pipeline: all 4 melee grab strikes (`53/60/63/65`) blocked by solid wall.
    for (species, pos) in [
        (EnemySpecies::PyramidHead, Vec3::new(0.0, 0.0, 420.0)),
        (EnemySpecies::FleshLips, Vec3::new(0.0, -1500.0, 420.0)),
        (EnemySpecies::AbstractDaddy, Vec3::new(0.0, 0.0, 680.0)),
        (EnemySpecies::MaryBoss, Vec3::new(0.0, -1000.0, 520.0)),
    ] {
        let mut arena = spawn_single_boss_arena(species, pos, std::f32::consts::PI);
        arena.ai.enemies[0].set_attacking(true);
        for _ in 0..90 {
            arena.ai.enemies[0].set_position(pos);
            arena.tick_with_collision_input(CombatInputSnapshot::default(), Some(&wall), DT_30HZ);
        }
        assert_eq!(
            arena.player.mode,
            CombatMode::Free,
            "Solid wall must block {species:?} grab"
        );
        assert!(arena.grapple_session.is_none());
        assert_eq!(arena.player.health, 100.0);
    }

    // 3. Direct dispatcher verification across Strike (`44/46/52`), Fog (`42`), Needle (`70`), Shot (`58`)
    //    for both James (`z = 0`) and Maria (`z = -50`) behind the solid wall at `z = 250`.
    let attack_cases = [
        (
            EnemySpecies::Mannequin,
            44usize,
            Vec3::new(0.0, 0.0, 450.0),
            20u8,
        ),
        (EnemySpecies::Nurse, 46, Vec3::new(0.0, 0.0, 450.0), 16),
        (EnemySpecies::PyramidHead, 52, Vec3::new(0.0, 0.0, 450.0), 8),
        (
            EnemySpecies::LyingFigure,
            42,
            Vec3::new(0.0, 0.0, 500.0),
            14,
        ),
        (EnemySpecies::Mandarin, 70, Vec3::new(0.0, 0.0, 600.0), 5),
        (EnemySpecies::Eddie, 58, Vec3::new(0.0, 0.0, 800.0), 1),
    ];
    for (species, atk_id, enemy_pos, frame) in attack_cases {
        for target_pos in [Vec3::ZERO, Vec3::new(0.0, 0.0, -50.0)] {
            let tip = Vec3::new(0.0, -700.0, target_pos.z);
            let open =
                eval_dispatch_case(species, atk_id, frame, enemy_pos, target_pos, tip, 2, None);
            assert!(
                open.hit_player,
                "Attack {atk_id} ({species:?}) should hit without wall"
            );

            let blocked = eval_dispatch_case(
                species,
                atk_id,
                frame,
                enemy_pos,
                target_pos,
                tip,
                2,
                Some(&wall),
            );
            assert!(
                !blocked.hit_player,
                "Solid wall must block attack {atk_id} ({species:?})"
            );
            assert!(
                blocked.hit_wall,
                "Solid wall must set hit_wall for attack {atk_id}"
            );
        }
    }
}

#[test]
fn test_sh2_458_eye_ray_mode_material_parity_nothru_vs_thru() {
    let nothru_attacks = [
        (
            EnemySpecies::PyramidHead,
            50usize,
            Vec3::new(0.0, 0.0, 500.0),
            23u8,
        ),
        (EnemySpecies::Mannequin, 44, Vec3::new(0.0, 0.0, 450.0), 20),
        (EnemySpecies::PyramidHead, 53, Vec3::new(0.0, 0.0, 380.0), 9),
    ];
    let thru_attacks = [
        (
            EnemySpecies::Eddie,
            58usize,
            Vec3::new(0.0, 0.0, 800.0),
            1u8,
        ),
        (
            EnemySpecies::LyingFigure,
            42,
            Vec3::new(0.0, 0.0, 500.0),
            14,
        ),
        (EnemySpecies::Mandarin, 70, Vec3::new(0.0, 0.0, 600.0), 5),
        (EnemySpecies::Nurse, 47, Vec3::new(0.0, 0.0, 450.0), 14), // `kind == 3` Strike
    ];
    let tip = Vec3::new(0.0, -700.0, 0.0);

    for bar_mat in [9u32, 11u32] {
        let bars = wall_world(-2000.0, 2000.0, 200.0, bar_mat);
        for (species, atk_id, enemy_pos, frame) in nothru_attacks {
            let out = eval_dispatch_case(
                species,
                atk_id,
                frame,
                enemy_pos,
                Vec3::ZERO,
                tip,
                2,
                Some(&bars),
            );
            assert!(
                !out.hit_player,
                "mat={bar_mat} must block NoThru attack {atk_id}"
            );
        }
        for (species, atk_id, enemy_pos, frame) in thru_attacks {
            let out = eval_dispatch_case(
                species,
                atk_id,
                frame,
                enemy_pos,
                Vec3::ZERO,
                tip,
                2,
                Some(&bars),
            );
            assert!(
                out.hit_player,
                "mat={bar_mat} must allow Thru attack {atk_id}"
            );
        }
    }

    // `mat == 12` passes ALL kinds (`NoThru` and `Thru`).
    let pass_wall = wall_world(-2000.0, 2000.0, 200.0, 12);
    for (species, atk_id, enemy_pos, frame) in nothru_attacks.into_iter().chain(thru_attacks) {
        let out = eval_dispatch_case(
            species,
            atk_id,
            frame,
            enemy_pos,
            Vec3::ZERO,
            tip,
            2,
            Some(&pass_wall),
        );
        assert!(out.hit_player, "mat=12 must pass attack {atk_id}");
    }
}

#[test]
fn test_sh2_458_retail_pc_hard_difficulty_sweep_continuation() {
    // Corner wall covers `x in [-600, -50]` at `z = 220` (strictly outside James's `r = 200`
    // cylinder): from `curr_base = (0, -750, 300)`, ray 0 (`prev_tip = (-400, -750, 0)`) crosses
    // `z = 220` at `x = -106.7` (hitting the wall before James), while ray 4 (`curr_tip = (0, -750, 0)`)
    // crosses `z = 220` at `x = 0` (clearing the corner and hitting James).
    let corner_wall = wall_world(-600.0, -50.0, 220.0, 0);
    let full_wall = wall_world(-600.0, 600.0, 220.0, 0);
    let pos = Vec3::new(0.0, 0.0, 450.0);
    let tip = Vec3::new(-400.0, -750.0, 0.0);

    // Normal (`difficulty = 2 < 3`): stops on ray 0 wall hit (`sh2pc 0x00527f10:4714-4718`).
    let out_normal = eval_dispatch_case(
        EnemySpecies::Mannequin,
        44,
        20,
        pos,
        Vec3::ZERO,
        tip,
        2,
        Some(&corner_wall),
    );
    assert!(
        !out_normal.hit_player,
        "Normal difficulty must stop sweep on early corner wall hit"
    );
    assert!(out_normal.hit_wall);

    // Hard (`difficulty = 3 >= 3`): continues sweep past ray 0 wall hit (`sh2pc 0x00527f10:4719-4722`).
    let out_hard = eval_dispatch_case(
        EnemySpecies::Mannequin,
        44,
        20,
        pos,
        Vec3::ZERO,
        tip,
        3,
        Some(&corner_wall),
    );
    assert!(
        out_hard.hit_player,
        "Hard difficulty must continue sweep past early wall hit"
    );
    assert!(out_hard.hit_wall);

    // Full wall still blocks Hard difficulty on all 5 rays.
    let out_hard_full = eval_dispatch_case(
        EnemySpecies::Mannequin,
        44,
        20,
        pos,
        Vec3::ZERO,
        tip,
        3,
        Some(&full_wall),
    );
    assert!(
        !out_hard_full.hit_player,
        "Full solid wall must still block Hard difficulty"
    );
}

#[test]
fn test_sh2_458_headless_mary_moth_swarm_overhead_initiation_and_dot() {
    // Mary Boss 4000 mm away with `world_bone_matrices = empty` (`None`):
    // `shGetEnemyBOSAttackPos` (`0x00220df0`) spawns overhead at `(player.x, player.y - 1000, player.z)`.
    let mut arena = setup_mary_moth_swarm_arena(Vec3::new(0.0, -1000.0, 4000.0));
    assert!(arena.ai.enemies[0].world_bone_matrices.is_empty());

    // Tick 1 seeds `prev_weapon_tip`; tick 2 connects overhead (`1.0 AP` + latches `68/69`).
    for _ in 0..5 {
        arena.tick_with_collision_input(CombatInputSnapshot::default(), None, DT_30HZ);
        if arena.player.mode == CombatMode::Held {
            break;
        }
    }
    assert_eq!(arena.player.mode, CombatMode::Held);
    assert!(
        (arena.player.health - 99.0).abs() < 1e-3,
        "Expected 1.0 AP initial strike deduction"
    );
    assert_eq!(arena.grapple_session.as_ref().unwrap().spec.hold_dps, 1.5);

    // Advance into `GrapplePhase::Holding` and verify 1.5 DPS over 1.0s.
    for _ in 0..60 {
        if arena.grapple_session.as_ref().map(|s| s.phase) == Some(GrapplePhase::Holding) {
            break;
        }
        arena.tick_with_collision_input(CombatInputSnapshot::default(), None, DT_30HZ);
    }
    assert_eq!(
        arena.grapple_session.as_ref().unwrap().phase,
        GrapplePhase::Holding
    );
    let hp_at_hold = arena.player.health;
    for _ in 0..30 {
        arena.tick_with_collision_input(CombatInputSnapshot::default(), None, DT_30HZ);
    }
    assert!(
        (hp_at_hold - arena.player.health - 1.5).abs() < 0.1,
        "Expected 1.5 DPS moth swarm hold DoT over 1.0s, got {}",
        hp_at_hold - arena.player.health
    );
}
