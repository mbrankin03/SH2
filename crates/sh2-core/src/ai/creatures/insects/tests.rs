use super::*;
use sh2_assets::formats::cld::HitPolyPlane;

#[test]
fn test_room_insect_approach_to_escape_and_ambient_fly() {
    let mut leader = RoomInsectController::new(1, Vec3::new(0.0, -16_800.0, 0.0), 0.0, true);
    let player = PerceivableTarget::new(Vec3::new(0.0, -16_800.0, 100.0), 0.0, false, false);
    leader.update(&player, None, true, 1.0 / 60.0);
    assert_eq!(leader.state, InsectState::Escape);

    let mut fly = AmbientFlyController::new(Vec3::new(0.0, -1000.0, 0.0), 0.0);
    fly.update(10.0, 0.01, 1.0 / 60.0);
    assert!(fly.position.y >= fly.min_y && fly.position.y <= fly.max_y);
    assert!(fly.position.z > 0.0);
}

#[test]
fn test_en_ins_anime_exec_golden_vectors_and_uv_quadrants() {
    // `enINSAnimeExec` (`SLUS 0x0027e270`):
    // At `speed_q12 = 0x0400` (1024) and `dt = 1/60`:
    // `dt_scaled = (144000.0 / 60.0) as i32 = 2400`, `delta = (1024 * 2400) >> 12 = 600`.
    // 4 ticks = 2400 (`0x960`) -> frame 1; 16 ticks = 9600 (`0x2580`) -> wraps to 0 (frame 0).
    let mut timer = 0i32;
    let dt = 1.0 / 60.0;
    for tick in 1..=16 {
        let frame = step_insect_anime(&mut timer, INSECT_ANIM_DEFAULT_SPEED_Q12, dt);
        let expected_timer = (tick * 600) % INSECT_ANIM_PERIOD;
        let expected_frame = ((expected_timer / INSECT_ANIM_FRAME_DIVISOR) & 3) as u8;
        assert_eq!(timer, expected_timer, "tick {tick}");
        assert_eq!(frame, expected_frame, "tick {tick}");
    }
    assert_eq!(timer, 0);

    // `enEfctDrawInsect` (`SLUS 0x0014f440`): 2×2 sprite-sheet UV quadrants.
    assert_eq!(insect_uv_quadrant(0), [0.0, 0.0, 0.5, 0.5]);
    assert_eq!(insect_uv_quadrant(1), [0.5, 0.0, 1.0, 0.5]);
    assert_eq!(insect_uv_quadrant(2), [0.0, 0.5, 0.5, 1.0]);
    assert_eq!(insect_uv_quadrant(3), [0.5, 0.5, 1.0, 1.0]);
    assert_eq!(insect_uv_quadrant(4), insect_uv_quadrant(0));
}

#[test]
fn test_en_ins_check_wall_stay_only_and_pushback() {
    // Vertical wall at Z = 20.0 mm, spanning X ∈ [-1000, 1000], Y ∈ [-5000, 5000].
    let mut world = CollisionWorld::new();
    world.raw_walls.push(HitPolyPlane {
        kind: 1,
        shape: 1,
        wall_id: 0,
        weight: 0,
        material: 0,
        flg: 0,
        p: [
            [-1000.0, -5000.0, 20.0, 1.0],
            [1000.0, -5000.0, 20.0, 1.0],
            [1000.0, 5000.0, 20.0, 1.0],
            [-1000.0, 5000.0, 20.0, 1.0],
        ],
    });

    // Insect at (0, -1000, 0) heading +Z (yaw = 0.0) is 20 mm from wall (< 50 mm threshold).
    let mut stay_bug =
        RoomInsectController::new_ambient_stay(10, Vec3::new(0.0, -1000.0, 0.0), 0.0);
    assert!(stay_bug.check_wall(&world));
    // Pushed back 50 mm along wall normal (0, 0, -1) from hit point (0, -1000, 20) -> Z = -30 mm.
    assert!(
        (stay_bug.position.z - (-30.0)).abs() < 1e-2,
        "got z={}",
        stay_bug.position.z
    );

    // Non-Stay insect (`Approach`) must NOT invoke `enINSCheckWall` per retail PC `sh2pc 0x004abc10`.
    let mut approach_bug = RoomInsectController::new(11, Vec3::new(0.0, -1000.0, 0.0), 0.0, true);
    let player = PerceivableTarget::new(Vec3::new(0.0, -1000.0, 5000.0), 0.0, false, false);
    approach_bug.update_with_collision(&player, None, false, Some(&world), 1.0 / 60.0);
    assert!(
        approach_bug.position.z > 0.0,
        "Approach insect must not be pushed back by Stay-only wall check"
    );
}
