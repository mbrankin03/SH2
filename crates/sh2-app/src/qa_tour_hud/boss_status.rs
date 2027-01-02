//! Boss Tour 1 Hz status readout, `[Insert]` survival-timer fast-forward, and `[Home]` real
//! instant defeat / phase-transition trigger across all 7 Boss Tour stops (`SH2-451`).

use sh2_core::ai::creatures::abstract_daddy::PapState;
use sh2_core::ai::creatures::eddie::EdbState;
use sh2_core::ai::creatures::flesh_lips::IkeState;
use sh2_core::ai::creatures::mary::BosState;
use sh2_core::ai::creatures::pyramid_head::RedState;
use sh2_core::ai::creatures::twin_pyramid_head::OniState;
use sh2_core::ai::enemy_actor::EnemyActor;
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::ai::{ActiveEnemy, AiSubsystem};
use sh2_core::combat::attack_list::ATK_HUNTING_RIFLE;
use sh2_core::scenario::ScenarioState;
use sh2_debug::{QaTourPlaylistKind, QaTourSession};

/// QA Boss Tour (`native-upgrade`) `[Insert]` fast-forward target for the Pyramid Head stairwell
/// timer (`ap88`, `enREDCtrlAutomatic` `SLUS_202.28` `0x0015d6d0`): `math-derived` `3.0 s * 60 Hz`
/// (`180.0` ticks).
pub(crate) const PH_FAST_FORWARD_TICKS: f32 = 180.0;
/// QA Boss Tour (`native-upgrade`) `[Insert]` fast-forward target for the Twin Pyramid Head
/// survival timer (`ru25`, `enONICtrlSub` `SLUS_202.28` `0x0015b580`): `3.0 s`.
pub(crate) const TWIN_PH_FAST_FORWARD_SEC: f32 = 3.0;

/// Computes the live ASCII boss status HUD line for every stop in [`QaTourPlaylistKind::Bosses`].
///
/// Returns `None` for non-Boss playlists so other tours remain a compact 2-line overlay.
#[must_use]
pub(crate) fn compute_boss_tour_status_line(
    session: &QaTourSession,
    scenario: &ScenarioState,
    ai: &AiSubsystem,
) -> Option<String> {
    if session.playlist != QaTourPlaylistKind::Bosses {
        return None;
    }
    match session.current().id {
        "boss-ph-stairwell" => Some(format_ph_stairwell_status(scenario, ai)),
        "boss-flesh-lips" => Some(format_flesh_lips_status(scenario, ai)),
        "boss-abstract-daddy" => Some(format_abstract_daddy_status(scenario, ai)),
        "boss-eddie-1" => Some(format_eddie_phase1_status(scenario, ai)),
        "boss-eddie-2" => Some(format_eddie_phase2_status(scenario, ai)),
        "boss-twin-ph" => Some(format_twin_ph_status(scenario, ai)),
        "boss-mary-maria" => Some(format_mary_status(scenario, ai)),
        _ => None,
    }
}

/// Formats the Pyramid Head stairwell (`ap88`) countdown and retreat/drain lifecycle status.
///
/// Phase order matches `enREDCtrlAutomatic` (`SLUS_202.28` `0x0015d6d0`), `enREDCtrlBattleEnd`
/// (`0x0015eeb0`: `z < -99400.0`, `flag(144)` siren), and `HH_Class_Water_30` (`0x00267940`:
/// `flag(147)` draining -> `flag(148)` cleared).
fn format_ph_stairwell_status(scenario: &ScenarioState, ai: &AiSubsystem) -> String {
    let ph = ai.enemies.iter().find_map(|e| match &e.controller {
        ActiveEnemy::PyramidHead(p) => Some(p),
        _ => None,
    });
    if scenario.has_flag(148) || ph.is_some_and(|p| p.battle_end_complete) {
        return "BOSS CLEARED".to_string();
    }
    if scenario.has_flag(147) {
        return "DRAINING STAIRWELL WATER".to_string();
    }
    let Some(p) = ph else {
        return "PH TIMER: --:-- | HP: 0/0".to_string();
    };
    if p.state == RedState::Leave {
        // `enREDCtrlBattleEnd` case 0 (`SLUS_202.28` `0x0015eeb0:921`) sets `flag(144)` (air-raid
        // siren SE `0x2716`) immediately upon entering `Leave` (`sub_state 0 -> 1`).
        return if p.sub_state >= 4 {
            "PH RETREATING (SIREN ACTIVE)".to_string()
        } else {
            "PH SIREN ACTIVE - STEP BACK (z < -99.4m)".to_string()
        };
    }
    let secs = (p.stairwell_timer_ticks / 60.0).max(0.0).ceil() as u32;
    let cur_hp = p.stats.health.max(0.0).round() as u32;
    let max_hp = p.stats.max_health.max(0.0).round() as u32;
    format!(
        "PH TIMER: {:02}:{:02} | HP: {cur_hp}/{max_hp} ([Insert] 3s | [Home] Defeat)",
        secs / 60,
        secs % 60
    )
}

/// Formats the Brookhaven Otherworld Flesh Lips (`hp37`) live HP & handoff status.
///
/// Matches `enIKECtrlDead` (`SLUS_202.28` `0x001528d0` / `sh2pc.exe` `0x004b9df0`: last Flesh
/// Lips sets `flag(210)` -> Stage 22 `prog[3]` `demo 42` -> `prog[4]` `demo 43` -> `flag(214)`).
fn format_flesh_lips_status(scenario: &ScenarioState, ai: &AiSubsystem) -> String {
    if scenario.has_flag(214) || scenario.has_flag(212) {
        if scenario.current_room.eq_ignore_ascii_case("hp170") {
            return "BOSS CLEARED (hp170 - PgDn for Next Stop)".to_string();
        }
        return "BOSS CLEARED".to_string();
    }
    let mut active_count: usize = 0;
    let mut cur_hp: f32 = 0.0;
    let mut max_hp: f32 = 0.0;
    let mut handoff_active = scenario.has_flag(210) || scenario.has_flag(211);
    let mut any_dying = false;

    for enemy in &ai.enemies {
        if let ActiveEnemy::FleshLips(f) = &enemy.controller {
            if (f.state == IkeState::Dead && matches!(f.sub_state, 2 | 4 | 6 | 7))
                || f.battle_cleared_event
            {
                handoff_active = true;
            } else if f.state == IkeState::Damage && f.stats.health <= 0.0 {
                any_dying = true;
            } else if !matches!(f.state, IkeState::Wait | IkeState::Dead) && f.stats.health > 0.0 {
                active_count += 1;
                cur_hp += f.stats.health.max(0.0);
                max_hp += f.stats.max_health.max(0.0);
            }
        }
    }
    if handoff_active || (active_count == 0 && any_dying) {
        return "FLESH LIPS DEFEATED - HANDOFF ACTIVE".to_string();
    }
    if active_count == 0 {
        return "FLESH LIPS HP: 0/0".to_string();
    }
    format!(
        "FLESH LIPS ({active_count} ACTIVE) HP: {}/{} ([Home] Defeat)",
        cur_hp.round() as u32,
        max_hp.round() as u32
    )
}

/// Formats the Labyrinth East Abstract Daddy (`ps97`) live HP & handoff status.
///
/// Matches `enPAPCtrlLastMove` (`SLUS_202.28` `0x0015c430`: `flag(334)` -> Stage 35 `prog[4]`
/// `demo 68`, despawn `0x0d`, `flag(335)`).
fn format_abstract_daddy_status(scenario: &ScenarioState, ai: &AiSubsystem) -> String {
    if scenario.has_flag(335) {
        return "BOSS CLEARED".to_string();
    }
    let pap = ai.enemies.iter().find_map(|e| match &e.controller {
        ActiveEnemy::AbstractDaddy(p) if p.is_boss => Some(p),
        _ => None,
    });
    if scenario.has_flag(334)
        || pap.is_some_and(|p| {
            p.boss_defeated_event || matches!(p.state, PapState::LastMove | PapState::Dying)
        })
    {
        return "ABSTRACT DADDY DEFEATED - HANDOFF ACTIVE".to_string();
    }
    let Some(p) = pap else {
        return "ABSTRACT DADDY HP: 0/0".to_string();
    };
    let cur_hp = p.stats.health.max(0.0).round() as u32;
    let max_hp = p.stats.max_health.max(0.0).round() as u32;
    format!("ABSTRACT DADDY HP: {cur_hp}/{max_hp} ([Home] Defeat)")
}

/// Formats the Meat Locker Eddie Phase 1 (`ps189`) live HP & escape handoff status.
///
/// Matches `enEDBCtrlEscape2` (`SLUS_202.28` `0x0014c2b0`: `flag(373)` -> Stage 37 `prog[2]`
/// `demo 73`, despawn `0x0e`, `flag(376)`).
fn format_eddie_phase1_status(scenario: &ScenarioState, ai: &AiSubsystem) -> String {
    if scenario.has_flag(376) {
        return "BOSS CLEARED".to_string();
    }
    let eddie = ai.enemies.iter().find_map(|e| match &e.controller {
        ActiveEnemy::Eddie(ed) if ed.phase == 0 => Some(ed),
        _ => None,
    });
    if scenario.has_flag(373)
        || eddie.is_some_and(|e| {
            e.room1_escaped_event
                || matches!(e.state, EdbState::Escape2 | EdbState::Dead)
                || (e.state == EdbState::Damage && e.stats.health <= 0.0)
        })
    {
        return "EDDIE P1 ESCAPING - HANDOFF ACTIVE".to_string();
    }
    let Some(e) = eddie else {
        return "EDDIE P1 HP: 0/0".to_string();
    };
    let cur_hp = e.stats.health.max(0.0).round() as u32;
    let max_hp = e.stats.max_health.max(0.0).round() as u32;
    format!("EDDIE P1 HP: {cur_hp}/{max_hp} ([Home] Defeat)")
}

/// Formats the Meat Locker Eddie Phase 2 (`ps193`) live HP & defeat handoff status.
///
/// Matches `enEDBCtrlDead` (`SLUS_202.28` `0x0014c750`: `flag(374)` -> Stage 37 `prog[4]`
/// `demo 75`, despawn `0x0e`, `flag(378)` & `flag(626)`).
fn format_eddie_phase2_status(scenario: &ScenarioState, ai: &AiSubsystem) -> String {
    if scenario.has_flag(378) {
        return "BOSS CLEARED".to_string();
    }
    let eddie = ai.enemies.iter().find_map(|e| match &e.controller {
        ActiveEnemy::Eddie(ed) if ed.phase == 1 => Some(ed),
        _ => None,
    });
    if scenario.has_flag(374)
        || eddie.is_some_and(|e| {
            e.room2_dead_event
                || e.state == EdbState::Dead
                || (e.state == EdbState::Damage && e.stats.health <= 0.0)
        })
    {
        return "EDDIE P2 DEFEATED - HANDOFF ACTIVE".to_string();
    }
    let Some(e) = eddie else {
        return "EDDIE P2 HP: 0/0".to_string();
    };
    let cur_hp = e.stats.health.max(0.0).round() as u32;
    let max_hp = e.stats.max_health.max(0.0).round() as u32;
    format!("EDDIE P2 HP: {cur_hp}/{max_hp} ([Home] Defeat)")
}

/// Formats the Twin Pyramid Head (`ru25`) survival countdown and dual HP status.
///
/// Matches `enONICtrlAutomatic` (`SLUS_202.28` `0x00228dd0`) and `enONICtrlSuicide` (`flag(483)` ->
/// `STAGE_HOTEL_1F_B_EV[8]` `demo 85` -> `flag(484)`).
fn format_twin_ph_status(scenario: &ScenarioState, ai: &AiSubsystem) -> String {
    if scenario.has_flag(484) {
        return "BOSS CLEARED".to_string();
    }
    let mut twins = ai.enemies.iter().filter_map(|e| match &e.controller {
        ActiveEnemy::TwinPyramidHead(t) => Some(t),
        _ => None,
    });
    let t1 = twins.next();
    let t2 = twins.next();
    let suicide_active = scenario.has_flag(483)
        || t1.is_some_and(|t| matches!(t.state, OniState::Suicide | OniState::Dead))
        || t2.is_some_and(|t| matches!(t.state, OniState::Suicide | OniState::Dead));
    if suicide_active && (t1.is_some() || t2.is_some() || scenario.has_flag(483)) {
        return "TWIN PH SUICIDE - DEMO 85".to_string();
    }
    let max_remaining = [t1, t2]
        .into_iter()
        .flatten()
        .map(|t| t.survival_timer_sec)
        .fold(0.0_f32, f32::max);
    let secs = max_remaining.max(0.0).ceil() as u32;
    let hp1 = t1.map_or(0, |t| t.stats.health.max(0.0).round() as u32);
    let hp2 = t2.map_or(0, |t| t.stats.health.max(0.0).round() as u32);
    format!(
        "TWIN PH TIMER: {:02}:{:02} | HP: {hp1}/{hp2} ([Insert] 3s | [Home] Defeat)",
        secs / 60,
        secs % 60
    )
}

/// Formats the Lakeview Hotel Roof Mary / Maria (`ru73`) Phase 1 & Phase 2 status.
///
/// Matches `enBOSCtrlDead` (`SLUS_202.28` `0x00140820` / `sh2pc.exe` `0x004b4ca0`):
/// Phase 1 -> `flag(506)` -> `demo 87` -> Phase 2 (`sub_type = 0x0d`) -> `flag(508)`.
fn format_mary_status(scenario: &ScenarioState, ai: &AiSubsystem) -> String {
    if scenario.has_flag(508) {
        return "BOSS CLEARED".to_string();
    }
    let mary = ai.enemies.iter().find_map(|e| match &e.controller {
        ActiveEnemy::MaryBoss(m) => Some(m),
        _ => None,
    });
    let Some(m) = mary else {
        return if scenario.has_flag(506) {
            "MARY P1 DEFEATED - DEMO 87 HANDOFF".to_string()
        } else {
            "MARY HP: 0/0".to_string()
        };
    };
    if m.is_phase2_floor {
        if m.sub_state >= 1 || m.ending_triggered_event {
            return "MARY P2 FINISHED - ENDING HANDOFF".to_string();
        }
        return "MARY P2 FLOOR EXECUTION ([Home] Defeat)".to_string();
    }
    if scenario.has_flag(506) || m.state == BosState::Dead || m.phase1_cleared_event {
        return "MARY P1 DEFEATED - DEMO 87 HANDOFF".to_string();
    }
    let cur_hp = m.stats.health.max(0.0).round() as u32;
    let max_hp = m.stats.max_health.max(0.0).round() as u32;
    format!("MARY P1 HP: {cur_hp}/{max_hp} ([Home] Defeat)")
}

/// Clamps the active Boss Tour survival timer to `3.0 s` when `[Insert]` is pressed.
///
/// Guarded strictly to [`QaTourPlaylistKind::Bosses`]. Returns `true` if a timer was clamped
/// (so the caller consumes the key and refreshes the HUD).
pub(crate) fn fast_forward_boss_tour_timer(session: &QaTourSession, ai: &mut AiSubsystem) -> bool {
    if session.playlist != QaTourPlaylistKind::Bosses {
        return false;
    }
    match session.current().id {
        "boss-ph-stairwell" => {
            let mut clamped = false;
            for enemy in &mut ai.enemies {
                if let ActiveEnemy::PyramidHead(p) = &mut enemy.controller {
                    if p.is_boss_encounter && p.state != RedState::Leave {
                        p.stairwell_timer_ticks =
                            p.stairwell_timer_ticks.min(PH_FAST_FORWARD_TICKS);
                        clamped = true;
                    }
                }
            }
            clamped
        }
        "boss-twin-ph" => {
            let mut clamped = false;
            for enemy in &mut ai.enemies {
                if let ActiveEnemy::TwinPyramidHead(t) = &mut enemy.controller {
                    if t.variant == 2 && t.state != OniState::Suicide && t.state != OniState::Dead {
                        t.survival_timer_sec = t.survival_timer_sec.min(TWIN_PH_FAST_FORWARD_SEC);
                        clamped = true;
                    }
                }
            }
            clamped
        }
        _ => false,
    }
}

/// Delivers one live lethal hit via [`EnemyActor::receive_hit_with_overflow_and_rng`] using
/// `SH2_ATTACK_LIST[6]` (`ATK_HUNTING_RIFLE`, `sh2pc.exe` `0x00629000`) scaled to the actor's
/// live HP so every boss species follows its authentic damage/death/transition FSM path across
/// all difficulties without artificially flipping event flags.
fn deliver_lethal_rifle_hit(actor: &mut EnemyActor, difficulty: DifficultyLevel) {
    let mut lethal = ATK_HUNTING_RIFLE;
    lethal.ap = actor.stats().health.max(ATK_HUNTING_RIFLE.ap);
    actor.stats_mut().reset_multi_hit_if_idle();
    let _ = actor.receive_hit_with_overflow_and_rng(&lethal, [0.0, 1.0], difficulty, 0.5);
}

/// Triggers the real live boss defeat or timer-expiry transition on `[Home]` across all 7 stops
/// of [`QaTourPlaylistKind::Bosses`] so authentic `FSM -> consume_boss_events() ->
/// apply_boss_events() -> ev_prog` handoffs execute end-to-end (`SH2-451`).
///
/// Guarded strictly to [`QaTourPlaylistKind::Bosses`]. Returns `true` if any active boss timer
/// was expired or any living boss received a lethal hit.
pub(crate) fn trigger_boss_tour_instant_defeat(
    session: &QaTourSession,
    ai: &mut AiSubsystem,
) -> bool {
    if session.playlist != QaTourPlaylistKind::Bosses {
        return false;
    }
    let difficulty = ai.difficulty;
    let mut triggered = false;
    match session.current().id {
        "boss-ph-stairwell" => {
            for enemy in &mut ai.enemies {
                if let ActiveEnemy::PyramidHead(p) = &mut enemy.controller {
                    if p.is_boss_encounter && p.state != RedState::Leave {
                        p.stairwell_timer_ticks = 0.0;
                        triggered = true;
                    }
                }
            }
        }
        "boss-flesh-lips" => {
            for enemy in &mut ai.enemies {
                let can_hit = !enemy.is_grappling_player
                    && matches!(
                        &enemy.controller,
                        ActiveEnemy::FleshLips(f)
                            if f.stats.health > 0.0
                                && !f.is_hugging_player
                                && !matches!(
                                    f.state,
                                    IkeState::Wait | IkeState::Dead | IkeState::TakePlayer
                                )
                    );
                if can_hit {
                    deliver_lethal_rifle_hit(enemy, difficulty);
                    triggered = true;
                }
            }
        }
        "boss-abstract-daddy" => {
            for enemy in &mut ai.enemies {
                let can_hit = !enemy.is_grappling_player
                    && matches!(
                        &enemy.controller,
                        ActiveEnemy::AbstractDaddy(p)
                            if p.is_boss
                                && !p.is_event_actor
                                && !p.is_hugging_player
                                && p.stats.health > 0.0
                                && !matches!(p.state, PapState::LastMove | PapState::Dying)
                                && !(p.state == PapState::Down && p.sub_state == 2)
                    );
                if can_hit {
                    deliver_lethal_rifle_hit(enemy, difficulty);
                    triggered = true;
                }
            }
        }
        "boss-eddie-1" => {
            for enemy in &mut ai.enemies {
                let can_hit = matches!(
                    &enemy.controller,
                    ActiveEnemy::Eddie(e)
                        if e.phase == 0
                            && e.stats.health > 0.0
                            && !e.room1_escaped_event
                            && !matches!(e.state, EdbState::Escape2 | EdbState::Dead)
                );
                if can_hit {
                    deliver_lethal_rifle_hit(enemy, difficulty);
                    triggered = true;
                }
            }
        }
        "boss-eddie-2" => {
            for enemy in &mut ai.enemies {
                let can_hit = matches!(
                    &enemy.controller,
                    ActiveEnemy::Eddie(e)
                        if e.phase == 1
                            && e.stats.health > 0.0
                            && !e.room2_dead_event
                            && e.state != EdbState::Dead
                );
                if can_hit {
                    deliver_lethal_rifle_hit(enemy, difficulty);
                    triggered = true;
                }
            }
        }
        "boss-twin-ph" => {
            for enemy in &mut ai.enemies {
                if let ActiveEnemy::TwinPyramidHead(t) = &mut enemy.controller {
                    if t.variant == 2 && !matches!(t.state, OniState::Suicide | OniState::Dead) {
                        t.survival_timer_sec = 0.0;
                        triggered = true;
                    }
                }
            }
        }
        "boss-mary-maria" => {
            for enemy in &mut ai.enemies {
                let can_hit = !enemy.is_grappling_player
                    && matches!(
                        &enemy.controller,
                        ActiveEnemy::MaryBoss(m)
                            if !m.is_hugging_player
                                && ((!m.is_phase2_floor
                                    && m.state != BosState::Dead
                                    && m.stats.health > 0.0)
                                    || (m.is_phase2_floor && m.sub_state == 0))
                    );
                if can_hit {
                    deliver_lethal_rifle_hit(enemy, difficulty);
                    triggered = true;
                }
            }
        }
        _ => {}
    }
    triggered
}
