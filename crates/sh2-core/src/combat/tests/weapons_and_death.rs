use super::super::*;
use glam::Vec3;

#[test]
fn test_continuous_weapon_sfx_matches_slus_m3_play_efect() {
    let mut ctrl = CombatController::new(false, false);

    // Chainsaw: Free/Lower -> stopped; Raise/Ready -> 0x2b24 idle (0.7); Swing -> 0x2b24 + 0x2b25 (0.7)
    ctrl.weapon = WeaponGrip::Chainsaw;
    ctrl.mode = CombatMode::Free;
    assert_eq!(
        ctrl.continuous_weapon_sfx(),
        ContinuousWeaponSfxState::default()
    );
    ctrl.mode = CombatMode::Raise;
    assert_eq!(ctrl.continuous_weapon_sfx().chainsaw_idle_vol, Some(0.7));
    assert_eq!(ctrl.continuous_weapon_sfx().chainsaw_attack_vol, None);
    ctrl.mode = CombatMode::Swing;
    assert_eq!(ctrl.continuous_weapon_sfx().chainsaw_idle_vol, Some(0.7));
    assert_eq!(ctrl.continuous_weapon_sfx().chainsaw_attack_vol, Some(0.7));
    ctrl.mode = CombatMode::Rebound;
    assert_eq!(ctrl.continuous_weapon_sfx().chainsaw_idle_vol, Some(0.7));
    assert_eq!(ctrl.continuous_weapon_sfx().chainsaw_attack_vol, None);
    ctrl.mode = CombatMode::Lower;
    assert_eq!(ctrl.continuous_weapon_sfx().chainsaw_idle_vol, None);

    // Hyper Spray: Ready -> None; Shot full charge -> 0.5; Shot 5s -> 0.25; Shot 0s -> None
    ctrl.weapon = WeaponGrip::HyperSpray;
    ctrl.mode = CombatMode::Ready;
    assert_eq!(ctrl.continuous_weapon_sfx().hyper_spray_vol, None);
    ctrl.mode = CombatMode::Shot;
    ctrl.hyper_spray_charge = 15.0;
    assert_eq!(ctrl.continuous_weapon_sfx().hyper_spray_vol, Some(0.5));
    ctrl.hyper_spray_charge = 5.0;
    assert_eq!(ctrl.continuous_weapon_sfx().hyper_spray_vol, Some(0.25));
    ctrl.hyper_spray_charge = 0.0;
    assert_eq!(ctrl.continuous_weapon_sfx().hyper_spray_vol, None);

    assert!(is_continuous_weapon_sfx(SE_CHAINSAW_IDLE_START));
    assert!(is_continuous_weapon_sfx(SE_CHAINSAW_ATTACK_REV));
    assert!(is_continuous_weapon_sfx(SE_HYPER_SPRAY_SHOT));
    assert!(!is_continuous_weapon_sfx(SE_HANDGUN_SHOT));
}

#[test]
fn test_chained_handgun_shots_reset_hit_and_pitch_aims_at_downed_enemy() {
    let dt = 1.0 / 60.0;

    // 1. Chained rapid-fire Handgun (`ID 1` -> `ID 2` -> `ID 2` without leaving `CombatMode::Shot`):
    //    every chained shot must reset `attack_hit_registered` and damage the enemy.
    let mut arena = CombatArena::new();
    arena.player.equip_weapon(WeaponGrip::Handgun);
    arena.player.mode = CombatMode::Ready;
    arena.player_position = Vec3::ZERO;
    arena.player_yaw = 0.0;
    arena.ai.enemies[0].snap_pose(Vec3::new(0.0, 0.0, 2000.0), std::f32::consts::PI);
    let initial_hp = arena.ai.enemies[0].controller.health();

    // Fire Shot 1 (`ID 1`), then press fire periodically to hit the `24..=27` / `11..=14`
    // combo windows and chain Shot 2 & Shot 3 directly in `CombatMode::Shot`.
    arena.tick_isolated(true, true, true, dt, 0);
    for tick in 0..200 {
        let press = tick > 15 && tick % 5 == 0;
        arena.tick_isolated(true, press, true, dt, 0);
        if arena.player.loaded_ammo() <= 7 {
            break;
        }
    }
    let shots_fired = 10 - arena.player.loaded_ammo();
    assert!(
        shots_fired >= 2,
        "expected at least 2 chained handgun shots, got {shots_fired}"
    );
    let total_dmg = initial_hp - arena.ai.enemies[0].controller.health();
    assert!(
        total_dmg >= 199.0,
        "chained Handgun shots must all land (expected >= 200 dmg across {shots_fired} shots, got {total_dmg})"
    );

    // 2. Classic PS2 Rail vertical pitch aiming: standing James (`muzzle.y = -1100`) must hit
    //    a downed Lying Figure (`top_y = -400..0`) at Z = 2000 mm when locked on.
    let mut arena2 = CombatArena::new();
    arena2.free_aim_mode = false;
    arena2.player.equip_weapon(WeaponGrip::Handgun);
    arena2.player.mode = CombatMode::Ready;
    arena2.player_position = Vec3::ZERO;
    arena2.player_yaw = 0.0;
    arena2.ai.enemies[0].snap_pose(Vec3::new(0.0, 0.0, 2000.0), 0.0);
    arena2.ai.enemies[0].force_downed(10.0);
    let downed_hp_before = arena2.ai.enemies[0].controller.health();

    arena2.tick_isolated(true, true, true, dt, 0);
    for _ in 0..45 {
        arena2.tick_isolated(true, false, false, dt, 0);
    }
    assert!(
        arena2.ai.enemies[0].controller.health() < downed_hp_before,
        "locked-on Handgun shot must pitch downward to hit downed enemy (hp stayed at {downed_hp_before})"
    );

    // 3. `PlayerCheckBothArmsAngle` (`0x00109260` L1618-1628) pitch clamp:
    //    even when standing directly over a downed enemy, Hunting Rifle ray pitch must not
    //    exceed `±0.8` rad (and Handgun must not exceed `±1.0` rad).
    let mut arena3 = CombatArena::new();
    arena3.free_aim_mode = false;
    arena3.player.equip_weapon(WeaponGrip::HuntingRifle);
    arena3.player.mode = CombatMode::Ready;
    arena3.player_position = Vec3::ZERO;
    arena3.player_yaw = 0.0;
    // Just outside the 600 mm stomp radius: `dy = 900 mm`, `horiz_dist = 450 mm` -> unclamped
    // pitch `atan2(900, 450) ≈ 1.107 rad > 0.8 rad`, which must clamp to `0.8 rad`.
    arena3.ai.enemies[0].snap_pose(Vec3::new(0.0, 0.0, 650.0), 0.0);
    arena3.ai.enemies[0].force_downed(10.0);
    arena3.locked_target_idx = Some(0);
    arena3.debug_hit_segments.clear();
    let mut rifle_dir = None;
    arena3.tick_isolated(true, true, true, dt, 0);
    for _ in 0..45 {
        if let Some(seg) = arena3.debug_hit_segments.iter().find(|s| {
            matches!(
                s.kind,
                CombatDebugSegmentKind::PlayerHit | CombatDebugSegmentKind::PlayerMiss
            )
        }) {
            rifle_dir = Some((seg.end - seg.start).normalize());
            break;
        }
        arena3.tick_isolated(true, false, false, dt, 0);
    }
    let dir = rifle_dir.expect("expected Rifle debug ray segment");
    let pitch_rad = dir.y.asin().abs();
    assert!(
        pitch_rad <= 0.8 + 1e-3,
        "Hunting Rifle pitch must clamp to <= 0.8 rad (`0x00109260`), got {pitch_rad:.4}"
    );
}

#[test]
fn test_sh2_226_death_collapse_anim_and_session_reset_clears_dead_state() {
    use crate::animation::{resolve_player_combat_anim, AnimationStateKind, JamesStageClips};

    // 1. `CombatMode::Dying` & `CombatMode::Dead` resolve to `pjames_stage_anim[4]`
    //    (`aid=20010`, frames `80..=109` @ `11.25 fps` in `jms_stg_town_east.anm`).
    for mode in [CombatMode::Dying, CombatMode::Dead] {
        let cmd = resolve_player_combat_anim(WeaponGrip::WoodenPlank, mode, None, false, 0)
            .expect("Dying/Dead must resolve to a death collapse animation");
        assert_eq!(cmd.state, AnimationStateKind::Fall);
        assert_eq!(cmd.clip, JamesStageClips::DEATH_COLLAPSE);
        assert_eq!(
            cmd.anm_rel_path,
            JamesStageClips::DEATH_COLLAPSE_ANM_REL_PATH
        );
    }

    // 2. Lethal damage transitions `Free -> Dying -> Dead`, and `reset_for_session` cleanly
    //    restores saved HP and clears `CombatMode::Dead` / enemies / locks (`SH2-226` #15).
    let mut arena = CombatArena::new();
    arena.player.apply_damage(150.0, false);
    assert_eq!(arena.player.health, 0.0);
    assert_eq!(arena.player.mode, CombatMode::Dying);

    for _ in 0..240 {
        arena.tick_isolated(false, false, false, 1.0 / 60.0, 0);
        if arena.player.mode == CombatMode::Dead {
            break;
        }
    }
    assert_eq!(arena.player.mode, CombatMode::Dead);

    arena.locked_target_idx = Some(0);
    arena.player.weapon = WeaponGrip::WoodenPlank;
    arena.reset_for_session(72.5, 100.0, WeaponGrip::None);
    assert_eq!(arena.player.mode, CombatMode::Free);
    assert_eq!(arena.player.health, 72.5);
    assert_eq!(arena.player.max_health, 100.0);
    assert_eq!(arena.player.weapon, WeaponGrip::None);
    assert!(arena.locked_target_idx.is_none());
    assert!(arena.grapple_session.is_none());
    assert!(arena.ai.enemies.is_empty());

    // 3. Corrupt/0-HP save hydration guards against spawning dead on tick 1 (`SH2-226`).
    arena.reset_for_session(0.0, 100.0, WeaponGrip::None);
    assert_eq!(arena.player.health, 100.0);
    assert_eq!(arena.player.mode, CombatMode::Free);

    // 4. `player_base_max_hp` parity (`SLUS_202.28` `0x0010fcf0` / `0x002205b0` / `0x00533e80`):
    //    Beginner & Easy = 200 (James) / 160 (Maria); Normal & Hard = 100 / 80.
    use crate::config::ActionDifficulty;
    use crate::scenario::{player_base_max_hp, ScenarioKind};
    assert_eq!(
        player_base_max_hp(
            ScenarioKind::LetterFromSilentHeaven,
            ActionDifficulty::Beginner
        ),
        200.0
    );
    assert_eq!(
        player_base_max_hp(ScenarioKind::LetterFromSilentHeaven, ActionDifficulty::Easy),
        200.0
    );
    assert_eq!(
        player_base_max_hp(
            ScenarioKind::LetterFromSilentHeaven,
            ActionDifficulty::Normal
        ),
        100.0
    );
    assert_eq!(
        player_base_max_hp(ScenarioKind::LetterFromSilentHeaven, ActionDifficulty::Hard),
        100.0
    );
    assert_eq!(
        player_base_max_hp(ScenarioKind::BornFromAWish, ActionDifficulty::Beginner),
        160.0
    );
    assert_eq!(
        player_base_max_hp(ScenarioKind::BornFromAWish, ActionDifficulty::Easy),
        160.0
    );
    assert_eq!(
        player_base_max_hp(ScenarioKind::BornFromAWish, ActionDifficulty::Normal),
        80.0
    );
    assert_eq!(
        player_base_max_hp(ScenarioKind::BornFromAWish, ActionDifficulty::Hard),
        80.0
    );

    // 5. Grapple death (`CombatMode::Held -> Dying`) resets `anim_ended = false` and applies
    //    death collapse clip timing rather than skipping straight to `Dead`.
    let mut grapple_arena = CombatArena::new();
    grapple_arena.player.health = 5.0;
    grapple_arena.player.anim_ended = true;
    grapple_arena.player.enter_dying();
    assert_eq!(grapple_arena.player.mode, CombatMode::Dying);
    assert!(!grapple_arena.player.anim_ended);
    assert_eq!(grapple_arena.player.clip_length, 30.0);

    // 6. `shBattleSetSoundDamage` (`SLUS_202.28` `0x001207c0`) enemy-hit impact SFX parity.
    use crate::ai::creatures::EnemySpecies;
    assert_eq!(
        resolve_enemy_hit_sfx(
            EnemySpecies::LyingFigure,
            WeaponGrip::WoodenPlank,
            false,
            false,
            0
        ),
        Some((0x2eef, 1.0))
    );
    assert_eq!(
        resolve_enemy_hit_sfx(
            EnemySpecies::LyingFigure,
            WeaponGrip::WoodenPlank,
            false,
            false,
            3
        ),
        Some((0x2ef2, 1.0))
    );
    assert_eq!(
        resolve_enemy_hit_sfx(
            EnemySpecies::LyingFigure,
            WeaponGrip::WoodenPlank,
            true,
            false,
            0
        ),
        Some((SE_STOMP_ENEMY_HIT, 0.8))
    );
    assert_eq!(
        resolve_enemy_hit_sfx(
            EnemySpecies::Mannequin,
            WeaponGrip::Chainsaw,
            false,
            false,
            0
        ),
        Some((SE_CHAINSAW_ENEMY_HIT, 0.8))
    );
    assert_eq!(
        resolve_enemy_hit_sfx(
            EnemySpecies::LyingFigure,
            WeaponGrip::HyperSpray,
            false,
            false,
            0
        ),
        None
    );
    assert_eq!(
        resolve_enemy_hit_sfx(
            EnemySpecies::PyramidHead,
            WeaponGrip::SteelPipe,
            false,
            false,
            0
        ),
        Some((0x3eef, 1.0))
    );
    assert_eq!(
        resolve_enemy_hit_sfx(
            EnemySpecies::PyramidHead,
            WeaponGrip::WoodenPlank,
            false,
            false,
            0
        ),
        Some((0x3ef0, 1.0))
    );
    assert_eq!(
        resolve_enemy_hit_sfx(
            EnemySpecies::LyingFigure,
            WeaponGrip::WoodenPlank,
            false,
            true,
            0
        ),
        None
    );
}

#[test]
fn test_auto_aim_respects_ps2_player_search_area_day_night_flashlight_and_maria() {
    use crate::ai::creatures::lying_figure::LyingFigureController;
    use crate::ai::sensory::{DifficultyLevel, RoomLighting};
    use crate::ai::{ActiveEnemy, EnemyActor};

    let make_arena = |lighting: RoomLighting, flashlight_on: bool, is_maria: bool, z_mm: f32| {
        let mut arena = CombatArena::new();
        arena.ai.enemies.clear();
        arena.ai.lighting = lighting;
        arena.ai.difficulty = DifficultyLevel::Normal;
        arena.flashlight_on = flashlight_on;
        arena.player = CombatController::new(false, is_maria);
        arena.player.weapon = if is_maria {
            WeaponGrip::MariaRevolver
        } else {
            WeaponGrip::Handgun
        };
        arena.player.mode = CombatMode::Ready;
        arena.player_position = Vec3::ZERO;
        arena.player_yaw = 0.0; // Facing +Z
        arena
            .ai
            .enemies
            .push(EnemyActor::new(ActiveEnemy::LyingFigure(
                LyingFigureController::new(
                    0,
                    Vec3::new(0.0, 0.0, z_mm),
                    0.0,
                    DifficultyLevel::Normal,
                ),
            )));
        arena
    };

    // 1. Daytime Normal (`look_offset = look_radius = 3000 mm`, reach = 6000 mm):
    //    Enemy at +5500 mm ahead locks on cleanly.
    let mut day_arena = make_arena(RoomLighting::Day, true, false, 5500.0);
    day_arena.step_runtime_auto_aim_for_test();
    assert_eq!(
        day_arena.locked_target_idx,
        Some(0),
        "Daytime Normal must lock onto enemy within 6000 mm forward look sphere"
    );

    // 2. Night + Flashlight ON Normal (`look_offset = look_radius = 1900 mm`, reach = 3800 mm):
    //    Enemy at +3500 mm ahead locks on cleanly.
    let mut night_lit = make_arena(RoomLighting::NightIndoorLightOn, true, false, 3500.0);
    night_lit.step_runtime_auto_aim_for_test();
    assert_eq!(
        night_lit.locked_target_idx,
        Some(0),
        "Night + Flashlight ON Normal must lock onto enemy at 3500 mm"
    );

    // 3. Night + Flashlight OFF Normal (`look_offset = look_radius = 900 mm`, reach = 1800 mm,
    //    `feel_radius = 1150 mm`): Enemy at +3500 mm ahead MUST NOT lock on (regression guard
    //    against guessed 10000 mm firearm lock-on in pitch darkness).
    let mut night_dark_far = make_arena(RoomLighting::NightLightOff, false, false, 3500.0);
    night_dark_far.step_runtime_auto_aim_for_test();
    assert_eq!(
        night_dark_far.locked_target_idx, None,
        "Night + Flashlight OFF Normal must NOT lock onto enemy at 3500 mm"
    );

    // 4. Night + Flashlight OFF Normal: Enemy at +1500 mm ahead (inside 1800 mm look sphere)
    //    and enemy at -900 mm behind (inside 1150 mm feel sphere) DO lock on.
    let mut night_dark_near = make_arena(RoomLighting::NightLightOff, false, false, 1500.0);
    night_dark_near.step_runtime_auto_aim_for_test();
    assert_eq!(
        night_dark_near.locked_target_idx,
        Some(0),
        "Night + Flashlight OFF Normal must lock onto enemy within 1800 mm look sphere"
    );
    let mut night_dark_behind = make_arena(RoomLighting::NightLightOff, false, false, -900.0);
    night_dark_behind.step_runtime_auto_aim_for_test();
    assert_eq!(
        night_dark_behind.locked_target_idx,
        Some(0),
        "Night + Flashlight OFF Normal must lock onto enemy within 1150 mm feel sphere behind James"
    );

    // 5. Born from a Wish Playable Maria (`0x10e`) Night Normal (`sh2pc.exe` `0x0052f9f5` row 3:
    //    `look_offset = look_radius = 2500 mm`, reach = 5000 mm): locks at +4500 mm even with
    //    `flashlight_on = false`.
    let mut maria_night = make_arena(RoomLighting::NightLightOff, false, true, 4500.0);
    maria_night.step_runtime_auto_aim_for_test();
    assert_eq!(
        maria_night.locked_target_idx,
        Some(0),
        "Playable Maria Night Normal (row 3, 5000 mm reach) must lock at 4500 mm"
    );

    // 6. Night + Flashlight OFF under a bright static room lamp (`ap22` Wood Side Lobby,
    //    `sh2gfw_Check_CharaDarkOrBright` `0x0012f6d0` > `inf_hosei$1029` `0.1`):
    //    `feel_radius` is 1150 mm, while `1.5 * look_radius` is 1350 mm. Placing the enemy
    //    at 1250 mm behind James (outside feel_radius, inside 1.5 * look_radius) locks on
    //    under `ap22`'s static lamp and does NOT lock on in pitch-dark `ap30`.
    let ap22_env = crate::lighting::lookup_draw_env("AP", 22).expect("AP_DrawEnvData[1] ap22");
    let lamp_pos = Vec3::from_array(ap22_env.active_point_lights()[0].position);
    let mut lamp_arena = make_arena(RoomLighting::NightLightOff, false, false, 0.0);
    lamp_arena.active_room_code = "ap22".to_string();
    lamp_arena.player_position = Vec3::new(lamp_pos.x, 0.0, lamp_pos.z + 1250.0);
    lamp_arena.player_yaw = 0.0; // Facing +Z (away from lamp_pos)
    lamp_arena.ai.enemies[0] =
        EnemyActor::new(ActiveEnemy::LyingFigure(LyingFigureController::new(
            0,
            Vec3::new(lamp_pos.x, 0.0, lamp_pos.z),
            0.0,
            DifficultyLevel::Normal,
        )));
    lamp_arena.step_runtime_auto_aim_for_test();
    assert_eq!(
        lamp_arena.locked_target_idx,
        Some(0),
        "Enemy under ap22 static room lamp must trigger 1.5x bright-target lock-on with flashlight OFF"
    );

    lamp_arena.locked_target_idx = None;
    lamp_arena.active_room_code = "ap30".to_string();
    lamp_arena.has_flashlight_item = true;
    lamp_arena.step_runtime_auto_aim_for_test();
    assert_eq!(
        lamp_arena.locked_target_idx, None,
        "Same 1250 mm distance in pitch-dark ap30 with flashlight OFF must NOT lock on"
    );
}
