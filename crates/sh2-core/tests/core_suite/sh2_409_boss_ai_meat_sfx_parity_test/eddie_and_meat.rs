//! SH2-409 parity tests: Eddie AI (`ps189`/`ps193`, `en_edb.c`) & Stage 37 hanging meat carcasses
//! (`0x0421`, `b_nik.mdl` + `b_nik.anm`, `ObjectNIKFunction` `0x00221c50` / `enNIKCtrlMain` `0x0014ddd0`).

use glam::Vec3;
use sh2_assets::formats::anm::parse_anm;
use sh2_assets::formats::cld::WallSegment;
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::AssetPathResolver;
use sh2_core::ai::creatures::eddie::{
    EdbState, EddieController, EDB_PUNCH_LIMIT_PC, NIK_MEAT_POSITIONS_MM,
};
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::{AiWallSource, DifficultyLevel, PerceivableTarget};
use sh2_core::campaign::evaluate_stage_model_props;
use sh2_core::campaign::room_name::room_name_for_stage_pos;
use sh2_core::combat::attack_list::WeaponGrip;
use sh2_core::combat::CombatArena;
use sh2_core::events::stagemdl::{
    eddie_meat_anim_clip, stage_model_anim_clip, StageModelKind, StageModelManager,
    StageModelTickInput, EDDIE_MEAT_ANM_REL_PATH, EDDIE_MEAT_CLIP_IDS, EDDIE_MEAT_COUNT,
    EDDIE_MEAT_PLACEMENTS, EDDIE_MEAT_START_FRAME_OFFSETS, MODEL_KIND_EDDIE_HANGING_MEAT,
};
use sh2_core::events::EventFlags;

const DT_60HZ: f32 = 1.0 / 60.0;

fn make_north_wall(z_mm: f32, x_min: f32, x_max: f32) -> WallSegment {
    WallSegment {
        start: [x_min, z_mm],
        end: [x_max, z_mm],
        y_top: -4000.0,
        y_bottom: 1000.0,
        group: 1,
        material: 0,
    }
}

#[test]
fn sh2_409_eddie_away_avoids_wall_below_500mm_with_90_deg_turn() {
    let mut eddie = EddieController::new(
        1,
        Vec3::new(0.0, 0.0, 0.0),
        0.0,
        false,
        DifficultyLevel::Normal,
    );
    eddie.state = EdbState::Away;
    eddie.sub_state = 1;
    eddie.yaw = 0.0;

    let wall = [make_north_wall(300.0, -5000.0, 5000.0)];
    let player = PerceivableTarget::new(Vec3::new(0.0, 0.0, -3000.0), 0.0, true, false);

    eddie.update_with_context(
        &player,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&wall),
        None,
        0.0,
        WeaponGrip::Handgun,
        false,
        DT_60HZ,
    );
    assert_eq!(eddie.state, EdbState::Away);
    assert_eq!(
        eddie.sub_state, 2,
        "enEDBCtrlAway (< 500 mm wall hit) must transition sub 1 -> sub 2 in-place turn"
    );

    for _ in 0..45 {
        eddie.update_with_context(
            &player,
            DifficultyLevel::Normal,
            AiWallSource::Slice(&wall),
            None,
            0.0,
            WeaponGrip::Handgun,
            false,
            DT_60HZ,
        );
    }
    assert!(
        eddie.yaw.abs() > 0.7,
        "Eddie Away turn must rotate yaw away from wall (yaw={})",
        eddie.yaw
    );
    assert!(
        eddie.position.z < 300.0,
        "Eddie must not clip through Z=300 wall during Away turn (z={})",
        eddie.position.z
    );
}

#[test]
fn sh2_409_eddie_room1_damage_counters_and_approach_firearm_gate() {
    let player_far = PerceivableTarget::new(Vec3::new(0.0, 0.0, 2500.0), 0.0, true, false);

    // `Approach` firearm gate (`enEDBCtrlApproach` `0x001497e0:290-303`).
    let mut eddie = EddieController::new(1, Vec3::ZERO, 0.0, false, DifficultyLevel::Normal);
    eddie.state = EdbState::Approach;
    eddie.update_with_context(
        &player_far,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::SteelPipe,
        true,
        DT_60HZ,
    );
    assert_eq!(
        eddie.state,
        EdbState::Approach,
        "Eddie must not jump to Shoot while player holds a melee weapon"
    );

    eddie.update_with_context(
        &player_far,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::Handgun,
        true,
        DT_60HZ,
    );
    assert_eq!(
        eddie.state,
        EdbState::Shoot,
        "Eddie must transition Approach -> Shoot when player aims a firearm with clear LOS"
    );

    // Room 1 Damage counters on Normal+ (`sh2pc.exe` `0x004b19d7..0x004b1a08`).
    for (weapon, diff, expected) in [
        (
            WeaponGrip::Shotgun,
            DifficultyLevel::Normal,
            EdbState::Shoot,
        ),
        (
            WeaponGrip::WoodenPlank,
            DifficultyLevel::Normal,
            EdbState::Shoot,
        ),
        (
            WeaponGrip::SteelPipe,
            DifficultyLevel::Normal,
            EdbState::Punch,
        ),
        (
            WeaponGrip::Handgun,
            DifficultyLevel::Normal,
            EdbState::Punch,
        ),
        (WeaponGrip::Shotgun, DifficultyLevel::Easy, EdbState::Away),
    ] {
        let mut e = EddieController::new(2, Vec3::ZERO, 0.0, false, diff);
        e.state = EdbState::Damage;
        e.sub_state = 1;
        e.anim_finished = true;
        e.update_with_context(
            &player_far,
            diff,
            AiWallSource::Slice(&[]),
            None,
            0.0,
            weapon,
            false,
            DT_60HZ,
        );
        assert_eq!(
            e.state, expected,
            "Room 1 Damage exit mismatch for weapon={weapon:?} diff={diff:?}"
        );
    }
}

#[test]
fn sh2_409_eddie_punch_facing_abort_post_punch_evasion_and_hidden_meat_cover() {
    // 1. Retail PC `enEDBCtrlPunch` (`sh2pc.exe` `0x004b3af0`, `0x004b3d80..0x004b3dc0`):
    //    removed `SLUS_202.28` `0x0014b6a0:1158-1170` `< 30°` facing-angle abort to `Approach`;
    //    Room 1 `sub 1/2` remains in `Punch` while `timer_ticks > 0` and exits to `Away` on timeout.
    let mut eddie_r1 = EddieController::new(1, Vec3::ZERO, 0.0, false, DifficultyLevel::Normal);
    eddie_r1.state = EdbState::Punch;
    eddie_r1.sub_state = 2;
    eddie_r1.timer_ticks = 60.0;
    eddie_r1.yaw = 0.0;
    let aligned_player = PerceivableTarget::new(Vec3::new(0.0, 0.0, 800.0), 0.1, true, false);
    eddie_r1.update_with_context(
        &aligned_player,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::Handgun,
        false,
        DT_60HZ,
    );
    assert_eq!(eddie_r1.state, EdbState::Punch);
    eddie_r1.timer_ticks = 1.0;
    eddie_r1.update_with_context(
        &aligned_player,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::Handgun,
        false,
        DT_60HZ,
    );
    assert_eq!(eddie_r1.state, EdbState::Away);

    // 2. Room 2 post-punch evasion (`sub 3 -> 5 -> 6`, `enEDBCtrlPunch` `0x0014b6a0:1194-1255`).
    let mut eddie = EddieController::new(1, Vec3::ZERO, 0.0, true, DifficultyLevel::Normal);
    eddie.state = EdbState::Punch;
    eddie.sub_state = 3;
    eddie.ammo = 6;
    eddie.afford = 5;
    eddie.punch_count = EDB_PUNCH_LIMIT_PC[DifficultyLevel::Normal.as_index()];
    eddie.anim_finished = true;
    eddie.yaw = 0.0;
    let front_player = PerceivableTarget::new(Vec3::new(0.0, 0.0, 500.0), 0.0, true, false);
    eddie.update_with_context(
        &front_player,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::Handgun,
        false,
        DT_60HZ,
    );
    assert_eq!(eddie.sub_state, 5);
    eddie.update_with_context(
        &front_player,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::Handgun,
        false,
        DT_60HZ,
    );
    assert_eq!(eddie.sub_state, 6);

    // 3. `Hidden` meat-slab cover targeting (`enEDBGetNearMeat` `0x0014c880` in `ps193`).
    let mut eddie_r2 = EddieController::new(
        2,
        Vec3::new(140_200.0, 0.0, -99_000.0),
        0.0,
        true,
        DifficultyLevel::Normal,
    );
    eddie_r2.state = EdbState::Hidden;
    eddie_r2.sub_state = 0;
    let james_r2 = PerceivableTarget::new(Vec3::new(140_200.0, 0.0, -96_000.0), 0.0, true, false);
    eddie_r2.update_with_context(
        &james_r2,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::Handgun,
        false,
        DT_60HZ,
    );
    let meat_idx = eddie_r2
        .target_meat_idx
        .expect("Hidden sub 0 in ps193 must pick a real NIK_MEAT_POSITIONS_MM cover carcass");
    assert!(meat_idx < NIK_MEAT_POSITIONS_MM.len());
    let cover_dist = (eddie_r2.target_meat_pos.x - james_r2.position.x)
        .hypot(eddie_r2.target_meat_pos.z - james_r2.position.z);
    assert!(cover_dist >= 2000.0 - 1e-2);
}

#[test]
fn sh2_409_stage37_ps193_hanging_meat_carcasses_animated_and_pendulum_driven() {
    let flags = EventFlags::new();

    // 1. Static `stage_props` excludes `0x0421`.
    let static_props = evaluate_stage_model_props(37, &flags);
    assert!(static_props
        .iter()
        .all(|p| p.kind != MODEL_KIND_EDDIE_HANGING_MEAT));

    // 2. Room filter: `ps189` emits 0 carcasses; `ps193` emits all 11 with `< 300 mm` hide.
    let mut mgr = StageModelManager::new();
    let ps189_room = room_name_for_stage_pos(37, [100_000.0, 0.0, -100_000.0]);
    let ps193_room = room_name_for_stage_pos(37, EDDIE_MEAT_PLACEMENTS[0].0);
    assert_ne!(ps189_room, ps193_room);

    let out_r1 = mgr.tick(&StageModelTickInput {
        stage_id: 37,
        dt_secs: DT_60HZ,
        flags: &flags,
        enable_sh2ee_fixes: true,
        sixty_fps_mode: true,
        room_id: Some(ps189_room),
        camera_pos_mm: None,
        player_pos_mm: None,
        retract_doorway_piston: false,
    });
    assert!(out_r1.instances.is_empty());

    let cam_near_0 = [
        EDDIE_MEAT_PLACEMENTS[0].0[0] + 100.0,
        -1500.0,
        EDDIE_MEAT_PLACEMENTS[0].0[2],
    ];
    let out_r2 = mgr.tick(&StageModelTickInput {
        stage_id: 37,
        dt_secs: DT_60HZ,
        flags: &flags,
        enable_sh2ee_fixes: true,
        sixty_fps_mode: true,
        room_id: Some(ps193_room),
        camera_pos_mm: Some(cam_near_0),
        player_pos_mm: None,
        retract_doorway_piston: false,
    });
    assert_eq!(out_r2.instances.len(), EDDIE_MEAT_COUNT);
    assert!(!out_r2.instances[0].visible);
    for (i, inst) in out_r2.instances.iter().enumerate() {
        assert_eq!(inst.kind, StageModelKind::EddieHangingMeat);
        assert_eq!(inst.instance_id, i as u8);
        assert_eq!(inst.model_kind_id, MODEL_KIND_EDDIE_HANGING_MEAT);
        assert_eq!(inst.anm_rel_path, Some(EDDIE_MEAT_ANM_REL_PATH));
        assert_eq!(inst.anim_id, Some(EDDIE_MEAT_CLIP_IDS[i]));
        assert_eq!(
            inst.anim_start_frame_offset,
            EDDIE_MEAT_START_FRAME_OFFSETS[i]
        );
        assert!((inst.position_mm[1] - (-2000.0)).abs() < 1e-3);
        if i > 0 {
            assert!(inst.visible);
        }
        let clip = stage_model_anim_clip(inst.model_kind_id, EDDIE_MEAT_CLIP_IDS[i]).unwrap();
        assert!(clip.looping && (clip.fps - 15.0).abs() < 1e-4);
    }

    // 3. Hitback pendulum impulse swings only the hit carcass.
    let base_rot_3 = EDDIE_MEAT_PLACEMENTS[3].1;
    mgr.apply_eddie_meat_impulse(3, [0.0, 1.0], 120.0);
    let mut peak_delta = 0.0_f32;
    for _ in 0..15 {
        let out = mgr.tick(&StageModelTickInput {
            stage_id: 37,
            dt_secs: DT_60HZ,
            flags: &flags,
            enable_sh2ee_fixes: true,
            sixty_fps_mode: true,
            room_id: Some(ps193_room),
            camera_pos_mm: None,
            player_pos_mm: None,
            retract_doorway_piston: false,
        });
        let r = out.instances[3].rotation_rad;
        peak_delta = peak_delta.max((r[0] - base_rot_3[0]).abs() + (r[2] - base_rot_3[2]).abs());
        assert_eq!(out.instances[4].rotation_rad, EDDIE_MEAT_PLACEMENTS[4].1);
    }
    assert!(peak_delta > 0.05, "peak_delta={peak_delta}");

    // 4. Retail `data/chr/item/b_nik.mdl` + `b_nik.anm`: clips 8301..=8303 fit in parsed frames.
    let resolver = AssetPathResolver::resolve();
    let mdl_path = resolver.data_dir.join("chr/item/b_nik.mdl");
    let anm_path = resolver.data_dir.join(EDDIE_MEAT_ANM_REL_PATH);
    if mdl_path.exists() && anm_path.exists() {
        let mdl = parse_mdl(&std::fs::read(&mdl_path).unwrap()).unwrap();
        let anm = parse_anm(
            &std::fs::read(&anm_path).unwrap(),
            mdl.bone_count,
            &mdl.parents,
        )
        .expect("parse b_nik.anm");
        for clip_id in [8301u16, 8302, 8303] {
            let clip = eddie_meat_anim_clip(clip_id).unwrap();
            assert!(usize::from(clip.end_frame) < anm.frames.len());
        }
    }

    // 5. Live `CombatArena`: Handgun shot hitting meat #0 queues impulse and shields Eddie behind it.
    let mut arena = CombatArena::new();
    arena.ai.enemies.clear();
    let meat0 = NIK_MEAT_POSITIONS_MM[0];
    // Stand north of meat #0 (`z = -96760`) aiming `-Z` (`yaw = PI`) toward meat #0 (`z = -97760`)
    // with Eddie standing directly behind meat #0 (`z = -98360`, ahead of meat #3 at `-98986`).
    arena.player_position = Vec3::new(meat0.x, 0.0, meat0.z + 1000.0);
    arena.player_yaw = std::f32::consts::PI;
    arena.free_aim_mode = true;
    arena.player.weapon = WeaponGrip::Handgun;
    arena.ai.spawn_enemy(
        EnemySpecies::Eddie,
        1,
        Vec3::new(meat0.x, 0.0, meat0.z - 600.0),
        0.0,
    );
    let eddie_hp_before = arena.ai.enemies[0].controller.health();
    for _ in 0..25 {
        arena.tick(true, false, false, DT_60HZ);
    }
    arena.tick(true, true, true, DT_60HZ);
    for _ in 0..35 {
        arena.tick(true, false, false, DT_60HZ);
    }
    assert!(!arena.pending_meat_impulses.is_empty());
    assert_eq!(arena.pending_meat_impulses[0].0, 0);
    assert!(arena.pending_meat_impulses[0].3);
    assert_eq!(arena.ai.enemies[0].controller.health(), eddie_hp_before);
}
