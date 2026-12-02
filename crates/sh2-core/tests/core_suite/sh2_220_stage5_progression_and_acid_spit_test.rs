//! Golden-vector & retail-asset parity tests for `SH2-220`:
//! 1. `cb54` `saisho` trilogy `.dds` paths and concatenated `.anm`/`.cls` per-actor frame offsets.
//! 2. Stage 5 `ev_prog[8..=11]` (`sh2pc.exe` `0x0059dc80`, `0x0059dcd0`, `0x0059dcf0`, `0x0059dd10`).
//! 3. Mid-stage dynamic street enemy spawning (`sync_manifest_spawns_with_flags`) on `flag(43)`.
//! 4. Lying Figure acid spit (`enSCUAnimeExec` `0x001642f0` -> `enEfctSetPoisonFog` `0x0014e9b0`
//!    -> `enEfctMovePoisonFog` `0x0014eb70`).

use std::path::PathBuf;

use glam::Vec3;
use sh2_core::ai::creatures::anim::{CreatureAnimStateKind, LyingFigureAnimClips};
use sh2_core::ai::creatures::lying_figure::ScuState;
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::{DifficultyLevel, RoomLighting};
use sh2_core::ai::{ActiveEnemy, AiSubsystem};
use sh2_core::campaign::{CampaignOrchestrator, CampaignTickInput};
use sh2_core::config::{OutdoorStreamingMode, RiddleDifficulty};
use sh2_core::cutaway::CutawayOverlayEngine;
use sh2_core::cutscene::{find_drama_demo_by_no, DramaDemoPlayer};
use sh2_core::events::{
    EventFlags, PuzzleState, StageProgramRunner, PROG_KEY_A, SE_ID_ITEM_GET,
    STG5_APARTMENT_GATE_SE_POS, STG5_FIRST_BATTLE_AFTER_DEMO_NO, STG5_FIRST_BATTLE_DEMO_NO,
    STG5_FIRST_BATTLE_EXIT_DEMO_NO, STG5_FLAG_APARTMENT_GATE_CHECKED,
    STG5_FLAG_APARTMENT_KEY_MAP_MARK, STG5_FLAG_SWAMP_ALT_CONDITION, STG5_FLAG_SWAMP_ALT_SEEN,
    STG5_FLAG_SWAMP_MONUMENT_SEEN, STG5_FLAG_TUNNEL_EXIT_DONE, STG5_ITEM_APARTMENT_GATE_KEY,
    STG5_MSG_APARTMENT_GATE_KEY_GET, STG5_MSG_APARTMENT_GATE_UNLOCK, STG5_PIC_SWAMP_ALT,
    STG5_PIC_SWAMP_DEFAULT, STG5_SE_APARTMENT_GATE_UNLOCK,
};
use sh2_core::inventory::InventoryManager;
use sh2_core::lighting::{
    HyperSprayEmitter, POISON_FOG_GRAVITY_MM_S, POISON_FOG_MAX_ALPHA, POISON_FOG_PHASE0_TICKS_30HZ,
    POISON_FOG_PHASE1_TICKS_30HZ, POISON_FOG_PHASE2_TICKS_30HZ, POISON_FOG_RADIUS_SCALE,
};
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

fn retail_data_dir() -> Option<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest_dir
        .parent()?
        .parent()?
        .join("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip")
        .join("Silent Hill 2")
        .join("data");
    root.is_dir().then_some(root)
}

#[test]
fn sh2_220_saisho_dds_and_concatenated_anm_cls_offsets_match_retail() {
    let Some(data_dir) = retail_data_dir() else {
        return;
    };

    type ActorOffset = (&'static str, u16, u16);
    type SaishoCase = (u32, &'static str, u32, &'static [ActorOffset]);
    let cases: &[SaishoCase] = &[
        (
            STG5_FIRST_BATTLE_DEMO_NO,
            "data/demo/saisho/saisho.dds",
            1434,
            &[
                ("hhh_jms_pos", 0, 0),
                ("i_kakuzai_pos", 0, 0),
                ("i_radio_pos", 0, 0),
                ("scu_pos", 0, 0),
            ],
        ),
        (
            STG5_FIRST_BATTLE_AFTER_DEMO_NO,
            "data/demo/saisho/saisho_c.dds",
            343,
            &[
                ("hhh_jms_pos", 1434, 1434),
                ("i_kakuzai_pos", 1434, 1434),
                ("scu_pos", 1434, 1434),
            ],
        ),
        (
            STG5_FIRST_BATTLE_EXIT_DEMO_NO,
            "data/demo/saisho/saisho_d.dds",
            1102,
            &[("hhh_jms_pos", 1777, 1777), ("i_radio_pos", 1434, 1434)],
        ),
    ];

    for &(demo_no, expected_path, expected_frames, expected_offsets) in cases {
        let info = find_drama_demo_by_no(demo_no as u16).expect("demo in catalog");
        assert_eq!(info.dds_path, expected_path);
        let rel = expected_path.strip_prefix("data/").unwrap();
        let bytes = std::fs::read(data_dir.join(rel)).expect("read retail saisho .dds");
        let parsed = sh2_assets::parse_demo_dds(&bytes).expect("parse saisho .dds");
        assert_eq!(parsed.header.total_frames, expected_frames);
        let player = DramaDemoPlayer::new(*info, parsed, false);
        for &(actor_name, exp_anm, exp_cls) in expected_offsets {
            let actor = player
                .actors
                .iter()
                .find(|a| a.actor_name.eq_ignore_ascii_case(actor_name))
                .unwrap_or_else(|| panic!("missing actor {actor_name} in {expected_path}"));
            assert_eq!(
                actor.anm_frame_offset, exp_anm,
                "{expected_path} {actor_name} anm offset"
            );
            assert_eq!(
                actor.cls_frame_offset, exp_cls,
                "{expected_path} {actor_name} cls offset"
            );
        }
    }
}

#[test]
fn sh2_220_stage5_ev_prog_8_swamp_cutaway_default_and_alt() {
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::new();
    let mut puzzle = PuzzleState::new();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();

    // Default state (`!flag(251)`, `!flag(44)`): `out_p_swamp` + msg 4.
    runner.start(5, 8, STG5_FLAG_SWAMP_MONUMENT_SEEN as u16);
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(overlay.active_picture(), Some(STG5_PIC_SWAMP_DEFAULT));
    assert_eq!(runner.active_message_id(), Some(4));
    assert!(!runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(overlay.active_picture(), None);
    assert!(flags.get(STG5_FLAG_SWAMP_MONUMENT_SEEN));

    // Alternate state (`flag(251)`, `flag(44)`): `out_p_swamp2` + msg 5 + sets `flag(628)`.
    flags.set(STG5_FLAG_SWAMP_ALT_CONDITION, true);
    runner.start(5, 8, STG5_FLAG_SWAMP_MONUMENT_SEEN as u16);
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(overlay.active_picture(), Some(STG5_PIC_SWAMP_ALT));
    assert_eq!(runner.active_message_id(), Some(5));
    assert!(flags.get(STG5_FLAG_SWAMP_ALT_SEEN));
}

#[test]
fn sh2_220_stage5_ev_prog_9_and_10_apartment_gate_key_and_unlock() {
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::new();
    let mut puzzle = PuzzleState::new();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();

    // Pre-check locked Wood Side gate so `ev_prog[9]` sets the map update bit (`flag(1511)`).
    flags.set(STG5_FLAG_APARTMENT_GATE_CHECKED, true);
    runner.start(5, 9, 45);
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert!(inv.has_item(STG5_ITEM_APARTMENT_GATE_KEY));
    assert!(flags.get(STG5_FLAG_APARTMENT_KEY_MAP_MARK));
    assert_eq!(
        runner.active_message_id(),
        Some(STG5_MSG_APARTMENT_GATE_KEY_GET)
    );
    assert!(runner.sound_effects().contains(&SE_ID_ITEM_GET));
    assert!(!runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert!(flags.get(45));

    // `ev_prog[10]`: consume Apartment Gate Key, emit 3D unlock SE `0x4076`, display msg `0x13`.
    runner.start(5, 10, 46);
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert!(!inv.has_item(STG5_ITEM_APARTMENT_GATE_KEY));
    assert_eq!(
        runner.active_message_id(),
        Some(STG5_MSG_APARTMENT_GATE_UNLOCK)
    );
    assert_eq!(
        runner.positional_sound_effects(),
        &[(STG5_SE_APARTMENT_GATE_UNLOCK, STG5_APARTMENT_GATE_SE_POS)]
    );
    assert!(!runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert!(flags.get(46));
}

#[test]
fn sh2_220_stage5_ev_prog_11_corpse_memos_and_flag_cleanup() {
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::new();
    let mut puzzle = PuzzleState::new();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();

    // First corpse memo (`flag(51)`, unread `flag(50) == false`) shows intro `0x1a` then `0x14`.
    flags.set(51, true);
    runner.start(5, 11, 50);
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.active_message_id(), Some(0x1a));
    assert!(runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.active_message_id(), Some(0x14));
    assert!(!runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert!(!flags.get(51), "ev_prog[11] cleanup must clear flag(51)");
    assert!(flags.get(50));

    // Second branch (`!flag(51)`, `flag(53)` set, none of flags 52/54/56/58/610 set):
    // shows intro `0x1b`, then memo `0x15`, then clears `flag(53)`.
    flags.set(53, true);
    runner.start(5, 11, 52);
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.active_message_id(), Some(0x1b));
    assert!(runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.active_message_id(), Some(0x15));
    assert!(!runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert!(!flags.get(53), "ev_prog[11] cleanup must clear flag(53)");
    assert!(flags.get(52));

    // Repeat-read branch (`!flag(51)`, `flag(52)` already set): skips `0x1b` and shows `0x15` directly.
    flags.set(53, true);
    runner.start(5, 11, 52);
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.active_message_id(), Some(0x15));
    assert!(!runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert!(!flags.get(53));
}

#[test]
fn sh2_220_stage5_street_enemies_spawn_dynamically_when_flag_43_is_set() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        5,
        Some("cb54".to_string()),
        [47_495.0, 0.0, 48_615.0],
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    let mut manifest = None;
    for _ in 0..32 {
        let fx = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        if let Some(m) = fx.load_room {
            manifest = Some(m);
            orch.notify_room_assets_loaded();
            break;
        }
    }
    let manifest = manifest.expect("Stage 5 cb54 RoomLoadManifest");
    let mut flags = EventFlags::new();
    let mut ai = AiSubsystem::default();
    ai.is_outdoor = manifest.is_outdoor;
    ai.spawn_from_manifest_with_flags(&manifest.enemy_spawns, DifficultyLevel::Normal, 5, &flags);
    assert_eq!(
        ai.enemies.len(),
        1,
        "only pre-tunnel Lying Figure spawns before flag(43)"
    );

    // Flip `flag(43)` (`STG5_FLAG_TUNNEL_EXIT_DONE`) mid-stage as `ev_prog[7]` completes.
    flags.set(STG5_FLAG_TUNNEL_EXIT_DONE, true);
    let newly_spawned = ai.sync_manifest_spawns_with_flags(
        &manifest.enemy_spawns,
        DifficultyLevel::Normal,
        5,
        &flags,
    );
    assert!(
        newly_spawned.contains(&EnemySpecies::LyingFigure),
        "flag(43) should spawn Town East street Lying Figures"
    );
    let count_after_flag43 = ai.enemies.len();
    assert!(
        count_after_flag43 > 10,
        "expected daytime Town East street enemies to spawn, got {count_after_flag43}"
    );

    // Re-running sync must be strictly idempotent (no duplicates, no respawn after removal).
    let second_sync = ai.sync_manifest_spawns_with_flags(
        &manifest.enemy_spawns,
        DifficultyLevel::Normal,
        5,
        &flags,
    );
    assert!(second_sync.is_empty());
    assert_eq!(ai.enemies.len(), count_after_flag43);
}

#[test]
fn sh2_220_poison_fog_three_phase_kinematics_and_lying_figure_spit_emission() {
    // 1. Direct golden-vector verification of `enEfctSetPoisonFog` / `enEfctMovePoisonFog`.
    let mut emitter = HyperSprayEmitter::new();
    emitter.spawn_poison_fog(
        Vec3::new(0.0, -700.0, 0.0),
        Vec3::new(0.0, 0.0, 1250.0),
        true,
        false,
        false,
    );
    assert_eq!(emitter.particles().len(), 1);
    let p0 = emitter.particles()[0];
    assert!(!p0.is_hyper_spray);
    assert!((p0.color_rgb[0] - 24.0 / 128.0).abs() < 1e-5);
    let total_len = p0.velocity.length();
    let t0 = POISON_FOG_PHASE0_TICKS_30HZ / 30.0;
    let t1 = POISON_FOG_PHASE1_TICKS_30HZ / 30.0;
    let t2 = POISON_FOG_PHASE2_TICKS_30HZ / 30.0;

    // Mid-phase 1: peak alpha `0.25`, radius `total_len * 0.25 * 0.75`, gravity active.
    emitter.update(t0 + t1 * 0.5);
    let p1 = emitter.particles()[0];
    assert!((p1.alpha - POISON_FOG_MAX_ALPHA).abs() < 1e-5);
    assert!((p1.radius_mm - total_len * POISON_FOG_RADIUS_SCALE * 0.75).abs() < 1e-2);
    assert!(p1.position.y > -700.0 + (POISON_FOG_GRAVITY_MM_S * t1 * 0.5) - 100.0);

    // Past total lifetime (`t0 + t1 + t2`): particle expires.
    emitter.update(t1 * 0.5 + t2 + 0.01);
    assert!(emitter.particles().is_empty());

    // 2. End-to-end `AiSubsystem` emission during Lying Figure `ACID_SPRAY` particle window.
    let mut ai = AiSubsystem::default();
    ai.is_outdoor = false;
    ai.lighting = RoomLighting::Day;
    ai.spawn_enemy(EnemySpecies::LyingFigure, 1, Vec3::ZERO, 0.0);
    if let ActiveEnemy::LyingFigure(scu) = &mut ai.enemies[0].controller {
        scu.state = ScuState::Attack;
        scu.sub_state = 1;
        scu.anim.restart_transition_to(
            CreatureAnimStateKind::AttackPrimary,
            LyingFigureAnimClips::ACID_SPRAY,
            0.0,
            Some((
                LyingFigureAnimClips::ACID_SPRAY_DAMAGE_FRAME_START,
                LyingFigureAnimClips::ACID_SPRAY_DAMAGE_FRAME_END,
            )),
            Some((
                LyingFigureAnimClips::ACID_SPRAY_SPAWN_FRAME_START,
                LyingFigureAnimClips::ACID_SPRAY_SPAWN_FRAME_END,
            )),
        );
    }

    // Step through the attack clip (~1.0 s at 60 Hz) and verify poison-fog puffs spawn.
    let mut max_particles = 0usize;
    for _ in 0..60 {
        ai.update(
            Vec3::new(0.0, 0.0, 1000.0),
            0.0,
            true,
            false,
            false,
            1.0 / 60.0,
        );
        max_particles = max_particles.max(ai.spray_emitter.particles().len());
    }
    assert!(
        max_particles > 0,
        "Lying Figure acid spit must spawn poison-fog puffs during frames 84..=92"
    );
}

#[test]
fn sh2_220_concurrent_lying_figures_spit_without_parity_starvation() {
    let mut emitter = HyperSprayEmitter::new();
    // Even tick (initial parity == true): BOTH concurrent Lying Figures emit on the same 60 Hz frame.
    emitter.spawn_poison_fog(Vec3::ZERO, Vec3::new(0.0, 0.0, 1250.0), false, true, true);
    emitter.spawn_poison_fog(
        Vec3::new(500.0, 0.0, 0.0),
        Vec3::new(0.0, 0.0, 1250.0),
        false,
        true,
        true,
    );
    assert_eq!(
        emitter.particles().len(),
        2,
        "both concurrent Lying Figures must emit on an enabled 30 Hz parity tick"
    );

    // Advance one 60 Hz tick -> flips parity to false; both skip cleanly on the odd tick.
    emitter.update(1.0 / 60.0);
    emitter.spawn_poison_fog(Vec3::ZERO, Vec3::new(0.0, 0.0, 1250.0), false, true, true);
    emitter.spawn_poison_fog(
        Vec3::new(500.0, 0.0, 0.0),
        Vec3::new(0.0, 0.0, 1250.0),
        false,
        true,
        true,
    );
    assert_eq!(emitter.particles().len(), 2);

    // Advance next 60 Hz tick -> flips parity back to true; both emit again.
    emitter.update(1.0 / 60.0);
    emitter.spawn_poison_fog(Vec3::ZERO, Vec3::new(0.0, 0.0, 1250.0), false, true, true);
    emitter.spawn_poison_fog(
        Vec3::new(500.0, 0.0, 0.0),
        Vec3::new(0.0, 0.0, 1250.0),
        false,
        true,
        true,
    );
    assert_eq!(emitter.particles().len(), 4);
}

#[test]
fn sh2_220_retail_poison_tbn2_decodes_cleanly() {
    let Some(data_dir) = retail_data_dir() else {
        return;
    };
    for rel in ["pic/effect/poison.tbn2", "etc/effect/poison.tbn2"] {
        let path = data_dir.join(rel);
        let bytes =
            std::fs::read(&path).unwrap_or_else(|e| panic!("failed to read retail {rel}: {e}"));
        let decoded = sh2_assets::decode_texture_bytes(&bytes, &path)
            .unwrap_or_else(|e| panic!("failed to decode retail {rel}: {e}"));
        assert!(decoded.width > 0 && decoded.height > 0);
        assert_eq!(decoded.rgba.len(), decoded.width * decoded.height * 4);
    }
}

#[test]
fn sh2_227_cb05_ev_prog3_clears_blood_subtitle_before_machi_dds() {
    use sh2_core::campaign::{CampaignOrchestrator, CampaignPhase, CampaignTickInput};
    use sh2_core::config::OutdoorStreamingMode;
    use sh2_core::events::{
        STG5_BLOOD_MSG_CLEAR_SECS, STG5_BLOOD_TRAIL_DEMO_NO, STG5_BLOOD_TRAIL_WALK_TARGET_POS,
        STG5_MSG_BLOOD_MARKS,
    };

    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 5;
    sim.scenario.current_room = "cb05".to_string();
    let mut orch = CampaignOrchestrator::from_saved_stage(
        5,
        Some("cb05".to_string()),
        STG5_BLOOD_TRAIL_WALK_TARGET_POS,
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    orch.player_locked = false;

    // Start Stage 5 `ev_prog[3]` (`cb05` blood-trail / first Lying Figure sighting).
    sim.scenario.prog_runner.start(5, 3, 0);
    let idle = CampaignTickInput::default();

    // Advance through step `0x00` -> `0x1b` walk-in until `msg[28]` (*"Are these marks... blood!?"*) appears.
    let mut saw_blood_msg = false;
    for _ in 0..300 {
        let eff = orch.step(&mut sim, &idle, 1.0 / 60.0);
        if eff.stage_message == Some(STG5_MSG_BLOOD_MARKS as u16) {
            saw_blood_msg = true;
            break;
        }
    }
    assert!(saw_blood_msg, "ev_prog[3] must show msg[28] after walk-in");

    // Step across `STG5_BLOOD_MSG_CLEAR_SECS` (2.2s): `effects.clear_message` MUST fire while
    // `ev_prog[3]` is still running, before `machi.dds` (`demo_no = 42`) launches at `2.3s`.
    let mut cleared_before_demo = false;
    let mut launched_machi = false;
    let ticks = ((STG5_BLOOD_MSG_CLEAR_SECS + 0.3) * 60.0).ceil() as usize;
    for _ in 0..ticks {
        let eff = orch.step(&mut sim, &idle, 1.0 / 60.0);
        if eff.clear_message {
            cleared_before_demo = true;
        }
        if eff
            .start_drama_demo
            .as_ref()
            .is_some_and(|d| d.demo_no == STG5_BLOOD_TRAIL_DEMO_NO)
        {
            launched_machi = true;
            break;
        }
    }
    assert!(
        cleared_before_demo,
        "ev_prog[3] must emit effects.clear_message at 2.2s so msg[28] never sticks across machi.dds"
    );
    assert!(launched_machi, "ev_prog[3] must launch machi.dds at 2.3s");
}
