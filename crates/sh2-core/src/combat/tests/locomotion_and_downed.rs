use super::super::*;
use glam::Vec3;

#[test]
fn test_locks_locomotion_matches_ps2_lower_body_rules() {
    let mut ctrl = CombatController::new(false, false);

    // Free / Raise / Ready / Lower never lock locomotion (`lower_hold` `0x0021dc00`)
    for mode in [
        CombatMode::Free,
        CombatMode::Raise,
        CombatMode::Ready,
        CombatMode::Lower,
    ] {
        ctrl.mode = mode;
        assert!(!ctrl.locks_locomotion(), "expected {mode:?} unlocked");
    }

    // Always-locking lower-body modes (`lower_kick`, `lower_damage`, reload/rebound/recover)
    for mode in [
        CombatMode::Stomp,
        CombatMode::Hurt,
        CombatMode::Held,
        CombatMode::Dying,
        CombatMode::Dead,
        CombatMode::Reload,
        CombatMode::Rebound,
        CombatMode::Recover,
    ] {
        ctrl.mode = mode;
        assert!(ctrl.locks_locomotion(), "expected {mode:?} locked");
    }

    // Handgun Shot & light Plank/Pipe swings allow walking; Shotgun/Rifle/GreatKnife/Chainsaw
    // and heavy Plank/Pipe overhead swings lock locomotion (`lower_attack` `0x0021e7e0`).
    ctrl.mode = CombatMode::Shot;
    ctrl.weapon = WeaponGrip::Handgun;
    assert!(!ctrl.locks_locomotion());
    ctrl.weapon = WeaponGrip::Shotgun;
    assert!(ctrl.locks_locomotion());
    ctrl.weapon = WeaponGrip::HuntingRifle;
    assert!(ctrl.locks_locomotion());

    ctrl.mode = CombatMode::Swing;
    ctrl.weapon = WeaponGrip::WoodenPlank;
    ctrl.is_heavy_attack = false;
    assert!(!ctrl.locks_locomotion());
    ctrl.is_heavy_attack = true;
    assert!(ctrl.locks_locomotion());

    ctrl.weapon = WeaponGrip::SteelPipe;
    ctrl.is_heavy_attack = false;
    assert!(!ctrl.locks_locomotion());
    ctrl.is_heavy_attack = true;
    assert!(ctrl.locks_locomotion());

    ctrl.weapon = WeaponGrip::GreatKnife;
    ctrl.is_heavy_attack = false;
    assert!(ctrl.locks_locomotion());
    ctrl.weapon = WeaponGrip::Chainsaw;
    assert!(ctrl.locks_locomotion());
}

#[test]
fn test_standing_scu_mkn_nse_zero_hp_enters_down_and_free_mode_stomp_finishes() {
    use crate::ai::creatures::lying_figure::LyingFigureController;
    use crate::ai::creatures::mannequin::MannequinController;
    use crate::ai::creatures::nurse::NurseController;
    use crate::ai::creatures::EnemySpecies;
    use crate::ai::sensory::{DifficultyLevel, PerceivableTarget, RoomLighting};
    use crate::ai::{ActiveEnemy, EnemyActor};

    let species_cases: [(&str, ActiveEnemy); 3] = [
        (
            "LyingFigure",
            ActiveEnemy::LyingFigure(LyingFigureController::new(
                1,
                Vec3::new(0.0, 0.0, 500.0),
                0.0,
                DifficultyLevel::Normal,
            )),
        ),
        (
            "Mannequin",
            ActiveEnemy::Mannequin(MannequinController::new(
                2,
                Vec3::new(0.0, 0.0, 500.0),
                0.0,
                DifficultyLevel::Normal,
            )),
        ),
        (
            "Nurse",
            ActiveEnemy::Nurse(NurseController::new(
                3,
                Vec3::new(0.0, 0.0, 500.0),
                0.0,
                DifficultyLevel::Normal,
            )),
        ),
    ];

    // Overkill standing hit (2000 AP) must drop SCU/MKN/NSE to 0 HP and into `Down`
    // (writhing, stompable, `!is_dead()`), NOT straight to `Dying` (`SLUS_202.28`
    // `en_scu.c:1241-1255`, `en_mkn.c:1147-1193`, `en_nse.c:559-601`).
    let lethal_standing_hit = AttackSpec {
        ap: 2000.0,
        ..ATK_SHOTGUN
    };

    for (label, controller) in species_cases {
        let mut enemy = EnemyActor::new(controller);
        assert!(matches!(
            enemy.species(),
            EnemySpecies::LyingFigure | EnemySpecies::Mannequin | EnemySpecies::Nurse
        ));
        assert!(!enemy.is_downed());
        assert!(!enemy.is_dead());

        let _ = enemy.receive_hit_with_overflow_and_rng(
            &lethal_standing_hit,
            [0.0, 1.0],
            DifficultyLevel::Normal,
            0.5,
        );

        assert!(
            enemy.is_downed(),
            "{label} dropping to 0 HP while standing must enter Down"
        );
        assert!(
            !enemy.is_dead(),
            "{label} dropping to 0 HP while standing must NOT die immediately"
        );
        assert_eq!(enemy.stats().health, 0.0);
        assert!(
            enemy.stats().down_timer > 0.0,
            "{label} must have an active down_timer while writhing"
        );

        // Stepping AI while Down at 0 HP must keep it Down (not prematurely flip to Dying).
        let target = PerceivableTarget {
            position: Vec3::ZERO,
            yaw: 0.0,
            is_flashlight_on: true,
            is_running: false,
            is_alive: true,
        };
        enemy.controller.update(
            &target,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
        assert!(
            enemy.is_downed() && !enemy.is_dead(),
            "{label} must remain Down & stompable across ticks while down_timer > 0"
        );

        // `PlayerCheckAttack` (`SLUS_202.28` `0x0021c920` L393-400, 603-623):
        // Dispatch Stomp/Kick directly from `CombatMode::Free` WITHOUT holding Ready!
        let mut player = CombatController::new(false, false);
        player.weapon = WeaponGrip::WoodenPlank;
        player.enable_hold_to_stomp = false;
        assert_eq!(player.mode, CombatMode::Free);

        player.handle_combat_inputs(false, true, true, true, 1.0 / 60.0);
        assert_eq!(
            player.mode,
            CombatMode::Stomp,
            "{label}: Free-mode attack near downed enemy must dispatch Stomp without Ready"
        );
        let stomp_atk = player
            .active_attack
            .expect("stomp attack spec must be active");
        assert!(
            (31..=40).contains(&stomp_atk.id),
            "expected retail finish kick/stomp attack ID 31..=40, got {}",
            stomp_atk.id
        );

        // Landing the stomp finishes the downed enemy into `Dying` (`is_dead()`).
        let _ = enemy.receive_hit_with_overflow_and_rng(
            &stomp_atk,
            [0.0, 1.0],
            DifficultyLevel::Normal,
            0.5,
        );
        assert!(
            enemy.is_dead(),
            "{label} must transition to Dying/dead when stomped while Down"
        );
    }

    // Verify `CombatMode::Free` clears `charge_timer = -1.0` if `has_downed_enemy_nearby`
    // becomes `false` mid-charge.
    let mut player = CombatController::new(false, false);
    player.weapon = WeaponGrip::WoodenPlank;
    player.enable_hold_to_stomp = true;
    player.handle_combat_inputs(false, true, true, true, 1.0 / 60.0);
    assert_eq!(player.mode, CombatMode::Free);
    assert!(player.charge_timer >= 0.0);

    player.handle_combat_inputs(false, false, true, false, 1.0 / 60.0);
    assert_eq!(player.mode, CombatMode::Free);
    assert_eq!(
        player.charge_timer, -1.0,
        "charge_timer must reset to -1.0 when downed enemy leaves range in Free mode"
    );
}

#[test]
fn test_equip_weapon_from_inventory_applies_across_active_modes_and_blocks_held_dead() {
    let mut ctrl = CombatController::new(false, false);
    for mode in [
        CombatMode::Free,
        CombatMode::Raise,
        CombatMode::Ready,
        CombatMode::Swing,
        CombatMode::Rebound,
        CombatMode::Recover,
        CombatMode::Lower,
        CombatMode::Shot,
        CombatMode::Reload,
        CombatMode::Stomp,
        CombatMode::Hurt,
    ] {
        ctrl.weapon = WeaponGrip::Handgun;
        ctrl.mode = mode;
        ctrl.active_attack = Some(ATK_PLANK_LIGHT);
        assert!(
            ctrl.equip_weapon_from_inventory(WeaponGrip::Shotgun),
            "inventory weapon swap must succeed from {mode:?}"
        );
        assert_eq!(ctrl.weapon, WeaponGrip::Shotgun);
        assert_eq!(ctrl.mode, CombatMode::Free);
        assert!(ctrl.active_attack.is_none());
    }

    for blocked_mode in [CombatMode::Held, CombatMode::Dying, CombatMode::Dead] {
        ctrl.weapon = WeaponGrip::Handgun;
        ctrl.mode = blocked_mode;
        assert!(
            !ctrl.equip_weapon_from_inventory(WeaponGrip::Chainsaw),
            "inventory weapon swap must be blocked in {blocked_mode:?}"
        );
        assert_eq!(ctrl.weapon, WeaponGrip::Handgun);
        assert_eq!(ctrl.mode, blocked_mode);
    }
}

#[test]
fn test_hyper_spray_sfx_one_shot_latch_and_great_knife_run_lock() {
    let mut ctrl = CombatController::new(false, false);

    // `SLUS_202.28` `m3_play.c:554-559`: ONLY Great Knife (`DAT_003c8408 == 8`) disables running
    for weapon in [
        WeaponGrip::None,
        WeaponGrip::Handgun,
        WeaponGrip::Shotgun,
        WeaponGrip::HuntingRifle,
        WeaponGrip::HyperSpray,
        WeaponGrip::WoodenPlank,
        WeaponGrip::SteelPipe,
        WeaponGrip::Chainsaw,
        WeaponGrip::MariaRevolver,
        WeaponGrip::MariaChineseCleaver,
    ] {
        ctrl.weapon = weapon;
        assert!(
            !ctrl.prevents_running(),
            "{weapon:?} must NOT disable running"
        );
    }
    ctrl.weapon = WeaponGrip::GreatKnife;
    assert!(ctrl.prevents_running(), "GreatKnife must disable running");

    // `SLUS_202.28` `shBattleAttackByHumanFog` (`0x00121a40` L827-828, L905-911):
    // Hyper Spray `0x2b27` (`11047`) fires ONCE per continuous spray burst (not every 0.7 s).
    ctrl.weapon = WeaponGrip::HyperSpray;
    ctrl.mode = CombatMode::Ready;
    let dt = 1.0 / 60.0;
    let mut sfx_fires = 0u32;
    ctrl.handle_combat_inputs(true, true, true, false, dt);
    if ctrl.pending_sfx.take() == Some(SE_HYPER_SPRAY_SHOT) {
        sfx_fires += 1;
    }
    for _ in 0..90 {
        // 1.5 seconds of continuous held spray
        ctrl.handle_combat_inputs(true, false, true, false, dt);
        if ctrl.pending_sfx.take() == Some(SE_HYPER_SPRAY_SHOT) {
            sfx_fires += 1;
        }
    }
    assert_eq!(
        sfx_fires, 1,
        "continuous 1.5s Hyper Spray burst must emit 0x2b27 ONCE, not repeat every 0.7s"
    );

    // Release spray until back in Ready (clears `hyper_spray_sfx_played`), then start new burst
    for _ in 0..60 {
        ctrl.handle_combat_inputs(true, false, false, false, dt);
    }
    assert_eq!(ctrl.mode, CombatMode::Ready);
    assert!(!ctrl.hyper_spray_sfx_played);
    ctrl.handle_combat_inputs(true, true, true, false, dt);
    assert_eq!(ctrl.pending_sfx.take(), Some(SE_HYPER_SPRAY_SHOT));
}

#[test]
fn test_sh2_242_unarmed_ready_stays_free_and_downed_stomp_still_works() {
    use crate::animation::{resolve_player_combat_anim, JamesBasicClips};

    let mut ctrl = CombatController::new(false, false);
    ctrl.weapon = WeaponGrip::None;
    let dt = 1.0 / 60.0;

    // 1. Holding Ready (`R2` / Right-Click) while unarmed must stay in `CombatMode::Free`
    //    (`SLUS_202.28` `PlayerCheckAttack` `0x0021c920`: `DAT_003c840c != '\0'`).
    for _ in 0..10 {
        ctrl.handle_combat_inputs(true, false, false, false, dt);
        assert_eq!(
            ctrl.mode,
            CombatMode::Free,
            "unarmed ready_held must stay in CombatMode::Free"
        );
    }

    // 2. Defensively recover to `Free` if `mode` is ever `Ready` or `Raise` with `WeaponGrip::None`.
    for stale_mode in [CombatMode::Ready, CombatMode::Raise] {
        ctrl.mode = stale_mode;
        ctrl.handle_combat_inputs(true, false, false, false, dt);
        assert_eq!(
            ctrl.mode,
            CombatMode::Free,
            "stale unarmed {stale_mode:?} must immediately return to Free"
        );
    }

    // 3. `resolve_player_combat_anim` must return `None` for unarmed `Free | Raise | Ready | Lower`
    //    so `sim_core.animation_locked` can never lock onto `JamesBasicClips::IDLE`.
    for mode in [
        CombatMode::Free,
        CombatMode::Raise,
        CombatMode::Ready,
        CombatMode::Lower,
    ] {
        assert!(
            resolve_player_combat_anim(WeaponGrip::None, mode, None, false, 0).is_none(),
            "unarmed {mode:?} must not resolve a combat animation override"
        );
    }
    let stomp_cmd = resolve_player_combat_anim(WeaponGrip::None, CombatMode::Stomp, None, true, 0)
        .expect("unarmed stomp must still resolve STOMP_DOWNED");
    assert_eq!(stomp_cmd.clip, JamesBasicClips::STOMP_DOWNED);

    // 4. Unarmed downed stomp/kick still dispatches directly from `Free` and returns to `Free`
    //    even while `ready_held` remains true.
    ctrl.mode = CombatMode::Free;
    ctrl.handle_combat_inputs(true, true, true, true, dt);
    // Hold-to-stomp (`HOLD_TIMER_THRESHOLD = 0.2s`) dispatches `CombatMode::Stomp` once threshold is reached.
    for _ in 0..15 {
        ctrl.handle_combat_inputs(true, false, true, true, dt);
        if ctrl.mode == CombatMode::Stomp {
            break;
        }
    }
    assert_eq!(ctrl.mode, CombatMode::Stomp);
    assert_eq!(ctrl.active_attack, Some(ATK_STOMPS[0]));
    for _ in 0..240 {
        ctrl.handle_combat_inputs(true, false, false, true, dt);
        if ctrl.mode == CombatMode::Free {
            break;
        }
    }
    assert_eq!(
        ctrl.mode,
        CombatMode::Free,
        "unarmed stomp must return to Free (never Ready) even when ready_held is true"
    );
}
