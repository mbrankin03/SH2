//! Deterministic 1:1 parity tests for `SH2-375` (Room 202 moth head-tracking & combat target
//! exclusion) and `SH2-391` (`PlayerCheckModelParts` `0x001098d0` / `sh2pc.exe` `FUN_0052fa50`
//! left-hand skeletal pose table).

use glam::Vec3;
use sh2_core::ai::creatures::insects::{
    RoomInsectController, APART_E2F_INSECT_COUNT, APART_E2F_INSECT_HOME_POS_MM,
};
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::{ActiveEnemy, EnemyActor};
use sh2_core::combat::{CombatArena, WeaponGrip};
use sh2_core::{effective_left_hand_pose, JAMES_EMPTY_LEFT_HAND_POSE};

#[test]
fn sh2_375_room_insect_is_excluded_from_subcharacter_head_tracking_and_combat_lock() {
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
    //    of James and verify combat auto-aim (`acquire_target` / `locked_target_idx`) and stomp
    //    targeting never lock onto any moth.
    let mut arena = CombatArena::new();
    let player_pos = Vec3::new(-21_450.0, -5.0, 59_875.0);
    arena.player_position = player_pos;
    arena.player_yaw = (-143.0_f32).to_radians();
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
    assert!(arena
        .ai
        .enemies
        .iter()
        .all(|e| !e.is_subcharacter_targetable()));

    // Holding Ready with Handgun equipped across 30 live ticks must never lock onto any moth.
    arena.player.equip_weapon(WeaponGrip::Handgun);
    for _ in 0..30 {
        arena.tick(true, false, false, 1.0 / 60.0);
        assert!(
            arena.locked_target_idx.is_none(),
            "CombatArena must never lock onto RoomInsect moths"
        );
    }
    assert!(!arena.has_downed_enemy_at_feet());
}

#[test]
fn sh2_391_player_check_model_parts_left_hand_pose_table_matches_slus_and_sh2pc() {
    // Ground truth: `SLUS_202.28` `PlayerCheckModelParts` (`0x001098d0`, `Chacter/m3_play.c:1846-1922`)
    // & retail PC `sh2pc.exe` `FUN_0052fa50` (`0x0052fa50:8433-8519`).
    assert_eq!(JAMES_EMPTY_LEFT_HAND_POSE, 0x0e);

    // Unarmed / Handgun / HyperSpray / Chainsaw: relaxed open left hand `0x0e` (14)
    for wp in [
        WeaponGrip::None,
        WeaponGrip::Handgun,
        WeaponGrip::HyperSpray,
        WeaponGrip::Chainsaw,
    ] {
        assert_eq!(wp.left_hand_pose_index(false, false), 0x0e);
        assert_eq!(wp.left_hand_pose_index(true, false), 0x0e);
        assert_eq!(wp.left_hand_pose_index(false, true), 0x0e);
    }

    // Shotgun & HuntingRifle (`case 2 | 3`): `0x11` (17) forestock grip, `0x0e` on stagger (`iVar4 == 2`)
    for wp in [WeaponGrip::Shotgun, WeaponGrip::HuntingRifle] {
        assert_eq!(wp.left_hand_pose_index(false, false), 0x11);
        assert_eq!(wp.left_hand_pose_index(true, false), 0x11);
        assert_eq!(wp.left_hand_pose_index(false, true), 0x0e);
    }

    // WoodenPlank (`case 5`): `0x13` (19) idle/walk carry, `0x0e` (14) ready/attack/stagger
    assert_eq!(
        WeaponGrip::WoodenPlank.left_hand_pose_index(false, false),
        0x13
    );
    assert_eq!(
        WeaponGrip::WoodenPlank.left_hand_pose_index(true, false),
        0x0e
    );
    assert_eq!(
        WeaponGrip::WoodenPlank.left_hand_pose_index(false, true),
        0x0e
    );

    // SteelPipe (`case 6`): `0x13` (19) idle/walk, `0x12` (18) ready/attack, `0x0e` (14) stagger
    assert_eq!(
        WeaponGrip::SteelPipe.left_hand_pose_index(false, false),
        0x13
    );
    assert_eq!(
        WeaponGrip::SteelPipe.left_hand_pose_index(true, false),
        0x12
    );
    assert_eq!(
        WeaponGrip::SteelPipe.left_hand_pose_index(false, true),
        0x0e
    );

    // GreatKnife (`case 8`): `0x14` (20) two-handed grip, `0x0e` (14) stagger
    assert_eq!(
        WeaponGrip::GreatKnife.left_hand_pose_index(false, false),
        0x14
    );
    assert_eq!(
        WeaponGrip::GreatKnife.left_hand_pose_index(true, false),
        0x14
    );
    assert_eq!(
        WeaponGrip::GreatKnife.left_hand_pose_index(false, true),
        0x0e
    );

    // Cutscene unequip (`FUN_0052fa50:8512-8518` / `RemoveWeaponFromCutscene.cpp`)
    assert_eq!(
        effective_left_hand_pose(WeaponGrip::HuntingRifle, true, false, true, true),
        JAMES_EMPTY_LEFT_HAND_POSE
    );
    assert_eq!(
        effective_left_hand_pose(WeaponGrip::HuntingRifle, true, false, false, true),
        0x11
    );
}
