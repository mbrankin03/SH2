//! Retail weapon bone-ray parity, split-body strafe aiming, and Combat Arena inventory tests.

use sh2_assets::formats::anm::{evaluate_pose_into, interpolate_frames_into};
use sh2_assets::AssetPathResolver;
use sh2_core::animation::james_weapon_asset_spec;
use sh2_core::combat::WeaponGrip;

use crate::assets::load_anm_file;

#[test]
fn test_retail_weapon_bone_ray_parity() {
    use sh2_assets::formats::anm::{compute_bind_locals, mat4_mul, AnimationFrame};
    use sh2_assets::parse_mdl;
    use sh2_core::combat::{
        james_weapon_end_ray, james_weapon_start_ray, PlayerCombatBonePose, ATK_PLANK_LIGHT,
    };

    let resolver = AssetPathResolver::resolve();
    let base = resolver.game_root;
    if !resolver.data_dir.join("chr/jms/lll_jms.mdl").exists() {
        return;
    }

    let jms_bytes =
        std::fs::read(resolver.data_dir.join("chr/jms/lll_jms.mdl")).expect("read lll_jms.mdl");
    let jms_mdl = parse_mdl(&jms_bytes).expect("parse lll_jms.mdl");
    let jms_bind = compute_bind_locals(&jms_mdl.parents, &jms_mdl.initial_matrices);

    // Verify retail 2-bone weapon hierarchy (`parents = [255, 0]`) and rigid bone-1 lengths.
    for (weapon, expected_len_mm) in [
        (WeaponGrip::WoodenPlank, 339.3_f32),
        (WeaponGrip::SteelPipe, 499.0_f32),
        (WeaponGrip::Handgun, 138.1_f32),
    ] {
        let spec = james_weapon_asset_spec(weapon).expect("spec");
        let wp_bytes = std::fs::read(base.join(spec.weapon_mdl_rel_path)).expect("read wp mdl");
        let wp_mdl = parse_mdl(&wp_bytes).expect("parse wp mdl");
        let wp_bind = compute_bind_locals(&wp_mdl.parents, &wp_mdl.initial_matrices);
        assert_eq!(wp_mdl.bone_count, 2);
        assert_eq!(wp_mdl.parents, vec![255, 0]);
        let t = glam::Vec3::new(wp_bind[1][0][3], wp_bind[1][1][3], wp_bind[1][2][3]);
        assert!(
            (t.length() - expected_len_mm).abs() < 1.0,
            "{weapon:?} bone 1 length mismatch: got {}, expected ~{expected_len_mm}",
            t.length()
        );
    }

    let world_mat = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let mut interp = AnimationFrame { bones: Vec::new() };
    let mut pose = Vec::new();

    // WoodenPlank LIGHT_SWING_R mid-swing active frame 824 (local frame 14): sweeps forward along +Z.
    let plank_spec = james_weapon_asset_spec(WeaponGrip::WoodenPlank).expect("plank spec");
    let wp_anm = load_anm_file(
        plank_spec.james_anm_rel_path,
        jms_mdl.bone_count,
        &jms_mdl.parents,
    )
    .expect("load jms_wpkaku.anm");
    let wp_bytes = std::fs::read(base.join(plank_spec.weapon_mdl_rel_path)).expect("read plank");
    let wp_mdl = parse_mdl(&wp_bytes).expect("parse plank");
    let wp_bind = compute_bind_locals(&wp_mdl.parents, &wp_mdl.initial_matrices);
    let f824 = 824usize.min(wp_anm.frames.len() - 1);
    interpolate_frames_into(&wp_anm.frames[f824], &wp_anm.frames[f824], 0.0, &mut interp);
    evaluate_pose_into(&jms_mdl.parents, &jms_bind, &interp, &mut pose);
    let bone0_world = mat4_mul(world_mat, pose[35]);
    let bone1_world = mat4_mul(bone0_world, wp_bind[1]);
    let b0 = glam::Vec3::new(bone0_world[0][3], bone0_world[1][3], bone0_world[2][3]);
    let b1 = glam::Vec3::new(bone1_world[0][3], bone1_world[1][3], bone1_world[2][3]);
    let bone_pose = PlayerCombatBonePose {
        weapon_bone0_pos: Some(b0),
        weapon_bone1_pos: Some(b1),
        ..Default::default()
    };
    let (s_orig, s_dir) = james_weapon_start_ray(&bone_pose, glam::Vec3::ZERO, glam::Vec3::Z);
    assert_eq!(s_orig, b0);
    assert!(
        s_dir.z > 0.9,
        "Plank LIGHT_SWING_R f=824 must sweep forward +Z, got {s_dir:?}"
    );
    let curr_tip = s_orig + s_dir * ATK_PLANK_LIGHT.max_range;
    assert!(
        curr_tip.z > 600.0,
        "Plank tip at f=824 must reach >600 mm forward, got {curr_tip:?}"
    );

    // Handgun SHOT frame 772: muzzle ray (`_890[Handgun] = (500, 0, 0)`) points dead straight +Z.
    let hg_spec = james_weapon_asset_spec(WeaponGrip::Handgun).expect("hg spec");
    let hg_anm = load_anm_file(
        hg_spec.james_anm_rel_path,
        jms_mdl.bone_count,
        &jms_mdl.parents,
    )
    .expect("load jms_wphand.anm");
    let hg_bytes = std::fs::read(base.join(hg_spec.weapon_mdl_rel_path)).expect("read hg");
    let hg_mdl = parse_mdl(&hg_bytes).expect("parse hg");
    let hg_bind = compute_bind_locals(&hg_mdl.parents, &hg_mdl.initial_matrices);
    let f772 = 772usize.min(hg_anm.frames.len() - 1);
    interpolate_frames_into(&hg_anm.frames[f772], &hg_anm.frames[f772], 0.0, &mut interp);
    evaluate_pose_into(&jms_mdl.parents, &jms_bind, &interp, &mut pose);
    let bone0_world = mat4_mul(world_mat, pose[35]);
    let bone1_world = mat4_mul(bone0_world, hg_bind[1]);
    let b0 = glam::Vec3::new(bone0_world[0][3], bone0_world[1][3], bone0_world[2][3]);
    let b1 = glam::Vec3::new(bone1_world[0][3], bone1_world[1][3], bone1_world[2][3]);
    let bone_pose = PlayerCombatBonePose {
        weapon_bone0_pos: Some(b0),
        weapon_bone1_pos: Some(b1),
        weapon_bone1_rot: Some([
            [bone1_world[0][0], bone1_world[0][1], bone1_world[0][2]],
            [bone1_world[1][0], bone1_world[1][1], bone1_world[1][2]],
            [bone1_world[2][0], bone1_world[2][1], bone1_world[2][2]],
        ]),
        ..Default::default()
    };
    let (e_orig, e_dir) = james_weapon_end_ray(
        WeaponGrip::Handgun,
        &bone_pose,
        glam::Vec3::ZERO,
        glam::Vec3::Z,
        false,
    );
    assert_eq!(e_orig, b1);
    assert!(
        e_dir.z > 0.99,
        "Handgun SHOT f=772 muzzle ray must point straight +Z, got {e_dir:?}"
    );
}

#[test]
fn test_retail_james_split_body_pose_strafe_while_aiming_handgun() {
    use crate::assets::load_anm_file;
    use sh2_assets::formats::anm::{
        compute_bind_locals, evaluate_pose_into, evaluate_split_body_pose_into,
    };
    use sh2_assets::formats::mdls::parse_mdl;
    use sh2_assets::AssetPathResolver;
    use sh2_core::animation::{
        is_james_lower_body_bone, james_weapon_asset_spec, HandgunClips, JamesBasicClips,
        JAMES_SKELETON_BONE_COUNT,
    };
    use sh2_core::combat::WeaponGrip;

    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("chr/jms/lll_jms.mdl").exists() {
        return;
    }

    let jms_bytes =
        std::fs::read(resolver.data_dir.join("chr/jms/lll_jms.mdl")).expect("read lll_jms.mdl");
    let jms_mdl = parse_mdl(&jms_bytes).expect("parse lll_jms.mdl");
    assert_eq!(jms_mdl.bone_count, JAMES_SKELETON_BONE_COUNT);
    assert_eq!(jms_mdl.parents[0], 255);
    assert_eq!(jms_mdl.parents[1], 255);
    let jms_bind = compute_bind_locals(&jms_mdl.parents, &jms_mdl.initial_matrices);

    let hg_spec = james_weapon_asset_spec(WeaponGrip::Handgun).expect("handgun spec");
    let hg_anm = load_anm_file(
        hg_spec.james_anm_rel_path,
        jms_mdl.bone_count,
        &jms_mdl.parents,
    )
    .expect("load jms_wphand.anm");

    let strafe_frame_idx = (JamesBasicClips::STRAFE_LEFT_WALK.start_frame + 6) as usize;
    let ready_frame_idx = HandgunClips::READY_HOLD.start_frame as usize;
    assert!(ready_frame_idx < hg_anm.frames.len());

    let mut pose_strafe = Vec::new();
    let mut pose_ready = Vec::new();
    let mut pose_split = Vec::new();
    evaluate_pose_into(
        &jms_mdl.parents,
        &jms_bind,
        &hg_anm.frames[strafe_frame_idx],
        &mut pose_strafe,
    );
    evaluate_pose_into(
        &jms_mdl.parents,
        &jms_bind,
        &hg_anm.frames[ready_frame_idx],
        &mut pose_ready,
    );
    evaluate_split_body_pose_into(
        &jms_mdl.parents,
        &jms_bind,
        &hg_anm.frames[strafe_frame_idx],
        &hg_anm.frames[ready_frame_idx],
        is_james_lower_body_bone,
        &mut pose_split,
    );

    // 1. All pure lower-body leg chain bones (`[1, 4, 5, 6, 7, 13, 14, 25, 26, 29, 30]`)
    //    must match the live strafe pose identically.
    for &leg_bone in &[1usize, 4, 5, 6, 7, 13, 14, 25, 26, 29, 30] {
        for r in 0..4 {
            for c in 0..4 {
                assert!(
                    (pose_split[leg_bone][r][c] - pose_strafe[leg_bone][r][c]).abs() < 1e-4,
                    "lower-body bone {leg_bone} [{r}][{c}] mismatch: split={} strafe={}",
                    pose_split[leg_bone][r][c],
                    pose_strafe[leg_bone][r][c]
                );
            }
        }
    }

    // 2. Verify legs actually moved relative to static READY_HOLD (`741`).
    let foot_split = glam::Vec3::new(
        pose_split[29][0][3],
        pose_split[29][1][3],
        pose_split[29][2][3],
    );
    let foot_ready = glam::Vec3::new(
        pose_ready[29][0][3],
        pose_ready[29][1][3],
        pose_ready[29][2][3],
    );
    assert!(
        foot_split.distance(foot_ready) > 30.0,
        "left foot (bone 29) should move during STRAFE_LEFT_WALK vs READY_HOLD, dist={}",
        foot_split.distance(foot_ready)
    );

    // 3. Zero waist disconnect (`shCharacterAnimeReconstruct` `0x00100b10` `param_3 != 0`):
    //    upper root bone 0 must inherit lower pelvis root bone 1's translation.
    for axis in 0..3 {
        assert!(
            (pose_split[0][axis][3] - pose_split[1][axis][3]).abs() < 1e-4,
            "waist root bone 0 translation[{axis}] must match pelvis bone 1: {} vs {}",
            pose_split[0][axis][3],
            pose_split[1][axis][3]
        );
    }

    // 4. Right-hand weapon bone `35` retains exact `READY_HOLD` aiming orientation.
    for r in 0..3 {
        for c in 0..3 {
            assert!(
                (pose_split[35][r][c] - pose_ready[35][r][c]).abs() < 1e-4,
                "right-hand bone 35 rot[{r}][{c}] must match READY_HOLD: split={} ready={}",
                pose_split[35][r][c],
                pose_ready[35][r][c]
            );
        }
    }
}

#[test]
fn test_combat_arena_inventory_contains_all_8_james_weapons_and_ammo() {
    use sh2_core::combat::CombatController;
    use sh2_core::inventory::InventoryManager;

    let mut inv = InventoryManager::new();
    super::super::populate_combat_arena_inventory(&mut inv);

    let expected_weapons = [
        (13u8, WeaponGrip::WoodenPlank),
        (14, WeaponGrip::SteelPipe),
        (4, WeaponGrip::Handgun),
        (6, WeaponGrip::Shotgun),
        (8, WeaponGrip::HuntingRifle),
        (15, WeaponGrip::GreatKnife),
        (16, WeaponGrip::Chainsaw),
        (12, WeaponGrip::HyperSpray),
    ];
    for (id, grip) in expected_weapons {
        assert!(
            inv.has_item(id),
            "Combat Arena inventory must contain weapon item ID {id} ({grip:?})"
        );
        assert_eq!(CombatController::weapon_grip_from_item_id(id), Some(grip));
    }

    for (ammo_id, min_qty) in [(5u8, 50u16), (7, 30), (9, 20)] {
        assert!(
            inv.count(ammo_id) >= min_qty,
            "Combat Arena inventory must contain >= {min_qty} rounds of ammo ID {ammo_id}, got {}",
            inv.count(ammo_id)
        );
    }
}
