//! All 6 Main Scenario endings + Born From a Wish + 10-Star Ranking + ClearData NG+ carry-over.

use sh2_core::config::{ActionDifficulty, RiddleDifficulty};
use sh2_core::endings::{
    credits_descriptor_for_ending, evaluate_ngplus_secret_spawns, evaluate_star_ranking,
    letter_scroll_total_duration_secs, resolve_spray_power, try_trigger_dog_ending, use_blue_gem,
    BlueGemUseResult, ClearEndKind, EndingEvalFlags, EndingPointTracker, GameEnding,
    MainEndingKind, PlayingInfo, RankingRuleset, UfoSlideShowPlayer, FLAG_SPAWN_BLUE_GEM,
    FLAG_SPAWN_DOG_KEY, ITEM_ANGELAS_KNIFE, ITEM_LETTER_FROM_MARY, ITEM_PHOTO_OF_MARY,
    LETTER_MSG_E_ENTRIES, ROOM_DARK_HOSPITAL_GARDEN, ROOM_HOTEL_312,
    ROOM_HOTEL_3F_OBSERVATION_CORRIDOR, ROOM_TOLUCA_LAKE_DOCK,
};
use sh2_core::events::{ClearData, EventFlags};

use super::report::SaveEndingAuditEntry;

/// Audits all 6 Main endings, BFaW, 10-Star ranking, Hyper Spray tiers, and NG+ ClearData unlocks.
pub fn audit_ending_matrix_and_ngplus() -> Vec<SaveEndingAuditEntry> {
    vec![
        audit_ending_leave(),
        audit_ending_in_water(),
        audit_ending_maria(),
        audit_ending_rebirth(),
        audit_ending_dog(),
        audit_ending_ufo(),
        audit_ten_star_ranking_and_spray(),
        audit_ngplus_and_bfaw_carryover(),
    ]
}

fn verify_credits(ending: GameEnding, notes: &mut Vec<String>) {
    let desc = credits_descriptor_for_ending(ending);
    if desc.ending != ending {
        notes.push(format!("credits descriptor mismatch for {ending:?}"));
    }
}

fn audit_ending_leave() -> SaveEndingAuditEntry {
    let mut notes = Vec::new();
    let mut tracker = EndingPointTracker::default();
    tracker.record_heal(90.0, 50.0, 100.0);
    tracker.record_item_examined(ITEM_LETTER_FROM_MARY);
    tracker.record_item_examined(ITEM_PHOTO_OF_MARY);

    let playing = PlayingInfo::default();
    let flags = EndingEvalFlags {
        mary_corridor_monologue_complete: true,
        ..EndingEvalFlags::default()
    };
    let report = tracker.evaluate(&playing, flags);
    let ok = report.selected_ending == MainEndingKind::Leave;
    if !ok {
        notes.push(format!("expected Leave, got {:?}", report.selected_ending));
    }
    verify_credits(GameEnding::Leave, &mut notes);
    let dur = letter_scroll_total_duration_secs(&LETTER_MSG_E_ENTRIES);
    if !dur.is_finite() || dur <= 0.0 {
        notes.push(format!("invalid Leave letter scroll duration: {dur}"));
    }

    SaveEndingAuditEntry::new(
        "ending_leave",
        "Ending 1: Leave (Evaluator + Credits + Letter Scroll)",
        ok && notes.is_empty(),
        format!(
            "pts L={} M={} W={}",
            report.leave_points, report.maria_points, report.in_water_points
        ),
        notes,
    )
}

fn audit_ending_in_water() -> SaveEndingAuditEntry {
    let mut notes = Vec::new();
    let mut tracker = EndingPointTracker::default();
    tracker.record_item_examined(ITEM_ANGELAS_KNIFE);
    tracker.tick_low_hp(10.0, 100.0, 300.0);

    let playing = PlayingInfo::default();
    let flags = EndingEvalFlags {
        hospital_roof_diary_read: true,
        hotel_reading_room_tape_heard: true,
        neelys_bar_second_message_read: true,
        angelas_knife_examined: true,
        ..EndingEvalFlags::default()
    };
    let report = tracker.evaluate(&playing, flags);
    let ok = report.selected_ending == MainEndingKind::InWater;
    if !ok {
        notes.push(format!(
            "expected InWater, got {:?}",
            report.selected_ending
        ));
    }
    verify_credits(GameEnding::InWater, &mut notes);

    SaveEndingAuditEntry::new(
        "ending_in_water",
        "Ending 2: In Water (Evaluator + Credits)",
        ok && notes.is_empty(),
        format!(
            "pts L={} M={} W={}",
            report.leave_points, report.maria_points, report.in_water_points
        ),
        notes,
    )
}

fn audit_ending_maria() -> SaveEndingAuditEntry {
    let mut notes = Vec::new();
    let mut tracker = EndingPointTracker::default();
    tracker.tick_maria_escort(800.0, false, 600.0);

    let playing = PlayingInfo::default();
    let flags = EndingEvalFlags {
        hospital_s3_maria_second_check: true,
        labyrinth_maria_room_revisited: true,
        maria_wrong_direction: true,
        ..EndingEvalFlags::default()
    };
    let report = tracker.evaluate(&playing, flags);
    let ok = report.selected_ending == MainEndingKind::Maria;
    if !ok {
        notes.push(format!("expected Maria, got {:?}", report.selected_ending));
    }
    verify_credits(GameEnding::Maria, &mut notes);

    SaveEndingAuditEntry::new(
        "ending_maria",
        "Ending 3: Maria (Escort Points + Credits)",
        ok && notes.is_empty(),
        format!(
            "pts L={} M={} W={}",
            report.leave_points, report.maria_points, report.in_water_points
        ),
        notes,
    )
}

fn audit_ending_rebirth() -> SaveEndingAuditEntry {
    let mut notes = Vec::new();
    let tracker = EndingPointTracker::default();
    let playing = PlayingInfo::default();
    let flags = EndingEvalFlags {
        rebirth_ritual_items_count: 4,
        ..EndingEvalFlags::default()
    };
    let report = tracker.evaluate(&playing, flags);
    let ok = report.selected_ending == MainEndingKind::Rebirth;
    if !ok {
        notes.push(format!(
            "expected Rebirth, got {:?}",
            report.selected_ending
        ));
    }
    verify_credits(GameEnding::Rebirth, &mut notes);

    SaveEndingAuditEntry::new(
        "ending_rebirth",
        "Ending 4: Rebirth (4 Ritual Items Override + Credits)",
        ok && notes.is_empty(),
        "4/4 ritual items".to_string(),
        notes,
    )
}

fn audit_ending_dog() -> SaveEndingAuditEntry {
    let mut notes = Vec::new();
    let mut flags = EventFlags::default();
    flags.set(FLAG_SPAWN_DOG_KEY, true);

    let triggered =
        try_trigger_dog_ending(46, ROOM_HOTEL_3F_OBSERVATION_CORRIDOR, true, &mut flags);
    if !triggered {
        notes.push("try_trigger_dog_ending returned false with Dog Key in Hotel 3F".to_string());
    }
    verify_credits(GameEnding::Dog, &mut notes);

    SaveEndingAuditEntry::new(
        "ending_dog",
        "Ending 5: Dog (Observation Room Unlock + Credits)",
        triggered && notes.is_empty(),
        format!("triggered={triggered}"),
        notes,
    )
}

fn audit_ending_ufo() -> SaveEndingAuditEntry {
    let mut notes = Vec::new();
    let mut flags = EventFlags::default();
    flags.set(FLAG_SPAWN_BLUE_GEM, true);

    let r1 = use_blue_gem(22, ROOM_DARK_HOSPITAL_GARDEN, true, &mut flags);
    let r2 = use_blue_gem(38, ROOM_TOLUCA_LAKE_DOCK, true, &mut flags);
    let r3 = use_blue_gem(42, ROOM_HOTEL_312, true, &mut flags);

    let sequence_ok = matches!(r1, BlueGemUseResult::Pulsed(_))
        && matches!(r2, BlueGemUseResult::Pulsed(_))
        && matches!(r3, BlueGemUseResult::TriggeredUfoEnding);
    if !sequence_ok {
        notes.push(format!(
            "Blue Gem 3-location UFO sequence failed: {r1:?}, {r2:?}, {r3:?}"
        ));
    }

    let mut slideshow = UfoSlideShowPlayer::new();
    let mut ticks = 0usize;
    while !slideshow.finished && ticks < 20_000 {
        slideshow.tick(1.0 / 60.0, false);
        ticks += 1;
    }
    if !slideshow.finished {
        notes.push("UfoSlideShowPlayer did not finish within 20,000 ticks".to_string());
    }
    verify_credits(GameEnding::Ufo, &mut notes);

    SaveEndingAuditEntry::new(
        "ending_ufo",
        "Ending 6: UFO (3x Blue Gem + Slideshow + Credits)",
        sequence_ok && slideshow.finished && notes.is_empty(),
        format!("slideshow_ticks={ticks}"),
        notes,
    )
}

fn audit_ten_star_ranking_and_spray() -> SaveEndingAuditEntry {
    let mut notes = Vec::new();
    let p = PlayingInfo {
        battle_level: ActionDifficulty::Hard as u8,
        riddle_level: RiddleDifficulty::Extra as u8,
        time: 2.0 * 3600.0,
        savecount: 1,
        kill_by_shot: 80,
        kill_by_fight: 80,
        boat_clear_time: 55.0,
        jms_damage_total: 50.0,
        item_get: 150,
        hidden_item_get: 0xFF,
        clear_end_kind: ClearEndKind(0x7F),
        ..PlayingInfo::default()
    };

    let rank = evaluate_star_ranking(&p, RankingRuleset::PcDirectorCut);
    let spray_hi = resolve_spray_power(rank.total_points);
    let spray_lo = resolve_spray_power(15);
    if rank.total_points < 95 {
        notes.push(format!(
            "expected >=95 rank for 10-star run, got {}",
            rank.total_points
        ));
    }
    if spray_hi != 2 || spray_lo != -1 {
        notes.push(format!(
            "unexpected spray tiers: hi={spray_hi}, lo={spray_lo} (expected Green=2, Purple=-1)"
        ));
    }

    SaveEndingAuditEntry::new(
        "ending_10star_ranking",
        "10-Star Result Ranking & Hyper Spray Tiers",
        notes.is_empty(),
        format!(
            "rank={} ({} big stars)",
            rank.total_points,
            rank.big_stars()
        ),
        notes,
    )
}

fn audit_ngplus_and_bfaw_carryover() -> SaveEndingAuditEntry {
    let mut notes = Vec::new();
    let clear = ClearData {
        endings_seen: 0x47, // Leave + Maria + InWater + BFaW
        cleared_levels: ClearData::ALL_BASE_RIDDLES_CLEARED | 0x80,
        clear_count: 4,
    };
    let spawns = evaluate_ngplus_secret_spawns(
        ClearEndKind(clear.endings_seen),
        clear.clear_count,
        2,
        clear.cleared_levels,
        true,
    );
    if !(spawns.spawn_chainsaw
        && spawns.spawn_hyper_spray
        && spawns.spawn_blue_gem
        && spawns.spawn_dog_key)
    {
        notes.push(format!("NG+ secret spawns missing: {spawns:?}"));
    }
    if !clear.is_extra_riddle_unlocked() {
        notes.push(
            "ClearData with all difficulties cleared did not unlock Extra Riddle".to_string(),
        );
    }
    verify_credits(GameEnding::BornFromAWish, &mut notes);

    SaveEndingAuditEntry::new(
        "ending_ngplus_bfaw_carryover",
        "ClearData NG+ Secret Spawns & BFaW Carry-Over",
        notes.is_empty(),
        "Chainsaw+Spray+Gem+DogKey+Extra".to_string(),
        notes,
    )
}
