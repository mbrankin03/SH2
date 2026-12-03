use super::*;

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
