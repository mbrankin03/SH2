use super::*;
use std::f32::consts::PI;

#[test]
fn test_mannequin_dormant_stay_and_wake() {
    let mut mkn =
        MannequinController::new(1, Vec3::new(0.0, 0.0, 0.0), 0.0, DifficultyLevel::Normal);
    assert_eq!(mkn.state, MknState::Stay);

    // Player is at 2000 units with flashlight OFF: Mannequin stays dormant
    let target_dark = PerceivableTarget::new(Vec3::new(0.0, 0.0, 2000.0), PI, false, false);
    mkn.update(
        &target_dark,
        RoomLighting::NightLightOff,
        DifficultyLevel::Normal,
        0.1,
    );
    assert_eq!(mkn.state, MknState::Stay);

    // Player shines flashlight towards mannequin from 2000 units (facing PI = -Z towards 0,0,0)
    let target_lit = PerceivableTarget::new(Vec3::new(0.0, 0.0, 2000.0), PI, true, false);
    mkn.update(
        &target_lit,
        RoomLighting::NightIndoorLightOn,
        DifficultyLevel::Normal,
        0.1,
    );
    assert_eq!(mkn.state, MknState::Precaution);
}

#[test]
fn test_mannequin_event_fall_jump_and_confuse_friendly_fire() {
    let mut mkn = MannequinController::new(
        2,
        Vec3::new(0.0, -2000.0, 0.0),
        0.0,
        DifficultyLevel::Normal,
    );
    mkn.state = MknState::Fall;
    let player = PerceivableTarget::new(Vec3::new(0.0, 0.0, 2500.0), 0.0, false, false);
    for _ in 0..80 {
        mkn.update(
            &player,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
    }
    assert!(matches!(mkn.state, MknState::Chase | MknState::Attack));
    assert_eq!(mkn.position.y, 0.0);

    // Fall2 (parabolic leap) wakes at <3000 mm, rises with vel_y = -7500, and lands into Chase.
    let mut jumper = MannequinController::new(
        3,
        Vec3::new(0.0, -2000.0, 0.0),
        0.0,
        DifficultyLevel::Normal,
    );
    jumper.state = MknState::Fall2;
    for _ in 0..160 {
        jumper.update(
            &player,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
    }
    assert_eq!(jumper.position.y, 0.0);
    assert!(matches!(
        jumper.state,
        MknState::Chase | MknState::Attack | MknState::Circle
    ));

    // Event stand-up completes when stand-up animation finishes (`*(i32*)(work+0x14) == -1`).
    mkn.state = MknState::Event;
    mkn.sub_state = 0;
    mkn.event_triggered = true;
    mkn.update(
        &player,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        1.0 / 60.0,
    );
    mkn.anim_finished = true;
    mkn.update(
        &player,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        1.0 / 60.0,
    );
    assert_eq!(mkn.state, MknState::Precaution);

    // Confuse with nearby enemy triggers friendly-fire sub_state 4.
    mkn.state = MknState::Confuse;
    mkn.sub_state = 0;
    mkn.confuse_friendly_target = Some(mkn.position + Vec3::new(500.0, 0.0, 0.0));
    mkn.update(
        &player,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        1.0 / 60.0,
    );
    assert_eq!(mkn.sub_state, 4);
}

#[test]
fn woodside_205_mannequin_and_rotating_mannequin_fixes_respect_toggle() {
    let mut mkn = MannequinController::new(10, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    mkn.state = MknState::Dying;

    // Vanilla leaves Dying untouched
    mkn.fix_woodside_205_mannequin_state(0x17, false, false);
    assert_eq!(mkn.state, MknState::Dying);

    // SH2:EE resets Dying -> Stay (dormant) in Room 205 (0x17) before flashlight pickup
    mkn.fix_woodside_205_mannequin_state(0x17, false, true);
    assert_eq!(mkn.state, MknState::Stay);

    // RotatingMannequinGlitch.cpp: 0x206 -> 0x207 in R_APT_E_HALLWAY_2F (0x15) with flashlight
    assert_eq!(
        fix_rotating_mannequin_glitch(0x15, true, 0x206, false),
        0x206
    );
    assert_eq!(
        fix_rotating_mannequin_glitch(0x15, true, 0x206, true),
        0x207
    );
}

#[test]
fn test_mannequin_chase_wall_los_gates_attack() {
    use sh2_assets::formats::cld::WallSegment;

    let mut mkn = MannequinController::new(11, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    mkn.state = MknState::Chase;
    let wall = [WallSegment {
        start: [-1000.0, 350.0],
        end: [1000.0, 350.0],
        y_top: -2000.0,
        y_bottom: 200.0,
        group: 1,
        material: 0,
    }];
    let target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 600.0), 0.0, true, false);
    mkn.update_with_wall_source(
        &target,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&wall),
        None,
        None,
        0.0,
        1.0 / 60.0,
    );
    assert_ne!(
        mkn.state,
        MknState::Attack,
        "Mannequin must not transition Chase -> Attack through a blocking wall"
    );
}
