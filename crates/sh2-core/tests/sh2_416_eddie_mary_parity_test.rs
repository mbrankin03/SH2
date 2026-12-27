//! End-to-end live-pipeline 1:1 PS2/PC parity tests for `SH2-416` (Eddie & Mary Final Boss):
//! 1. Retail `ps193.cld` Eddie meat-slab pathing (`r_eff = 400 mm`), `Search` ANSI-LCG sway &
//!    blocked reset, Phase 2 `Shoot sub 2` LOS abort, `sub 4` 300-tick (5.0s) aim-hold cooldown,
//!    `EDB_HOLD_SPEED_PC = [0.5, 0.6, 0.72, 1.2, 1.5]` (clamped >= 1.0 vs Shotgun), and `1/3×`
//!    full-HP aim slowdown strictly gated to `difficulty < Hard`.
//! 2. Mary Final Boss `sh_sway1f` exact ANSI-LCG golden vectors (`sh2pc 0x00448770`), 60s live
//!    hover envelope (`< ±250 mm` around `-17500 mm` at 30 Hz & 60 Hz), exact `FUN_004b4940` descent
//!    gate + Beginner/Easy mercy guard (`FUN_004b4790`), and `flag(531)` (`0x01f7aa20 |= 0x00080000`)
//!    set by Stages `48..=51` `#1` (`ENDINGS_SPECS` + `tick_bespoke`).

use glam::Vec3;
use sh2_core::ai::creatures::eddie::{
    EdbState, EddieController, EDB_HOLD_SPEED_PC, NIK_MEAT_POSITIONS_MM,
};
use sh2_core::ai::creatures::mary::{BosState, MaryBossController, BOS_HOVER_CENTER_Y_MM};
use sh2_core::ai::sensory::{AiWallSource, DifficultyLevel, PerceivableTarget};
use sh2_core::ai::sway::{sh_rand_step, sh_sway1f};
use sh2_core::combat::attack_list::WeaponGrip;
use sh2_core::events::stage_programs::endings::ENDINGS_SPECS;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

const DT_60HZ: f32 = 1.0 / 60.0;
const DT_30HZ: f32 = 1.0 / 30.0;

#[test]
fn sh2_416_eddie_meat_pathing_search_sway_shoot_cooldown_and_hold_speed() {
    // 1. Inflated meat ray check (`r_eff = 200 + 200 = 400 mm`) hits meat #0 at `dist = 600 mm`.
    let meat0 = NIK_MEAT_POSITIONS_MM[0];
    let hit = sh2_core::ai::creatures::eddie::ray_nearest_eddie_meat_hit_inflated(
        Vec3::new(meat0.x, 0.0, meat0.z + 1000.0),
        Vec3::new(meat0.x, 0.0, meat0.z - 1000.0),
        200.0,
    );
    assert!(
        (hit - 600.0).abs() < 1.0,
        "expected inflated hit ~600mm, got {hit}"
    );

    // Grazing ray at offset 350 mm passes uninflated r=200 but hits inflated r=400.
    let graze = sh2_core::ai::creatures::eddie::ray_nearest_eddie_meat_hit_inflated(
        Vec3::new(meat0.x + 350.0, 0.0, meat0.z + 1000.0),
        Vec3::new(meat0.x + 350.0, 0.0, meat0.z - 1000.0),
        200.0,
    );
    assert!(
        graze > 0.0,
        "expected inflated 400mm cylinder to block 350mm graze"
    );

    // 2. Retail PC `EDB_HOLD_SPEED_PC` (`0x004b1110`) + Shotgun clamp + `< Hard` 1/3x gate (`0x004b34a0:1318`).
    assert_eq!(EDB_HOLD_SPEED_PC, [0.5, 0.6, 0.72, 1.2, 1.5]);
    let mut edb = EddieController::new(1, Vec3::ZERO, 0.0, true, DifficultyLevel::Normal);
    edb.state = EdbState::Shoot;
    edb.sub_state = 2;
    assert!(
        (edb.hold_speed_scale(DifficultyLevel::Normal, WeaponGrip::Handgun) - 0.24).abs() < 1e-4
    );
    assert!(
        (edb.hold_speed_scale(DifficultyLevel::Normal, WeaponGrip::Shotgun) - (1.0 / 3.0)).abs()
            < 1e-4
    );
    assert!((edb.hold_speed_scale(DifficultyLevel::Hard, WeaponGrip::Handgun) - 1.2).abs() < 1e-4);
    edb.stats.health -= 10.0;
    assert!(
        (edb.hold_speed_scale(DifficultyLevel::Normal, WeaponGrip::Handgun) - 0.72).abs() < 1e-4
    );
    assert!(
        (edb.hold_speed_scale(DifficultyLevel::Normal, WeaponGrip::Shotgun) - 1.0).abs() < 1e-4
    );

    // 3. `Search` ANSI-LCG sway accumulates & resets on blocked meat path.
    let mut searcher = EddieController::new(
        2,
        Vec3::new(meat0.x, 0.0, meat0.z + 600.0),
        std::f32::consts::PI,
        true,
        DifficultyLevel::Normal,
    );
    searcher.state = EdbState::Search;
    let far_player =
        PerceivableTarget::new(Vec3::new(140_200.0, 0.0, -104_500.0), 0.0, true, false);
    searcher.update_with_search_context(
        &far_player,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        0.01,
        0.5,
        WeaponGrip::None,
        false,
        DT_60HZ,
    );
    assert_eq!(
        searcher.search_sway_ang, 0.0,
        "Blocked meat path must reset search_sway_ang"
    );
    assert_eq!(
        searcher.search_sway_vel, 0.0,
        "Blocked meat path must reset search_sway_vel"
    );

    // 4. Phase 2 `Shoot sub 2` LOS abort and `sub 3 -> sub 4` 300-tick (5.0s) aim-hold cooldown.
    // Place on `x = 139_550` so sightline to `z = -96_500` has 650 mm clearance from all meat slabs.
    let mut shooter = EddieController::new(
        3,
        Vec3::new(139_550.0, 0.0, -99_000.0),
        0.0,
        true,
        DifficultyLevel::Normal,
    );
    let visible_player =
        PerceivableTarget::new(Vec3::new(139_550.0, 0.0, -96_500.0), 0.0, true, false);
    shooter.state = EdbState::Shoot;
    shooter.sub_state = 2;
    shooter.update_with_context(
        &PerceivableTarget::new(Vec3::new(139_550.0, 0.0, -104_500.0), 0.0, true, false),
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::None,
        false,
        DT_60HZ,
    );
    assert_eq!(
        shooter.state,
        EdbState::Punch,
        "Phase 2 Shoot sub 2 must abort on lost LOS"
    );

    shooter.state = EdbState::Shoot;
    shooter.sub_state = 3;
    shooter.anim_finished = true;
    shooter.afford = 5;
    shooter.ammo = 6;
    shooter.update_with_context(
        &visible_player,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&[]),
        None,
        0.0,
        WeaponGrip::None,
        false,
        DT_60HZ,
    );
    assert_eq!(shooter.state, EdbState::Shoot);
    assert_eq!(shooter.sub_state, 4);
    assert_eq!(
        shooter.timer_ticks, 300.0,
        "Phase 2 consecutive shot must enter 300-tick sub 4 hold"
    );
}

#[test]
fn sh2_416_mary_sway_lcg_hover_envelope_gate_and_bgm_flag_531() {
    // 1. Exact ANSI-LCG `sh_sway1f` golden vector matching `sh2pc.exe` `0x00448770`.
    let mut seed = 0x1234_5678u32;
    let mut ref_seed = seed;
    let s1 = sh_rand_step(&mut ref_seed);
    let s2 = sh_rand_step(&mut ref_seed);
    let mut expected_amp = -250.0_f32;
    if (s1 & 0x1000) != 0 {
        expected_amp = 250.0;
    }
    let u = (s2 as f32) * 4.656_613e-10;
    let expected = (((1.1_f32 * 0.1_f32) / (u + 0.1_f32)) - 0.1_f32) * expected_amp;
    let got = sh_sway1f(&mut seed, -250.0, 0.1);
    assert_eq!(seed, ref_seed);
    assert!(
        (got - expected).abs() < 1e-4,
        "sh_sway1f mismatch: {got} vs {expected}"
    );

    // 2. 60-second `hover_mode == 0` (`BosState::Approach`) sway envelope strictly within
    // +/-250 mm of `-17500 mm` at both 30 Hz and 60 Hz (with non-zero live sway motion).
    for (dt, ticks) in [(DT_30HZ, 1800usize), (DT_60HZ, 3600usize)] {
        let mut mary = MaryBossController::new(
            1,
            Vec3::new(57_000.0, BOS_HOVER_CENTER_Y_MM, 57_000.0),
            0.0,
            false,
            DifficultyLevel::Normal,
        );
        // Keep `moth_swarm_active = true` so Mary remains in `Approach` (`hover_mode == 0`)
        // instead of entering `Generate` (`hover_mode == 1`), exercising `sh_sway1f` continuously.
        mary.moth_swarm_active = true;
        let far_player =
            PerceivableTarget::new(Vec3::new(57_000.0, -16_005.0, 62_000.0), 0.0, true, false);
        let mut rng = 0x1999_0901u32;
        let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
        for _ in 0..ticks {
            let sway = sh_sway1f(&mut rng, -250.0, 0.1);
            mary.update_with_leader_and_melee(
                &far_player,
                false,
                sway,
                None,
                false,
                DifficultyLevel::Normal,
                dt,
            );
            assert_eq!(mary.hover_mode, 0, "expected hover_mode == 0 sway test");
            min_y = min_y.min(mary.position.y);
            max_y = max_y.max(mary.position.y);
            assert!(
                (mary.position.y - BOS_HOVER_CENTER_Y_MM).abs() < 250.0,
                "dt={dt}: Mary drifted outside ±250mm hover envelope: y={}",
                mary.position.y
            );
        }
        assert!(
            max_y - min_y > 10.0,
            "dt={dt}: expected live sh_sway1f hover motion, got y=[{min_y}, {max_y}]"
        );
    }

    // 3. Exact `FUN_004b4940` descent gate + `FUN_004b4790` Beginner/Easy mercy guard.
    let mut mary = MaryBossController::new(
        1,
        Vec3::new(0.0, -17_500.0, 0.0),
        0.0,
        false,
        DifficultyLevel::Normal,
    );
    let mid_player = PerceivableTarget::new(Vec3::new(0.0, -16_005.0, 650.0), 0.0, true, false);
    mary.update_with_leader_and_melee(
        &mid_player,
        false,
        0.0,
        None,
        false,
        DifficultyLevel::Normal,
        DT_60HZ,
    );
    assert!(
        mary.vel_y_hover < 100.0,
        "650mm non-melee must NOT trigger vel_y_hover=500"
    );

    mary.position = Vec3::new(0.0, -17_500.0, 0.0);
    mary.vel_y_hover = 0.0;
    mary.state = BosState::Approach;
    mary.update_with_leader_and_melee(
        &mid_player,
        false,
        0.0,
        None,
        true,
        DifficultyLevel::Normal,
        DT_60HZ,
    );
    assert!(
        mary.vel_y_hover > 400.0,
        "650mm melee swinging MUST trigger FUN_004b4940 vel_y_hover=500"
    );

    let melee_close = PerceivableTarget::new(Vec3::new(0.0, -16_005.0, 500.0), 0.0, true, false);
    let mary_easy = MaryBossController::new(
        2,
        Vec3::new(0.0, -17_500.0, 0.0),
        0.0,
        false,
        DifficultyLevel::Easy,
    );
    assert_eq!(
        mary_easy.can_attack_player_with_guard(&melee_close, DifficultyLevel::Easy, true),
        0
    );
    assert_eq!(
        mary_easy.can_attack_player_with_guard(&melee_close, DifficultyLevel::Normal, true),
        1
    );

    // 4. `ENDINGS_SPECS` + `tick_bespoke` set `flag(531)` (`0x01f7aa20 |= 0x00080000`) for Stages 48..=51.
    for stage in 48u8..=51 {
        let spec = ENDINGS_SPECS
            .iter()
            .find(|s| s.stage == stage && s.prog_no == 1)
            .expect("ending spec exists");
        assert!(
            spec.flags_set.contains(&531),
            "Stage {stage} #1 spec must include flag 531"
        );

        let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
        let scen = &mut sim.scenario;
        scen.prog_runner.start(stage, 1, 505);
        let _ = scen.prog_runner.tick_with_campaign(
            0,
            0,
            DT_60HZ,
            &mut scen.flags,
            &mut scen.puzzle_state,
            &mut scen.inventory_mgr,
            &mut scen.cutaway_overlay,
            scen.riddle_difficulty,
            Some(&scen.playing_info),
            Some(&scen.ending_tracker),
            Some(&mut scen.active_elevator),
        );
        assert!(
            scen.flags.get(531),
            "Stage {stage} #1 bespoke tick must set flag(531)"
        );
    }
}
