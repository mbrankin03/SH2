//! Deterministic golden-vector & retail `ps193.cld` integration tests for `SH2-526`:
//! - Retail PC `enEDBCtrlPunch` (`sh2pc.exe` `0x004b3af0`): unconditional timer in both phases,
//!   circling breakout (`|angle_diff(yaw, player_dir)| > PI/2 && timer_ticks < 180 -> Shoot`),
//!   removed `SLUS` `< 30°` abort, and non-stagger firearm counter-shot on all sub-states except `3|4`.
//! - Retail PC `enEDBCtrlSearch` (`sh2pc.exe` `0x004b3220`): `timer = 600` & `punch_count = 0` on
//!   `sub 0`, `timer < 450` gate on `dist < 1500 -> Punch`, post-`enSetPath` `!blocked` sway,
//!   `timer <= 0 -> Punch` timeout, and non-stagger behind-back counter-shot.
//! - Phase 2 `check_ray` clear-distance preservation (`wall_d` instead of `-1.0`) for
//!   `enEDBGetNearMeat` (`sh2pc.exe` `0x004b1ad0`) + `y - 50.0 mm` grounded ray elevation.

use glam::Vec3;
use sh2_assets::formats::cld::parse_cld;
use sh2_core::ai::creatures::eddie::{
    EdbState, EddieController, EDB_PUNCH_CIRCLING_BREAKOUT_TICKS, EDB_PUNCH_TIMER_PC_TICKS,
    EDB_SEARCH_CLOSE_PUNCH_GATE_TICKS, EDB_SEARCH_TIMER_PC_TICKS, NIK_MEAT_POSITIONS_MM,
};
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::{AiWallSource, DifficultyLevel, PerceivableTarget};
use sh2_core::ai::spawn::EnemySpawnVariant;
use sh2_core::ai::ActiveEnemy;
use sh2_core::collision::CollisionWorld;
use sh2_core::combat::attack_list::WeaponGrip;
use sh2_core::combat::CombatArena;
use std::f32::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};

const DT_60HZ: f32 = 1.0 / 60.0;

fn retail_ps193_cld() -> Option<CollisionWorld> {
    let p: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join(
        "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/bg/ps/ps193.cld",
    );
    if !p.exists() {
        assert!(
            std::env::var_os("SH2_REQUIRE_RETAIL").is_none(),
            "SH2_REQUIRE_RETAIL is set but missing {}",
            p.display()
        );
        return None;
    }
    let cld = parse_cld(&fs::read(p).expect("read ps193.cld")).expect("parse ps193.cld");
    Some(CollisionWorld::from_cld(&cld))
}

#[test]
fn test_punch_unconditional_timer_both_phases_and_removed_30deg_abort() {
    // 1. Phase 0 (`phase == 0`): unconditional timer decrements 300 -> 0 -> `Away`.
    let mut r1 = EddieController::new(1, Vec3::ZERO, 0.0, false, DifficultyLevel::Normal);
    r1.state = EdbState::Punch;
    r1.sub_state = 0;
    let far_player = PerceivableTarget::new(Vec3::new(0.0, 0.0, 10_000.0), 0.0, true, false);
    r1.update_with_context(
        &far_player,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::None,
        false,
        DT_60HZ,
    );
    assert_eq!(r1.sub_state, 1);
    assert!((r1.timer_ticks - EDB_PUNCH_TIMER_PC_TICKS).abs() < 1e-3);

    for _ in 0..299 {
        r1.update_with_context(
            &far_player,
            DifficultyLevel::Normal,
            AiWallSource::Slice(&[]),
            None,
            0.0,
            WeaponGrip::None,
            false,
            DT_60HZ,
        );
        assert_eq!(r1.state, EdbState::Punch);
    }
    r1.update_with_context(
        &far_player,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::None,
        false,
        DT_60HZ,
    );
    assert_eq!(
        r1.state,
        EdbState::Away,
        "Room 1 Punch timeout must exit to Away (sh2pc 0x004b3d99)"
    );

    // 2. Phase 1 (`phase == 1`): unconditional timer decrements 300 -> 0 -> `Shoot`.
    let mut r2 = EddieController::new(2, Vec3::ZERO, 0.0, true, DifficultyLevel::Normal);
    r2.state = EdbState::Punch;
    r2.sub_state = 1;
    r2.timer_ticks = 2.0;
    // Aligned `< 30°` with low HP (< 30%) at `dist < 1000 mm` must NOT abort to `Hidden`
    // (SLUS 0x0014b6a0:1158-1170 was removed in retail PC `sh2pc.exe` `0x004b3af0`).
    r2.stats.health = r2.stats.max_health * 0.1;
    let aligned_close = PerceivableTarget::new(Vec3::new(0.0, 0.0, 800.0), 0.05, true, false);
    r2.update_with_context(
        &aligned_close,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::None,
        false,
        DT_60HZ,
    );
    assert_eq!(
        r2.state,
        EdbState::Punch,
        "Retail PC removed SLUS < 30 deg facing-angle abort"
    );
    assert!((r2.timer_ticks - 1.0).abs() < 1e-3);

    r2.update_with_context(
        &aligned_close,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::None,
        false,
        DT_60HZ,
    );
    assert_eq!(
        r2.state,
        EdbState::Shoot,
        "Room 2 Punch timeout must exit to Shoot (sh2pc 0x004b3dad)"
    );
}

#[test]
fn test_punch_circling_breakout_pi_over_2_and_timer_180() {
    // Retail PC `sh2pc.exe` `0x004b3dc1..0x004b3e05`:
    // when `|angle_diff(yaw, player_dir)| > PI/2` and `timer_ticks < 180` (`0xb4`), exit to `Shoot`.
    let mut edb = EddieController::new(1, Vec3::ZERO, PI, true, DifficultyLevel::Normal);
    edb.state = EdbState::Punch;
    edb.sub_state = 1;
    edb.path.init(PI);
    // Player is at +Z (player_dir = 0.0), Eddie faces -Z (yaw = PI) -> |diff| = PI > PI/2.
    let target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 2000.0), 0.0, true, false);

    // At `timer_ticks = 181.0`, after decrement `timer_ticks == 180.0` (NOT `< 180`) -> stays `Punch`.
    edb.timer_ticks = EDB_PUNCH_CIRCLING_BREAKOUT_TICKS + 1.0;
    edb.update_with_context(
        &target,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::None,
        false,
        DT_60HZ,
    );
    assert_eq!(edb.state, EdbState::Punch);
    assert!((edb.timer_ticks - EDB_PUNCH_CIRCLING_BREAKOUT_TICKS).abs() < 1e-3);

    // Next tick: `timer_ticks == 179.0 < 180.0` with `|yaw - player_dir| > PI/2` -> breaks to `Shoot`.
    edb.update_with_context(
        &target,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::None,
        false,
        DT_60HZ,
    );
    assert_eq!(
        edb.state,
        EdbState::Shoot,
        "Punch sub 1/2 must break out to Shoot when |yaw - player_dir| > PI/2 && timer < 180"
    );
}

#[test]
fn test_punch_non_stagger_firearm_counter_shot_substate_gating() {
    // Retail PC `sh2pc.exe` `0x004b3b3c..0x004b3b8c`:
    // non-stagger counter-shot fires on all sub-states except `3 | 4`, strictly for firearms
    // (`enCheckPlayerWeapon() != 0` at `0x004a66c0`) at `dist > 750.0`.
    let far_player = PerceivableTarget::new(Vec3::new(0.0, 0.0, 1200.0), 0.0, true, false);
    let close_player = PerceivableTarget::new(Vec3::new(0.0, 0.0, 700.0), 0.0, true, false);

    for sub in [0u8, 1, 2, 5, 6, 7] {
        let mut edb = EddieController::new(1, Vec3::ZERO, 0.0, true, DifficultyLevel::Normal);
        edb.state = EdbState::Punch;
        edb.sub_state = sub;
        edb.timer_ticks = 250.0;
        edb.non_stagger_hit_pending = true;
        edb.update_with_context(
            &far_player,
            DifficultyLevel::Normal,
            AiWallSource::Slice(&[]),
            None,
            0.0,
            WeaponGrip::Handgun,
            false,
            DT_60HZ,
        );
        assert_eq!(
            edb.state,
            EdbState::Shoot,
            "sub_state={sub} must counter-shot on non-stagger firearm hit > 750 mm"
        );
    }

    // `sub 3` (punching) and `sub 4` (reloading) must NOT counter-shot.
    for sub in [3u8, 4] {
        let mut edb = EddieController::new(2, Vec3::ZERO, 0.0, true, DifficultyLevel::Normal);
        edb.state = EdbState::Punch;
        edb.sub_state = sub;
        edb.non_stagger_hit_pending = true;
        edb.update_with_context(
            &far_player,
            DifficultyLevel::Normal,
            AiWallSource::Slice(&[]),
            None,
            0.0,
            WeaponGrip::Shotgun,
            false,
            DT_60HZ,
        );
        assert_eq!(
            edb.state,
            EdbState::Punch,
            "sub_state={sub} must NOT counter-shot (sh2pc 0x004b3b3f..0x004b3b45)"
        );
    }

    // Melee weapon (`SteelPipe`) or `dist <= 750.0` must NOT counter-shot.
    let mut melee_hit = EddieController::new(3, Vec3::ZERO, 0.0, true, DifficultyLevel::Normal);
    melee_hit.state = EdbState::Punch;
    melee_hit.sub_state = 1;
    melee_hit.timer_ticks = 250.0;
    melee_hit.non_stagger_hit_pending = true;
    melee_hit.update_with_context(
        &far_player,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::SteelPipe,
        false,
        DT_60HZ,
    );
    assert_eq!(melee_hit.state, EdbState::Punch);

    let mut close_hit = EddieController::new(4, Vec3::ZERO, 0.0, true, DifficultyLevel::Normal);
    close_hit.state = EdbState::Punch;
    close_hit.sub_state = 1;
    close_hit.timer_ticks = 250.0;
    close_hit.non_stagger_hit_pending = true;
    close_hit.update_with_context(
        &close_player,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::Handgun,
        false,
        DT_60HZ,
    );
    assert_eq!(close_hit.state, EdbState::Punch);
}

#[test]
fn test_search_retail_pc_parity_timer_punch_count_gate_sway_and_counter_shot() {
    // 1. `sub 0` initializes `timer_ticks = 600` (`0x258`), resets `punch_count = 0`, and
    //    gates `dist < 1500 -> Punch` behind `timer_ticks < 450` (`0x1c2`, `sh2pc 0x004b337d`).
    let mut edb = EddieController::new(1, Vec3::ZERO, 0.0, true, DifficultyLevel::Normal);
    edb.state = EdbState::Search;
    edb.sub_state = 0;
    edb.punch_count = 3;
    // Player behind Eddie (`see == 0`) at `dist = 1000 mm < 1500 mm`.
    let behind_close = PerceivableTarget::new(Vec3::new(0.0, 0.0, -1000.0), 0.0, true, false);
    edb.update_with_search_context(
        &behind_close,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        0.02,
        0.5,
        WeaponGrip::None,
        false,
        DT_60HZ,
    );
    assert_eq!(edb.state, EdbState::Search);
    assert_eq!(edb.punch_count, 0, "Search sub 0 resets punch_count = 0");
    assert!(
        (edb.timer_ticks - (EDB_SEARCH_TIMER_PC_TICKS - 1.0)).abs() < 1e-3,
        "Search sub 0 sets timer = 600 then decrements 1 tick"
    );
    assert!(
        edb.search_sway_vel > 0.0 && edb.search_sway_ang > 0.0,
        "Unblocked Search updates sway post-enSetPath"
    );

    // At `timer_ticks = 450.0` (NOT `< 450`), still stays in `Search`; at `449.0`, enters `Punch`.
    edb.timer_ticks = EDB_SEARCH_CLOSE_PUNCH_GATE_TICKS;
    edb.update_with_search_context(
        &behind_close,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        0.0,
        0.5,
        WeaponGrip::None,
        false,
        DT_60HZ,
    );
    assert_eq!(edb.state, EdbState::Search);
    assert!((edb.timer_ticks - 449.0).abs() < 1e-3);
    edb.update_with_search_context(
        &behind_close,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        0.0,
        0.5,
        WeaponGrip::None,
        false,
        DT_60HZ,
    );
    assert_eq!(
        edb.state,
        EdbState::Punch,
        "Search dist < 1500 enters Punch once timer < 450 (sh2pc 0x004b3390)"
    );

    // 2. `timer <= 0 -> Punch` timeout (`sh2pc 0x004b347a..0x004b348e`).
    let mut timeout_edb = EddieController::new(2, Vec3::ZERO, 0.0, true, DifficultyLevel::Normal);
    timeout_edb.state = EdbState::Search;
    timeout_edb.sub_state = 1;
    timeout_edb.timer_ticks = 1.0;
    let behind_far = PerceivableTarget::new(Vec3::new(0.0, 0.0, -3000.0), 0.0, true, false);
    timeout_edb.update_with_search_context(
        &behind_far,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        0.0,
        0.5,
        WeaponGrip::None,
        false,
        DT_60HZ,
    );
    assert_eq!(
        timeout_edb.state,
        EdbState::Punch,
        "Search timer <= 0 must transition to Punch"
    );

    // 3. Non-stagger behind-back counter-shot (`sh2pc 0x004b324b..0x004b3299`):
    //    `dist > 750 && idx >= 2 && |angle_diff(yaw, player_dir)| > PI/2 -> Shoot`.
    let mut counter_edb = EddieController::new(3, Vec3::ZERO, 0.0, true, DifficultyLevel::Normal);
    counter_edb.state = EdbState::Search;
    counter_edb.sub_state = 1;
    counter_edb.timer_ticks = 500.0;
    counter_edb.non_stagger_hit_pending = true;
    counter_edb.update_with_context(
        &behind_far,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::Handgun,
        false,
        DT_60HZ,
    );
    assert_eq!(counter_edb.state, EdbState::Shoot);

    // Easy (`idx == 1 < 2`) must NOT trigger the Search counter-shot.
    let mut easy_edb = EddieController::new(4, Vec3::ZERO, 0.0, true, DifficultyLevel::Easy);
    easy_edb.state = EdbState::Search;
    easy_edb.sub_state = 1;
    easy_edb.timer_ticks = 500.0;
    easy_edb.non_stagger_hit_pending = true;
    easy_edb.update_with_context(
        &behind_far,
        DifficultyLevel::Easy,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::Handgun,
        false,
        DT_60HZ,
    );
    assert_eq!(easy_edb.state, EdbState::Search);
}

#[test]
fn test_phase2_check_ray_preserves_clear_distance_for_get_near_meat() {
    // Place Eddie in SE `ps193` right next to carcass #10 `(141_500, -2000, -102_587.93)`
    // and James in NW `(138_250, 0, -96_500)`. With `wall_d` preserved (instead of `-1.0`),
    // `enEDBGetNearMeat` (`sh2pc 0x004b1ad0`) must select the nearest clear carcass (#10),
    // NOT tie all clear carcasses at `1.0` and pick #0.
    let meat10 = NIK_MEAT_POSITIONS_MM[10];
    let mut edb = EddieController::new(
        1,
        Vec3::new(meat10.x + 600.0, 0.0, meat10.z - 600.0),
        0.0,
        true,
        DifficultyLevel::Normal,
    );
    edb.state = EdbState::Hidden;
    edb.sub_state = 0;
    let james = PerceivableTarget::new(Vec3::new(138_250.0, 0.0, -96_500.0), 0.0, true, false);
    edb.update_with_context(
        &james,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::Handgun,
        false,
        DT_60HZ,
    );
    assert_eq!(
        edb.target_meat_idx,
        Some(10),
        "Phase 2 check_ray must preserve negative clear distance so enEDBGetNearMeat picks nearest carcass #10"
    );
}

#[test]
fn test_retail_ps193_se_corner_circling_breakout_live_pipeline() {
    let Some(world) = retail_ps193_cld() else {
        return;
    };

    // Reproduce the SH2-526 playtest scenario in retail Meat Locker 2 (`ps193`):
    // Eddie in SE corner `(142_200, 0, -103_400)` rushing James across the hanging carcasses
    // at NW `(138_250, 0, -97_000)`. Before SH2-526, `enSetPath` steered Eddie in circles in
    // `Punch sub 1` indefinitely because Phase 2 never decremented `timer_ticks` and lacked the
    // `|yaw - player_dir| > PI/2 && timer_ticks < 180 -> Shoot` breakout.
    let mut arena = CombatArena::default();
    arena.ai.enemies.clear();
    arena.ai.difficulty = DifficultyLevel::Normal;
    arena.player_position = Vec3::new(138_250.0, 0.0, -97_000.0);
    arena.player_yaw = 0.0;
    arena.player.weapon = WeaponGrip::Handgun;
    arena.player.health = 100.0;
    arena.ai.spawn_enemy_with_variant(
        EnemySpecies::Eddie,
        1,
        Vec3::new(142_200.0, 0.0, -103_400.0),
        PI * 0.75,
        EnemySpawnVariant {
            sub_type: 6,
            ..Default::default()
        },
    );
    if let ActiveEnemy::Eddie(e) = &mut arena.ai.enemies[0].controller {
        e.state = EdbState::Punch;
        e.sub_state = 0;
        e.ammo = 6;
    }

    let mut breakout_tick: Option<usize> = None;
    let mut saw_punch_sub1 = false;
    let mut saw_punch_swing = false;
    let mut csv = String::from("tick,x,z,yaw_deg,state,sub_state,timer_ticks\n");

    for tick in 0..=305 {
        arena.tick_with_collision(false, false, false, Some(&world), DT_60HZ);
        let ActiveEnemy::Eddie(e) = &arena.ai.enemies[0].controller else {
            panic!("expected Eddie");
        };
        csv.push_str(&format!(
            "{tick},{:.1},{:.1},{:.1},{:?},{},{:.1}\n",
            e.position.x,
            e.position.z,
            e.yaw.to_degrees(),
            e.state,
            e.sub_state,
            e.timer_ticks
        ));
        if e.state == EdbState::Punch && e.sub_state == 1 {
            saw_punch_sub1 = true;
        }
        if e.state == EdbState::Punch && e.sub_state == 3 {
            saw_punch_swing = true;
        }
        if saw_punch_sub1 && e.state == EdbState::Shoot {
            breakout_tick = Some(tick);
            break;
        }
    }

    if let Ok(out_path) = std::env::var("SH2_526_DUMP_CSV") {
        let _ = fs::write(&out_path, &csv);
    }

    assert!(saw_punch_sub1, "Eddie should enter Punch sub 1 in ps193");
    assert!(
        !saw_punch_swing,
        "Eddie should break out of Punch sub 1 directly into Shoot without reaching James"
    );
    let tick = breakout_tick.expect(
        "Eddie must break out of SE-corner Punch circling into Shoot within <= 300 ticks (5.0s)",
    );
    assert!(
        tick <= 301,
        "Breakout must occur within retail 300-tick Punch bound, got tick {tick}"
    );
}
