//! Deterministic golden-vector tests for SH2-74: Togglable 1:1 PS2 Ending Tracker & live HUD.
//!
//! Verified 1:1 against:
//! - `SLUS_202.28`: `Chacter/player_result.c` (`GameJamesDamagedCountUp` `0x002904e0`,
//!   `GameMariaDamagedCountUp` `0x00290500` cutoff `< 0x24`), `MariaCheckDamage` (`0x002270d0`).
//! - `sh2pc.exe`: `EvProgEndingJudge` (`0x00576490..0x0057672a`), `FUN_00539bb0` (`0x00539bb0`),
//!   `FUN_00539bd0` (`0x00539bd0` cutoff `< 0x2a`).

use sh2_core::ai::maria::{MariaCompanionController, MariaMainState};
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::campaign::{CampaignSaveSnapshot, SAVE_FORMAT_VERSION};
use sh2_core::config::{ActionDifficulty, AppConfig, EndingTrackerMode, RiddleDifficulty};
use sh2_core::endings::{
    build_ending_breakdown, ClearEndKind, EndingPointTracker, EndingPredictionBreakdown,
    MainEndingKind, MaryCorridorMonologueState, PlayingInfo, PredictedEnding,
    FLAG_ANGELAS_KNIFE_EXAMINED, FLAG_BLUE_GEM_HOSPITAL_GARDEN, FLAG_BLUE_GEM_TOLUCA_DOCK,
    FLAG_ENDING_DOG, FLAG_ENDING_UFO, FLAG_HOSPITAL_ROOF_DIARY,
    FLAG_HOSPITAL_S3_MARIA_SECOND_CHECK, FLAG_HOTEL_READING_ROOM_TAPE,
    FLAG_HOTEL_VIDEOTAPE_WATCHED, FLAG_LABYRINTH_MARIA_REVISIT, FLAG_MARIA_REMINDED_ABOUT_MARY,
    FLAG_MARIA_WRONG_DIRECTION, FLAG_MARY_HALLWAY_MONOLOGUE_COMPLETE,
    FLAG_NEELYS_BAR_SECOND_MESSAGE, FLAG_SPAWN_BLUE_GEM, FLAG_SPAWN_DOG_KEY, IN_WATER_START_POINTS,
    ITEM_BLUE_GEM, ITEM_BOOK_CRIMSON_CEREMONY, ITEM_BOOK_LOST_MEMORIES, ITEM_DOG_KEY,
    ITEM_OBSIDIAN_GOBLET, ITEM_WHITE_CHRISM, LEAVE_START_POINTS, MARIA_START_POINTS,
    PC_PLAYER_ATTACK_ID_LIMIT,
};
use sh2_core::events::{ClearData, EventFlags};
use sh2_core::ScenarioKind;

fn assert_breakdown_sums_match_totals(b: &EndingPredictionBreakdown) {
    let sum_l = LEAVE_START_POINTS
        + b.continuous_factors
            .iter()
            .map(|f| f.delta_leave)
            .sum::<i32>()
        + b.discrete_flags.iter().map(|f| f.delta_leave).sum::<i32>()
        + b.seen_bias.bonus_leave;
    let sum_m = MARIA_START_POINTS
        + b.continuous_factors
            .iter()
            .map(|f| f.delta_maria)
            .sum::<i32>()
        + b.discrete_flags.iter().map(|f| f.delta_maria).sum::<i32>()
        + b.seen_bias.bonus_maria;
    let sum_w = IN_WATER_START_POINTS
        + b.continuous_factors
            .iter()
            .map(|f| f.delta_in_water)
            .sum::<i32>()
        + b.discrete_flags
            .iter()
            .map(|f| f.delta_in_water)
            .sum::<i32>()
        + b.seen_bias.bonus_in_water;

    assert_eq!(sum_l, b.leave_points, "Leave factor sum must match total");
    assert_eq!(sum_m, b.maria_points, "Maria factor sum must match total");
    assert_eq!(
        sum_w, b.in_water_points,
        "In Water factor sum must match total"
    );
}

#[test]
fn fresh_save_baseline_matches_ev_prog_ending_judge() {
    let tracker = EndingPointTracker::default();
    let playing = PlayingInfo::default();
    let flags = EventFlags::new();

    let b = build_ending_breakdown(&tracker, &playing, &flags, &[]);
    // Base: L=5, M=3, W=2.
    // Fresh save has bumps=0 (<3 -> +1M) and jms_damage=0 (<=1.0 -> +1M), so M=5.
    // Unseen Leave ties Maria (5 == 5) and wins via 0x0057667f (!seen_leave && leave >= maria).
    assert_eq!(b.leave_points, 5);
    assert_eq!(b.maria_points, 5);
    assert_eq!(b.in_water_points, 2);
    assert_eq!(b.predicted_ending, PredictedEnding::Leave);
    assert_eq!(b.point_winner, MainEndingKind::Leave);
    assert_eq!(b.special.minimal_badge(), None);
    assert_breakdown_sums_match_totals(&b);
}

#[test]
fn continuous_threshold_boundaries_match_sh2pc_strict_inequalities() {
    let flags = EventFlags::new();

    // 1. Low-HP weighted time: > 60.0 (+1W), > 240.0 (+2W)
    for (val, expected_w) in [(60.0, 0), (60.01, 1), (240.0, 1), (240.01, 2)] {
        let t = EndingPointTracker {
            low_hp_weighted_secs: val,
            ..Default::default()
        };
        let b = build_ending_breakdown(&t, &PlayingInfo::default(), &flags, &[]);
        assert_eq!(
            b.continuous_factors[0].delta_in_water, expected_w,
            "low_hp={val}"
        );
        assert_breakdown_sums_match_totals(&b);
    }

    // 2. Overheal ratio sum: > 2.0 (+1L)
    for (val, expected_l) in [(2.0, 0), (2.01, 1)] {
        let t = EndingPointTracker {
            overheal_ratio_sum: val,
            ..Default::default()
        };
        let b = build_ending_breakdown(&t, &PlayingInfo::default(), &flags, &[]);
        assert_eq!(
            b.continuous_factors[1].delta_leave, expected_l,
            "overheal={val}"
        );
        assert_breakdown_sums_match_totals(&b);
    }

    // 3 & 4. Maria close (> 600.0 -> +1M) and far (> 300.0 -> -1M)
    for (close, exp_c, far, exp_f) in [(600.0, 0, 300.0, 0), (600.01, 1, 300.01, -1)] {
        let t = EndingPointTracker {
            maria_close_secs: close,
            maria_far_secs: far,
            ..Default::default()
        };
        let b = build_ending_breakdown(&t, &PlayingInfo::default(), &flags, &[]);
        assert_eq!(b.continuous_factors[2].delta_maria, exp_c);
        assert_eq!(b.continuous_factors[3].delta_maria, exp_f);
        assert_breakdown_sums_match_totals(&b);
    }

    // 5. Maria bumps: < 3 (+1M), 3..=30 (0), > 30 (-1M)
    for (bumps, exp) in [(0, 1), (2, 1), (3, 0), (30, 0), (31, -1)] {
        let t = EndingPointTracker {
            maria_bump_count: bumps,
            ..Default::default()
        };
        let b = build_ending_breakdown(&t, &PlayingInfo::default(), &flags, &[]);
        assert_eq!(b.continuous_factors[4].delta_maria, exp, "bumps={bumps}");
        assert_breakdown_sums_match_totals(&b);
    }

    // 6. Mary photo/letter examines: >= 2 (-1M)
    for (cnt, exp) in [(0, 0), (1, 0), (2, -1)] {
        let t = EndingPointTracker {
            mary_item_examine_count: cnt,
            ..Default::default()
        };
        let b = build_ending_breakdown(&t, &PlayingInfo::default(), &flags, &[]);
        assert_eq!(b.continuous_factors[5].delta_maria, exp, "examines={cnt}");
        assert_breakdown_sums_match_totals(&b);
    }

    // 7. Maria friendly-fire damage: Easy (scale 160 -> 50% = 80) vs Normal (scale 80 -> 50% = 40)
    for (battle_level, ff_dmg, exp) in [
        (1, 0.0, 0),
        (1, 0.1, -1),
        (1, 80.0, -1),
        (1, 80.01, -2),
        (2, 40.0, -1),
        (2, 40.01, -2),
    ] {
        let p = PlayingInfo {
            battle_level,
            mar_damage_by_jms: ff_dmg,
            ..Default::default()
        };
        let b = build_ending_breakdown(&EndingPointTracker::default(), &p, &flags, &[]);
        assert_eq!(
            b.continuous_factors[6].delta_maria, exp,
            "battle={battle_level}, ff={ff_dmg}"
        );
        assert_breakdown_sums_match_totals(&b);
    }

    // 8. Maria enemy damage protection ratio: jms <= 1.0 || (mar_enemy / jms) < 0.03 (+1M)
    for (jms, enemy, exp) in [(0.5, 50.0, 1), (100.0, 2.99, 1), (100.0, 3.0, 0)] {
        let p = PlayingInfo {
            jms_damage_total: jms,
            mar_damage_by_enemy: enemy,
            ..Default::default()
        };
        let b = build_ending_breakdown(&EndingPointTracker::default(), &p, &flags, &[]);
        assert_eq!(
            b.continuous_factors[7].delta_maria, exp,
            "jms={jms}, enemy={enemy}"
        );
        assert_breakdown_sums_match_totals(&b);
    }
}

#[test]
fn all_nine_discrete_story_flags_apply_exact_ev_prog_deltas() {
    let cases = [
        (FLAG_MARIA_WRONG_DIRECTION, (-1, 0, 0)),
        (FLAG_MARIA_REMINDED_ABOUT_MARY, (0, -1, 0)),
        (FLAG_HOSPITAL_ROOF_DIARY, (0, 0, 1)),
        (FLAG_LABYRINTH_MARIA_REVISIT, (0, 1, 0)),
        (FLAG_HOTEL_READING_ROOM_TAPE, (0, 0, 1)),
        (FLAG_NEELYS_BAR_SECOND_MESSAGE, (0, 0, 1)),
        (FLAG_ANGELAS_KNIFE_EXAMINED, (0, 0, 1)),
        (FLAG_HOSPITAL_S3_MARIA_SECOND_CHECK, (0, 1, 0)),
        (FLAG_MARY_HALLWAY_MONOLOGUE_COMPLETE, (1, 0, 1)),
    ];

    let base = build_ending_breakdown(
        &EndingPointTracker::default(),
        &PlayingInfo::default(),
        &EventFlags::new(),
        &[],
    );
    for (flag_id, (dl, dm, dw)) in cases {
        let mut flags = EventFlags::new();
        flags.set(flag_id, true);
        let b = build_ending_breakdown(
            &EndingPointTracker::default(),
            &PlayingInfo::default(),
            &flags,
            &[],
        );
        assert_eq!(b.leave_points - base.leave_points, dl, "flag {flag_id}");
        assert_eq!(b.maria_points - base.maria_points, dm, "flag {flag_id}");
        assert_eq!(
            b.in_water_points - base.in_water_points,
            dw,
            "flag {flag_id}"
        );
        assert_breakdown_sums_match_totals(&b);
    }
}

#[test]
fn all_eight_clear_end_kind_tie_breakers_match_sh2pc_0x00576677() {
    // Construct a state where base scores before seen_bias are L=5, M=5, W=5:
    // Start L=5, M=3 (+1 bump<3, +1 protect = 5), W=2 (+3 from flags 204, 500, 615 = 5).
    let mut flags = EventFlags::new();
    flags.set(FLAG_HOSPITAL_ROOF_DIARY, true);
    flags.set(FLAG_HOTEL_READING_ROOM_TAPE, true);
    flags.set(FLAG_NEELYS_BAR_SECOND_MESSAGE, true);
    let tracker = EndingPointTracker::default();

    // Expected winner for each 3-bit `clear_end_kind` mask (0x01=Leave, 0x02=Maria, 0x04=InWater):
    let expected = [
        (0x00, PredictedEnding::Leave), // none seen -> L=5,M=5,W=5 -> unseen Leave wins
        (0x01, PredictedEnding::Maria), // Leave seen -> L=5,M=6,W=6 -> unseen Maria wins tie
        (0x02, PredictedEnding::Leave), // Maria seen -> L=6,M=5,W=6 -> unseen Leave wins tie
        (0x03, PredictedEnding::InWater), // L+M seen -> L=6,M=6,W=7 -> In Water strict win
        (0x04, PredictedEnding::Leave), // W seen -> L=6,M=6,W=5 -> unseen Leave wins tie
        (0x05, PredictedEnding::Maria), // L+W seen -> L=6,M=7,W=6 -> Maria strict win
        (0x06, PredictedEnding::Leave), // M+W seen -> L=7,M=6,W=6 -> Leave strict win
        (0x07, PredictedEnding::InWater), // all 3 seen -> L=5,M=5,W=5 -> 0x005766c9 checks InWater first!
    ];

    for (mask, exp_winner) in expected {
        let p = PlayingInfo {
            clear_end_kind: ClearEndKind(mask),
            ..Default::default()
        };
        let b = build_ending_breakdown(&tracker, &p, &flags, &[]);
        assert_eq!(
            b.predicted_ending, exp_winner,
            "clear_end_kind=0x{mask:02x} (L={}, M={}, W={})",
            b.leave_points, b.maria_points, b.in_water_points
        );
        assert_eq!(b.seen_bias.all_three_seen, mask == 0x07);
        assert_breakdown_sums_match_totals(&b);
    }
}

#[test]
fn special_endings_rebirth_dog_and_ufo_status_and_overrides() {
    let tracker = EndingPointTracker::default();
    let playing = PlayingInfo::default();
    let mut flags = EventFlags::new();

    // 3 Rebirth items -> not yet overriding
    let three_items = [
        ITEM_WHITE_CHRISM,
        ITEM_BOOK_LOST_MEMORIES,
        ITEM_OBSIDIAN_GOBLET,
    ];
    let b3 = build_ending_breakdown(&tracker, &playing, &flags, &three_items);
    assert_eq!(b3.predicted_ending, PredictedEnding::Leave);
    assert!(!b3.special.rebirth_override_active);
    assert_eq!(b3.special.rebirth_items_owned, 3);
    assert_eq!(b3.special.minimal_badge(), Some("REBIRTH 3/4"));

    // All 4 Rebirth items -> overrides to Rebirth
    let four_items = [
        ITEM_WHITE_CHRISM,
        ITEM_BOOK_LOST_MEMORIES,
        ITEM_OBSIDIAN_GOBLET,
        ITEM_BOOK_CRIMSON_CEREMONY,
    ];
    let b4 = build_ending_breakdown(&tracker, &playing, &flags, &four_items);
    assert_eq!(b4.predicted_ending, PredictedEnding::Rebirth);
    assert!(b4.special.rebirth_override_active);
    assert_eq!(b4.special.minimal_badge(), Some("REBIRTH 4/4"));

    // Dog Key ready (NG+ unlocked + Key held) vs triggered (Flag 622)
    flags.set(FLAG_SPAWN_DOG_KEY, true);
    let b_dog_ready = build_ending_breakdown(&tracker, &playing, &flags, &[ITEM_DOG_KEY]);
    assert!(b_dog_ready.special.has_dog_key && b_dog_ready.special.dog_ngplus_unlocked);
    assert_eq!(b_dog_ready.special.minimal_badge(), Some("DOG READY"));

    flags.set(FLAG_ENDING_DOG, true);
    let b_dog_done = build_ending_breakdown(&tracker, &playing, &flags, &[ITEM_DOG_KEY]);
    assert_eq!(b_dog_done.predicted_ending, PredictedEnding::Dog);

    // UFO Blue Gem progression 0 -> 1 -> 2 -> VCR-blocked -> 3 (triggered)
    let mut ufo_flags = EventFlags::new();
    ufo_flags.set(FLAG_SPAWN_BLUE_GEM, true);
    let u0 = build_ending_breakdown(&tracker, &playing, &ufo_flags, &[ITEM_BLUE_GEM]);
    assert_eq!(u0.special.ufo_stage_progress, 0);
    assert_eq!(u0.special.minimal_badge(), Some("UFO 0/3"));

    ufo_flags.set(FLAG_BLUE_GEM_HOSPITAL_GARDEN, true);
    let u1 = build_ending_breakdown(&tracker, &playing, &ufo_flags, &[ITEM_BLUE_GEM]);
    assert_eq!(u1.special.ufo_stage_progress, 1);
    assert_eq!(u1.special.minimal_badge(), Some("UFO 1/3"));

    ufo_flags.set(FLAG_BLUE_GEM_TOLUCA_DOCK, true);
    let u2 = build_ending_breakdown(&tracker, &playing, &ufo_flags, &[ITEM_BLUE_GEM]);
    assert_eq!(u2.special.ufo_stage_progress, 2);
    assert_eq!(u2.special.minimal_badge(), Some("UFO 2/3"));

    ufo_flags.set(FLAG_HOTEL_VIDEOTAPE_WATCHED, true);
    let u_blocked = build_ending_breakdown(&tracker, &playing, &ufo_flags, &[ITEM_BLUE_GEM]);
    assert!(u_blocked.special.ufo_blocked_by_vcr);

    ufo_flags.set(FLAG_ENDING_UFO, true);
    let u3 = build_ending_breakdown(&tracker, &playing, &ufo_flags, &[ITEM_BLUE_GEM]);
    assert_eq!(u3.special.ufo_stage_progress, 3);
    assert!(!u3.special.ufo_blocked_by_vcr);
    assert_eq!(u3.predicted_ending, PredictedEnding::Ufo);
}

#[test]
fn maria_damage_events_feed_playing_info_with_melee_0_1x_firearm_1x_and_pc_0x2a_cutoff() {
    let mut maria = MariaCompanionController::new(DifficultyLevel::Normal);
    maria.is_present = true;
    let mut playing = PlayingInfo::default();

    // 1. Non-instant-fatal player firearm attacks (`0x03`, `0x07` in `0x01..=0x07`; `0x01`/`0x02`/
    //    `0x04`/`0x06` latch `DAT_01fb0f4c` instant-fatal in `FUN_0052d630:7300-7315`): full 1.0x
    //    damage -> mar_damage_by_jms (`FUN_0052d630` `0x0052d630`: 0.1x only for `7 < id < 0x1f`).
    maria.receive_damage_with_attack_id(10.0, 0x03);
    maria.main_state = MariaMainState::Stand;
    maria.invuln_timer = 0.0;
    maria.receive_damage_with_attack_id(5.0, 0x07);
    maria.main_state = MariaMainState::Stand;
    maria.invuln_timer = 0.0;

    // 2. Player melee attacks (0x08..=0x1e): 0.1x scaling -> mar_damage_by_jms.
    maria.receive_damage_with_attack_id(20.0, 0x08);
    maria.main_state = MariaMainState::Stand;
    maria.invuln_timer = 0.0;
    maria.receive_damage_with_attack_id(30.0, 0x1e);
    maria.main_state = MariaMainState::Stand;
    maria.invuln_timer = 0.0;

    // 3. Enemy attacks (>= 0x2a): full 1.0x damage -> mar_damage_by_enemy (`FUN_00539bd0`).
    maria.receive_damage_with_attack_id(15.0, PC_PLAYER_ATTACK_ID_LIMIT);

    for (atk_id, dmg) in maria.drain_damage_events() {
        playing.record_maria_damage_by_attack(atk_id, dmg);
    }
    // Firearms (10.0 + 5.0 = 15.0) + scaled melee (2.0 + 3.0 = 5.0) = 20.0
    assert!((playing.mar_damage_by_jms - 20.0).abs() < 1e-5);
    assert!((playing.mar_damage_by_enemy - 15.0).abs() < 1e-5);
    // Remaining HP: 80.0 - 20.0 - 15.0 = 45.0
    assert!((maria.health - 45.0).abs() < 1e-5);
    assert!(maria.drain_damage_events().is_empty());
}

#[test]
fn save_snapshot_roundtrip_and_legacy_json_compatibility_preserve_ending_telemetry() {
    let tracker = EndingPointTracker {
        maria_close_secs: 612.5,
        maria_far_secs: 45.0,
        overheal_ratio_sum: 2.4,
        low_hp_weighted_secs: 88.25,
        mary_item_examine_count: 2,
        maria_bump_count: 4,
        angelas_knife_examined: true,
        corridor_monologue: MaryCorridorMonologueState::Completed,
    };

    let snap = CampaignSaveSnapshot {
        scenario: ScenarioKind::LetterFromSilentHeaven,
        stage_id: 44,
        room_id: "hp01".to_string(),
        player_position: [100.0, 0.0, -200.0],
        player_yaw: 0.5,
        action_difficulty: ActionDifficulty::Normal,
        riddle_difficulty: RiddleDifficulty::Normal,
        play_time_secs: 5400.0,
        save_count: 5,
        save_version: SAVE_FORMAT_VERSION,
        save_point_name_id: 10,
        secondary_timer_secs: 0.0,
        player_hp: 75.0,
        player_max_hp: 100.0,
        clear_data: ClearData::default(),
        previous_total_rank: 0,
        spray_pow: 0,
        event_flags_words: Vec::new(),
        inventory_items: Vec::new(),
        thumbnail_rgba: None,
        ending_tracker: tracker.clone(),
        jms_damage_total: 320.0,
        mar_damage_by_enemy: 12.5,
        mar_damage_by_jms: 4.0,
    };

    let json = serde_json::to_string(&snap).expect("serialize");
    let decoded: CampaignSaveSnapshot = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded.ending_tracker, tracker);
    assert_eq!(decoded.jms_damage_total, 320.0);
    assert_eq!(decoded.mar_damage_by_enemy, 12.5);
    assert_eq!(decoded.mar_damage_by_jms, 4.0);

    // Verify backward compatibility: legacy save JSON without SH2-74 fields loads cleanly with defaults.
    let mut legacy_val: serde_json::Value = serde_json::from_str(&json).expect("parse value");
    let obj = legacy_val.as_object_mut().expect("json object");
    obj.remove("ending_tracker");
    obj.remove("jms_damage_total");
    obj.remove("mar_damage_by_enemy");
    obj.remove("mar_damage_by_jms");
    let legacy_decoded: CampaignSaveSnapshot =
        serde_json::from_value(legacy_val).expect("legacy save deserializes");
    assert_eq!(legacy_decoded.ending_tracker, EndingPointTracker::default());
    assert_eq!(legacy_decoded.jms_damage_total, 0.0);
    assert_eq!(legacy_decoded.mar_damage_by_enemy, 0.0);
    assert_eq!(legacy_decoded.mar_damage_by_jms, 0.0);
}

#[test]
fn ending_tracker_option_defaults_off_and_cycles_cleanly() {
    let cfg = AppConfig::default();
    assert_eq!(cfg.debug.ending_tracker_mode, EndingTrackerMode::Off);
    assert_eq!(EndingTrackerMode::Off.next(), EndingTrackerMode::Minimal);
    assert_eq!(
        EndingTrackerMode::Minimal.next(),
        EndingTrackerMode::Detailed
    );
    assert_eq!(EndingTrackerMode::Detailed.next(), EndingTrackerMode::Off);
    assert_eq!(EndingTrackerMode::Off.prev(), EndingTrackerMode::Detailed);
    assert_eq!(
        EndingTrackerMode::Detailed.prev(),
        EndingTrackerMode::Minimal
    );
    assert_eq!(EndingTrackerMode::Minimal.prev(), EndingTrackerMode::Off);
}
