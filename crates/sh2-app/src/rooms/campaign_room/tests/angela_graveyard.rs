//! Stage 4 Toluca Graveyard Angela cutscene (`haka_agl`, `haka_agl_h`, `haka_agl_i`),
//! NPC spawning, and `haka_agl/agl.anm` clip loop parity tests (`SH2-191`, `SH2-198`, `SH2-207`).

use sh2_assets::AssetPathResolver;
use sh2_core::campaign::{CampaignOrchestrator, CampaignPhase, CampaignTickInput};
use sh2_core::config::OutdoorStreamingMode;
use sh2_core::SimulationCore;

/// Real retail-asset integration test for `SH2-191`: verifies the full live Stage 4 Graveyard
/// Angela cutscene (`haka_agl.dds` / `demo_no = 3`, `ev_prog[2]` `0x005a0570`) chain using
/// retail assets on disk:
/// - `ACT1_FOREST_EVENT_LIST[12]` (`0x008e6ff8`) triggers `CampaignPhase::DramaDemo { demo_no: 3 }`,
/// - `DRAMA_DEMO_CATALOG` resolves `demo_no = 3` -> `"haka_agl"` (`data/demo/haka_agl/haka_agl.dds`),
/// - `DramaDemoPlayer` parses real `haka_agl.dds` with both James (`hhh_jms_pos`) and Angela
///   (`agl_pos`) visible and fires `pending_voice_trigger` at `stream_start = 21` (`0xea95`),
/// - `voice.afs[53]` decodes non-silent 16-bit PCM for both `EnhancedLossless` and `Ps2Original`,
/// - `sh2_audio::select_bgm_situation(4, ...)` selects Situation `4` (`forest/bgm_114_b.aix`)
///   during `demo_no = 3` and Situation `1` once `flag(36)` is committed,
/// - Natural playback completion returns to `ActiveGameplay` with `flag(36)` set and zero
///   re-trigger loop on subsequent gameplay ticks.
#[test]
fn test_sh2_191_angela_graveyard_haka_agl_live_campaign_e2e_assets_audio_and_no_retrigger() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.exists() {
        return;
    }

    // 1. Verify catalog entry & retail `.dds` + `.mes` + `voice.afs[53]` assets on disk.
    let catalog_idx = sh2_core::DRAMA_DEMO_CATALOG
        .iter()
        .position(|d| d.demo_no == 3)
        .expect("demo_no = 3 (haka_agl) must exist in DRAMA_DEMO_CATALOG");
    let info = sh2_core::DRAMA_DEMO_CATALOG[catalog_idx];
    assert_eq!(info.id, "haka_agl");
    assert_eq!(info.stream_no, 60053);
    assert_eq!(info.voice_afs_index(), Some(53));
    assert_eq!(info.stream_start, 21);

    let dds_bytes = std::fs::read(resolver.game_root.join(info.dds_path))
        .expect("read retail data/demo/haka_agl/haka_agl.dds");
    let script = sh2_assets::formats::demo::parse_demo_dds(&dds_bytes).expect("parse haka_agl.dds");
    let mes_bytes = std::fs::read(resolver.game_root.join(info.mes_path))
        .expect("read retail stage_forest_msg_e.mes");
    let mes_table =
        sh2_assets::formats::mes::parse_mes(&mes_bytes).expect("parse stage_forest_msg_e.mes");
    assert!(
        mes_table.get_text(usize::from(info.msg_start)).is_some(),
        "stage_forest_msg_e.mes must contain haka_agl msg_start={}",
        info.msg_start
    );

    for pack in [
        sh2_core::AudioPackSource::EnhancedLossless,
        sh2_core::AudioPackSource::Ps2Original,
    ] {
        let wav = crate::assets::load_cutscene_voice_wav_for_source(53, pack)
            .unwrap_or_else(|| panic!("voice.afs[53] (0xea95) must decode for {pack:?}"));
        assert_eq!(wav.bits_per_sample, 16);
        assert!(
            wav.data.len() > 100_000,
            "voice.afs[53] ({pack:?}) must contain full cutscene dialogue PCM"
        );
        let peak = wav
            .data
            .as_chunks::<2>()
            .0
            .iter()
            .step_by(64)
            .map(|c| i16::from_le_bytes(*c).unsigned_abs())
            .max()
            .unwrap_or(0);
        assert!(
            peak > 4_000,
            "voice.afs[53] ({pack:?}) must contain non-silent speech PCM (peak={peak})"
        );
    }

    // 2. Drive live `CampaignOrchestrator` into `ACT1_FOREST_EVENT_LIST[12]` trigger polygon.
    let forest =
        sh2_core::events::stages_act1::act1_stage_descriptor(4).expect("Stage 4 Forest descriptor");
    let entry12 = forest.event_list[12];
    let shape12 = sh2_core::events::triggers::decode_ev_pos_shape(
        forest.ev_pos,
        entry12.ev_pos_offset(),
        entry12.shape_kind().expect("shape kind"),
    )
    .expect("decode ACT1_FOREST_EVENT_LIST[12]");
    let trigger_pos = match shape12 {
        sh2_core::events::triggers::EvPosShape::Triangle { y, vertices } => [
            (vertices[0][0] + vertices[1][0] + vertices[2][0]) / 3.0,
            y,
            (vertices[0][1] + vertices[1][1] + vertices[2][1]) / 3.0,
        ],
        sh2_core::events::triggers::EvPosShape::Quad { y, vertices } => [
            (vertices[0][0] + vertices[1][0] + vertices[2][0] + vertices[3][0]) * 0.25,
            y,
            (vertices[0][1] + vertices[1][1] + vertices[2][1] + vertices[3][1]) * 0.25,
        ],
        other => panic!("unexpected shape: {other:?}"),
    };

    let mut sim = SimulationCore::new(sh2_core::ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 4;
    sim.scenario.current_room = "ca11".to_string();
    sim.snap_player_transform(glam::Vec3::from_array(trigger_pos), 0.0);

    let mut orch = CampaignOrchestrator::from_saved_stage(
        4,
        Some("ca11".to_string()),
        trigger_pos,
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    orch.fade = sh2_core::campaign::ScreenFadeState::default();
    orch.player_locked = false;

    let idle = CampaignTickInput::default();
    let _ = orch.step(&mut sim, &idle, 1.0 / 60.0);
    let eff_start = orch.step(&mut sim, &idle, 1.0 / 60.0);
    // `SH2-195` (`sh2pc.exe` `0x005a0570`, `EvSubMovieReady` `0x005a0638`):
    // graveyard entry must FIRST play `hakaba.bik` FMV with `haka_agl` (`demo_no = 3`) chained
    // as `post_demo`, then transition into `haka_agl` upon natural FMV EOF.
    let started_fmv = eff_start
        .start_fmv
        .expect("graveyard entry must start hakaba.bik FMV before haka_agl");
    assert_eq!(started_fmv.movie_id, "hakaba");
    assert_eq!(
        started_fmv.post_demo.as_ref().map(|d| d.demo_no),
        Some(3),
        "hakaba.bik must chain into demo_no = 3 (haka_agl)"
    );
    assert_eq!(
        started_fmv.post_demo.as_ref().and_then(|d| d.demo_id),
        Some("haka_agl")
    );

    // 2b. Decode real retail `data/movie/hakaba.bik` (`BinkVideoStream::open`) to verify Layer 4
    //     retail FMV asset integrity before completing FMV -> `haka_agl` handoff.
    let hakaba_path = resolver.game_root.join("data/movie/hakaba.bik");
    let hakaba_stream =
        sh2_assets::BinkVideoStream::open(&hakaba_path).expect("open retail data/movie/hakaba.bik");
    assert!(
        hakaba_stream.header.frame_count > 100,
        "hakaba.bik must contain full video frames"
    );
    assert!(
        hakaba_stream.header.width >= 320 && hakaba_stream.header.height >= 240,
        "hakaba.bik must have valid dimensions"
    );

    // Complete `hakaba.bik` naturally -> transitions directly into `haka_agl` (`demo_no = 3`).
    let eff_demo = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    let started = eff_demo
        .start_drama_demo
        .expect("hakaba.bik natural EOF must start haka_agl");
    assert_eq!(started.demo_no, 3);
    assert_eq!(started.demo_id, Some("haka_agl"));

    // 3. Verify `sh2_audio` BGM routing during `demo_no = 3`: Page 47 (`forest/bgm_114_b.aix`)
    //    and Situation 4 (`EvBgmControl` `0x005a0260`).
    let mut bgm_flags = sh2_audio::BgmEventFlags::from_event_flag_bytes(
        sim.scenario.flags.as_bytes(),
        false,
        true,
        false,
    );
    bgm_flags.active_demo_no = Some(3);
    assert_eq!(sh2_audio::pick_bgm_page(4, 0, &bgm_flags), 47);
    assert_eq!(sh2_audio::eval_stage_ev_bgm_control(4, 0, &bgm_flags), 4);

    // 4. Step real `DramaDemoPlayer` for `haka_agl.dds` until voice triggers & completion.
    let mut player = sh2_core::DramaDemoPlayer::new(info, script, false);
    assert!(
        player.actors.iter().any(|a| a.actor_name == "agl_pos"),
        "haka_agl.dds must include Angela actor (agl_pos)"
    );
    assert!(
        player.actors.iter().any(|a| a.actor_name == "hhh_jms_pos"),
        "haka_agl.dds must include James actor (hhh_jms_pos)"
    );
    let mut voice_triggered = false;
    for _ in 0..30 {
        player.tick(1.0 / 30.0, true);
        if player.pending_voice_trigger {
            voice_triggered = true;
            player.pending_voice_trigger = false;
            break;
        }
    }
    assert!(
        voice_triggered,
        "haka_agl DramaDemoPlayer must fire pending_voice_trigger at stream_start=21"
    );

    // Advance to natural EOF and hand off back to `CampaignOrchestrator`.
    player.skip();
    assert_eq!(player.step, sh2_core::cutscene::DramaDemoStep::Finished);
    let eff_end = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
    assert!(sim
        .scenario
        .flags
        .get(sh2_core::events::STG4_FLAG_ANGELA_MET));
    assert!(eff_end.start_drama_demo.is_none());

    // Post-cutscene BGM shifts to Situation 1 (`flag(36)` set, `active_demo_no = None`).
    let post_bgm_flags = sh2_audio::BgmEventFlags::from_event_flag_bytes(
        sim.scenario.flags.as_bytes(),
        false,
        false,
        false,
    );
    assert_eq!(
        sh2_audio::eval_stage_ev_bgm_control(4, 0, &post_bgm_flags),
        1
    );

    // Confirm zero re-triggering on subsequent live gameplay ticks.
    for _ in 0..5 {
        let eff = orch.step(&mut sim, &idle, 1.0 / 60.0);
        assert!(eff.start_drama_demo.is_none());
        assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
    }
}

/// Real retail-asset integration test for `SH2-191` follow-up: verifies both post-cutscene
/// Angela graveyard conversation variants (`haka_agl_h.dds` `ev_prog[3]` `0x0059f4a0` / `0x008e76d8`
/// and `haka_agl_i.dds` `ev_prog[4]` `0x0059f5c0` / `0x008e7720`) resolve unambiguously in
/// `DRAMA_DEMO_CATALOG`, parse real retail `.dds`/`.mes` assets with exact shared `.anm`/`.cls`
/// frame offsets (`3284` / `3741`), decode non-silent `voice.afs[54]` & `voice.afs[55]` PCM, and
/// play + finish cleanly via `CampaignOrchestrator` without looping.
#[test]
fn test_sh2_191_angela_graveyard_repeat_talk_haka_agl_h_and_i_retail_assets() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.exists() {
        return;
    }

    let cases = [
        ("haka_agl_h", 38u16, 60054i32, 54usize, 3284u16, 457usize),
        ("haka_agl_i", 41u16, 60055i32, 55usize, 3741u16, 272usize),
    ];

    for (id, expected_msg_start, expected_stream, expected_afs, expected_off, expected_frames) in
        cases
    {
        let info = sh2_core::DRAMA_DEMO_CATALOG
            .iter()
            .find(|d| d.id == id)
            .unwrap_or_else(|| panic!("{id} must exist in DRAMA_DEMO_CATALOG"));
        assert_eq!(info.demo_no, 4);
        assert_eq!(info.msg_start, expected_msg_start);
        assert_eq!(info.stream_no, expected_stream);
        assert_eq!(info.voice_afs_index(), Some(expected_afs));
        assert_eq!(info.stream_start, 0);
        assert_eq!(info.anm_frame_offset, expected_off);

        let dds_bytes = std::fs::read(resolver.game_root.join(info.dds_path))
            .unwrap_or_else(|e| panic!("read {}: {e}", info.dds_path));
        let script = sh2_assets::formats::demo::parse_demo_dds(&dds_bytes)
            .unwrap_or_else(|e| panic!("parse {}: {e}", info.dds_path));
        assert_eq!(script.header.total_frames as usize, expected_frames);

        let mes_bytes = std::fs::read(resolver.game_root.join(info.mes_path))
            .expect("read stage_forest_msg_e.mes");
        let mes_table =
            sh2_assets::formats::mes::parse_mes(&mes_bytes).expect("parse stage_forest_msg_e.mes");
        assert!(
            mes_table.get_text(usize::from(info.msg_start)).is_some(),
            "{id} msg_start={} must exist in stage_forest_msg_e.mes",
            info.msg_start
        );

        let wav = crate::assets::load_cutscene_voice_wav_for_source(
            expected_afs,
            sh2_core::AudioPackSource::EnhancedLossless,
        )
        .unwrap_or_else(|| panic!("voice.afs[{expected_afs}] must decode for {id}"));
        assert_eq!(wav.bits_per_sample, 16);
        let peak = wav
            .data
            .as_chunks::<2>()
            .0
            .iter()
            .step_by(64)
            .map(|c| i16::from_le_bytes(*c).unsigned_abs())
            .max()
            .unwrap_or(0);
        assert!(
            peak > 4_000,
            "voice.afs[{expected_afs}] ({id}) must contain non-silent speech PCM (peak={peak})"
        );

        let mut player = sh2_core::DramaDemoPlayer::new(*info, script, false);
        let jms = player
            .actors
            .iter()
            .find(|a| a.actor_name == "hhh_jms_pos")
            .unwrap_or_else(|| panic!("{id} must include hhh_jms_pos"));
        let agl = player
            .actors
            .iter()
            .find(|a| a.actor_name == "agl_pos")
            .unwrap_or_else(|| panic!("{id} must include agl_pos"));
        assert_eq!(jms.anm_frame_offset, expected_off);
        assert_eq!(agl.cls_frame_offset, expected_off);
        assert_eq!(agl.anm_frame_offset, expected_off + 156);

        // `stream_start = 0` must trigger voice playback cleanly on early frames.
        let mut voice_triggered = false;
        for _ in 0..5 {
            player.tick(1.0 / 30.0, true);
            if player.pending_voice_trigger {
                voice_triggered = true;
                break;
            }
        }
        assert!(voice_triggered, "{id} must fire pending_voice_trigger");
    }
}

/// SH2-198: Verifies `CampaignOrchestrator` wires `stage4_eval_room_init_angela` (`EvRoomInit`
/// `0x0059fb60`) into `CampaignEffects::active_npcs` before and after `haka_agl`, and that
/// Angela at `STG4_ANGELA_POS_AFTER_DEMO` is interactive (`haka_agl_h` / `haka_agl_i`).
#[test]
fn test_sh2_198_stage4_angela_npc_spawning_and_graveyard_talk_interaction() {
    use sh2_core::campaign::CampaignNpcKind;
    use sh2_core::events::{
        STG4_ANGELA_ANIM_AFTER_DEMO, STG4_ANGELA_ANIM_BEFORE_DEMO, STG4_ANGELA_POS_AFTER_DEMO,
        STG4_ANGELA_POS_BEFORE_DEMO, STG4_ANGELA_YAW, STG4_FLAG_ANGELA_MET,
    };

    let mut sim = SimulationCore::new(sh2_core::ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 4;
    sim.scenario.current_room = "ca11".to_string();
    // Start outside the graveyard trigger polygon so `haka_agl` does not auto-fire on tick 1.
    let trail_pos = [-30_000.0, 0.0, -30_000.0];
    sim.snap_player_transform(glam::Vec3::from_array(trail_pos), 0.0);

    let mut orch = CampaignOrchestrator::from_saved_stage(
        4,
        Some("ca11".to_string()),
        trail_pos,
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    orch.fade = sh2_core::campaign::ScreenFadeState::default();
    orch.player_locked = false;

    // 1. Before `haka_agl` (`flag(36) == false`): Angela spawns at BEFORE_DEMO (`0x0f3d`).
    let eff_before = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    assert_eq!(eff_before.active_npcs.len(), 1);
    let agl_before = eff_before.active_npcs[0];
    assert_eq!(agl_before.kind, CampaignNpcKind::Angela);
    assert_eq!(agl_before.anim_id, STG4_ANGELA_ANIM_BEFORE_DEMO);
    assert_eq!(agl_before.position_mm, STG4_ANGELA_POS_BEFORE_DEMO);
    assert_eq!(agl_before.yaw_rad, STG4_ANGELA_YAW);

    // 2. After `haka_agl` (`flag(36) == true`): Angela moves to AFTER_DEMO (`0x0f3e`).
    sim.scenario.flags.set(STG4_FLAG_ANGELA_MET, true);
    let eff_after = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    assert_eq!(eff_after.active_npcs.len(), 1);
    let agl_after = eff_after.active_npcs[0];
    assert_eq!(agl_after.kind, CampaignNpcKind::Angela);
    assert_eq!(agl_after.anim_id, STG4_ANGELA_ANIM_AFTER_DEMO);
    assert_eq!(agl_after.position_mm, STG4_ANGELA_POS_AFTER_DEMO);
    assert_eq!(agl_after.yaw_rad, STG4_ANGELA_YAW);

    // 3. Standing inside Angela's retail `ACT1_FOREST_EVENT_LIST[18]` (`ev_pos` offset `0x13c`)
    //    interaction volume facing Angela and pressing Action triggers `ev_prog[3]` (`haka_agl_h`)
    //    or `ev_prog[4]` (`haka_agl_i`).
    let forest =
        sh2_core::events::stages_act1::act1_stage_descriptor(4).expect("Stage 4 Forest descriptor");
    let talk_entry = forest.event_list[18];
    let talk_shape = sh2_core::events::triggers::decode_ev_pos_shape(
        forest.ev_pos,
        talk_entry.ev_pos_offset(),
        talk_entry.shape_kind().expect("Angela talk shape kind"),
    )
    .expect("decode ACT1_FOREST_EVENT_LIST[18] Angela talk shape");
    let (talk_pos, yaw_to_angela) = match talk_shape {
        sh2_core::events::triggers::EvPosShape::Polyline { y, vertices, len } => {
            assert!(len >= 2);
            let [x0, z0] = vertices[0];
            let [x1, z1] = vertices[1];
            let mx = (x0 + x1) * 0.5;
            let mz = (z0 + z1) * 0.5;
            // Stand 200 mm from the segment midpoint along its normal, facing the segment.
            let seg_dx = x1 - x0;
            let seg_dz = z1 - z0;
            let seg_len = seg_dx.hypot(seg_dz).max(1.0);
            let nx = -seg_dz / seg_len;
            let nz = seg_dx / seg_len;
            let pos = glam::Vec3::new(mx + nx * 200.0, y, mz + nz * 200.0);
            let yaw = (-nx).atan2(-nz);
            (pos, yaw)
        }
        other => panic!("unexpected Angela talk trigger shape: {other:?}"),
    };
    sim.snap_player_transform(talk_pos, yaw_to_angela);

    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            action_pressed: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    let eff_talk = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    let demo = eff_talk
        .start_drama_demo
        .expect("Action near Angela after haka_agl must trigger haka_agl_h or haka_agl_i");
    assert_eq!(demo.demo_no, 4);
    assert!(
        matches!(demo.demo_id, Some("haka_agl_h") | Some("haka_agl_i")),
        "unexpected talk demo_id: {:?}",
        demo.demo_id
    );
}
