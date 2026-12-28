//! Integration & golden-vector tests for SH2-426 cutscene dialogue, pre-roll seek, and stale
//! voice-handle sync parity against retail `sh2pc.exe`, `voice.afs`, and `.mes` tables.

use std::path::PathBuf;

use sh2_assets::formats::demo::{DemoDdsFile, DemoDdsHeader, DemoFrameRecord};
use sh2_assets::formats::mes::parse_mes;
use sh2_assets::formats::sound::parse_afs_index;
use sh2_core::cutscene::{
    find_drama_demo_by_id, DemoVoiceBufferState, DramaDemoPlayer, DramaDemoStep, SubtitleWindow,
    CUTSCENE_NATIVE_FPS,
};

fn minimal_demo_script(total_frames: u32) -> DemoDdsFile {
    DemoDdsFile {
        header: DemoDdsHeader {
            version_a: 0.0,
            version_b: 0.0,
            total_frames,
            total_objects: 0,
            point_light_count: 0,
            spot_light_count: 0,
            inf_light_count: 0,
            character_names: Vec::new(),
        },
        records: vec![DemoFrameRecord {
            frame: 0,
            is_cut: false,
            trigger_animations: false,
            flag_14: false,
            camera_ops: Vec::new(),
            light_ops: Vec::new(),
            char_ops: Vec::new(),
        }],
        animation_trigger_frames: Vec::new(),
    }
}

fn retail_root() -> Option<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.parent()?.parent()?;
    let root = workspace_root.join("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    root.exists().then_some(root)
}

#[test]
fn sh2_426_ikiteruka_1_and_2_match_sh2pc_playinfo_and_subtitle_tables() {
    let part1 = find_drama_demo_by_id("ikiteruka_1").expect("ikiteruka_1 must exist in catalog");
    assert_eq!(part1.demo_no, 63);
    assert_eq!(part1.stream_no, 60092);
    assert_eq!(part1.voice_afs_index(), Some(92));
    assert_eq!(part1.stream_start, 278);
    assert_eq!(part1.stream_seek_frames, 0);
    assert_eq!(part1.msg_start, 3);
    assert_eq!(
        part1.subtitle_windows,
        &[
            SubtitleWindow::new(0, 278, 341),
            SubtitleWindow::new(1, 341, 443),
            SubtitleWindow::new(2, 443, 497),
            SubtitleWindow::new(3, 497, 593),
            SubtitleWindow::new(4, 668, 713),
            SubtitleWindow::new(5, 728, 875),
            SubtitleWindow::new(6, 875, 962),
            SubtitleWindow::new(7, 962, 1028),
            SubtitleWindow::new(8, 1028, 1109),
            SubtitleWindow::new(9, 1109, 1208),
        ]
    );

    let part2 = find_drama_demo_by_id("ikiteruka_2").expect("ikiteruka_2 must exist in catalog");
    assert_eq!(part2.demo_no, 64);
    assert_eq!(part2.stream_no, 60093);
    assert_eq!(part2.voice_afs_index(), Some(93));
    assert_eq!(part2.stream_start, 6);
    assert_eq!(part2.stream_seek_frames, 0);
    assert_eq!(part2.msg_start, 31);
    assert_eq!(
        part2.subtitle_windows,
        &[
            SubtitleWindow::new(0, 6, 78),
            SubtitleWindow::new(1, 78, 177),
            SubtitleWindow::new(2, 177, 225),
            SubtitleWindow::new(3, 225, 327),
            SubtitleWindow::new(4, 327, 408),
            SubtitleWindow::new(5, 408, 501),
        ]
    );
}

#[test]
fn sh2_426_piano_lau_has_212_frame_preroll_seek_offset() {
    let piano_b = find_drama_demo_by_id("piano_lau").expect("piano_lau must exist in catalog");
    assert_eq!(piano_b.demo_no, 78);
    assert_eq!(piano_b.stream_no, 60105);
    assert_eq!(piano_b.voice_afs_index(), Some(105));
    assert_eq!(piano_b.stream_start, 0);
    assert_eq!(piano_b.stream_seek_frames, 212);
    assert!((piano_b.stream_seek_secs() - (212.0 / 30.0)).abs() < 1e-6);

    let piano_e = find_drama_demo_by_id("piano_lau_e").expect("piano_lau_e must exist in catalog");
    assert_eq!(piano_e.stream_no, 60106);
    assert_eq!(piano_e.stream_start, 30);
    assert_eq!(piano_e.stream_seek_frames, 0);

    // Seeking `voice.afs[105]` to `212 / 30.0` s must keep `piano_lau_b` aligned near frame 1
    // rather than jumping forward by 212 frames and skipping lines 30 & 31.
    let mut player = DramaDemoPlayer::new(*piano_b, minimal_demo_script(1679), false);
    player.voice_preload_requested = true;
    player.voice_started = true;
    player.pending_voice_trigger = false;
    player.tick_with_voice_buffer_sync(
        1.0 / CUTSCENE_NATIVE_FPS,
        true,
        Some(212.0 / CUTSCENE_NATIVE_FPS),
        DemoVoiceBufferState::Playing,
    );
    assert_eq!(player.step, DramaDemoStep::Playing);
    assert!(
        player.scene_frame < 5.0,
        "piano_lau must stay near frame 1 at seek start (got {})",
        player.scene_frame
    );
}

#[test]
fn sh2_426_kagikeri_ignores_stale_voice_position_while_trigger_pending() {
    let info = find_drama_demo_by_id("kagikeri").expect("kagikeri must exist in catalog");
    assert_eq!(info.stream_start, 25);

    let mut player = DramaDemoPlayer::new(*info, minimal_demo_script(633), false);
    // Tick 1 at frame 25 requests preload (`0x80`).
    player.scene_frame = 25.0;
    player.msg_frame = 25.0;
    player.tick_with_voice_buffer_sync(
        1.0 / CUTSCENE_NATIVE_FPS,
        true,
        Some(28.0),
        DemoVoiceBufferState::Playing,
    );
    assert!(player.voice_preload_requested);
    assert!(!player.voice_started);

    // Tick 2 flips `voice_started = true` and `pending_voice_trigger = true` while a stale
    // `voice.afs[48]` handle from `gero_edi` still reports 28.0 s (`want = 25 + 1 + 840 = 866 >= 633`).
    // Guard must keep `kagikeri` playing at frame ~27 instead of auto-skipping.
    player.tick_with_voice_buffer_sync(
        1.0 / CUTSCENE_NATIVE_FPS,
        true,
        Some(28.0),
        DemoVoiceBufferState::Playing,
    );
    assert!(player.voice_started);
    assert!(player.pending_voice_trigger);
    assert_eq!(player.step, DramaDemoStep::Playing);
    assert!(
        player.scene_frame < 30.0,
        "stale voice handle must not advance/skip kagikeri (got frame {})",
        player.scene_frame
    );

    // Once `step_cutscene_player` starts the new `voice.afs[67]` stream and clears
    // `pending_voice_trigger`, clock sync resumes cleanly.
    player.pending_voice_trigger = false;
    player.tick_with_voice_buffer_sync(
        1.0 / CUTSCENE_NATIVE_FPS,
        true,
        Some(0.2),
        DemoVoiceBufferState::Playing,
    );
    assert_eq!(player.step, DramaDemoStep::Playing);
    assert!(
        (player.msg_frame - 32.0).abs() < 1.0,
        "expected resync to stream_start+1+0.2*30=32, got {}",
        player.msg_frame
    );
}

#[test]
fn sh2_426_retail_voice_afs_and_mes_entries_match_catalog_indices() {
    let Some(root) = retail_root() else {
        eprintln!("Skipping retail-asset test: Silent Hill 2 retail data not found");
        return;
    };

    let afs_bytes =
        std::fs::read(root.join("data/sound/adx/voice/voice.afs")).expect("read voice.afs");
    let afs = parse_afs_index(&afs_bytes).expect("parse voice.afs");

    // Verify `voice.afs[92]`, `[93]`, and `[105]` exist and are valid ADX streams with durations
    // matching `ikiteruka_1` (31.08s), `ikiteruka_2` (17.63s), and `piano_lau_b` (58.06s > 7.07s).
    for (idx, min_secs) in [(92usize, 30.0f64), (93, 17.0), (105, 57.0)] {
        let slice = afs
            .slice_entry(&afs_bytes, idx)
            .expect("voice.afs entry must exist");
        assert_eq!(&slice[0..2], &[0x80, 0x00], "voice.afs[{idx}] must be ADX");
        let sample_rate = u32::from_be_bytes([slice[8], slice[9], slice[10], slice[11]]);
        let total_samples = u32::from_be_bytes([slice[12], slice[13], slice[14], slice[15]]);
        let dur = f64::from(total_samples) / f64::from(sample_rate.max(1));
        assert!(
            dur >= min_secs,
            "voice.afs[{idx}] duration {dur:.2}s shorter than expected {min_secs:.2}s"
        );
    }

    // Verify decoded `.mes` dialogue lines for `ikiteruka_1` (`3..=12`) and `ikiteruka_2` (`31..=36`).
    let lab_bytes = std::fs::read(root.join("data/etc/message/stage_labyrinth_w_msg_e.mes"))
        .expect("read stage_labyrinth_w_msg_e.mes");
    let lab_mes = parse_mes(&lab_bytes).expect("parse stage_labyrinth_w_msg_e.mes");
    assert!(lab_mes
        .get_text(3)
        .expect("msg 3")
        .contains("You're alive!"));
    assert!(lab_mes
        .get_text(12)
        .expect("msg 12")
        .contains("Don't you remember?"));
    assert!(lab_mes
        .get_text(31)
        .expect("msg 31")
        .contains("Don't you want to touch me?"));
    assert!(lab_mes
        .get_text(36)
        .expect("msg 36")
        .contains("I'll be there soon."));

    // Verify decoded `.mes` dialogue lines for `piano_lau_b` (`30..=45`).
    let hotel_bytes = std::fs::read(root.join("data/etc/message/stage_hotel_1f_f_msg_e.mes"))
        .expect("read stage_hotel_1f_f_msg_e.mes");
    let hotel_mes = parse_mes(&hotel_bytes).expect("parse stage_hotel_1f_f_msg_e.mes");
    assert!(hotel_mes
        .get_text(30)
        .expect("msg 30")
        .contains("Did I scare you?"));
    assert!(hotel_mes
        .get_text(45)
        .expect("msg 45")
        .contains("I took it from her locker."));
}
