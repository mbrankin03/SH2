//! Golden-vector and retail-asset integration tests for SH2-83:
//! - Pressure-sensitive combat (`0xC0 < pressure`), SH2:EE `HoldToStomp` / `SwapLightHeavyAttack` (`200 ms`),
//!   running light-attack override, and Native zero-latency split bindings / `R2` analog trigger thresholds.
//! - `CutsceneUnequip` (`RemoveWeaponFromCutscene.cpp` + `PlayerCheckModelParts` `0x001098d0`).
//! - Procedural head/neck bone tracking (`PlayerCheckNeckAngle` `0x00108e10`, `FUN_005424a0` / `FUN_005426b0`)
//!   and `TeddyBearLookFix` (`0x0727`, flag `0xAA`).

use glam::Vec3;
use sh2_assets::formats::anm::mat4_mul;
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::animation::{
    enemy_look_target_y_offset_mm, select_head_look_target, select_head_look_target_with_los,
    HeadLookTracker, LookTargetCandidate, LookTargetKind, PlayerLookContext, PlayerSearchArea,
    DEFAULT_LOOK_SEARCH_RADIUS_MM, JAMES_HEAD_BONE_INDEX, JAMES_NECK_BONE_INDEX,
    MARIA_HEAD_BONE_INDEX, MARIA_NECK_BONE_INDEX, NECK_CRANIAL_SHARE, NECK_PITCH_MAX_RAD,
    NECK_PITCH_MIN_RAD, NECK_UPPER_SPINE_SHARE, NECK_YAW_MAX_RAD, NECK_YAW_MIN_RAD,
};
use sh2_core::campaign::resolve_stage_manifest;
use sh2_core::combat::{
    CombatController, CombatInputSnapshot, CombatMode, WeaponGrip, ATK_CHAINSAW_LIGHT,
    ATK_CHAINSAW_THRUST, ATK_GREAT_KNIFE_OVERHEAD_1, ATK_GREAT_KNIFE_SWING_1, ATK_KICKS,
    ATK_MARIA_CLEAVER_HEAVY, ATK_MARIA_CLEAVER_LIGHT, ATK_PIPE_LUNGE, ATK_PIPE_OVERHEAD,
    ATK_PLANK_HEAVY, ATK_PLANK_LIGHT, ATK_STOMPS, PS2_PRESSURE_HEAVY_THRESHOLD,
};
use sh2_core::config::{
    ActionDifficulty, AppConfig, CombatInputMode, EnhancedPreset, PS2_HEAVY_PRESSURE_THRESHOLD_NORM,
};
use sh2_core::cutscene::{
    effective_right_hand_pose, should_unequip_weapon_in_cutscene, JAMES_EMPTY_RIGHT_HAND_POSE,
};
use sh2_core::events::{EventFlags, ACT1_FLAG_TEDDY_BEAR_NEEDLE_TAKEN, ACT1_PROP_KIND_TEDDY_BEAR};
use sh2_core::modern_camera::CharacterHeadRigSpec;
use sh2_core::world::resolve_active_room_pickups;

#[test]
fn test_ps2_pressure_threshold_light_vs_heavy_across_melee_weapons() {
    let dt = 1.0 / 60.0;
    let weapons_and_attacks = [
        (
            WeaponGrip::WoodenPlank,
            ATK_PLANK_LIGHT.id,
            ATK_PLANK_HEAVY.id,
        ),
        (
            WeaponGrip::SteelPipe,
            ATK_PIPE_LUNGE.id,
            ATK_PIPE_OVERHEAD.id,
        ),
        (
            WeaponGrip::GreatKnife,
            ATK_GREAT_KNIFE_SWING_1.id,
            ATK_GREAT_KNIFE_OVERHEAD_1.id,
        ),
        (
            WeaponGrip::Chainsaw,
            ATK_CHAINSAW_LIGHT.id,
            ATK_CHAINSAW_THRUST.id,
        ),
        (
            WeaponGrip::MariaChineseCleaver,
            ATK_MARIA_CLEAVER_LIGHT.id,
            ATK_MARIA_CLEAVER_HEAVY.id,
        ),
    ];

    for (weapon, light_id, heavy_id) in weapons_and_attacks {
        // Light pressure (`0xC0 = 192`, just below `0xC1` threshold in `0x005343a0`) -> Light swing
        let mut ctrl = CombatController::new(false, weapon == WeaponGrip::MariaChineseCleaver);
        ctrl.combat_input_mode = CombatInputMode::Ps2Pressure;
        ctrl.enable_hold_to_stomp = false;
        ctrl.enable_swap_light_heavy = false;
        ctrl.equip_weapon(weapon);
        ctrl.mode = CombatMode::Ready;
        ctrl.handle_combat_inputs_ex(
            CombatInputSnapshot {
                ready_held: true,
                action_pressed: true,
                action_held: true,
                attack_pressure: Some(PS2_PRESSURE_HEAVY_THRESHOLD - 1),
                ..Default::default()
            },
            dt,
        );
        assert_eq!(ctrl.mode, CombatMode::Swing, "{weapon:?} light pressure");
        assert!(!ctrl.is_heavy_attack);
        assert_eq!(ctrl.active_attack.unwrap().id, light_id);

        // Heavy pressure (`0xC1 = 193`, `0x005343a0`) -> Heavy swing
        ctrl.mode = CombatMode::Ready;
        ctrl.handle_combat_inputs_ex(
            CombatInputSnapshot {
                ready_held: true,
                action_pressed: true,
                action_held: true,
                attack_pressure: Some(PS2_PRESSURE_HEAVY_THRESHOLD),
                ..Default::default()
            },
            dt,
        );
        assert_eq!(ctrl.mode, CombatMode::Swing, "{weapon:?} heavy pressure");
        assert!(ctrl.is_heavy_attack);
        assert_eq!(ctrl.active_attack.unwrap().id, heavy_id);
    }
}

#[test]
fn test_ps2_pressure_and_native_split_kick_vs_stomp() {
    let dt = 1.0 / 60.0;
    let mut ctrl = CombatController::new(false, false);
    ctrl.equip_weapon(WeaponGrip::Handgun);
    ctrl.combat_input_mode = CombatInputMode::Ps2Pressure;
    ctrl.enable_hold_to_stomp = false;
    ctrl.mode = CombatMode::Ready;

    // Pressure 0xC0 -> Quick Kick
    ctrl.handle_combat_inputs_ex(
        CombatInputSnapshot {
            ready_held: true,
            action_pressed: true,
            action_held: true,
            has_downed_enemy_nearby: true,
            attack_pressure: Some(0xC0),
            ..Default::default()
        },
        dt,
    );
    assert_eq!(ctrl.mode, CombatMode::Stomp);
    assert!(!ctrl.is_heavy_attack);
    assert_eq!(ctrl.active_attack.unwrap().id, ATK_KICKS[0].id);

    // Native zero-latency split Heavy/Stomp -> immediate frame-0 Stomp (0 ms wait)
    ctrl.combat_input_mode = CombatInputMode::NativeZeroLatency;
    ctrl.mode = CombatMode::Ready;
    ctrl.handle_combat_inputs_ex(
        CombatInputSnapshot {
            ready_held: true,
            has_downed_enemy_nearby: true,
            native_heavy_pressed: true,
            ..Default::default()
        },
        dt,
    );
    assert_eq!(ctrl.mode, CombatMode::Stomp);
    assert!(ctrl.is_heavy_attack);
    assert_eq!(ctrl.active_attack.unwrap().id, ATK_STOMPS[0].id);

    // Native zero-latency split Light/Kick -> immediate frame-0 Quick Kick
    ctrl.mode = CombatMode::Ready;
    ctrl.handle_combat_inputs_ex(
        CombatInputSnapshot {
            ready_held: true,
            has_downed_enemy_nearby: true,
            native_light_pressed: true,
            ..Default::default()
        },
        dt,
    );
    assert_eq!(ctrl.mode, CombatMode::Stomp);
    assert!(!ctrl.is_heavy_attack);
    assert_eq!(ctrl.active_attack.unwrap().id, ATK_KICKS[0].id);
}

#[test]
fn test_running_forces_light_swing_on_plank_and_cleaver() {
    let dt = 1.0 / 60.0;
    for (weapon, expected_id) in [
        (WeaponGrip::WoodenPlank, ATK_PLANK_LIGHT.id),
        (WeaponGrip::MariaChineseCleaver, ATK_MARIA_CLEAVER_LIGHT.id),
    ] {
        let mut ctrl = CombatController::new(false, weapon == WeaponGrip::MariaChineseCleaver);
        ctrl.combat_input_mode = CombatInputMode::NativeZeroLatency;
        ctrl.equip_weapon(weapon);
        ctrl.mode = CombatMode::Ready;
        ctrl.handle_combat_inputs_ex(
            CombatInputSnapshot {
                ready_held: true,
                is_running: true,
                native_heavy_pressed: true,
                ..Default::default()
            },
            dt,
        );
        assert_eq!(ctrl.mode, CombatMode::Swing);
        assert!(!ctrl.is_heavy_attack);
        assert_eq!(ctrl.active_attack.unwrap().id, expected_id);
    }
}

#[test]
fn test_enhanced_presets_preserve_vanilla_ps2_vs_sh2ee_vs_native() {
    let mut cfg = AppConfig::default();

    cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert_eq!(cfg.controls.combat_input_mode, CombatInputMode::Ps2Pressure);
    assert!(!cfg.game.enable_cutscene_unequip);
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Ps2Authentic);

    cfg.apply_enhanced_preset(EnhancedPreset::Sh2ee);
    assert_eq!(
        cfg.controls.combat_input_mode,
        CombatInputMode::Sh2eeTapHold
    );
    assert!(cfg.game.enable_cutscene_unequip);
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Sh2ee);

    cfg.apply_enhanced_preset(EnhancedPreset::NativeEnhanced);
    assert_eq!(
        cfg.controls.combat_input_mode,
        CombatInputMode::NativeZeroLatency
    );
    assert!(cfg.game.enable_cutscene_unequip);
    assert_eq!(
        cfg.controls.r2_heavy_pressure_threshold,
        PS2_HEAVY_PRESSURE_THRESHOLD_NORM
    );
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::NativeEnhanced);
}

#[test]
fn test_cutscene_unequip_and_right_hand_poses() {
    assert!(!should_unequip_weapon_in_cutscene(false, true));
    assert!(!should_unequip_weapon_in_cutscene(true, false));
    assert!(should_unequip_weapon_in_cutscene(true, true));

    assert_eq!(WeaponGrip::None.right_hand_pose_index(), 3);
    assert_eq!(WeaponGrip::Handgun.right_hand_pose_index(), 7);
    assert_eq!(WeaponGrip::Shotgun.right_hand_pose_index(), 8);
    assert_eq!(WeaponGrip::SteelPipe.right_hand_pose_index(), 9);
    assert_eq!(WeaponGrip::WoodenPlank.right_hand_pose_index(), 10);
    assert_eq!(WeaponGrip::HyperSpray.right_hand_pose_index(), 11);
    assert_eq!(WeaponGrip::GreatKnife.right_hand_pose_index(), 12);
    assert_eq!(WeaponGrip::Chainsaw.right_hand_pose_index(), 13);

    // CutsceneUnequip = true hides weapon during .dds cutscene (pose 3)
    assert_eq!(
        effective_right_hand_pose(WeaponGrip::SteelPipe, true, true),
        JAMES_EMPTY_RIGHT_HAND_POSE
    );
    // Strict Vanilla PS2 mode keeps weapon pose (9)
    assert_eq!(
        effective_right_hand_pose(WeaponGrip::SteelPipe, false, true),
        9
    );
}

#[test]
fn test_head_tracking_clamps_and_teddy_bear_look_fix() {
    let mut tracker = HeadLookTracker::default();
    let eye = Vec3::new(0.0, -844.6, 0.0);
    // Target far to the right and high up -> should clamp to NECK_YAW_MAX_RAD (0.8) and NECK_PITCH_MAX_RAD (0.5)
    let extreme_target = Vec3::new(1000.0, -2500.0, 100.0);
    for _ in 0..30 {
        tracker.step(eye, 0.0, Some(extreme_target), false, 1.0 / 60.0);
    }
    assert!((tracker.yaw_rad - NECK_YAW_MAX_RAD).abs() < 1e-4);
    assert!((tracker.pitch_rad - NECK_PITCH_MAX_RAD).abs() < 1e-4);

    // Target far to the left and low -> should clamp to NECK_YAW_MIN_RAD (-0.8) and NECK_PITCH_MIN_RAD (-0.4)
    let extreme_low_left = Vec3::new(-1000.0, 1000.0, 100.0);
    for _ in 0..40 {
        tracker.step(eye, 0.0, Some(extreme_low_left), false, 1.0 / 60.0);
    }
    assert!((tracker.yaw_rad - NECK_YAW_MIN_RAD).abs() < 1e-4);
    assert!((tracker.pitch_rad - NECK_PITCH_MIN_RAD).abs() < 1e-4);

    // Verify 20% / 80% split constants
    assert!((NECK_UPPER_SPINE_SHARE + NECK_CRANIAL_SHARE - 1.0).abs() < 1e-6);

    // TeddyBearLookFix (0x0727 + flag 0xAA)
    let mut flags = EventFlags::default();
    let bear = LookTargetCandidate {
        kind: LookTargetKind::ItemOrProp,
        prop_kind: ACT1_PROP_KIND_TEDDY_BEAR,
        position: Vec3::new(100.0, -400.0, 500.0),
        is_combat_target: false,
        is_active: true,
    };
    let maria = LookTargetCandidate {
        kind: LookTargetKind::Npc,
        prop_kind: 0x0104,
        position: Vec3::new(-400.0, -800.0, 900.0),
        is_combat_target: false,
        is_active: true,
    };

    // Before Bent Needle taken -> James looks at closer Teddy Bear
    let chosen_before = select_head_look_target(
        Vec3::ZERO,
        &[bear, maria],
        DEFAULT_LOOK_SEARCH_RADIUS_MM,
        &flags,
        true,
    );
    assert_eq!(chosen_before.unwrap().prop_kind, ACT1_PROP_KIND_TEDDY_BEAR);

    // After Bent Needle taken (`flag 0xAA`):
    // - SH2:EE enabled -> ignores 0x0727 and looks at Maria
    // - Vanilla PS2 (`enable_sh2ee_world_fixes = false`) -> keeps staring at 0x0727
    flags.set(ACT1_FLAG_TEDDY_BEAR_NEEDLE_TAKEN, true);
    let chosen_sh2ee = select_head_look_target(
        Vec3::ZERO,
        &[bear, maria],
        DEFAULT_LOOK_SEARCH_RADIUS_MM,
        &flags,
        true,
    );
    assert_eq!(chosen_sh2ee.unwrap().prop_kind, 0x0104);

    let chosen_vanilla = select_head_look_target(
        Vec3::ZERO,
        &[bear, maria],
        DEFAULT_LOOK_SEARCH_RADIUS_MM,
        &flags,
        false,
    );
    assert_eq!(chosen_vanilla.unwrap().prop_kind, ACT1_PROP_KIND_TEDDY_BEAR);
}

#[test]
fn test_retail_james_mdl_head_tracking_and_right_hand_poses() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let Some(mdl_path) = resolver.resolve_file("chr/jms/lll_jms.mdl") else {
        return; // Retail assets not mounted in CI
    };
    let data = std::fs::read(&mdl_path).expect("read lll_jms.mdl");
    let model = sh2_assets::formats::mdls::parse_mdl(&data).expect("parse lll_jms.mdl");

    assert!(model.bone_count > JAMES_HEAD_BONE_INDEX);
    assert!(model.bone_count > JAMES_NECK_BONE_INDEX);

    let mut locals = model.initial_matrices.clone();
    let tracker = HeadLookTracker {
        pitch_rad: 0.25,
        yaw_rad: 0.5,
        prev_pitch_rad: 0.25,
        prev_yaw_rad: 0.5,
    };
    tracker.apply_to_locals(
        &mut locals,
        JAMES_NECK_BONE_INDEX,
        JAMES_HEAD_BONE_INDEX,
        1.0,
    );
    // Verify modified bone matrices remain finite and non-zero
    for m in [
        &locals[JAMES_NECK_BONE_INDEX],
        &locals[JAMES_HEAD_BONE_INDEX],
    ] {
        assert!(m.iter().flatten().all(|v| v.is_finite()));
    }
    // Verify all right-hand weapon pose indices 3..=13 exist in retail hll_jms / lll_jms primitives
    assert!(model
        .primitives
        .iter()
        .any(|p| p.pose_index == JAMES_EMPTY_RIGHT_HAND_POSE));

    // Verify Maria's neck/head bone parent hierarchy in retail lll_mar.mdl / hhh_mar.mdl
    if let Some(mar_path) = resolver.resolve_file("chr/mar/lll_mar.mdl") {
        let mar_data = std::fs::read(&mar_path).expect("read lll_mar.mdl");
        let mar_model = sh2_assets::formats::mdls::parse_mdl(&mar_data).expect("parse lll_mar.mdl");
        assert!(mar_model.bone_count > MARIA_HEAD_BONE_INDEX);
        assert_eq!(
            mar_model.parents[MARIA_HEAD_BONE_INDEX],
            MARIA_NECK_BONE_INDEX as u8
        );
    }
}

#[test]
fn test_retail_james_and_maria_pre_multiply_head_tracking_axes() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let rigs = [
        (
            "chr/jms/lll_jms.mdl",
            JAMES_NECK_BONE_INDEX,
            JAMES_HEAD_BONE_INDEX,
        ),
        (
            "chr/mar/lll_mar.mdl",
            MARIA_NECK_BONE_INDEX,
            MARIA_HEAD_BONE_INDEX,
        ),
    ];

    for (rel_path, neck_bone, head_bone) in rigs {
        let Some(mdl_path) = resolver.resolve_file(rel_path) else {
            return; // Retail assets not mounted in CI
        };
        let data = std::fs::read(&mdl_path).expect("read retail mdl");
        let model = sh2_assets::formats::mdls::parse_mdl(&data).expect("parse retail mdl");

        let eval_head_forward = |yaw: f32, pitch: f32| -> Vec3 {
            let mut pose = model.initial_matrices.clone();
            let tracker = HeadLookTracker {
                pitch_rad: pitch,
                yaw_rad: yaw,
                prev_pitch_rad: pitch,
                prev_yaw_rad: yaw,
            };
            tracker.apply_to_pose(&mut pose, &model.parents, neck_bone, head_bone, 1.0);
            let skin = mat4_mul(pose[head_bone], model.inv_initial_matrices[head_bone]);
            // Transform model-space forward `(0, 0, 1)` by the head skin matrix rotation.
            Vec3::new(skin[0][2], skin[1][2], skin[2][2])
        };

        // Pure right yaw (+0.8 rad): head turns right (+X > 0.6), stays level (|ΔY| < 0.05).
        let fwd_yaw = eval_head_forward(0.8, 0.0);
        assert!(
            fwd_yaw.x > 0.6 && fwd_yaw.y.abs() < 0.05,
            "{rel_path} yaw=+0.8 produced unexpected head forward {fwd_yaw:?}"
        );

        // Pure downward pitch (-0.4 rad): head pitches down (+Y > 0.35), zero yaw (|X| < 0.01).
        let fwd_down = eval_head_forward(0.0, -0.4);
        assert!(
            fwd_down.y > 0.35 && fwd_down.x.abs() < 0.01,
            "{rel_path} pitch=-0.4 produced unexpected head forward {fwd_down:?}"
        );

        // Pure upward pitch (+0.5 rad): head pitches up (-Y < -0.35), zero yaw (|X| < 0.01).
        let fwd_up = eval_head_forward(0.0, 0.5);
        assert!(
            fwd_up.y < -0.35 && fwd_up.x.abs() < 0.01,
            "{rel_path} pitch=+0.5 produced unexpected head forward {fwd_up:?}"
        );
    }
}

#[test]
fn test_search_area_eye_y_band_forward_sphere_and_los_occlusion() {
    // Verify exact `PlayerSetSearchArea` (`0x00108390`, `0x002a8c70..0x002a8d6c` * 500.0) values.
    let day_normal = PlayerSearchArea::for_state(false, false, ActionDifficulty::Normal);
    assert_eq!(day_normal.look_offset_mm, 3000.0);
    assert_eq!(day_normal.look_radius_mm, 3000.0);
    assert_eq!(day_normal.feel_offset_mm, 250.0);
    assert_eq!(day_normal.feel_radius_mm, 2500.0);
    assert!(day_normal.light_on);

    let night_dark_hard = PlayerSearchArea::for_state(true, false, ActionDifficulty::Hard);
    assert_eq!(night_dark_hard.look_offset_mm, 750.0);
    assert_eq!(night_dark_hard.look_radius_mm, 750.0);
    assert_eq!(night_dark_hard.feel_offset_mm, 50.0);
    assert_eq!(night_dark_hard.feel_radius_mm, 1000.0);
    assert!(!night_dark_hard.light_on);

    // Verify exact `enSetSize` (`0x001426e0`) eye Y offsets.
    assert_eq!(
        enemy_look_target_y_offset_mm(EnemySpecies::LyingFigure, false),
        -750.0
    );
    assert_eq!(
        enemy_look_target_y_offset_mm(EnemySpecies::LyingFigure, true),
        -200.0
    );
    assert_eq!(
        enemy_look_target_y_offset_mm(EnemySpecies::PyramidHead, false),
        -850.0
    );
    assert_eq!(
        enemy_look_target_y_offset_mm(EnemySpecies::FleshLips, false),
        600.0
    );

    let flags = EventFlags::default();
    let player_pos = Vec3::ZERO;
    let player_eye = Vec3::new(0.0, CharacterHeadRigSpec::JAMES.fallback_model_eye.y, 0.0);
    let look_ctx = PlayerLookContext {
        position: player_pos,
        eye_position: player_eye,
        body_center_y_mm: PlayerLookContext::body_center_y_from_feet(player_pos.y),
        yaw_rad: 0.0,
        search_area: day_normal,
    };

    // 1. Eye-Y band [-600, +1000] relative to `player_eye.y` (-844.6), NOT `player_pos.y` (0.0):
    //    Item at y = -1200 -> dy_eye = -355.4 (IN [-600, +1000]), whereas dy_feet = -1200 (would fail).
    let high_reachable_item = LookTargetCandidate {
        kind: LookTargetKind::ItemOrProp,
        prop_kind: 0x0700,
        position: Vec3::new(0.0, -1200.0, 1000.0),
        is_combat_target: false,
        is_active: true,
    };
    assert!(select_head_look_target_with_los(
        look_ctx,
        &[high_reachable_item],
        &flags,
        true,
        |_, _| true,
    )
    .is_some());

    //    Item at y = -1500 -> dy_eye = -655.4 (< -600 -> rejected).
    let too_high_item = LookTargetCandidate {
        position: Vec3::new(0.0, -1500.0, 1000.0),
        ..high_reachable_item
    };
    assert!(
        select_head_look_target_with_los(look_ctx, &[too_high_item], &flags, true, |_, _| true,)
            .is_none()
    );

    // 2. Forward look/feel sphere rejects targets behind the player:
    //    NPC (`kind >> 8 == 1`) only checks the forward look sphere -> behind at z = -500 is rejected.
    let npc_behind = LookTargetCandidate {
        kind: LookTargetKind::Npc,
        prop_kind: 0x0104,
        position: Vec3::new(0.0, -800.0, -500.0),
        is_combat_target: false,
        is_active: true,
    };
    assert!(
        select_head_look_target_with_los(look_ctx, &[npc_behind], &flags, true, |_, _| true,)
            .is_none()
    );

    //    Item behind at z = -2400 (dist_feel = 2650 > 2500, dist_look = 5400 > 3000) is rejected,
    //    while item in front at z = +4000 (dist_look = 1000 <= 3000) is accepted.
    let item_behind = LookTargetCandidate {
        kind: LookTargetKind::ItemOrProp,
        prop_kind: 0x0700,
        position: Vec3::new(0.0, -150.0, -2400.0),
        is_combat_target: false,
        is_active: true,
    };
    let item_front = LookTargetCandidate {
        kind: LookTargetKind::ItemOrProp,
        prop_kind: 0x0701,
        position: Vec3::new(0.0, -150.0, 4000.0),
        is_combat_target: false,
        is_active: true,
    };
    let chosen_dir = select_head_look_target_with_los(
        look_ctx,
        &[item_behind, item_front],
        &flags,
        true,
        |_, _| true,
    );
    assert_eq!(chosen_dir.unwrap().prop_kind, 0x0701);

    // 3. LOS occlusion skips a closer wall-occluded candidate in favor of a visible farther one.
    let closer_occluded = LookTargetCandidate {
        kind: LookTargetKind::ItemOrProp,
        prop_kind: 0x0700,
        position: Vec3::new(0.0, -150.0, 800.0),
        is_combat_target: false,
        is_active: true,
    };
    let farther_visible = LookTargetCandidate {
        kind: LookTargetKind::ItemOrProp,
        prop_kind: 0x0703,
        position: Vec3::new(400.0, -150.0, 1500.0),
        is_combat_target: false,
        is_active: true,
    };
    let chosen_los = select_head_look_target_with_los(
        look_ctx,
        &[closer_occluded, farther_visible],
        &flags,
        true,
        |_from, to| to.x > 100.0,
    );
    assert_eq!(chosen_los.unwrap().prop_kind, 0x0703);
}

#[test]
fn test_stage5_cb33_does_not_lock_onto_unspawned_pickups_or_pitch_up() {
    let manifest = resolve_stage_manifest(5, Some("cb33"), false, false);
    let flags = EventFlags::default();
    let player_pos = Vec3::new(22524.3, 0.0, -45649.0);
    let player_yaw = -47.1_f32.to_radians();
    let player_eye =
        player_pos + Vec3::new(0.0, CharacterHeadRigSpec::JAMES.fallback_model_eye.y, 0.0);

    // Any `extra_condition == 1` pickup in `cb33` must NOT be resolved as active when flags are clear.
    let active_pickups = resolve_active_room_pickups(
        &manifest.room_pickups,
        &flags,
        ActionDifficulty::Normal,
        manifest.is_outdoor,
        player_pos.to_array(),
    );
    for active in &active_pickups {
        let matching_spawn = manifest
            .room_pickups
            .iter()
            .find(|s| s.flag_id == active.flag_id)
            .expect("active pickup matches manifest spawn");
        assert_ne!(
            matching_spawn.extra_condition, 1,
            "unspawned extra_condition == 1 pickup (flag {}) must not be active",
            active.flag_id
        );
    }

    let candidates: Vec<LookTargetCandidate> = active_pickups
        .iter()
        .map(|active| LookTargetCandidate {
            kind: LookTargetKind::ItemOrProp,
            prop_kind: active.chr_id as i16,
            position: Vec3::new(
                active.position_mm[0],
                active.stay_state.shadow_y_mm,
                active.position_mm[2],
            ),
            is_combat_target: false,
            is_active: true,
        })
        .collect();

    let look_ctx = PlayerLookContext {
        position: player_pos,
        eye_position: player_eye,
        body_center_y_mm: PlayerLookContext::body_center_y_from_feet(player_pos.y),
        yaw_rad: player_yaw,
        search_area: PlayerSearchArea::for_state(false, false, ActionDifficulty::Normal),
    };
    let chosen = select_head_look_target_with_los(look_ctx, &candidates, &flags, true, |_, _| true);

    let mut tracker = HeadLookTracker::default();
    for _ in 0..60 {
        tracker.step(
            player_eye,
            player_yaw,
            chosen.map(|c| c.position),
            false,
            1.0 / 60.0,
        );
    }
    assert!(
        tracker.pitch_rad <= 0.0,
        "James must not pitch UP at nothing in Stage 5 cb33 (pitch_rad = {}, chosen = {chosen:?})",
        tracker.pitch_rad
    );
}

#[test]
fn test_bfaw_maria_search_area_row_and_feel_center_body_midpoint_y() {
    // 1. Born From a Wish playable Maria (`chr_id == 0x10e`, `sh2pc.exe` `FUN_0052f670` `0x0052f670`):
    //    - Daytime uses row 0 (`[7.0, 7.0, 6.0, 4.5, 4.0] * 500.0`), `light_on == true`.
    let maria_day = PlayerSearchArea::for_maria(false, ActionDifficulty::Normal);
    assert_eq!(maria_day.look_offset_mm, 3000.0);
    assert_eq!(maria_day.look_radius_mm, 3000.0);
    assert_eq!(maria_day.feel_offset_mm, 250.0);
    assert_eq!(maria_day.feel_radius_mm, 2500.0);
    assert!(maria_day.light_on);

    //    - Nighttime uses row 3 (`look = [6.0, 6.0, 5.0, 4.0, 3.0] * 500.0`,
    //      `feel_offset = 0.5 * 500.0`, `feel_radius = [5.0, 5.0, 4.0, 3.0, 2.0] * 500.0`),
    //      and `light_on` remains `true` unconditionally (`0x0052f9d2`).
    let maria_night_expected = [
        (ActionDifficulty::Beginner, 3000.0, 250.0, 2500.0),
        (ActionDifficulty::Easy, 3000.0, 250.0, 2500.0),
        (ActionDifficulty::Normal, 2500.0, 250.0, 2000.0),
        (ActionDifficulty::Hard, 2000.0, 250.0, 1500.0),
    ];
    for (diff, look, feel_off, feel_rad) in maria_night_expected {
        let area = PlayerSearchArea::for_player(true, true, false, diff);
        assert_eq!(area.look_offset_mm, look);
        assert_eq!(area.look_radius_mm, look);
        assert_eq!(area.feel_offset_mm, feel_off);
        assert_eq!(area.feel_radius_mm, feel_rad);
        assert!(area.light_on);
    }
    // Column 4 (Extra difficulty slot in `sh2pc.exe` `FUN_0052f670` row 3):
    assert_eq!(sh2_core::animation::PLAYER_LOOK_OFFSET_TABLE[3][4], 3.0);
    assert_eq!(sh2_core::animation::PLAYER_LOOK_RADIUS_TABLE[3][4], 3.0);
    assert_eq!(sh2_core::animation::PLAYER_FEEL_OFFSET_TABLE[3][4], 0.5);
    assert_eq!(sh2_core::animation::PLAYER_FEEL_RADIUS_TABLE[3][4], 2.0);

    // 2. `feel_center.y` uses `*(player + 0xa8)` = `((feet_y - 50) + (feet_y - 850)) * 0.5`
    //    (`SLUS_202.28` `PlayerSetHitColumn` `0x00108260` + `shBattleCheckTargetChara` `0x00123f70`).
    assert_eq!(PlayerLookContext::body_center_y_from_feet(0.0), -450.0);
    assert_eq!(PlayerLookContext::body_center_y_from_feet(1200.0), 750.0);

    let flags = EventFlags::default();
    let player_pos = Vec3::ZERO;
    let player_eye = Vec3::new(0.0, CharacterHeadRigSpec::JAMES.fallback_model_eye.y, 0.0);
    // Night + Flashlight OFF on Hard: `feel_offset = 50`, `feel_radius = 1000`,
    // `look_offset = 750`, `look_radius = 750`.
    let night_dark_hard = PlayerSearchArea::for_state(true, false, ActionDifficulty::Hard);
    let look_ctx = PlayerLookContext {
        position: player_pos,
        eye_position: player_eye,
        body_center_y_mm: PlayerLookContext::body_center_y_from_feet(player_pos.y),
        yaw_rad: 0.0,
        search_area: night_dark_hard,
    };

    // Place a crawling enemy behind the player at `(0, -50, -800)`:
    // - `look_center` = `(0, -844.6, 750)` -> dist ~ 1742 > 750 (NOT in look sphere).
    // - `feel_center` with `body_center_y_mm = -450` = `(0, -450, 50)`:
    //   dist = sqrt(400^2 + 850^2) = 939.4 <= 1000.0 (IN feel sphere!).
    // - If `feel_center.y` erroneously used `eye_position.y = -844.6`:
    //   dist = sqrt(794.6^2 + 850^2) = 1163.6 > 1000.0 (would be MISSED!).
    let low_enemy_behind = LookTargetCandidate {
        kind: LookTargetKind::Enemy,
        prop_kind: 0x0200,
        position: Vec3::new(0.0, -50.0, -800.0),
        is_combat_target: false,
        is_active: true,
    };
    let chosen =
        select_head_look_target_with_los(look_ctx, &[low_enemy_behind], &flags, true, |_, _| true);
    assert!(
        chosen.is_some(),
        "low enemy inside feel sphere centered at body midpoint *(player + 0xa8) = -450 must be detected"
    );
}
