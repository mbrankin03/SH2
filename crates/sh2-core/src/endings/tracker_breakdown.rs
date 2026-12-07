//! Pure, deterministic 1:1 Ending Prediction Breakdown (`SH2-74`).
//!
//! Consumes [`EndingPointTracker`], [`PlayingInfo`], [`EventFlags`], and owned inventory item IDs
//! to produce an inspectable [`EndingPredictionBreakdown`] for the live Ending Tracker HUD overlay
//! (`Minimal` and `Detailed` modes) without duplicating any scoring math from
//! [`EndingPointTracker::evaluate`] (`EvProgEndingJudge`, `sh2pc.exe` `0x00576490..0x0057672a`).
//!
//! # Prototype-vs-Retail Drift Notes (`AGENTS.md` §4 Layer 1)
//! - `GameMariaDamagedCountUp`: `SLUS_202.28` (`0x00290500`) uses player attack ID cutoff `< 0x24`,
//!   whereas retail PC `sh2pc.exe` (`0x00539bd0`) shifts the cutoff by `+6` to `< 0x2a` to account
//!   for Born From a Wish Maria attacks (`25..=30`).
//! - Tie-breaker order when all 3 base endings (`clear_end_kind & 0x07 == 0x07`) have been seen:
//!   `sh2pc.exe` (`0x005766c9..0x00576716`) checks `In Water` first (`>=`), then `Leave` (`>=`),
//!   then `Maria` (`>=`).
//! - Flag `615` = Neely's Bar 2nd visit message in Dark South Vale (`+1` In Water);
//!   Flag `656` = reminded Maria about Mary (`-1` Maria).

use crate::events::EventFlags;

use super::playing_info::{
    ClearEndKind, MainEndingKind, PlayingInfo, FLAG_ANGELAS_KNIFE_EXAMINED, FLAG_ENDING_DOG,
    FLAG_ENDING_UFO, FLAG_HOSPITAL_ROOF_DIARY, FLAG_HOSPITAL_S3_MARIA_SECOND_CHECK,
    FLAG_HOTEL_READING_ROOM_TAPE, FLAG_LABYRINTH_MARIA_REVISIT, FLAG_MARIA_REMINDED_ABOUT_MARY,
    FLAG_MARIA_WRONG_DIRECTION, FLAG_MARY_HALLWAY_MONOLOGUE_COMPLETE,
    FLAG_NEELYS_BAR_SECOND_MESSAGE, LOW_HP_RATIO_THRESHOLD, LOW_HP_WEIGHTED_SECS_TIER_1,
    LOW_HP_WEIGHTED_SECS_TIER_2, MARIA_BUMP_HIGH_THRESHOLD, MARIA_BUMP_LOW_THRESHOLD,
    MARIA_CLOSE_TIME_THRESHOLD_SECS, MARIA_ENEMY_DAMAGE_RATIO_LIMIT, MARIA_FAR_TIME_THRESHOLD_SECS,
    MARIA_HP_SCALE_EASY, MARIA_HP_SCALE_NORMAL_HARD, OVERHEAL_RATIO_THRESHOLD,
};
use super::point_evaluator::{EndingEvalFlags, EndingPointTracker, MaryCorridorMonologueState};
use super::secret_weapons::{FLAG_SPAWN_BLUE_GEM, FLAG_SPAWN_DOG_KEY};
use super::special_endings::{
    count_rebirth_ritual_items, FLAG_BLUE_GEM_HOSPITAL_GARDEN, FLAG_BLUE_GEM_TOLUCA_DOCK,
    FLAG_HOTEL_VIDEOTAPE_WATCHED, ITEM_BLUE_GEM, ITEM_BOOK_CRIMSON_CEREMONY,
    ITEM_BOOK_LOST_MEMORIES, ITEM_DOG_KEY, ITEM_OBSIDIAN_GOBLET, ITEM_WHITE_CHRISM,
};

/// Predicted main-scenario ending across all 6 James endings (`Leave`, `Maria`, `In Water`,
/// `Rebirth`, `Dog`, `UFO`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PredictedEnding {
    /// *Leave* (`Recovery`, `Flag 618`).
    Leave,
    /// *Maria* (`Flag 619`).
    Maria,
    /// *In Water* (`Suicide`, `Flag 620`).
    InWater,
    /// *Rebirth* (`Flag 621`, all 4 ceremonial items `74..=77` held).
    Rebirth,
    /// *Dog* (`Flag 622`, triggered in Lakeview Hotel 3F Observation Room with `Dog key` `25`).
    Dog,
    /// *UFO* (`Flag 727`, triggered in Room 312 pre-VCR with `Blue Gem` `78`).
    Ufo,
}

impl PredictedEnding {
    /// Converts a [`MainEndingKind`] from `EvProgEndingJudge` into a [`PredictedEnding`].
    #[must_use]
    pub const fn from_main(kind: MainEndingKind) -> Self {
        match kind {
            MainEndingKind::Leave => Self::Leave,
            MainEndingKind::Maria => Self::Maria,
            MainEndingKind::InWater => Self::InWater,
            MainEndingKind::Rebirth => Self::Rebirth,
        }
    }

    /// Display name for the HUD overlay.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Leave => "LEAVE",
            Self::Maria => "MARIA",
            Self::InWater => "IN WATER",
            Self::Rebirth => "REBIRTH",
            Self::Dog => "DOG",
            Self::Ufo => "UFO",
        }
    }
}

/// One of the 8 continuous ending-point accumulators evaluated by `EvProgEndingJudge` (`0x00576490`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContinuousFactorEntry {
    /// Short HUD label for this continuous counter.
    pub label: &'static str,
    /// Current live counter value.
    pub current_value: f32,
    /// Next active threshold (or primary threshold) for visual progress bars.
    pub next_threshold: f32,
    /// Unit suffix (`"s"`, `"x"`, `""`, `"hp"`, `"%"`).
    pub unit: &'static str,
    /// Clamped `[0.0, 1.0]` fill ratio for progress bar rendering.
    pub progress_ratio: f32,
    /// Currently active *Leave* point contribution from this counter.
    pub delta_leave: i32,
    /// Currently active *Maria* point contribution from this counter.
    pub delta_maria: i32,
    /// Currently active *In Water* point contribution from this counter.
    pub delta_in_water: i32,
    /// Short threshold rule summary (e.g. `">60s/+1W >240s/+2W"`).
    pub rule_summary: &'static str,
}

/// One of the 9 discrete story flags evaluated by `EvProgEndingJudge` (`0x005764c9..0x00576530`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiscreteFlagEntry {
    /// Authentic retail `EventFlags` bit index.
    pub flag_id: usize,
    /// Short HUD description.
    pub label: &'static str,
    /// Whether this flag is currently set (or satisfied by live tracker state).
    pub active: bool,
    /// Active *Leave* point delta (`0` when inactive).
    pub delta_leave: i32,
    /// Active *Maria* point delta (`0` when inactive).
    pub delta_maria: i32,
    /// Active *In Water* point delta (`0` when inactive).
    pub delta_in_water: i32,
    /// Short effect badge (e.g. `"+1 W"`, `"-1 M"`, `"+1 L/+1 W"`).
    pub effect_tag: &'static str,
}

/// Seen-ending tie-breaker bias computed from `playing.clear_end_kind` (`0x005765a0..0x005765d8`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeenEndingBias {
    /// `ClearEndKind::LEAVE` (`0x01`) previously cleared.
    pub seen_leave: bool,
    /// `ClearEndKind::MARIA` (`0x02`) previously cleared.
    pub seen_maria: bool,
    /// `ClearEndKind::IN_WATER` (`0x04`) previously cleared.
    pub seen_in_water: bool,
    /// Point bonus added to *Leave* (`0..=2`) from unseen-ending bias.
    pub bonus_leave: i32,
    /// Point bonus added to *Maria* (`0..=2`) from unseen-ending bias.
    pub bonus_maria: i32,
    /// Point bonus added to *In Water* (`0..=2`) from unseen-ending bias.
    pub bonus_in_water: i32,
    /// `true` when all 3 base endings have been cleared (`0x07`: `In Water >= Leave >= Maria` tie order).
    pub all_three_seen: bool,
}

/// Status of the 3 special endings (*Rebirth*, *Dog*, *UFO*) from `EventFlags` and inventory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpecialEndingStatus {
    /// Count of owned Rebirth ceremonial items (`0..=4`: `76, 74, 77, 75`).
    pub rebirth_items_owned: u8,
    /// Individual ownership flags `[White Chrism (76), Lost Memories (74), Obsidian Goblet (77), Crimson Ceremony (75)]`.
    pub rebirth_item_flags: [bool; 4],
    /// `true` when all 4 Rebirth ceremonial items are held (overrides point-based winner).
    pub rebirth_override_active: bool,
    /// `true` when NG+ Dog Key spawn flag (`FLAG_SPAWN_DOG_KEY`) is active.
    pub dog_ngplus_unlocked: bool,
    /// `true` when `Dog key` (`Item 25`) is in inventory.
    pub has_dog_key: bool,
    /// `true` when `FLAG_ENDING_DOG` (`Flag 622`) has been triggered.
    pub dog_ending_triggered: bool,
    /// `true` when NG+ Blue Gem spawn flag (`FLAG_SPAWN_BLUE_GEM`) is active.
    pub ufo_ngplus_unlocked: bool,
    /// `true` when `Blue Gem` (`Item 78`) is in inventory.
    pub has_blue_gem: bool,
    /// Blue Gem UFO sequence progress (`0..=3`: 1 = Garden `725`, 2 = Toluca Dock `726`, 3 = Room 312 `727`).
    pub ufo_stage_progress: u8,
    /// `true` when Hotel Room 312 videotape (`Flag 476`) was watched before triggering UFO.
    pub ufo_blocked_by_vcr: bool,
    /// `true` when `FLAG_ENDING_UFO` (`Flag 727`) has been triggered.
    pub ufo_ending_triggered: bool,
}

impl SpecialEndingStatus {
    /// Optional concise badge string for the `Minimal` HUD corner overlay when a special ending
    /// route is actively armed or progressing.
    #[must_use]
    pub const fn minimal_badge(&self) -> Option<&'static str> {
        if self.dog_ending_triggered {
            Some("DOG")
        } else if self.ufo_ending_triggered {
            Some("UFO")
        } else if self.rebirth_override_active {
            Some("REBIRTH 4/4")
        } else if self.has_dog_key && self.dog_ngplus_unlocked {
            Some("DOG READY")
        } else if self.has_blue_gem && self.ufo_ngplus_unlocked && !self.ufo_blocked_by_vcr {
            match self.ufo_stage_progress {
                2 => Some("UFO 2/3"),
                1 => Some("UFO 1/3"),
                _ => Some("UFO 0/3"),
            }
        } else if self.rebirth_items_owned > 0 {
            match self.rebirth_items_owned {
                3 => Some("REBIRTH 3/4"),
                2 => Some("REBIRTH 2/4"),
                _ => Some("REBIRTH 1/4"),
            }
        } else {
            None
        }
    }
}

/// Complete live ending-prediction breakdown for the HUD overlay (`SH2-74`).
#[derive(Debug, Clone, PartialEq)]
pub struct EndingPredictionBreakdown {
    /// Predicted ending across all 6 main-scenario endings.
    pub predicted_ending: PredictedEnding,
    /// Underlying `EvProgEndingJudge` (`0x00576490`) main-ending outcome (`Leave`/`Maria`/`InWater`/`Rebirth`).
    pub point_winner: MainEndingKind,
    /// Live *Leave* point total (`%edi`).
    pub leave_points: i32,
    /// Live *Maria* point total (`%ecx`).
    pub maria_points: i32,
    /// Live *In Water* point total (`%esi`).
    pub in_water_points: i32,
    /// All 8 continuous counters with current value, next threshold, and active deltas.
    pub continuous_factors: [ContinuousFactorEntry; 8],
    /// All 9 discrete story flags with active state and point deltas.
    pub discrete_flags: [DiscreteFlagEntry; 9],
    /// Seen-ending tie-breaker biases from `playing.clear_end_kind`.
    pub seen_bias: SeenEndingBias,
    /// Special ending (*Rebirth*, *Dog*, *UFO*) item and flag progress.
    pub special: SpecialEndingStatus,
}

/// Builds a complete 1:1 [`EndingPredictionBreakdown`] by delegating final scoring and winner
/// selection directly to [`EndingPointTracker::evaluate`] (`sh2pc.exe` `0x00576490..0x0057672a`).
#[must_use]
pub fn build_ending_breakdown(
    tracker: &EndingPointTracker,
    playing: &PlayingInfo,
    flags: &EventFlags,
    owned_item_ids: &[u8],
) -> EndingPredictionBreakdown {
    let rebirth_items_owned = count_rebirth_ritual_items(owned_item_ids);
    let eval_flags = EndingEvalFlags::from_event_flags(flags, rebirth_items_owned);
    let report = tracker.evaluate(playing, eval_flags);

    let knife_examined = eval_flags.angelas_knife_examined || tracker.angelas_knife_examined;
    let monologue_complete = eval_flags.mary_corridor_monologue_complete
        || tracker.corridor_monologue == MaryCorridorMonologueState::Completed;

    let discrete_flags = build_discrete_flags(&eval_flags, knife_examined, monologue_complete);

    let continuous_factors = build_continuous_factors(tracker, playing);
    let seen_bias = build_seen_bias(playing.clear_end_kind);
    let special = build_special_status(flags, owned_item_ids, rebirth_items_owned);

    let predicted_ending = if special.dog_ending_triggered {
        PredictedEnding::Dog
    } else if special.ufo_ending_triggered {
        PredictedEnding::Ufo
    } else {
        PredictedEnding::from_main(report.selected_ending)
    };

    EndingPredictionBreakdown {
        predicted_ending,
        point_winner: report.selected_ending,
        leave_points: report.leave_points,
        maria_points: report.maria_points,
        in_water_points: report.in_water_points,
        continuous_factors,
        discrete_flags,
        seen_bias,
        special,
    }
}

fn build_discrete_flags(
    ef: &EndingEvalFlags,
    knife_examined: bool,
    monologue_complete: bool,
) -> [DiscreteFlagEntry; 9] {
    let specs: [(usize, &'static str, bool, i32, i32, i32, &'static str); 9] = [
        (
            FLAG_MARIA_WRONG_DIRECTION,
            "Wrong Direction",
            ef.maria_wrong_direction,
            -1,
            0,
            0,
            "-1 L",
        ),
        (
            FLAG_MARIA_REMINDED_ABOUT_MARY,
            "Remind of Mary",
            ef.maria_reminded_about_mary,
            0,
            -1,
            0,
            "-1 M",
        ),
        (
            FLAG_HOSPITAL_ROOF_DIARY,
            "Roof Diary",
            ef.hospital_roof_diary_read,
            0,
            0,
            1,
            "+1 W",
        ),
        (
            FLAG_LABYRINTH_MARIA_REVISIT,
            "Labyrinth Room",
            ef.labyrinth_maria_room_revisited,
            0,
            1,
            0,
            "+1 M",
        ),
        (
            FLAG_HOTEL_READING_ROOM_TAPE,
            "Hotel 2F Tape",
            ef.hotel_reading_room_tape_heard,
            0,
            0,
            1,
            "+1 W",
        ),
        (
            FLAG_NEELYS_BAR_SECOND_MESSAGE,
            "Neely's Bar 2nd",
            ef.neelys_bar_second_message_read,
            0,
            0,
            1,
            "+1 W",
        ),
        (
            FLAG_ANGELAS_KNIFE_EXAMINED,
            "Angela's Knife",
            knife_examined,
            0,
            0,
            1,
            "+1 W",
        ),
        (
            FLAG_HOSPITAL_S3_MARIA_SECOND_CHECK,
            "Hosp S3 Check",
            ef.hospital_s3_maria_second_check,
            0,
            1,
            0,
            "+1 M",
        ),
        (
            FLAG_MARY_HALLWAY_MONOLOGUE_COMPLETE,
            "Hall Monologue",
            monologue_complete,
            1,
            0,
            1,
            "+1L/+1W",
        ),
    ];
    specs.map(
        |(flag_id, label, active, l, m, w, effect_tag)| DiscreteFlagEntry {
            flag_id,
            label,
            active,
            delta_leave: if active { l } else { 0 },
            delta_maria: if active { m } else { 0 },
            delta_in_water: if active { w } else { 0 },
            effect_tag,
        },
    )
}

fn build_continuous_factors(
    tracker: &EndingPointTracker,
    playing: &PlayingInfo,
) -> [ContinuousFactorEntry; 8] {
    // 1. Low-HP Weighted Time (`0x01f7add8`, `> 60.0` +1W, `> 240.0` +1W)
    let low_hp_w = i32::from(tracker.low_hp_weighted_secs > LOW_HP_WEIGHTED_SECS_TIER_1)
        + i32::from(tracker.low_hp_weighted_secs > LOW_HP_WEIGHTED_SECS_TIER_2);
    let low_hp_next = if tracker.low_hp_weighted_secs <= LOW_HP_WEIGHTED_SECS_TIER_1 {
        LOW_HP_WEIGHTED_SECS_TIER_1
    } else {
        LOW_HP_WEIGHTED_SECS_TIER_2
    };

    // 2. Overheal Ratio Sum (`0x01f7add4`, `> 2.0` +1L)
    let overheal_l = i32::from(tracker.overheal_ratio_sum > OVERHEAL_RATIO_THRESHOLD);

    // 3. Maria Close Escort (`0x01f7adcc`, `> 600.0` +1M)
    let close_m = i32::from(tracker.maria_close_secs > MARIA_CLOSE_TIME_THRESHOLD_SECS);

    // 4. Maria Far Escort (`0x01f7add0`, `> 300.0` -1M)
    let far_m = -i32::from(tracker.maria_far_secs > MARIA_FAR_TIME_THRESHOLD_SECS);

    // 5. Maria Bump Count (`0x01f7ae7b`, `< 3` +1M, `> 30` -1M)
    let bump_m = i32::from(tracker.maria_bump_count < MARIA_BUMP_LOW_THRESHOLD)
        - i32::from(tracker.maria_bump_count > MARIA_BUMP_HIGH_THRESHOLD);
    let bump_next = if tracker.maria_bump_count < MARIA_BUMP_LOW_THRESHOLD {
        f32::from(MARIA_BUMP_LOW_THRESHOLD)
    } else {
        f32::from(MARIA_BUMP_HIGH_THRESHOLD)
    };

    // 6. Mary Photo/Letter Examines (`0x01f7ae7a`, `>= 2` -1M)
    let examine_m = -i32::from(tracker.mary_item_examine_count >= 2);

    // 7. Maria Friendly-Fire Damage (`0x01dbbfb0`, `> 0` -1M, `> 0.5 * scale` -1M)
    let maria_hp_scale = if playing.battle_level <= 1 {
        MARIA_HP_SCALE_EASY
    } else {
        MARIA_HP_SCALE_NORMAL_HARD
    };
    let ff_tier2 = LOW_HP_RATIO_THRESHOLD * maria_hp_scale;
    let ff_m = -i32::from(playing.mar_damage_by_jms > 0.0)
        - i32::from(playing.mar_damage_by_jms > ff_tier2);

    // 8. Maria Enemy Damage / James Damage Ratio (`0x01dbbfac / 0x01dbbfa8`, `jms <= 1 || < 0.03` +1M)
    let enemy_dmg_ratio = if playing.jms_damage_total <= 1.0 {
        0.0
    } else {
        playing.mar_damage_by_enemy / playing.jms_damage_total
    };
    let protect_m = i32::from(
        playing.jms_damage_total <= 1.0 || enemy_dmg_ratio < MARIA_ENEMY_DAMAGE_RATIO_LIMIT,
    );

    [
        ContinuousFactorEntry {
            label: "Low-HP Time",
            current_value: tracker.low_hp_weighted_secs,
            next_threshold: low_hp_next,
            unit: "s",
            progress_ratio: (tracker.low_hp_weighted_secs / low_hp_next).clamp(0.0, 1.0),
            delta_leave: 0,
            delta_maria: 0,
            delta_in_water: low_hp_w,
            rule_summary: ">60s/+1W >240s/+2W",
        },
        ContinuousFactorEntry {
            label: "Overheal Sum",
            current_value: tracker.overheal_ratio_sum,
            next_threshold: OVERHEAL_RATIO_THRESHOLD,
            unit: "x",
            progress_ratio: (tracker.overheal_ratio_sum / OVERHEAL_RATIO_THRESHOLD).clamp(0.0, 1.0),
            delta_leave: overheal_l,
            delta_maria: 0,
            delta_in_water: 0,
            rule_summary: ">2.0/+1L",
        },
        ContinuousFactorEntry {
            label: "Maria Close",
            current_value: tracker.maria_close_secs,
            next_threshold: MARIA_CLOSE_TIME_THRESHOLD_SECS,
            unit: "s",
            progress_ratio: (tracker.maria_close_secs / MARIA_CLOSE_TIME_THRESHOLD_SECS)
                .clamp(0.0, 1.0),
            delta_leave: 0,
            delta_maria: close_m,
            delta_in_water: 0,
            rule_summary: ">600s/+1M",
        },
        ContinuousFactorEntry {
            label: "Maria Far",
            current_value: tracker.maria_far_secs,
            next_threshold: MARIA_FAR_TIME_THRESHOLD_SECS,
            unit: "s",
            progress_ratio: (tracker.maria_far_secs / MARIA_FAR_TIME_THRESHOLD_SECS)
                .clamp(0.0, 1.0),
            delta_leave: 0,
            delta_maria: far_m,
            delta_in_water: 0,
            rule_summary: ">300s/-1M",
        },
        ContinuousFactorEntry {
            label: "Maria Bumps",
            current_value: f32::from(tracker.maria_bump_count),
            next_threshold: bump_next,
            unit: "",
            progress_ratio: (f32::from(tracker.maria_bump_count) / bump_next).clamp(0.0, 1.0),
            delta_leave: 0,
            delta_maria: bump_m,
            delta_in_water: 0,
            rule_summary: "<3/+1M >30/-1M",
        },
        ContinuousFactorEntry {
            label: "Mary Examines",
            current_value: f32::from(tracker.mary_item_examine_count),
            next_threshold: 2.0,
            unit: "",
            progress_ratio: (f32::from(tracker.mary_item_examine_count) / 2.0).clamp(0.0, 1.0),
            delta_leave: 0,
            delta_maria: examine_m,
            delta_in_water: 0,
            rule_summary: ">=2/-1M",
        },
        ContinuousFactorEntry {
            label: "Maria FF Dmg",
            current_value: playing.mar_damage_by_jms,
            next_threshold: ff_tier2,
            unit: "hp",
            progress_ratio: (playing.mar_damage_by_jms / ff_tier2.max(1.0)).clamp(0.0, 1.0),
            delta_leave: 0,
            delta_maria: ff_m,
            delta_in_water: 0,
            rule_summary: ">0/-1M >50%/-2M",
        },
        ContinuousFactorEntry {
            label: "Maria Dmg Ratio",
            current_value: enemy_dmg_ratio * 100.0,
            next_threshold: MARIA_ENEMY_DAMAGE_RATIO_LIMIT * 100.0,
            unit: "%",
            progress_ratio: (enemy_dmg_ratio / MARIA_ENEMY_DAMAGE_RATIO_LIMIT).clamp(0.0, 1.0),
            delta_leave: 0,
            delta_maria: protect_m,
            delta_in_water: 0,
            rule_summary: "<3%/+1M",
        },
    ]
}

fn build_seen_bias(seen: ClearEndKind) -> SeenEndingBias {
    let seen_leave = seen.contains(ClearEndKind::LEAVE);
    let seen_maria = seen.contains(ClearEndKind::MARIA);
    let seen_in_water = seen.contains(ClearEndKind::IN_WATER);

    let mut bonus_leave = 0;
    let mut bonus_maria = 0;
    let mut bonus_in_water = 0;

    if seen_leave {
        if !seen_maria {
            bonus_maria += 1;
        }
        if !seen_in_water {
            bonus_in_water += 1;
        }
    }
    if seen_maria {
        if !seen_leave {
            bonus_leave += 1;
        }
        if !seen_in_water {
            bonus_in_water += 1;
        }
    }
    if seen_in_water {
        if !seen_leave {
            bonus_leave += 1;
        }
        if !seen_maria {
            bonus_maria += 1;
        }
    }

    SeenEndingBias {
        seen_leave,
        seen_maria,
        seen_in_water,
        bonus_leave,
        bonus_maria,
        bonus_in_water,
        all_three_seen: seen_leave && seen_maria && seen_in_water,
    }
}

fn build_special_status(
    flags: &EventFlags,
    owned_item_ids: &[u8],
    rebirth_items_owned: u8,
) -> SpecialEndingStatus {
    let rebirth_item_flags = [
        owned_item_ids.contains(&ITEM_WHITE_CHRISM),
        owned_item_ids.contains(&ITEM_BOOK_LOST_MEMORIES),
        owned_item_ids.contains(&ITEM_OBSIDIAN_GOBLET),
        owned_item_ids.contains(&ITEM_BOOK_CRIMSON_CEREMONY),
    ];
    let dog_ending_triggered = flags.get(FLAG_ENDING_DOG);
    let ufo_ending_triggered = flags.get(FLAG_ENDING_UFO);
    let ufo_stage_progress = if ufo_ending_triggered {
        3
    } else if flags.get(FLAG_BLUE_GEM_TOLUCA_DOCK) {
        2
    } else if flags.get(FLAG_BLUE_GEM_HOSPITAL_GARDEN) {
        1
    } else {
        0
    };
    let ufo_blocked_by_vcr = flags.get(FLAG_HOTEL_VIDEOTAPE_WATCHED) && !ufo_ending_triggered;

    SpecialEndingStatus {
        rebirth_items_owned,
        rebirth_item_flags,
        rebirth_override_active: rebirth_items_owned >= 4,
        dog_ngplus_unlocked: flags.get(FLAG_SPAWN_DOG_KEY),
        has_dog_key: owned_item_ids.contains(&ITEM_DOG_KEY),
        dog_ending_triggered,
        ufo_ngplus_unlocked: flags.get(FLAG_SPAWN_BLUE_GEM),
        has_blue_gem: owned_item_ids.contains(&ITEM_BLUE_GEM),
        ufo_stage_progress,
        ufo_blocked_by_vcr,
        ufo_ending_triggered,
    }
}
