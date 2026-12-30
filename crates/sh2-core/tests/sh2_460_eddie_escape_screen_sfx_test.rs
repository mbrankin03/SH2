//! End-to-end live-pipeline 1:1 PS2/PC parity tests for `SH2-460`:
//! - `enEDBCtrlEscape` `sub 0/1` player-relative `±90°` turn-away + PC critical flag (`0x004b2bf0..0x004b2d39`)
//! - `enEDBCtrlEscape` `sub 2 -> 3/4 -> 5 -> 6` corner pivot, `enEDBAnimeReset` clip restart,
//!   `(cond & 7) == 3` abort, `radius_mm = 250.0`, `anim_finished` gating (`0x004b2d53..0x004b3201`)
//! - `enCheckIntoScreen` (`FUN_004b0ed0` Room 1 bypass + `FUN_004a6cb0` / `FUN_00448090` two-point
//!   feet / `y ∓ 850 mm` frustum) across all 5 Eddie call sites
//! - `shBattleAttackByEnemyShot` (`SLUS 0x00122eb0` / `sh2pc 0x00544c20`) bone `0x1f` `(208, -26, -68)`
//!   3D `0x4719` `SeCallPos` muzzle origin on retail `lll_edi.mdl/.anm` + `ps193.cld`.

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{compute_bind_locals, evaluate_pose, parse_anm};
use sh2_assets::formats::cld::parse_cld;
use sh2_assets::formats::mdls::parse_mdl;
use sh2_core::ai::creatures::anim::{CreatureAnimationController, EddieBossAnimClips};
use sh2_core::ai::creatures::eddie::{
    eddie_check_into_screen, en_check_into_screen, EdbState, EddieController, ScreenFrustum,
    EDB_ROOM2_CORNERS, EDB_SCREEN_CHECK_HEIGHT_MM,
};
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::{AiWallSource, DifficultyLevel, PerceivableTarget};
use sh2_core::ai::spawn::EnemySpawnVariant;
use sh2_core::ai::ActiveEnemy;
use sh2_core::camera::ps2_wvs_matrix_from_look_at;
use sh2_core::collision::CollisionWorld;
use sh2_core::combat::attack_list::WeaponGrip;
use sh2_core::combat::enemy_attack_origin::compute_enemy_attack_start_pos;
use sh2_core::combat::CombatArena;
use std::f32::consts::{FRAC_PI_4, FRAC_PI_6, PI};
use std::fs;
use std::path::{Path, PathBuf};

const DT_60HZ: f32 = 1.0 / 60.0;

fn retail_data_path(rel: &str) -> Option<PathBuf> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data")
        .join(rel);
    if p.exists() {
        return Some(p);
    }
    assert!(
        std::env::var_os("SH2_REQUIRE_RETAIL").is_none(),
        "SH2_REQUIRE_RETAIL is set but retail asset is missing: {}",
        p.display()
    );
    None
}

fn load_eddie_world_mats(frame: usize, world_pos: Vec3, yaw: f32) -> Option<Vec<Mat4>> {
    let mdl_path = retail_data_path("chr/edi/lll_edi.mdl")?;
    let anm_path = retail_data_path("chr/edi/lll_edi.anm")?;
    let mdl = parse_mdl(&fs::read(mdl_path).unwrap()).unwrap();
    let anm = parse_anm(&fs::read(anm_path).unwrap(), mdl.bone_count, &mdl.parents).unwrap();
    let bind = compute_bind_locals(&mdl.parents, &mdl.initial_matrices);
    let pose = evaluate_pose(&mdl.parents, &bind, &anm.frames[frame]);
    let root = Mat4::from_translation(world_pos) * Mat4::from_rotation_y(yaw);
    Some(
        pose.iter()
            .map(|r| root * Mat4::from_cols_array_2d(r).transpose())
            .collect(),
    )
}

fn load_ps193_world() -> Option<CollisionWorld> {
    let cld_path = retail_data_path("bg/ps/ps193.cld")?;
    let cld = parse_cld(&fs::read(cld_path).unwrap()).unwrap();
    Some(CollisionWorld::from_cld(&cld))
}

fn eddie_mut(arena: &mut CombatArena) -> &mut EddieController {
    match &mut arena.ai.enemies[0].controller {
        ActiveEnemy::Eddie(e) => e,
        _ => panic!("expected Eddie"),
    }
}

fn make_eddie_arena(
    eddie_pos: Vec3,
    eddie_yaw: f32,
    james_pos: Vec3,
    is_room2: bool,
    difficulty: DifficultyLevel,
) -> CombatArena {
    let mut arena = CombatArena::default();
    arena.ai.enemies.clear();
    arena.ai.difficulty = difficulty;
    arena.player_position = james_pos;
    arena.player_yaw = (eddie_pos.x - james_pos.x).atan2(eddie_pos.z - james_pos.z);
    arena.player.weapon = WeaponGrip::Handgun;
    arena.player.health = 100.0;
    arena.ai.spawn_enemy_with_variant(
        EnemySpecies::Eddie,
        1,
        eddie_pos,
        eddie_yaw,
        EnemySpawnVariant {
            sub_type: if is_room2 { 6 } else { 0 },
            ..Default::default()
        },
    );
    arena
}

fn make_frustum(eye: Vec3, target: Vec3, fov_y_rad: f32, aspect: f32) -> ScreenFrustum {
    let wvs = ps2_wvs_matrix_from_look_at(eye, target, Vec3::new(0.0, -1.0, 0.0));
    ScreenFrustum::new(wvs, fov_y_rad, aspect)
}

#[test]
fn sh2_460_escape_sub0_and_sub1_turn_away_and_critical_flag() {
    let eddie_pos = Vec3::new(140_000.0, 0.0, -100_000.0);
    // 1. James at +30° relative to Eddie yaw=0 -> TURN_RIGHT (`turn_dir_left == false`), sub 1, critical=true.
    let james_pos_right =
        eddie_pos + Vec3::new(FRAC_PI_6.sin() * 2500.0, 0.0, FRAC_PI_6.cos() * 2500.0);
    let target_r = PerceivableTarget::new(james_pos_right, 0.0, true, false);
    let mut edb_r = EddieController::new(1, eddie_pos, 0.0, true, DifficultyLevel::Normal);
    edb_r.state = EdbState::Escape;
    edb_r.sub_state = 0;
    edb_r.update(&target_r, DifficultyLevel::Normal, DT_60HZ);
    assert_eq!(edb_r.sub_state, 1);
    assert!(
        !edb_r.turn_dir_left,
        "+30 deg diff must select TURN_RIGHT (slot 5)"
    );
    assert!(
        edb_r.is_critical_flag,
        "PC Escape sub 0->1 must set critical flag"
    );

    // Finishing sub 1 clears critical flag, resets stall counter, sets timer=60, enters sub 2.
    edb_r.anim_finished = true;
    edb_r.escape_stall_count = 3;
    edb_r.update(&target_r, DifficultyLevel::Normal, DT_60HZ);
    assert_eq!(edb_r.sub_state, 2);
    assert!(
        !edb_r.is_critical_flag,
        "PC Escape sub 1->2 must clear critical flag"
    );
    assert_eq!(edb_r.escape_stall_count, 0);
    assert!((edb_r.timer_ticks - 60.0).abs() < 1e-3);

    // 2. James at -30° relative to Eddie yaw=0 -> TURN_LEFT (`turn_dir_left == true`), sub 1, critical=true.
    let james_pos_left = eddie_pos
        + Vec3::new(
            (-FRAC_PI_6).sin() * 2500.0,
            0.0,
            (-FRAC_PI_6).cos() * 2500.0,
        );
    let target_l = PerceivableTarget::new(james_pos_left, 0.0, true, false);
    let mut edb_l = EddieController::new(2, eddie_pos, 0.0, true, DifficultyLevel::Normal);
    edb_l.state = EdbState::Escape;
    edb_l.sub_state = 0;
    edb_l.update(&target_l, DifficultyLevel::Normal, DT_60HZ);
    assert_eq!(edb_l.sub_state, 1);
    assert!(
        edb_l.turn_dir_left,
        "-30 deg diff must select TURN_LEFT (slot 4)"
    );
    assert!(edb_l.is_critical_flag);

    // 3. James behind Eddie (|diff| >= 90°) -> skips sub 1 straight to sub 2, critical stays false.
    let james_behind = eddie_pos + Vec3::new(0.0, 0.0, -2500.0);
    let target_b = PerceivableTarget::new(james_behind, 0.0, true, false);
    let mut edb_b = EddieController::new(3, eddie_pos, 0.0, true, DifficultyLevel::Normal);
    edb_b.state = EdbState::Escape;
    edb_b.sub_state = 0;
    edb_b.update(&target_b, DifficultyLevel::Normal, DT_60HZ);
    assert_eq!(edb_b.sub_state, 2);
    assert!(!edb_b.is_critical_flag);
    assert!((edb_b.timer_ticks - 60.0).abs() < 1e-3);
}

#[test]
fn sh2_460_escape_sub2_to_sub6_easy_hidden_normal_pivots_abort_and_anim_gate() {
    let corner0 = EDB_ROOM2_CORNERS[0];
    let far_james = Vec3::new(138_500.0, 0.0, -98_000.0);
    let target = PerceivableTarget::new(far_james, 0.0, true, false);

    // 1. Easy (`mode < 2`): direct arrival `sub 2 -> sub 4 -> Hidden`, and reload `sub 2 -> sub 3 -> sub 4 -> Hidden`.
    for start_ammo in [6u8, 0u8] {
        let mut edb = EddieController::new(1, corner0, 0.0, true, DifficultyLevel::Easy);
        edb.state = EdbState::Escape;
        edb.sub_state = 2;
        edb.ammo = start_ammo;
        edb.update(&target, DifficultyLevel::Easy, DT_60HZ);
        if start_ammo == 0 {
            assert_eq!(edb.sub_state, 3, "ammo=0 must reload in sub 3 first");
            edb.anim_finished = true;
            edb.update(&target, DifficultyLevel::Easy, DT_60HZ);
            assert_eq!(edb.ammo, 6);
        }
        assert_eq!(edb.sub_state, 4, "arrival/reload must route through sub 4");
        edb.update(&target, DifficultyLevel::Easy, DT_60HZ);
        assert_eq!(
            edb.state,
            EdbState::Hidden,
            "Easy mode < 2 must exit sub 4 to Hidden"
        );
    }

    // 2. Normal (`mode >= 2`): `sub 4 -> sub 5` chained `enEDBAnimeReset` pivots (max 3) + clip restart in `eddie_mary.rs`.
    let mut anim = CreatureAnimationController::new_eddie_boss();
    let mut edb = EddieController::new(2, corner0, PI, true, DifficultyLevel::Normal);
    edb.state = EdbState::Escape;
    edb.sub_state = 4;
    // Place James behind Eddie so |diff| > 50° across multiple turn completions.
    let james_front = corner0 + Vec3::new(0.0, 0.0, 2500.0);
    let target_front = PerceivableTarget::new(james_front, 0.0, true, false);
    edb.update(&target_front, DifficultyLevel::Normal, DT_60HZ);
    assert_eq!(edb.sub_state, 5);
    assert_eq!(edb.escape_turn_count, 0);
    anim.sync_eddie(&edb);
    assert!(
        matches!(
            anim.current_clip(),
            EddieBossAnimClips::TURN_LEFT | EddieBossAnimClips::TURN_RIGHT
        ),
        "Escape sub 5 must map to TURN_LEFT/TURN_RIGHT"
    );
    // Advance clip time, then complete first pivot while keeping yaw opposite James so sub 5 restarts clip.
    anim.update(0.3, edb.yaw);
    assert!(anim.clip_time() > 0.05);
    let prev_seq = edb.turn_restart_seq;
    edb.yaw = PI;
    edb.anim_finished = true;
    edb.update(&target_front, DifficultyLevel::Normal, DT_60HZ);
    assert_eq!(
        edb.sub_state, 5,
        "turn_count=1 < 3 with |diff| > 50° stays in sub 5"
    );
    assert_eq!(edb.escape_turn_count, 1);
    assert_eq!(
        edb.turn_restart_seq,
        prev_seq + 1,
        "enEDBAnimeReset must bump turn_restart_seq"
    );
    anim.sync_eddie(&edb);
    assert_eq!(
        anim.clip_time(),
        0.0,
        "boss_anim_sync/eddie_mary.rs must restart TURN clip to frame 0 on turn_restart_seq bump"
    );

    // 3. `(cond & 7) == 3` (James aiming Handgun facing Eddie) aborts `sub 5 -> sub 0`!
    let facing_eddie_yaw = (corner0.x - james_front.x).atan2(corner0.z - james_front.z);
    let aiming_james = PerceivableTarget::new(james_front, facing_eddie_yaw, true, false);
    // Align Eddie toward James so bit 2 (`|angle_diff(player_yaw + PI, eddie_yaw)| >= PI/2`) is 0 -> cond == 3.
    edb.yaw = (james_front.x - corner0.x).atan2(james_front.z - corner0.z);
    assert_eq!(
        edb.check_player_condition(&aiming_james, WeaponGrip::Handgun, true) & 7,
        3
    );
    edb.anim_finished = true;
    edb.update_with_context(
        &aiming_james,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::Handgun,
        true,
        DT_60HZ,
    );
    assert_eq!(edb.state, EdbState::Escape);
    assert_eq!(
        edb.sub_state, 0,
        "(cond & 7) == 3 in sub 5 must abort back to sub 0"
    );

    // 4. Completing 3rd turn enters `sub 6` (`AIM_DRAW`, `radius_mm == 250.0`, `timer = (mode+3)*60 = 300`),
    //    and `-> Shoot` is gated on `anim_finished`.
    edb.sub_state = 5;
    edb.escape_turn_count = 2;
    edb.anim_finished = true;
    edb.update(&target_front, DifficultyLevel::Normal, DT_60HZ);
    assert_eq!(edb.sub_state, 6);
    assert!(
        (edb.radius_mm - 250.0).abs() < 1e-3,
        "Escape sub 6 must widen radius to 250 mm"
    );
    assert!(
        (edb.timer_ticks - 300.0).abs() < 1e-3,
        "Normal mode=2 timer = (2+3)*60 = 300 ticks"
    );

    // Face James with clear sight (`see == 2`) but `anim_finished == false` -> must stay in `sub 6`.
    edb.yaw = (james_front.x - corner0.x).atan2(james_front.z - corner0.z);
    edb.anim_finished = false;
    edb.update(&target_front, DifficultyLevel::Normal, DT_60HZ);
    assert_eq!(edb.state, EdbState::Escape);
    assert_eq!(
        edb.sub_state, 6,
        "Escape sub 6 must wait for anim_finished before Shoot"
    );
    assert!((edb.radius_mm - 250.0).abs() < 1e-3);

    // Once `anim_finished == true` with `see == 2`, transitions to `Shoot`.
    edb.anim_finished = true;
    edb.update(&target_front, DifficultyLevel::Normal, DT_60HZ);
    assert_eq!(edb.state, EdbState::Shoot);
}

#[test]
fn sh2_460_en_check_into_screen_frustum_and_all_five_eddie_sites() {
    // Camera at origin looking down +Z (`fov_y = 60°`, `aspect = 4:3`).
    let frustum = make_frustum(Vec3::ZERO, Vec3::new(0.0, 0.0, 1000.0), PI / 3.0, 4.0 / 3.0);

    // 1. Two-point feet + `y ∓ 850 mm` golden vectors (`FUN_004a6cb0` + `FUN_00448090`):
    // At z = 2000 mm, half_h = 2000 * tan(30°) ≈ 1154.7 mm.
    // Feet at y = +1500 mm (below screen bottom +1154.7), upper body at y = 1500 - 850 = +650 mm (on-screen!).
    let feet_below_head_in = Vec3::new(0.0, 1500.0, 2000.0);
    assert!(en_check_into_screen(
        Some(&frustum),
        feet_below_head_in,
        EDB_SCREEN_CHECK_HEIGHT_MM,
        false
    ));
    // Both feet (+2200) and upper body (+1350) below +1154.7 -> off-screen.
    let both_below = Vec3::new(0.0, 2200.0, 2000.0);
    assert!(!en_check_into_screen(
        Some(&frustum),
        both_below,
        EDB_SCREEN_CHECK_HEIGHT_MM,
        false
    ));
    // Behind camera (z < 0) -> off-screen in Room 2, but ALWAYS on-screen in Room 1 (`FUN_004b0ed0`)!
    let behind_cam = Vec3::new(0.0, 0.0, -2000.0);
    assert!(!eddie_check_into_screen(1, Some(&frustum), behind_cam));
    assert!(
        eddie_check_into_screen(0, Some(&frustum), behind_cam),
        "Room 1 bypasses enCheckIntoScreen"
    );
    // Ceiling-anchored (`flags & 0x40`): tests `y + 850`.
    let ceiling_above = Vec3::new(0.0, -1500.0, 2000.0);
    assert!(en_check_into_screen(
        Some(&frustum),
        ceiling_above,
        EDB_SCREEN_CHECK_HEIGHT_MM,
        true
    ));

    // 2. Eddie Room 2 off-screen frustum (camera looking away from Eddie at -Z while Eddie is at +Z).
    let eddie_pos = Vec3::new(140_000.0, 0.0, -100_000.0);
    let james_pos = Vec3::new(140_000.0, 0.0, -98_000.0);
    let off_frustum = make_frustum(
        james_pos,
        james_pos + Vec3::new(0.0, 0.0, 1000.0), // looking +Z away from Eddie at -Z
        FRAC_PI_4,
        4.0 / 3.0,
    );
    let on_frustum = make_frustum(james_pos, eddie_pos, FRAC_PI_4, 4.0 / 3.0);
    let target = PerceivableTarget::new(james_pos, PI, true, false);

    // Site 1: `enEDBCanSeePlayer` downgrades `2 -> 1` when off-screen.
    assert_eq!(EddieController::apply_into_screen_to_sight(2, false), 1);
    assert_eq!(EddieController::apply_into_screen_to_sight(2, true), 2);

    let step_shoot_with = |edb: &mut EddieController, f: &ScreenFrustum| {
        edb.update_with_full_context(
            &target,
            DifficultyLevel::Normal,
            AiWallSource::Slice(&[]),
            None,
            0.0,
            0.0,
            1.0,
            WeaponGrip::Handgun,
            false,
            Some(f),
            DT_60HZ,
        );
    };

    // Site 2 & Site 5: `Shoot sub 0` off-screen -> `sub 6` (`timer = 150`); back on-screen in Room 2 -> `Search`.
    let mut edb = EddieController::new(10, eddie_pos, 0.0, true, DifficultyLevel::Normal);
    edb.state = EdbState::Shoot;
    edb.sub_state = 0;
    step_shoot_with(&mut edb, &off_frustum);
    assert_eq!(edb.state, EdbState::Shoot);
    assert_eq!(edb.sub_state, 6, "off-screen Shoot sub 0 must enter sub 6");
    assert!((edb.timer_ticks - 150.0).abs() < 1e-3);

    // Turn Eddie away so `see != 2` when coming back on-screen -> Room 2 `sub 6` exits to `Search`.
    edb.yaw = PI;
    step_shoot_with(&mut edb, &on_frustum);
    assert_eq!(
        edb.state,
        EdbState::Search,
        "Room 2 Shoot sub 6 back on-screen exits to Search"
    );

    // Site 3: `Shoot sub 3` off-screen prevents chain-fire to `sub 4`.
    edb.state = EdbState::Shoot;
    edb.sub_state = 3;
    edb.yaw = 0.0;
    edb.ammo = 5;
    edb.afford = 10;
    edb.anim_finished = true;
    step_shoot_with(&mut edb, &off_frustum);
    assert_eq!(
        edb.state,
        EdbState::Search,
        "Room 2 Shoot sub 3 off-screen must not chain to sub 4"
    );

    // Site 4: `Shoot sub 4` off-screen restores `radius_mm = 200.0` and aborts shot to `Punch` (zero `0x4719`).
    let mut arena = make_eddie_arena(eddie_pos, 0.0, james_pos, true, DifficultyLevel::Normal);
    arena.ai.set_screen_frustum(
        off_frustum.wvs_matrix,
        off_frustum.fov_y_rad,
        off_frustum.aspect,
    );
    {
        let e = eddie_mut(&mut arena);
        e.state = EdbState::Shoot;
        e.sub_state = 4;
        e.ammo = 5;
        e.timer_ticks = 0.0;
        e.anim_finished = true;
    }
    arena.tick(false, false, false, DT_60HZ);
    let e = eddie_mut(&mut arena);
    assert_eq!(
        e.state,
        EdbState::Punch,
        "off-screen Shoot sub 4 must abort to Punch"
    );
    assert!((e.radius_mm - 200.0).abs() < 1e-3);
    assert_eq!(e.ammo, 5, "aborted off-screen shot must not consume ammo");
    assert!(
        !arena.pending_enemy_sfx.iter().any(|ev| ev.se_id == 0x4719),
        "aborted off-screen shot must emit zero 0x4719 SFX"
    );
}

#[test]
fn sh2_460_retail_ps193_bone_0x1f_se_call_pos_muzzle_origin() {
    let Some(world) = load_ps193_world() else {
        return;
    };
    let eddie_pos = Vec3::new(139_550.0, 0.0, -101_000.0);
    let james_pos = Vec3::new(139_550.0, 0.0, -99_200.0);
    let eddie_yaw = (james_pos.x - eddie_pos.x).atan2(james_pos.z - eddie_pos.z);
    let Some(world_mats) = load_eddie_world_mats(121, eddie_pos, eddie_yaw) else {
        return;
    };

    let expected_muzzle = compute_enemy_attack_start_pos(
        EnemySpecies::Eddie,
        58,
        0,
        eddie_pos,
        eddie_yaw,
        james_pos,
        |idx| world_mats.get(idx).copied(),
    )
    .expect("bone 0x1f muzzle ray")
    .origin;
    assert!(
        (expected_muzzle - eddie_pos).length() > 100.0,
        "bone 0x1f muzzle must be distinct from root e_pos"
    );

    let mut arena = make_eddie_arena(
        eddie_pos,
        eddie_yaw,
        james_pos,
        true,
        DifficultyLevel::Normal,
    );
    arena.ai.enemies[0].world_bone_matrices = world_mats;
    {
        let e = eddie_mut(&mut arena);
        e.state = EdbState::Shoot;
        e.sub_state = 2;
        e.anim_finished = true;
    }

    arena.tick_with_collision(false, false, false, Some(&world), DT_60HZ);

    let shot_sfx = arena
        .pending_enemy_sfx
        .iter()
        .find(|ev| ev.se_id == 0x4719)
        .expect("expected 0x4719 gunshot EnemySfxEvent on firing tick");
    assert!(shot_sfx.is_3d, "0x4719 must have is_3d == true");
    let emitted_pos = Vec3::from(shot_sfx.pos_mm);
    let err_mm = (emitted_pos - expected_muzzle).length();
    assert!(
        err_mm < 1e-2,
        "0x4719 SeCallPos origin must match bone 0x1f (208, -26, -68) world muzzle within 1e-2 mm; got {emitted_pos:?} vs {expected_muzzle:?} (err={err_mm} mm)"
    );
}
