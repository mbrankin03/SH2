//! Unit tests for `qa_tour_hud`, boss status formatting across all 7 stops, `[Insert]`
//! fast-forward, and optional offscreen banner PNG export for visual proof (`SH2-451`).

mod boss_instant_defeat;
mod cutaway_reset;

use sh2_core::ai::creatures::eddie::EdbState;
use sh2_core::ai::creatures::mary::BosState;
use sh2_core::ai::creatures::pyramid_head::RedState;
use sh2_core::ai::creatures::twin_pyramid_head::OniState;
use sh2_core::ai::{ActiveEnemy, AiSubsystem};
use sh2_core::campaign::{
    CampaignEffects, CampaignOrchestrator, DramaDemoTrigger, ScreenFadeState,
};
use sh2_core::config::OutdoorStreamingMode;
use sh2_core::event_camera::PostSequenceRestorePolicy;
use sh2_core::scenario::{ScenarioKind, ScenarioState};
use sh2_debug::{QaTourPlaylistKind, QaTourSession};

use super::boss_status::{
    compute_boss_tour_status_line, fast_forward_boss_tour_timer, PH_FAST_FORWARD_TICKS,
    TWIN_PH_FAST_FORWARD_SEC,
};
use super::render::rasterize_qa_tour_banner;
use super::{
    release_cutscene_fade_in_on_skip, reset_pending_cutscene_fade_in,
    resolve_qa_tour_room_override, should_accept_qa_tour_input, start_cutscene_with_held_fade_in,
    trigger_pending_cutscene_fade_in,
};

#[test]
fn qa_tour_room_override_defaults_to_cutscene_stage_name_when_room_id_is_none() {
    let stop_without_room = sh2_debug::QaTourStop {
        id: "test-cs-default",
        title: "Test",
        what_to_check: "Test",
        stage_id: 5,
        room_id: None,
        spawn_pos_override: None,
        cutscene_id: Some("first_battle"),
        drop_into_gameplay_after_cutscene: true,
        pre_grant_items: &[],
        pre_set_flags: &[],
        flashlight_on: None,
        weapon_equip: None,
        scripted_boss_spawns: &[],
    };
    assert_eq!(
        resolve_qa_tour_room_override(&stop_without_room).as_deref(),
        Some("cb54")
    );

    let stop_with_explicit_room = sh2_debug::QaTourStop {
        room_id: Some("ap30"),
        ..stop_without_room
    };
    assert_eq!(
        resolve_qa_tour_room_override(&stop_with_explicit_room).as_deref(),
        Some("ap30")
    );
}

#[test]
fn qa_tour_input_gate_blocks_all_menus_and_overlays() {
    assert!(should_accept_qa_tour_input(
        true, false, false, false, false, false
    ));
    assert!(!should_accept_qa_tour_input(
        false, false, false, false, false, false
    ));
    assert!(!should_accept_qa_tour_input(
        true, true, false, false, false, false
    ));
    assert!(!should_accept_qa_tour_input(
        true, false, true, false, false, false
    ));
    assert!(!should_accept_qa_tour_input(
        true, false, false, true, false, false
    ));
    assert!(!should_accept_qa_tour_input(
        true, false, false, false, true, false
    ));
    assert!(!should_accept_qa_tour_input(
        true, false, false, false, false, true
    ));
}

#[test]
fn qa_tour_cutscene_launch_holds_black_fade_until_media_attaches() {
    let mut orch = CampaignOrchestrator::from_saved_stage(
        3,
        Some("ob01".to_string()),
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    assert_eq!(orch.fade.black_alpha(), 1.0);

    let mut effects = CampaignEffects::default();
    let mut pending_fade_in = false;
    start_cutscene_with_held_fade_in(
        &mut orch,
        DramaDemoTrigger {
            demo_no: 2,
            demo_id: Some("tenbou"),
            post_pos: Some([0.0, 0.0, 0.0]),
            post_yaw: Some(0.0),
            restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        },
        &mut effects,
        &mut pending_fade_in,
    );
    assert!(pending_fade_in);
    assert_eq!(orch.fade, ScreenFadeState::new_black());
    orch.fade.tick(1.0);
    assert_eq!(orch.fade.black_alpha(), 1.0);

    trigger_pending_cutscene_fade_in(&mut orch, &mut pending_fade_in);
    assert!(!pending_fade_in);
    assert_ne!(orch.fade, ScreenFadeState::new_black());
    orch.fade.tick(1.0);
    assert_eq!(orch.fade.black_alpha(), 0.0);
}

#[test]
fn qa_tour_skip_cutscene_and_room_exit_clear_pending_fade_in() {
    let mut orch = CampaignOrchestrator::from_saved_stage(
        35,
        Some("ps97".to_string()),
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    let mut effects = CampaignEffects::default();
    let mut pending_fade_in = false;
    start_cutscene_with_held_fade_in(
        &mut orch,
        DramaDemoTrigger {
            demo_no: 67,
            demo_id: Some("papa_agl_a"),
            post_pos: None,
            post_yaw: None,
            restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        },
        &mut effects,
        &mut pending_fade_in,
    );
    assert!(pending_fade_in);
    assert_eq!(orch.fade.black_alpha(), 1.0);

    release_cutscene_fade_in_on_skip(Some(&mut orch), &mut pending_fade_in);
    assert!(!pending_fade_in);
    orch.fade.tick(1.0);
    assert_eq!(orch.fade.black_alpha(), 0.0);

    pending_fade_in = true;
    release_cutscene_fade_in_on_skip(None, &mut pending_fade_in);
    assert!(!pending_fade_in);

    pending_fade_in = true;
    reset_pending_cutscene_fade_in(&mut pending_fade_in);
    assert!(!pending_fade_in);
}

fn save_proof_png(dir: &std::path::Path, name: &str, header: &str, detail: &str, status: &str) {
    assert!(
        header.is_ascii() && detail.is_ascii() && status.is_ascii(),
        "HUD proof banner '{name}' must remain pure ASCII for bitmap font rendering"
    );
    let r = rasterize_qa_tour_banner(header, detail, Some(status));
    let img =
        image::RgbaImage::from_raw(r.width as u32, r.height as u32, r.pixels).expect("rgba image");
    img.save(dir.join(name)).expect("save proof png");
}

#[test]
fn sh2_451_boss_tour_all_seven_status_lines_and_insert_fast_forward() {
    let mut session = QaTourSession::new(QaTourPlaylistKind::Bosses);
    let mut scenario = ScenarioState::new(ScenarioKind::LetterFromSilentHeaven);
    let mut ai = AiSubsystem::default();

    // Stop 1: Pyramid Head Stairwell (`ap88`)
    for sp in session.current().scripted_boss_spawns {
        ai.apply_scripted_enemy_spawn(sp);
    }
    let line_initial = compute_boss_tour_status_line(&session, &scenario, &ai).unwrap();
    assert_eq!(
        line_initial,
        "PH TIMER: 03:00 | HP: 4000/4000 ([Insert] 3s | [Home] Defeat)"
    );
    assert!(fast_forward_boss_tour_timer(&session, &mut ai));
    if let ActiveEnemy::PyramidHead(p) = &ai.enemies[0].controller {
        assert_eq!(p.stairwell_timer_ticks, PH_FAST_FORWARD_TICKS);
    }
    let line_ff = compute_boss_tour_status_line(&session, &scenario, &ai).unwrap();
    assert_eq!(
        line_ff,
        "PH TIMER: 00:03 | HP: 4000/4000 ([Insert] 3s | [Home] Defeat)"
    );

    if let ActiveEnemy::PyramidHead(p) = &mut ai.enemies[0].controller {
        p.state = RedState::Leave;
        p.sub_state = 1;
    }
    assert_eq!(
        compute_boss_tour_status_line(&session, &scenario, &ai).as_deref(),
        Some("PH SIREN ACTIVE - STEP BACK (z < -99.4m)")
    );
    if let ActiveEnemy::PyramidHead(p) = &mut ai.enemies[0].controller {
        p.sub_state = 4;
    }
    assert_eq!(
        compute_boss_tour_status_line(&session, &scenario, &ai).as_deref(),
        Some("PH RETREATING (SIREN ACTIVE)")
    );
    scenario.set_flag(147);
    assert_eq!(
        compute_boss_tour_status_line(&session, &scenario, &ai).as_deref(),
        Some("DRAINING STAIRWELL WATER")
    );
    scenario.set_flag(148);
    assert_eq!(
        compute_boss_tour_status_line(&session, &scenario, &ai).as_deref(),
        Some("BOSS CLEARED")
    );

    // Stop 2: Flesh Lips (`hp37`)
    scenario.reset_transient_runtime();
    scenario.flags = sh2_core::events::EventFlags::default();
    ai.clear_enemies();
    session.jump(1).expect("Stop 2 Flesh Lips");
    for sp in session.current().scripted_boss_spawns {
        ai.apply_scripted_enemy_spawn(sp);
    }
    let lips_active = compute_boss_tour_status_line(&session, &scenario, &ai).unwrap();
    assert_eq!(
        lips_active,
        "FLESH LIPS (2 ACTIVE) HP: 6000/6000 ([Home] Defeat)"
    );

    // Stop 3: Abstract Daddy (`ps97`)
    ai.clear_enemies();
    session.jump(2).expect("Stop 3 Abstract Daddy");
    for sp in session.current().scripted_boss_spawns {
        ai.apply_scripted_enemy_spawn(sp);
    }
    assert_eq!(
        compute_boss_tour_status_line(&session, &scenario, &ai).as_deref(),
        Some("ABSTRACT DADDY HP: 5000/5000 ([Home] Defeat)")
    );

    // Stop 4: Eddie Phase 1 (`ps189`)
    ai.clear_enemies();
    session.jump(3).expect("Stop 4 Eddie P1");
    for sp in session.current().scripted_boss_spawns {
        ai.apply_scripted_enemy_spawn(sp);
    }
    let eddie1_active = compute_boss_tour_status_line(&session, &scenario, &ai).unwrap();
    assert_eq!(eddie1_active, "EDDIE P1 HP: 2500/2500 ([Home] Defeat)");
    if let ActiveEnemy::Eddie(e) = &mut ai.enemies[0].controller {
        e.state = EdbState::Escape2;
    }
    let eddie1_handoff = compute_boss_tour_status_line(&session, &scenario, &ai).unwrap();
    assert_eq!(eddie1_handoff, "EDDIE P1 ESCAPING - HANDOFF ACTIVE");

    // Stop 5: Eddie Phase 2 (`ps193`)
    ai.clear_enemies();
    session.jump(4).expect("Stop 5 Eddie P2");
    for sp in session.current().scripted_boss_spawns {
        ai.apply_scripted_enemy_spawn(sp);
    }
    assert_eq!(
        compute_boss_tour_status_line(&session, &scenario, &ai).as_deref(),
        Some("EDDIE P2 HP: 5000/5000 ([Home] Defeat)")
    );

    // Stop 6: Twin Pyramid Heads (`ru25`)
    scenario.reset_transient_runtime();
    scenario.flags = sh2_core::events::EventFlags::default();
    ai.clear_enemies();
    session.jump(5).expect("Stop 6 Twin PH");
    assert_eq!(session.current().id, "boss-twin-ph");
    for sp in session.current().scripted_boss_spawns {
        ai.apply_scripted_enemy_spawn(sp);
    }
    let twin_initial = compute_boss_tour_status_line(&session, &scenario, &ai).unwrap();
    assert_eq!(
        twin_initial,
        "TWIN PH TIMER: 05:00 | HP: 9000/9000 ([Insert] 3s | [Home] Defeat)"
    );
    assert!(fast_forward_boss_tour_timer(&session, &mut ai));
    for enemy in &ai.enemies {
        if let ActiveEnemy::TwinPyramidHead(t) = &enemy.controller {
            assert_eq!(t.survival_timer_sec, TWIN_PH_FAST_FORWARD_SEC);
        }
    }
    let twin_ff = compute_boss_tour_status_line(&session, &scenario, &ai).unwrap();
    assert_eq!(
        twin_ff,
        "TWIN PH TIMER: 00:03 | HP: 9000/9000 ([Insert] 3s | [Home] Defeat)"
    );
    if let ActiveEnemy::TwinPyramidHead(t) = &mut ai.enemies[0].controller {
        t.state = OniState::Suicide;
    }
    assert_eq!(
        compute_boss_tour_status_line(&session, &scenario, &ai).as_deref(),
        Some("TWIN PH SUICIDE - DEMO 85")
    );
    scenario.set_flag(484);
    assert_eq!(
        compute_boss_tour_status_line(&session, &scenario, &ai).as_deref(),
        Some("BOSS CLEARED")
    );

    // Stop 7: Mary / Maria (`ru73`) — Phase 1 & Phase 2
    scenario.reset_transient_runtime();
    scenario.flags = sh2_core::events::EventFlags::default();
    ai.clear_enemies();
    session.jump(6).expect("Stop 7 Mary");
    for sp in session.current().scripted_boss_spawns {
        ai.apply_scripted_enemy_spawn(sp);
    }
    let mary_p1_active = compute_boss_tour_status_line(&session, &scenario, &ai).unwrap();
    assert_eq!(mary_p1_active, "MARY P1 HP: 8000/8000 ([Home] Defeat)");
    if let ActiveEnemy::MaryBoss(m) = &mut ai.enemies[0].controller {
        m.state = BosState::Dead;
    }
    assert_eq!(
        compute_boss_tour_status_line(&session, &scenario, &ai).as_deref(),
        Some("MARY P1 DEFEATED - DEMO 87 HANDOFF")
    );
    if let ActiveEnemy::MaryBoss(m) = &mut ai.enemies[0].controller {
        m.is_phase2_floor = true;
        m.sub_state = 0;
    }
    let mary_p2_floor = compute_boss_tour_status_line(&session, &scenario, &ai).unwrap();
    assert_eq!(mary_p2_floor, "MARY P2 FLOOR EXECUTION ([Home] Defeat)");

    // Render proof PNGs when `SH2_BOSS_TOUR_PROOF_DIR` is set.
    if let Ok(out_dir) = std::env::var("SH2_BOSS_TOUR_PROOF_DIR") {
        let dir = std::path::PathBuf::from(out_dir);
        std::fs::create_dir_all(&dir).expect("create proof dir");
        session.jump(0);
        let (h1, d1) = session.banner_lines();
        for (name, status) in [
            ("ph_timer_0300.png", line_initial.as_str()),
            ("ph_timer_0003_ff.png", line_ff.as_str()),
            (
                "ph_retreat_ready.png",
                "PH SIREN ACTIVE - STEP BACK (z < -99.4m)",
            ),
            ("ph_retreating_siren.png", "PH RETREATING (SIREN ACTIVE)"),
            ("ph_draining_water.png", "DRAINING STAIRWELL WATER"),
            ("ph_cleared.png", "BOSS CLEARED"),
        ] {
            save_proof_png(&dir, name, &h1, &d1, status);
        }

        session.jump(1);
        let (h2, d2) = session.banner_lines();
        save_proof_png(&dir, "flesh_lips_active.png", &h2, &d2, &lips_active);

        session.jump(3);
        let (h4, d4) = session.banner_lines();
        save_proof_png(&dir, "eddie_p1_active.png", &h4, &d4, &eddie1_active);
        save_proof_png(&dir, "eddie_p1_handoff.png", &h4, &d4, &eddie1_handoff);

        session.jump(5);
        let (h6, d6) = session.banner_lines();
        save_proof_png(&dir, "twin_ph_timer_0500.png", &h6, &d6, &twin_initial);
        save_proof_png(&dir, "twin_ph_timer_0003_ff.png", &h6, &d6, &twin_ff);

        session.jump(6);
        let (h7, d7) = session.banner_lines();
        save_proof_png(&dir, "mary_p1_active.png", &h7, &d7, &mary_p1_active);
        save_proof_png(&dir, "mary_p2_floor.png", &h7, &d7, &mary_p2_floor);
    }
}
