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
    for _ in 0..200 {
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
    for _ in 0..260 {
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

#[test]
fn test_sh2_241_mannequin_reaction_window_and_walk_loop_gate() {
    let dt = 1.0 / 60.0;

    // 0. `MannequinAnimClips::STAY` matches `SLUS_202.28` `mkn_anim[1]` @ `0x0038ae7c` (speed 2048 = 30 fps).
    assert_eq!(MannequinAnimClips::STAY.fps, 30.0);

    // 1. `Stay` wake outside forward attack cone (`enMKNCtrlMannequin` `0x001539e0`, `en_mkn.c:380-399`):
    //    player approaching from behind within 900 mm wakes into `Precaution`, NOT instant `Attack`.
    let mut mkn_stay = MannequinController::new(20, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    let behind_close = PerceivableTarget::new(Vec3::new(0.0, 0.0, -600.0), 0.0, false, false);
    mkn_stay.update(
        &behind_close,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        dt,
    );
    assert_eq!(
        mkn_stay.state,
        MknState::Precaution,
        "Non-cone close approach must wake Mannequin into Precaution, not instant Attack"
    );

    // 2. `Precaution` (`enMKNCtrlPrecaution` `0x00155040`, `en_mkn.c:873-897`) must wait for the
    //    `enMKNSetMoveCount` (`0x001575c0`) + `enSetAnimeCount` (`0x00146b40`) hesitation window
    //    (`2.00s` on Normal = `2.5` cycles of `0.80s` `EnMKNAnime[2]`) before transitioning to `Attack`.
    let mut mkn_prec = MannequinController::new(21, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    mkn_prec.state = MknState::Precaution;
    mkn_prec.sub_state = 0;
    mkn_prec.state_timer = 0.0;
    let front_close = PerceivableTarget::new(Vec3::new(0.0, 0.0, 600.0), PI, false, false);
    for tick in 0..119 {
        mkn_prec.update(&front_close, RoomLighting::Lit, DifficultyLevel::Normal, dt);
        assert_eq!(
            mkn_prec.state,
            MknState::Precaution,
            "Mannequin Precaution must hold for full 2.00s enMKNSetMoveCount window before Attack (exited at tick {tick})"
        );
    }
    // Tick 120..=121 (`>= 2.00s`) exits Precaution into Attack.
    for _ in 0..2 {
        mkn_prec.update(&front_close, RoomLighting::Lit, DifficultyLevel::Normal, dt);
        if mkn_prec.state == MknState::Attack {
            break;
        }
    }
    assert_eq!(mkn_prec.state, MknState::Attack);

    // 3. `Chase` (`enMKNCtrlChase` `0x001551a0`, `en_mkn.c:944, 951`) must complete at least one
    //    31-frame `EnMKNAnime[1]` walk cycle (`walk_loop_completed == true`) before `Chase -> Attack`.
    let mut mkn_chase = MannequinController::new(22, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    mkn_chase.state = MknState::Chase;
    mkn_chase.sub_state = 0;
    mkn_chase.state_timer = 0.0;
    let chase_target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 800.0), PI, false, false);
    for _ in 0..30 {
        mkn_chase.update(
            &chase_target,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            dt,
        );
        assert_eq!(
            mkn_chase.state,
            MknState::Chase,
            "Mannequin Chase must complete 1 walk cycle before Attack"
        );
        assert!(!mkn_chase.walk_loop_completed);
    }
    for _ in 0..45 {
        mkn_chase.update(
            &chase_target,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            dt,
        );
        if mkn_chase.state != MknState::Chase {
            break;
        }
    }
    assert!(mkn_chase.walk_loop_completed);
    assert!(matches!(
        mkn_chase.state,
        MknState::Attack | MknState::Precaution
    ));
}
