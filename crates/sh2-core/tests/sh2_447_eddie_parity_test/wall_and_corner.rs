//! Retail `ps189.cld` `Away` exact 50% endurance boundary (`sh2pc 0x004b1770..0x004b1786`),
//! single-turn corner exit (`SLUS 0x00149970:342-356`), and retail `ps193.cld` `Search` / `Escape`
//! wall-avoidance parity tests.

use crate::{eddie_mut, load_room_world, make_eddie_arena, maybe_write_proof, DT_60HZ};
use glam::Vec3;
use sh2_core::ai::creatures::eddie::{EdbState, EddieController};
use sh2_core::ai::sensory::{AiWallSource, DifficultyLevel, PerceivableTarget};
use sh2_core::combat::attack_list::WeaponGrip;
use std::fmt::Write as _;

#[test]
fn sh2_447_ps189_away_endurance_gate_and_single_turn_corner_exit() {
    let Some(world) = load_room_world("ps189") else {
        return;
    };
    let james = PerceivableTarget::new(Vec3::new(100_173.0, 0.0, -100_014.0), 0.0, true, false);

    // 1. Exact `50%` endurance boundary (`sh2pc 0x004b1770..0x004b1786`):
    //    `endurance == max_endurance * 0.5` MUST NOT enter `Away sub 2` wall-turn (strict `>`),
    //    while `endurance > max_endurance * 0.5` (even by 1 ULP) MUST enter `Away sub 2`.
    let mut eddie_eq = EddieController::new(
        1,
        Vec3::new(98_950.0, 0.0, -98_950.0),
        -std::f32::consts::FRAC_PI_2,
        false,
        DifficultyLevel::Normal,
    );
    eddie_eq.state = EdbState::Away;
    eddie_eq.sub_state = 1;
    eddie_eq.timer_ticks = 120.0;
    // Freeze auto-recovery for this boundary probe so `self.stats.endurance` evaluates `step_away`
    // at bit-exact `max_endurance * 0.5` and `next_up(max_endurance * 0.5)`.
    let half_endurance = eddie_eq.stats.max_endurance * 0.5;
    eddie_eq.stats.endurance_recovery_rate = 0.0;
    eddie_eq.stats.endurance = half_endurance;
    eddie_eq.update_with_context(
        &james,
        DifficultyLevel::Normal,
        AiWallSource::World(&world),
        None,
        0.0,
        WeaponGrip::Handgun,
        false,
        DT_60HZ,
    );
    assert_eq!(eddie_eq.stats.endurance, half_endurance);
    assert_eq!(
        eddie_eq.sub_state, 1,
        "exact endurance == 50% must NOT enter Away sub 2 wall-turn (strict `>` at sh2pc 0x004b1770..0x004b1786)"
    );

    let just_above_half = f32::from_bits(half_endurance.to_bits() + 1);
    assert!(just_above_half > half_endurance);
    eddie_eq.stats.endurance = just_above_half;
    eddie_eq.update_with_context(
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
        eddie_eq.sub_state, 2,
        "endurance strictly > 50% (1 ULP above) MUST enter Away sub 2 wall-turn"
    );

    // Also verify default auto-recovery path (`40%` stays in `sub 1`, `60%` enters `sub 2`).
    let mut eddie_low = EddieController::new(
        2,
        Vec3::new(98_950.0, 0.0, -98_950.0),
        -std::f32::consts::FRAC_PI_2,
        false,
        DifficultyLevel::Normal,
    );
    eddie_low.state = EdbState::Away;
    eddie_low.sub_state = 1;
    eddie_low.timer_ticks = 120.0;
    eddie_low.stats.endurance = eddie_low.stats.max_endurance * 0.4;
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
        "endurance < 50% must NOT enter Away sub 2 wall-turn"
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
    let mut saw_shoot_sfx = false;
    let mut csv = String::from("tick,x,z,yaw_deg,state,sub_state,timer_ticks,shoot_sfx\n");

    for tick in 0..300 {
        arena.pending_enemy_sfx.clear();
        arena.tick_with_collision(false, false, false, Some(&world), DT_60HZ);
        let shoot_hit = arena.pending_enemy_sfx.iter().any(|ev| ev.se_id == 0x4719);
        saw_shoot_sfx |= shoot_hit;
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
            u8::from(shoot_hit)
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
        saw_shoot_sfx,
        "Eddie must re-engage combat (0x4719 gunshot via AllNoThru LOS) after exiting corner"
    );
}

#[test]
fn sh2_447_ps193_search_and_escape_wall_avoidance() {
    let Some(world) = load_room_world("ps193") else {
        return;
    };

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
    let mut saw_step_sfx = false;
    let mut csv = String::from("tick,x,z,yaw_deg,state,sub_state,timer_ticks\n");
    for tick in 0..180 {
        arena.pending_enemy_sfx.clear();
        arena.tick_with_collision(false, false, false, Some(&world), DT_60HZ);
        saw_step_sfx |= arena.pending_enemy_sfx.iter().any(|ev| ev.se_id == 0x4718);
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
    assert!(
        saw_step_sfx,
        "Eddie footsteps (0x4718) must resume once running away from east wall"
    );
}
