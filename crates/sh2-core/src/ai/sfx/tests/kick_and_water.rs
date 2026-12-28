//! Kick/stomp grunt `0x2b0d` @ `0.9`, pipe lunge `11027`, `enCheckWater` thresholds, and
//! top-2 nearest 3D sound priority assignment (`DAT_01f7ce1c = 2`).

use glam::Vec3;

use crate::ai::active_enemy::ActiveEnemy;
use crate::ai::creatures::mannequin::MannequinController;
use crate::ai::enemy_actor::EnemyActor;
use crate::ai::sensory::DifficultyLevel;
use crate::ai::sfx::assign_3d_sound_priority;
use crate::ai::sfx::footsteps::{crossed_frame_fwd, crossed_frame_rev};
use crate::ai::sfx::water::en_water_threshold_y_mm;
use crate::combat::{
    CombatArena, CombatController, CombatInputSnapshot, CombatMode, WeaponGrip,
    SE_KICK_STOMP_GRUNT, SE_KICK_STOMP_GRUNT_VOLUME, SE_MELEE_SWISH, SE_PIPE_WALL_HIT,
    SH2_ATTACK_LIST,
};

#[test]
fn kick_stomp_grunt_and_pipe_lunge_match_player_check_sound_upper() {
    for spec in &SH2_ATTACK_LIST[15..=18] {
        assert_eq!(spec.sfx_id, SE_MELEE_SWISH);
    }
    for spec in &SH2_ATTACK_LIST[31..=40] {
        assert_eq!(spec.sfx_id, SE_KICK_STOMP_GRUNT);
    }
    assert_eq!(SE_KICK_STOMP_GRUNT, 0x2b0d);
    assert_eq!(SE_KICK_STOMP_GRUNT_VOLUME, 0.9);
    assert_eq!(SE_PIPE_WALL_HIT, 11040);

    let mut ctrl = CombatController::new(false, false);
    ctrl.weapon = WeaponGrip::SteelPipe;
    ctrl.start_pipe_lunge();
    assert_eq!(ctrl.pending_sfx, Some(SE_MELEE_SWISH));

    let mut arena = CombatArena::new();
    arena.player.weapon = WeaponGrip::SteelPipe;
    arena.player.mode = CombatMode::Stomp;
    arena.player.is_heavy_attack = false;
    arena.player.stomp_sfx_fired = false;
    arena.player.anim_frame = 7.9;
    arena.player.clip_length = 20.0;
    arena
        .player
        .handle_combat_inputs_ex(CombatInputSnapshot::default(), 0.0);
    assert_eq!(arena.player.pending_sfx, None);

    arena.player.anim_frame = 8.0;
    arena
        .player
        .handle_combat_inputs_ex(CombatInputSnapshot::default(), 0.0);
    assert_eq!(arena.player.pending_sfx, Some(SE_KICK_STOMP_GRUNT));
    assert_eq!(arena.player.pending_sfx_volume, Some(0.9));

    arena.player.pending_sfx = None;
    arena.player.pending_sfx_volume = None;
    arena.player.anim_frame = 9.0;
    arena
        .player
        .handle_combat_inputs_ex(CombatInputSnapshot::default(), 0.0);
    assert_eq!(arena.player.pending_sfx, None);

    let mut stomp_ctrl = CombatController::new(false, false);
    stomp_ctrl.mode = CombatMode::Stomp;
    stomp_ctrl.is_heavy_attack = true;
    stomp_ctrl.stomp_sfx_fired = false;
    stomp_ctrl.clip_length = 20.0;
    stomp_ctrl.anim_frame = 3.9;
    stomp_ctrl.handle_combat_inputs_ex(CombatInputSnapshot::default(), 0.0);
    assert_eq!(stomp_ctrl.pending_sfx, None);
    stomp_ctrl.anim_frame = 4.0;
    stomp_ctrl.handle_combat_inputs_ex(CombatInputSnapshot::default(), 0.0);
    assert_eq!(stomp_ctrl.pending_sfx, Some(SE_KICK_STOMP_GRUNT));
    assert_eq!(stomp_ctrl.pending_sfx_volume, Some(0.9));
}

#[test]
fn en_check_water_thresholds_match_binary() {
    let cases = [
        (0xb9, -350.0),
        (0xb8, -360.0),
        (0xab, -320.0),
        (0xb7, -310.0),
        (0xb6, -280.0),
        (0xbb, 160.0),
        (0x7a, -165.0),
        (0x7c, -165.0),
        (0x7e, -180.0),
        (0x80, -180.0),
        (0x82, -180.0),
        (0x85, -180.0),
        (0x62, -200.0),
        (0x63, -200.0),
    ];
    for (room_id, expected) in cases {
        assert_eq!(
            en_water_threshold_y_mm(room_id),
            Some(expected),
            "mismatch for room 0x{room_id:02x}"
        );
    }
    assert_eq!(en_water_threshold_y_mm(0x1e), None);
    assert!(crossed_frame_fwd(1, 2, 2));
    assert!(!crossed_frame_fwd(2, 3, 2));
    assert!(crossed_frame_rev(13, 12, 12));
    assert!(crossed_frame_fwd(30, 2, 2));
}

#[test]
fn top_two_nearest_active_enemies_receive_3d_priority() {
    let mut enemies = vec![
        EnemyActor::new(ActiveEnemy::Mannequin(MannequinController::new(
            1,
            Vec3::new(0.0, 0.0, 5000.0),
            0.0,
            DifficultyLevel::Normal,
        ))),
        EnemyActor::new(ActiveEnemy::Mannequin(MannequinController::new(
            2,
            Vec3::new(0.0, 0.0, 1000.0),
            0.0,
            DifficultyLevel::Normal,
        ))),
        EnemyActor::new(ActiveEnemy::Mannequin(MannequinController::new(
            3,
            Vec3::new(0.0, 0.0, 500.0),
            0.0,
            DifficultyLevel::Normal,
        ))),
        EnemyActor::new(ActiveEnemy::Mannequin(MannequinController::new(
            4,
            Vec3::new(0.0, 0.0, 2000.0),
            0.0,
            DifficultyLevel::Normal,
        ))),
    ];
    enemies[2].is_sleeping = true;

    assign_3d_sound_priority(&mut enemies, Vec3::ZERO);
    assert!(!enemies[0].is_3d_sound_priority);
    assert!(enemies[1].is_3d_sound_priority);
    assert!(!enemies[2].is_3d_sound_priority);
    assert!(enemies[3].is_3d_sound_priority);
}
