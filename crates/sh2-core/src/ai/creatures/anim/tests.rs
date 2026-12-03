use super::*;
use crate::ai::creatures::lying_figure::ScuState;
use crate::ai::creatures::mannequin::MknState;
use crate::ai::creatures::nurse::NseState;

#[test]
fn test_lying_figure_animation_bounds_and_sync() {
    let mut anim = CreatureAnimationController::new_lying_figure();
    assert_eq!(anim.state(), CreatureAnimStateKind::Idle);
    assert_eq!(anim.current_clip().start_frame, 0);
    assert_eq!(anim.current_clip().end_frame, 14);

    // Sync to Walk
    anim.sync_lying_figure(ScuState::Chase);
    assert_eq!(anim.state(), CreatureAnimStateKind::Locomotion);
    assert_eq!(anim.current_clip().start_frame, 15);
    assert_eq!(anim.current_clip().end_frame, 45);

    // Advance 0.5s walking at yaw 0 (forward along Z)
    anim.update(0.5, 0.0);
    let cursor = anim.evaluate_sample_cursor();
    assert!(cursor.0 >= 15 && cursor.0 <= 45);
    assert!(anim.root_motion_delta().z > 0.0);

    // Sync to Acid Spray Attack
    anim.sync_lying_figure(ScuState::Attack);
    assert_eq!(anim.state(), CreatureAnimStateKind::AttackPrimary);
    assert_eq!(anim.current_clip().start_frame, 77);
    assert_eq!(anim.current_clip().end_frame, 100);

    // Advance to particle/damage window (frame 85: approx 8/30s = 0.27s)
    anim.update(0.28, 0.0);
    let frame = anim.current_frame_index();
    assert!((84..=95).contains(&frame));
    assert!(anim.is_in_hit_window() || anim.is_in_particle_window());
}

#[test]
fn test_mannequin_attack_and_kick_sync() {
    let mut anim = CreatureAnimationController::new_mannequin();
    assert_eq!(anim.state(), CreatureAnimStateKind::Idle);

    // Sync to Arm Swing Attack (is_kick_next = false)
    anim.sync_mannequin(MknState::Attack, false);
    assert_eq!(anim.state(), CreatureAnimStateKind::AttackPrimary);
    assert_eq!(anim.current_clip().start_frame, 55);
    assert_eq!(anim.current_clip().end_frame, 89);

    // Advance into arm swing hit window (frame 65..=75)
    // 65 is 10 frames into clip -> 10/30 = 0.333s
    anim.update(0.35, 0.0);
    assert!(anim.is_in_hit_window());

    // Sync to Kick Attack (is_kick_next = true)
    anim.sync_mannequin(MknState::Attack, true);
    assert_eq!(anim.state(), CreatureAnimStateKind::AttackSecondary);
    assert_eq!(anim.current_clip().start_frame, 90);
    assert_eq!(anim.current_clip().end_frame, 124);

    // Advance into kick hit window (frame 100..=112)
    // 100 is 10 frames into clip -> 0.35s
    anim.update(0.35, 0.0);
    assert!(anim.is_in_hit_window());
}

#[test]
fn test_crossfade_blending() {
    let mut anim = CreatureAnimationController::new_nurse();
    assert_eq!(anim.blend_factor(), 1.0);

    // Transition from Idle to Twitch Walk
    anim.sync_nurse(NseState::Chase);
    assert_eq!(anim.blend_factor(), 0.0);

    let (prev, cur, blend) = anim.evaluate_blended_cursor();
    assert!(prev.is_some());
    assert_eq!(blend, 0.0);
    assert_eq!(cur.0, 17); // Start frame of nurse walk (EnNSEAnime slot 0x01 / nse_anim aid 5502: 17..=50)

    // Step halfway (75ms of 150ms)
    anim.update(0.075, 0.0);
    assert!((anim.blend_factor() - 0.5).abs() < 0.05);

    // Step past transition
    anim.update(0.1, 0.0);
    assert_eq!(anim.blend_factor(), 1.0);
    let (prev, _, blend) = anim.evaluate_blended_cursor();
    assert!(prev.is_none());
    assert_eq!(blend, 1.0);
}
