//! Deterministic 1:1 parity tests for `SH2-375` (Room 202 moth head-tracking, camera proximity,
//! combat lock-on, melee rebound, and gunfire ray passthrough exclusion) and `SH2-391`
//! (`PlayerCheckModelParts` `0x001098d0` / `sh2pc.exe` `FUN_0052fa50` left/right hand pose table).

use glam::Vec3;
use sh2_core::ai::creatures::insects::{
    RoomInsectController, APART_E2F_INSECT_COUNT, APART_E2F_INSECT_HOME_POS_MM,
};
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::{ActiveEnemy, EnemyActor};
use sh2_core::combat::{CombatArena, CombatMode, PlayerHandPoseState, WeaponGrip};
use sh2_core::{effective_left_hand_pose, JAMES_EMPTY_LEFT_HAND_POSE};

#[test]
fn sh2_375_room_insect_is_excluded_from_head_tracking_camera_targets_and_combat() {
    // 1. Only `RoomInsect` (`0x0f`, private scratch `SubCharacter` with `sc->kind == 0`,
    //    `enINSGetSubCharacter` `0x0027d4f0` / `sh2pc.exe` `FUN_004ab760`) is excluded.
    assert!(!EnemySpecies::RoomInsect.is_subcharacter_targetable());
    for species in [
        EnemySpecies::LyingFigure,
        EnemySpecies::Mannequin,
        EnemySpecies::Nurse,
        EnemySpecies::Creeper,
        EnemySpecies::PyramidHead,
        EnemySpecies::AbstractDaddy,
        EnemySpecies::FleshLips,
        EnemySpecies::Mandarin,
        EnemySpecies::Eddie,
        EnemySpecies::TwinPyramidHead,
        EnemySpecies::MaryBoss,
    ] {
        assert!(
            species.is_subcharacter_targetable(),
            "{species:?} must remain targetable by shBattleCheckTargetChara"
        );
    }

    // 2. Live CombatArena in Room 202 (`ap34`): spawn 5 buzzing `RoomInsect` moths right in front
    //    of James and verify:
    //    - `collect_camera_enemy_targets` (`vcSetNearestEnemyDataInVC_WORK`) emits 0 targets
    //    - combat auto-aim (`locked_target_idx`) and stomp targeting never lock onto any moth
    //    - melee plank swing right through the moths does not hit or trigger weapon rebound
    let mut arena = CombatArena::new();
    let player_pos = Vec3::new(-21_450.0, -5.0, 59_875.0);
    arena.player_position = player_pos;
    arena.player_yaw = 0.0; // Facing +Z
    arena.ai.enemies.clear();

    let home = Vec3::from_array(APART_E2F_INSECT_HOME_POS_MM);
    for ctrl in RoomInsectController::spawn_en_set_insect_swarm(100, home, APART_E2F_INSECT_COUNT) {
        let mut moth = ctrl;
        moth.position = player_pos + Vec3::new(0.0, -500.0, 300.0);
        arena
            .ai
            .enemies
            .push(EnemyActor::new(ActiveEnemy::RoomInsect(moth)));
    }
    assert_eq!(arena.ai.enemies.len(), APART_E2F_INSECT_COUNT);

    let mut cam_targets = Vec::new();
    arena.ai.collect_camera_enemy_targets(&mut cam_targets);
    assert!(
        cam_targets.is_empty(),
        "RoomInsect moths must not populate vcSetNearestEnemyDataInVC_WORK camera targets"
    );

    // Holding Ready with Handgun equipped across 20 live ticks must never lock onto any moth.
    arena.player.equip_weapon(WeaponGrip::Handgun);
    for _ in 0..20 {
        arena.tick(true, false, false, 1.0 / 60.0);
        assert!(
            arena.locked_target_idx.is_none(),
            "CombatArena must never lock onto RoomInsect moths"
        );
    }
    assert!(!arena.has_downed_enemy_at_feet());

    // Swinging WoodenPlank right through the moths must NOT hit or trigger melee rebound.
    arena.player.equip_weapon(WeaponGrip::WoodenPlank);
    arena.player.mode = CombatMode::Ready;
    for i in 0..35 {
        arena.tick(true, i == 0, i == 0, 1.0 / 60.0);
        assert_ne!(
            arena.player.mode,
            CombatMode::Rebound,
            "Swinging melee near RoomInsect moths must never trigger weapon rebound"
        );
    }
    assert!(
        arena.ai.enemies.iter().all(|e| !e.is_dead()),
        "RoomInsect moths must not take melee hit damage"
    );

    // 3. Gunfire ray passthrough: place a LyingFigure behind the moths along +Z and fire Handgun.
    //    The bullet ray must pass cleanly through the moths and damage the LyingFigure behind them.
    arena.ai.spawn_enemy(
        EnemySpecies::LyingFigure,
        999,
        player_pos + Vec3::new(0.0, 0.0, 1500.0),
        std::f32::consts::PI,
    );
    let scu_idx = arena.ai.enemies.len() - 1;
    let initial_scu_hp = arena.ai.enemies[scu_idx].controller.health();
    arena.player.equip_weapon(WeaponGrip::Handgun);
    arena.player.mode = CombatMode::Ready;
    for i in 0..45 {
        arena.tick(true, i == 0, i == 0, 1.0 / 60.0);
    }
    assert!(
        arena.ai.enemies[scu_idx].controller.health() < initial_scu_hp,
        "Handgun shot must pass through RoomInsect moths and hit the LyingFigure behind them"
    );
    assert_eq!(
        arena.locked_target_idx,
        Some(scu_idx),
        "Auto-aim must lock onto the LyingFigure, skipping all closer RoomInsect moths"
    );
}

#[test]
fn sh2_391_player_check_model_parts_hand_pose_table_matches_slus_and_sh2pc() {
    // Ground truth: `SLUS_202.28` `PlayerCheckModelParts` (`0x001098d0`, `Chacter/m3_play.c:1808-1922`)
    // & retail PC `sh2pc.exe` `FUN_0052fa50` (`0x0052fa50:8397-8519`).
    use PlayerHandPoseState::{CombatReadyOrAttack, Idle, Locomotion, StaggerOrDown};
    assert_eq!(JAMES_EMPTY_LEFT_HAND_POSE, 0x0e);

    // Unarmed / Handgun / HyperSpray: `0x0f` (15) closed fist on Locomotion (`iVar4 == 1`), `0x0e` otherwise.
    // Unarmed right hand switches to `4` on Locomotion (`m3_play.c:1851`).
    assert_eq!(WeaponGrip::None.right_hand_pose_index_for_state(Idle), 3);
    assert_eq!(
        WeaponGrip::None.right_hand_pose_index_for_state(Locomotion),
        4
    );
    for wp in [
        WeaponGrip::None,
        WeaponGrip::Handgun,
        WeaponGrip::HyperSpray,
    ] {
        assert_eq!(wp.left_hand_pose_index(Idle), 0x0e);
        assert_eq!(wp.left_hand_pose_index(Locomotion), 0x0f);
        assert_eq!(wp.left_hand_pose_index(CombatReadyOrAttack), 0x0e);
        assert_eq!(wp.left_hand_pose_index(StaggerOrDown), 0x0e);
    }

    // Chainsaw (`case 7`): always `0x0e` left, `0x0d` right
    for st in [Idle, Locomotion, CombatReadyOrAttack, StaggerOrDown] {
        assert_eq!(WeaponGrip::Chainsaw.left_hand_pose_index(st), 0x0e);
    }

    // Shotgun & HuntingRifle (`case 2 | 3`): `0x11` (17) forestock grip, `0x0e` on StaggerOrDown
    for wp in [WeaponGrip::Shotgun, WeaponGrip::HuntingRifle] {
        assert_eq!(wp.left_hand_pose_index(Idle), 0x11);
        assert_eq!(wp.left_hand_pose_index(Locomotion), 0x11);
        assert_eq!(wp.left_hand_pose_index(CombatReadyOrAttack), 0x11);
        assert_eq!(wp.left_hand_pose_index(StaggerOrDown), 0x0e);
    }

    // WoodenPlank (`case 5`): `0x13` (19) Idle/Locomotion, `0x0e` (14) CombatReadyOrAttack/StaggerOrDown
    assert_eq!(WeaponGrip::WoodenPlank.left_hand_pose_index(Idle), 0x13);
    assert_eq!(
        WeaponGrip::WoodenPlank.left_hand_pose_index(Locomotion),
        0x13
    );
    assert_eq!(
        WeaponGrip::WoodenPlank.left_hand_pose_index(CombatReadyOrAttack),
        0x0e
    );
    assert_eq!(
        WeaponGrip::WoodenPlank.left_hand_pose_index(StaggerOrDown),
        0x0e
    );

    // SteelPipe (`case 6`): `0x13` Idle/Locomotion, `0x12` CombatReadyOrAttack, `0x0e` StaggerOrDown
    assert_eq!(WeaponGrip::SteelPipe.left_hand_pose_index(Idle), 0x13);
    assert_eq!(WeaponGrip::SteelPipe.left_hand_pose_index(Locomotion), 0x13);
    assert_eq!(
        WeaponGrip::SteelPipe.left_hand_pose_index(CombatReadyOrAttack),
        0x12
    );
    assert_eq!(
        WeaponGrip::SteelPipe.left_hand_pose_index(StaggerOrDown),
        0x0e
    );

    // GreatKnife (`case 8`): `0x14` (20) grip, `0x0e` on StaggerOrDown
    assert_eq!(WeaponGrip::GreatKnife.left_hand_pose_index(Idle), 0x14);
    assert_eq!(
        WeaponGrip::GreatKnife.left_hand_pose_index(Locomotion),
        0x14
    );
    assert_eq!(
        WeaponGrip::GreatKnife.left_hand_pose_index(CombatReadyOrAttack),
        0x14
    );
    assert_eq!(
        WeaponGrip::GreatKnife.left_hand_pose_index(StaggerOrDown),
        0x0e
    );

    // Cutscene unequip (`FUN_0052fa50:8512-8518` / `RemoveWeaponFromCutscene.cpp`)
    assert_eq!(
        effective_left_hand_pose(WeaponGrip::HuntingRifle, CombatReadyOrAttack, true, true),
        JAMES_EMPTY_LEFT_HAND_POSE
    );
    assert_eq!(
        effective_left_hand_pose(WeaponGrip::HuntingRifle, CombatReadyOrAttack, false, true),
        0x11
    );
}
