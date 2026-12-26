use super::*;
use sh2_assets::formats::cld::WallSegment;

#[test]
fn test_flesh_lips_descent_shotgun_evasion_and_last_death_flag() {
    let mut ike = FleshLipsController::new(
        1,
        Vec3::new(-140_000.0, -2000.0, -20_000.0),
        0.0,
        DifficultyLevel::Normal,
    );
    assert_eq!(ike.state, IkeState::Appearance);
    assert_eq!(ike.stats.max_health, 3000.0);

    let target = PerceivableTarget::new(Vec3::new(-140_000.0, 0.0, -18_000.0), 0.0, true, false);
    for _ in 0..160 {
        ike.update(&target, 1, false, DifficultyLevel::Normal, 1.0 / 60.0);
    }
    assert_eq!(ike.position.y, IKE_ACTIVE_Y_MM);
    assert_eq!(ike.state, IkeState::Move);

    // Mutual exclusion prevents grab when another Flesh Lips is attacking (`enIKECheckOther2`).
    assert_eq!(ike.can_see_player_move(ike.position, true), 1);
    assert_eq!(ike.can_see_player_move(ike.position, false), 2);

    // 5 consecutive shotgun hits (0x11) trigger Kick evasion.
    for _ in 0..5 {
        ike.receive_hit(100.0, 0x11, false);
    }
    assert_eq!(ike.state, IkeState::Kick);

    // Non-last Flesh Lips death does NOT set battle_cleared_event.
    ike.position = Vec3::new(-141_000.0, IKE_ACTIVE_Y_MM, -20_000.0);
    ike.transition(IkeState::Dead);
    for _ in 0..15 {
        ike.update(&target, 1, false, DifficultyLevel::Normal, 1.0 / 60.0);
    }
    assert!(!ike.battle_cleared_event);

    // Last Flesh Lips (`other_alive_count == 0`) waits for `FALL_DEATH` (`sub 4`), then sets `battle_cleared_event` after 10 ticks.
    ike.transition(IkeState::Dead);
    for _ in 0..15 {
        if ike.sub_state == 4 {
            ike.anim_finished = true;
        }
        ike.update(&target, 0, false, DifficultyLevel::Normal, 1.0 / 60.0);
    }
    assert!(ike.battle_cleared_event);
}

#[test]
fn test_sh2_408_flesh_lips_attack2_requires_blocked_path_and_4quad_strafe_closes_to_grab() {
    // 1. Open space (`enCheckPath <= 0.0`): must NOT return `3` (Attack2 kick thrash) at 600 mm.
    let mut ike = FleshLipsController::new(
        10,
        Vec3::new(0.0, IKE_ACTIVE_Y_MM, 0.0),
        0.0,
        DifficultyLevel::Normal,
    );
    ike.state = IkeState::Chase;
    let ahead = Vec3::new(0.0, 0.0, 600.0);
    assert_eq!(
        ike.can_see_player_chase_ex(ahead, false, false, false, DifficultyLevel::Normal),
        1,
        "Clear path must keep chasing instead of spamming Attack2 kick thrash"
    );

    // 2. Wall between Flesh Lips and James (`enCheckPath > 0.0`) -> allows Attack2 (`3`).
    let blocker = WallSegment {
        start: [-500.0, 300.0],
        end: [500.0, 300.0],
        y_top: -2000.0,
        y_bottom: 0.0,
        group: 1,
        material: 1,
    };
    let blocked = ike.check_path_blocked(ahead, AiWallSource::Slice(&[blocker]), None);
    assert!(blocked, "Wall segment across ray must make enCheckPath > 0");
    assert_eq!(
        ike.can_see_player_chase_ex(ahead, false, false, blocked, DifficultyLevel::Normal),
        3,
        "Blocked path within 1000 mm & 10° cone on Normal+ must trigger Attack2"
    );

    // 3. 4-quadrant strafe (`enIKECtrlChase` `0x001516a0`): James is directly to the side (+X, 90°),
    //    Flesh Lips faces +Z (`yaw = 0`). Quadrant 1 (`yaw + PI/2`) slides straight into James (< 50 mm)
    //    and enters `IkeState::Attack` instead of orbiting endlessly!
    let mut strafer = FleshLipsController::new(
        11,
        Vec3::new(0.0, IKE_ACTIVE_Y_MM, 0.0),
        0.0,
        DifficultyLevel::Normal,
    );
    strafer.state = IkeState::Chase;
    let side_target = PerceivableTarget::new(Vec3::new(700.0, 0.0, 0.0), 0.0, true, false);
    let mut entered_attack = false;
    for _ in 0..180 {
        strafer.update(&side_target, 0, false, DifficultyLevel::Normal, 1.0 / 60.0);
        if strafer.state == IkeState::Attack {
            entered_attack = true;
            break;
        }
    }
    assert_eq!(strafer.dir_quad, 1);
    assert!(
        entered_attack,
        "4-quadrant strafe must close to < 50 mm and enter IkeState::Attack within 3 seconds"
    );
}
