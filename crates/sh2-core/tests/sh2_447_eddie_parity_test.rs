//! End-to-end live-pipeline 1:1 PS2/PC parity tests for `SH2-447` (Eddie boss AI `ps189`/`ps193`):
//! 1. Retail `lll_edi.mdl`/`lll_edi.anm` bone `0x1f` pitch (`f=121` flat vs `f=122/123` recoil)
//!    and unified `active_attack_id = Some(58)` + `gun_fire_fx_event` firing tick + `0x4719` (`is_3d`).
//! 2. `invulnerability_timer > 0.0` still emits `0x4719` (`is_3d: true`) with zero player damage.
//! 3. `EdbState::Shoot` (`sub 6 => STAND`, `sub 7 => TURN`) & `EdbState::Escape` (`sub 1 => TURN`,
//!    `sub 6 => AIM_DRAW`) animation clip parity.
//! 4. Retail `ps189.cld` `Away` endurance gate (`sh2pc 0x004b175c..0x004b1786`) and single-turn
//!    `sub 2 -> Approach` exit (`SLUS 0x00149970:342-356` / `sh2pc 0x004b1587..0x004b160f`).
//! 5. Retail `ps193.cld` `Search` `lock_timer = 0` clear (`en_edb.c:843-848`) and `Escape sub 2`
//!    wall-stuck counter + `sub 1` 90° turn (`en_edb.c:615-642`).

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{compute_bind_locals, evaluate_pose, parse_anm};
use sh2_assets::formats::cld::parse_cld;
use sh2_assets::formats::mdls::parse_mdl;
use sh2_core::ai::creatures::anim::{CreatureAnimationController, EddieBossAnimClips};
use sh2_core::ai::creatures::eddie::{EdbState, EddieController, EDB_ATTACK_ID_SHOOT_PC};
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::{AiWallSource, DifficultyLevel, PerceivableTarget};
use sh2_core::ai::spawn::EnemySpawnVariant;
use sh2_core::ai::ActiveEnemy;
use sh2_core::collision::CollisionWorld;
use sh2_core::combat::attack_list::WeaponGrip;
use sh2_core::combat::enemy_attack_origin::compute_enemy_attack_start_pos;
use sh2_core::combat::CombatArena;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

const DT_60HZ: f32 = 1.0 / 60.0;
const RETAIL_ROOT: &str = "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data";

fn load_eddie_col_mats(frame: usize) -> Vec<Mat4> {
    let mdl = parse_mdl(&fs::read(format!("{RETAIL_ROOT}/chr/edi/lll_edi.mdl")).unwrap()).unwrap();
    let anm = parse_anm(
        &fs::read(format!("{RETAIL_ROOT}/chr/edi/lll_edi.anm")).unwrap(),
        mdl.bone_count,
        &mdl.parents,
    )
    .unwrap();
    let bind = compute_bind_locals(&mdl.parents, &mdl.initial_matrices);
    let pose = evaluate_pose(&mdl.parents, &bind, &anm.frames[frame]);
    pose.iter()
        .map(|r| Mat4::from_cols_array_2d(r).transpose())
        .collect()
}

fn load_room_world(room: &str) -> CollisionWorld {
    let cld = parse_cld(&fs::read(format!("{RETAIL_ROOT}/bg/ps/{room}.cld")).unwrap()).unwrap();
    CollisionWorld::from_cld(&cld)
}

fn maybe_write_proof(filename: &str, body: &str) {
    if let Ok(dir) = std::env::var("SH2_447_PROOF_DIR") {
        let path = Path::new(&dir).join(filename);
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(path, body).expect("write proof trace");
    }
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
) -> CombatArena {
    let mut arena = CombatArena::default();
    arena.ai.enemies.clear();
    arena.ai.difficulty = DifficultyLevel::Normal;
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

fn pitch_deg_for_frame(mats: &[Mat4]) -> (f32, f32, Vec3, Vec3) {
    let ray = compute_enemy_attack_start_pos(
        EnemySpecies::Eddie,
        58,
        0,
        Vec3::ZERO,
        0.0,
        Vec3::new(0.0, 0.0, 2000.0),
        |idx| mats.get(idx).copied(),
    )
    .expect("bone 31 ray");
    let horiz = ray.dir.x.hypot(ray.dir.z).max(1e-5);
    let pitch_deg = (-ray.dir.y).atan2(horiz).to_degrees();
    let y_at_1500 = ray.origin.y + ray.dir.y * (1500.0 / horiz);
    (pitch_deg, y_at_1500, ray.origin, ray.dir)
}

#[test]
fn sh2_447_bone_31_aim_pitch_unified_fire_tick_and_invuln_sfx() {
    let mats_121 = load_eddie_col_mats(121);
    let mats_122 = load_eddie_col_mats(122);
    let mats_123 = load_eddie_col_mats(123);
    let (p121, y121, o121, d121) = pitch_deg_for_frame(&mats_121);
    let (p122, y122, o122, d122) = pitch_deg_for_frame(&mats_122);
    let (p123, y123, o123, d123) = pitch_deg_for_frame(&mats_123);

    assert!(
        p121.abs() < 1.0,
        "f=121 must be flat aim, got {p121:.2} deg"
    );
    assert!(
        p122 > 20.0,
        "f=122 must have upward recoil, got {p122:.2} deg"
    );
    assert!(
        p123 > 65.0,
        "f=123 must have steep recoil, got {p123:.2} deg"
    );

    let mut bone_csv =
        String::from("frame,pitch_deg,y_at_1500mm,orig_x,orig_y,orig_z,dir_x,dir_y,dir_z\n");
    for (f, p, y, o, d) in [
        (121, p121, y121, o121, d121),
        (122, p122, y122, o122, d122),
        (123, p123, y123, o123, d123),
    ] {
        let _ = writeln!(
            bone_csv,
            "{f},{p:.3},{y:.2},{:.2},{:.2},{:.2},{:.4},{:.4},{:.4}",
            o.x, o.y, o.z, d.x, d.y, d.z
        );
    }
    maybe_write_proof("bone_31_comparison.csv", &bone_csv);

    // Close-range (1500 mm) and point-blank (650 mm) live CombatArena firing ticks using f=121 bones.
    for dist_mm in [1500.0_f32, 650.0_f32] {
        let mut arena = make_eddie_arena(Vec3::ZERO, 0.0, Vec3::new(0.0, 0.0, dist_mm), false);
        arena.ai.enemies[0].world_bone_matrices = mats_121.clone();
        {
            let e = eddie_mut(&mut arena);
            e.state = EdbState::Shoot;
            e.sub_state = 2;
            e.anim_finished = true;
        }
        arena.tick(false, false, false, DT_60HZ);

        let e = eddie_mut(&mut arena);
        assert!(
            e.gun_fire_fx_event,
            "dist={dist_mm}: gun_fire_fx_event on fire tick"
        );
        assert_eq!(e.active_attack_id, Some(EDB_ATTACK_ID_SHOOT_PC));
        assert_eq!(e.sub_state, 3);
        assert!(
            arena
                .pending_enemy_sfx
                .iter()
                .any(|ev| ev.se_id == 0x4719 && ev.is_3d),
            "dist={dist_mm}: expected 3D 0x4719 gunshot SFX, got {:?}",
            arena.pending_enemy_sfx
        );
        assert!(
            (arena.player.health - 76.0).abs() < 1e-3,
            "dist={dist_mm}: expected 24.0 damage from f=121 flat shot, got HP={}",
            arena.player.health
        );
    }

    // Invulnerable James: still emits 3D `0x4719` + `gun_fire_fx_event`, takes zero damage.
    let mut invuln_arena = make_eddie_arena(Vec3::ZERO, 0.0, Vec3::new(0.0, 0.0, 1500.0), false);
    invuln_arena.player.invulnerability_timer = 0.5;
    invuln_arena.ai.enemies[0].world_bone_matrices = mats_121;
    {
        let e = eddie_mut(&mut invuln_arena);
        e.state = EdbState::Shoot;
        e.sub_state = 2;
        e.anim_finished = true;
    }
    invuln_arena.tick(false, false, false, DT_60HZ);
    assert!(eddie_mut(&mut invuln_arena).gun_fire_fx_event);
    assert!(
        invuln_arena
            .pending_enemy_sfx
            .iter()
            .any(|ev| ev.se_id == 0x4719 && ev.is_3d),
        "invulnerable James must still hear 3D 0x4719 gunshot SFX"
    );
    assert_eq!(
        invuln_arena.player.health, 100.0,
        "invulnerable James must take 0 damage"
    );

    // Recoiled f=123 bone pose misses overhead at 1500 mm (demonstrating the pre-fix bug).
    let mut recoil_arena = make_eddie_arena(Vec3::ZERO, 0.0, Vec3::new(0.0, 0.0, 1500.0), false);
    recoil_arena.ai.enemies[0].world_bone_matrices = mats_123;
    {
        let e = eddie_mut(&mut recoil_arena);
        e.state = EdbState::Shoot;
        e.sub_state = 2;
        e.anim_finished = true;
    }
    recoil_arena.tick(false, false, false, DT_60HZ);
    assert_eq!(
        recoil_arena.player.health, 100.0,
        "f=123 recoil (+70.76 deg) misses overhead"
    );

    // Phase 2 `Shoot sub 4` and Room 1 `Escape2 sub 5` also unify `active_attack_id` + `gun_fire_fx_event`.
    let mut e_sub4 = EddieController::new(2, Vec3::ZERO, 0.0, true, DifficultyLevel::Normal);
    e_sub4.state = EdbState::Shoot;
    e_sub4.sub_state = 4;
    e_sub4.timer_ticks = 0.0;
    e_sub4.anim_finished = true;
    let p_vis = PerceivableTarget::new(Vec3::new(0.0, 0.0, 2000.0), 0.0, true, false);
    e_sub4.update_with_context(
        &p_vis,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::Handgun,
        false,
        DT_60HZ,
    );
    assert!(e_sub4.gun_fire_fx_event);
    assert_eq!(e_sub4.active_attack_id, Some(EDB_ATTACK_ID_SHOOT_PC));
    assert_eq!(e_sub4.sub_state, 3);

    let mut e_esc2 = EddieController::new(
        3,
        Vec3::new(100_000.0, 0.0, -99_500.0),
        0.0,
        false,
        DifficultyLevel::Normal,
    );
    e_esc2.state = EdbState::Escape2;
    e_esc2.sub_state = 5;
    e_esc2.anim_finished = true;
    let p_door = PerceivableTarget::new(Vec3::new(100_000.0, 0.0, -99_100.0), 0.0, true, false);
    e_esc2.update_with_context(
        &p_door,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::Handgun,
        false,
        DT_60HZ,
    );
    assert!(e_esc2.gun_fire_fx_event);
    assert_eq!(e_esc2.active_attack_id, Some(EDB_ATTACK_ID_SHOOT_PC));
    assert_eq!(e_esc2.sub_state, 6);
}

#[test]
fn sh2_447_shoot_and_escape_clip_mapping_parity() {
    let mut anim = CreatureAnimationController::new_eddie_boss();
    let mut edb = EddieController::new(1, Vec3::ZERO, 0.0, false, DifficultyLevel::Normal);

    edb.state = EdbState::Shoot;
    edb.sub_state = 5;
    anim.sync_eddie(&edb);
    assert_eq!(anim.current_clip(), EddieBossAnimClips::RELOAD_TURN);

    edb.sub_state = 6;
    anim.sync_eddie(&edb);
    assert_eq!(anim.current_clip(), EddieBossAnimClips::STAND);

    edb.sub_state = 7;
    edb.turn_dir_left = true;
    anim.sync_eddie(&edb);
    assert_eq!(anim.current_clip(), EddieBossAnimClips::TURN_LEFT);

    edb.turn_dir_left = false;
    anim.sync_eddie(&edb);
    assert_eq!(anim.current_clip(), EddieBossAnimClips::TURN_RIGHT);

    edb.state = EdbState::Escape;
    edb.sub_state = 1;
    edb.turn_dir_left = true;
    anim.sync_eddie(&edb);
    assert_eq!(anim.current_clip(), EddieBossAnimClips::TURN_LEFT);

    edb.sub_state = 6;
    anim.sync_eddie(&edb);
    assert_eq!(anim.current_clip(), EddieBossAnimClips::AIM_DRAW);
}

#[test]
fn sh2_447_ps189_away_endurance_gate_and_single_turn_corner_exit() {
    let world = load_room_world("ps189");

    // 1. Retail PC `sh2pc 0x004b175c..0x004b1786` endurance gate (`endurance > max_endurance * 0.5`).
    let mut eddie_low = EddieController::new(
        1,
        Vec3::new(98_950.0, 0.0, -98_950.0),
        -std::f32::consts::FRAC_PI_2,
        false,
        DifficultyLevel::Normal,
    );
    eddie_low.state = EdbState::Away;
    eddie_low.sub_state = 1;
    eddie_low.timer_ticks = 120.0;
    // `enEDBAutoRecovery` (`SLUS 0x0014d950`) ticks `+70/60 = +1.17` before `step_away`, so test
    // strictly below 50% (`40%`) AND just above 50% (`60%`) to verify the `sh2pc 0x004b1770` gate.
    eddie_low.stats.endurance = eddie_low.stats.max_endurance * 0.4;
    let james = PerceivableTarget::new(Vec3::new(100_173.0, 0.0, -100_014.0), 0.0, true, false);
    eddie_low.update_with_context(
        &james,
        DifficultyLevel::Normal,
        AiWallSource::World(&world),
        None,
        0.0,
        WeaponGrip::Handgun,
        false,
        DT_60HZ,
    );
    assert_eq!(
        eddie_low.sub_state, 1,
        "endurance <= 50% must NOT enter Away sub 2 wall-turn"
    );
    eddie_low.stats.endurance = eddie_low.stats.max_endurance * 0.6;
    eddie_low.update_with_context(
        &james,
        DifficultyLevel::Normal,
        AiWallSource::World(&world),
        None,
        0.0,
        WeaponGrip::Handgun,
        false,
        DT_60HZ,
    );
    assert_eq!(
        eddie_low.sub_state, 2,
        "endurance > 50% MUST enter Away sub 2 wall-turn"
    );

    // 2. Corner escape in retail `ps189.cld`: single 90° turn in `sub 2` exits cleanly to `Approach`
    //    (zero `sub 1 <-> sub 2` ping-pong), and `sub 2` does not decrement `timer_ticks`.
    let mut arena = make_eddie_arena(
        Vec3::new(98_950.0, 0.0, -98_950.0),
        -std::f32::consts::FRAC_PI_2,
        Vec3::new(100_173.0, 0.0, -100_014.0),
        false,
    );
    {
        let e = eddie_mut(&mut arena);
        e.state = EdbState::Away;
        e.sub_state = 1;
        e.timer_ticks = 120.0;
    }

    let mut entered_sub2 = false;
    let mut timer_at_sub2_entry = 0.0_f32;
    let mut exited_to_approach = false;
    let mut sub2_entries = 0u32;
    let mut prev_sub = 1u8;
    let mut saw_step_sfx = false;
    let mut csv = String::from("tick,x,z,yaw_deg,state,sub_state,timer_ticks,step_sfx\n");

    for tick in 0..300 {
        arena.pending_enemy_sfx.clear();
        arena.tick_with_collision(false, false, false, Some(&world), DT_60HZ);
        let step_hit = arena.pending_enemy_sfx.iter().any(|ev| ev.se_id == 0x4718);
        saw_step_sfx |= step_hit;
        let e = eddie_mut(&mut arena);
        if e.state == EdbState::Away && e.sub_state == 2 && prev_sub != 2 {
            sub2_entries += 1;
            if !entered_sub2 {
                entered_sub2 = true;
                timer_at_sub2_entry = e.timer_ticks;
            }
        }
        if entered_sub2 && e.state == EdbState::Away && e.sub_state == 2 {
            assert_eq!(
                e.timer_ticks, timer_at_sub2_entry,
                "enEDBCtrlAway sub 2 must not decrement timer_ticks"
            );
        }
        if entered_sub2 && e.state == EdbState::Approach {
            exited_to_approach = true;
        }
        prev_sub = e.sub_state;
        let _ = writeln!(
            csv,
            "{tick},{:.1},{:.1},{:.2},{:?},{},{:.1},{}",
            e.position.x,
            e.position.z,
            e.yaw.to_degrees(),
            e.state,
            e.sub_state,
            e.timer_ticks,
            u8::from(step_hit)
        );
    }
    maybe_write_proof("ps189_away_escape.csv", &csv);

    assert!(
        entered_sub2,
        "corner wall < 500 mm with full endurance must enter Away sub 2"
    );
    assert!(
        exited_to_approach,
        "Away sub 2 must exit to Approach in ps189 without spin loop"
    );
    assert_eq!(
        sub2_entries, 1,
        "must not ping-pong back into Away sub 2 in the same corner"
    );
    assert!(
        saw_step_sfx,
        "Eddie footsteps (0x4718) must resume once moving out of corner"
    );
}

#[test]
fn sh2_447_ps193_search_and_escape_wall_avoidance() {
    let world = load_room_world("ps193");

    // 1. `Search`: blocked wall ray clears `path.lock_timer = 0` (`en_edb.c:843-848`) & resets sway.
    let mut searcher = EddieController::new(
        1,
        Vec3::new(142_500.0, 0.0, -100_000.0),
        std::f32::consts::FRAC_PI_2,
        true,
        DifficultyLevel::Normal,
    );
    searcher.state = EdbState::Search;
    searcher.sub_state = 1;
    searcher.path.lock_timer = 15;
    searcher.search_sway_ang = 0.25;
    searcher.search_sway_vel = 0.05;
    let far_james = PerceivableTarget::new(Vec3::new(138_200.0, 0.0, -100_000.0), 0.0, true, false);
    searcher.update_with_context(
        &far_james,
        DifficultyLevel::Normal,
        AiWallSource::World(&world),
        None,
        0.0,
        WeaponGrip::Handgun,
        false,
        DT_60HZ,
    );
    assert_eq!(
        searcher.path.lock_timer, 0,
        "blocked Search must clear lock_timer"
    );
    assert_eq!(searcher.search_sway_ang, 0.0);
    assert_eq!(searcher.search_sway_vel, 0.0);

    // 2. `Escape sub 2`: wall-stuck counter + `lock_timer = 0` (when timer <= 10) + `sub 1` turn
    //    (when timer > 10 and wall < 500 mm) (`en_edb.c:615-642` / `sh2pc 0x004b2de0..0x004b2e52`).
    let mut esc_wait = EddieController::new(
        2,
        Vec3::new(142_500.0, 0.0, -100_000.0),
        std::f32::consts::FRAC_PI_2,
        true,
        DifficultyLevel::Normal,
    );
    esc_wait.state = EdbState::Escape;
    esc_wait.sub_state = 2;
    esc_wait.timer_ticks = 5.0;
    esc_wait.path.lock_timer = 15;
    let close_james =
        PerceivableTarget::new(Vec3::new(141_900.0, 0.0, -100_000.0), 0.0, true, false);
    esc_wait.update_with_context(
        &close_james,
        DifficultyLevel::Normal,
        AiWallSource::World(&world),
        None,
        0.0,
        WeaponGrip::Handgun,
        false,
        DT_60HZ,
    );
    assert_eq!(
        esc_wait.sub_state, 2,
        "timer_ticks=5+1 <= 10 stays in sub 2"
    );
    assert_eq!(
        esc_wait.path.lock_timer, 0,
        "blocked Escape sub 2 must clear lock_timer"
    );

    let mut arena = make_eddie_arena(
        Vec3::new(142_500.0, 0.0, -100_000.0),
        std::f32::consts::FRAC_PI_2,
        Vec3::new(139_964.0, 0.0, -99_331.0),
        true,
    );
    {
        let e = eddie_mut(&mut arena);
        e.state = EdbState::Escape;
        e.sub_state = 2;
        e.timer_ticks = 60.0;
    }

    let mut entered_esc_sub1 = false;
    let mut resumed_sub2 = false;
    let mut csv = String::from("tick,x,z,yaw_deg,state,sub_state,timer_ticks\n");
    for tick in 0..180 {
        arena.tick_with_collision(false, false, false, Some(&world), DT_60HZ);
        let e = eddie_mut(&mut arena);
        if e.state == EdbState::Escape && e.sub_state == 1 {
            entered_esc_sub1 = true;
            assert!(
                e.turn_dir_left,
                "|yaw| >= PI/2 must select slot 4 TURN_LEFT"
            );
        } else if entered_esc_sub1 && e.state == EdbState::Escape && e.sub_state == 2 {
            resumed_sub2 = true;
        }
        assert!(
            e.position.x <= 142_855.0 && e.position.x >= 137_150.0,
            "Eddie escaped ps193 X bounds: {}",
            e.position.x
        );
        assert!(
            e.position.z <= -95_850.0 && e.position.z >= -104_100.0,
            "Eddie escaped ps193 Z bounds: {}",
            e.position.z
        );
        let _ = writeln!(
            csv,
            "{tick},{:.1},{:.1},{:.2},{:?},{},{:.1}",
            e.position.x,
            e.position.z,
            e.yaw.to_degrees(),
            e.state,
            e.sub_state,
            e.timer_ticks
        );
    }
    maybe_write_proof("ps193_escape_avoid.csv", &csv);

    assert!(
        entered_esc_sub1,
        "blocked Escape sub 2 (< 500 mm, timer > 10) must enter sub 1 turn"
    );
    assert!(
        resumed_sub2,
        "Escape sub 1 turn must complete and resume sub 2 away from wall"
    );
    let final_x = eddie_mut(&mut arena).position.x;
    assert!(
        final_x < 142_500.0,
        "Eddie must turn and run away from east wall x=142850, got x={final_x:.1}"
    );
}
