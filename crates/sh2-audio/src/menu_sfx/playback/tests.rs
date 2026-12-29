//! Unit and retail-asset lifecycle tests for [`MenuAudioBank`] 2D SFX tracking (`SH2-346`, `SH2-452`).

use std::path::PathBuf;
use std::sync::Arc;

use kira::manager::backend::mock::{MockBackend, MockBackendSettings};
use kira::manager::{AudioManager, AudioManagerSettings};
use kira::sound::static_sound::{StaticSoundData, StaticSoundSettings};
use kira::sound::PlaybackState;
use kira::Frame;
use sh2_core::{AudioPackPreference, SurfaceMaterial};

use crate::menu_sfx::{
    MenuAudioBank, SoundCueKind, SDDATA_PREPARED_LRU_CAPACITY, SE_2D_VOICE_TABLE_CAP,
};
use crate::AudioEngine;

fn empty_bank() -> MenuAudioBank {
    MenuAudioBank::new_empty(AudioPackPreference::Auto, SDDATA_PREPARED_LRU_CAPACITY)
}

fn mock_manager() -> AudioManager<MockBackend> {
    AudioManager::<MockBackend>::new(AudioManagerSettings {
        backend_settings: MockBackendSettings { sample_rate: 48000 },
        ..Default::default()
    })
    .expect("MockBackend audio manager")
}

fn advance_backend(manager: &mut AudioManager<MockBackend>, samples: usize) {
    let backend = manager.backend_mut();
    backend.on_start_processing();
    for _ in 0..samples {
        let _ = backend.process();
    }
}

fn make_loop_sound(frames: usize) -> StaticSoundData {
    StaticSoundData {
        sample_rate: 48000,
        frames: Arc::from(vec![Frame::ZERO; frames]),
        settings: StaticSoundSettings::new().loop_region(..),
        slice: None,
    }
}

fn make_dc_loop_sound(frames: usize, amplitude: f32) -> StaticSoundData {
    StaticSoundData {
        sample_rate: 48000,
        frames: Arc::from(vec![Frame::from_mono(amplitude); frames]),
        settings: StaticSoundSettings::new().loop_region(..),
        slice: None,
    }
}

fn make_oneshot_sound(frames: usize) -> StaticSoundData {
    StaticSoundData {
        sample_rate: 48000,
        frames: Arc::from(vec![Frame::ZERO; frames]),
        settings: StaticSoundSettings::new(),
        slice: None,
    }
}

fn make_dc_oneshot_sound(frames: usize, amplitude: f32) -> StaticSoundData {
    StaticSoundData {
        sample_rate: 48000,
        frames: Arc::from(vec![Frame::from_mono(amplitude); frames]),
        settings: StaticSoundSettings::new(),
        slice: None,
    }
}

fn process_and_measure_last(manager: &mut AudioManager<MockBackend>, samples: usize) -> f32 {
    let backend = manager.backend_mut();
    backend.on_start_processing();
    let mut last = Frame::ZERO;
    for _ in 0..samples {
        last = backend.process();
    }
    last.left
}

fn game_data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data")
}

#[test]
fn looping_2d_se_stays_playing_past_buffer_end_and_stops_cleanly() {
    let mut manager = mock_manager();

    // 16-frame looping clip (`0x2742` Forest wind stand-in) and second looping clip (`0x4DB8` Rain)
    let wind_handle = manager
        .play(make_loop_sound(16))
        .expect("play looping wind");
    let rain_handle = manager
        .play(make_loop_sound(16))
        .expect("play looping rain");

    let mut bank = empty_bank();
    bank.active_looping_2d_handles.insert(0x2742, wind_handle);
    bank.active_looping_2d_handles.insert(0x4DB8, rain_handle);

    // Advance well past the 16-frame clip length: looping handles MUST stay Playing.
    advance_backend(&mut manager, 256);
    assert!(bank.is_looping_2d_se_playing(0x2742));
    assert!(bank.is_looping_2d_se_playing(0x4DB8));
    assert!(bank.is_any_se_playing(0x2742));

    // Stop single looping SE (`0x2742`) while keeping `0x4DB8` active.
    assert!(bank.stop_looping_se_id(0x2742));
    assert!(!bank.stop_looping_se_id(0x2742));
    assert!(!bank.is_looping_2d_se_playing(0x2742));
    assert!(bank.is_looping_2d_se_playing(0x4DB8));

    // Stop all remaining looping SEs cleanly (e.g. stage transition).
    bank.stop_all_looping_se();
    assert!(!bank.is_looping_2d_se_playing(0x4DB8));
    assert!(bank.active_looping_2d_handles.is_empty());
}

#[test]
fn sh2_452_tracked_2d_se_duplicate_replace_pause_collect_and_stop_all_lifecycle() {
    let mut manager = mock_manager();
    let mut bank = empty_bank();

    // 1. Track looping `0x4a43` (`sddata[354]`) and verify duplicate restart stops the prior
    //    Kira mixer voice instead of stacking (`FUN_00518620`): mixer stays at 0.25, not 0.50.
    assert!(bank.track_2d_se_handle(
        0x4a43,
        manager.play(make_dc_loop_sound(48_000, 0.25)).unwrap(),
        true
    ));
    let amp_one = process_and_measure_last(&mut manager, 2_400);
    assert!(
        (amp_one - 0.25).abs() < 0.01,
        "expected single 0x4a43 voice = 0.25, got {amp_one}"
    );

    assert!(bank.track_2d_se_handle(
        0x4a43,
        manager.play(make_dc_loop_sound(48_000, 0.25)).unwrap(),
        true
    ));
    // Past the 25 ms fade, the prior voice must be completely silenced (0.25, not 0.50).
    let amp_after_restart = process_and_measure_last(&mut manager, 2_400);
    assert!(
        (amp_after_restart - 0.25).abs() < 0.01,
        "duplicate restart must stop prior voice (expected 0.25, got {amp_after_restart})"
    );
    assert!(bank.is_looping_2d_se_playing(0x4a43));
    assert!(bank.is_any_se_playing(0x4a43));

    // 2. Track non-looping gameplay 2D SE (`0x2b17`), footstep tail, and standalone menu Cancel chime.
    assert!(bank.track_2d_se_handle(
        0x2b17,
        manager
            .play(make_dc_oneshot_sound(48_000 * 2, 0.20))
            .unwrap(),
        false
    ));
    bank.last_footstep_handle = Some(
        manager
            .play(make_dc_oneshot_sound(48_000 * 2, 0.15))
            .unwrap(),
    );
    let menu_cancel_handle = manager
        .play(make_dc_oneshot_sound(48_000 * 2, 0.10))
        .unwrap();

    // 3. `collect_active_se_ids` reports both `0x4a43` and `0x2b17` without duplicates.
    let mut active_ids = Vec::new();
    bank.collect_active_se_ids(&mut active_ids);
    assert!(active_ids.contains(&0x4a43));
    assert!(active_ids.contains(&0x2b17));
    assert_eq!(active_ids.len(), 2);

    // 4. `set_spatial_handles_paused(true/false)` pauses/resumes `0x4a43`, `0x2b17`, and footstep.
    for _ in 0..4 {
        bank.set_spatial_handles_paused(true);
        advance_backend(&mut manager, 768);
    }
    assert_eq!(
        bank.active_looping_2d_handles[&0x4a43].state(),
        PlaybackState::Paused
    );
    assert_eq!(
        bank.active_2d_se_handles[&0x2b17].state(),
        PlaybackState::Paused
    );
    assert_eq!(
        bank.last_footstep_handle.as_ref().unwrap().state(),
        PlaybackState::Paused
    );
    assert_eq!(
        menu_cancel_handle.state(),
        PlaybackState::Playing,
        "standalone menu chime must never be paused with gameplay SE"
    );

    for _ in 0..4 {
        bank.set_spatial_handles_paused(false);
        advance_backend(&mut manager, 768);
    }
    assert_eq!(
        bank.active_looping_2d_handles[&0x4a43].state(),
        PlaybackState::Playing
    );
    assert_eq!(
        bank.active_2d_se_handles[&0x2b17].state(),
        PlaybackState::Playing
    );
    assert_eq!(
        bank.last_footstep_handle.as_ref().unwrap().state(),
        PlaybackState::Playing
    );

    // 5. `stop_looping_se_id` stops `0x4a43` (0.25) in the mixer while leaving `0x2b17` (0.20),
    //    footstep (0.15), and menu cancel (0.10) active (= 0.45).
    assert!(bank.stop_looping_se_id(0x4a43));
    assert!(!bank.is_any_se_playing(0x4a43));
    assert!(bank.is_any_se_playing(0x2b17));
    let amp_without_elevator = process_and_measure_last(&mut manager, 2_400);
    assert!(
        (amp_without_elevator - 0.45).abs() < 0.02,
        "stopping 0x4a43 must silence its mixer voice (expected 0.45, got {amp_without_elevator})"
    );

    // 6. `stop_all_gameplay_se` silences remaining gameplay SE + footstep in the mixer while
    //    only the standalone menu Cancel chime (0.10) survives.
    bank.stop_all_gameplay_se();
    assert!(bank.active_looping_2d_handles.is_empty());
    assert!(bank.active_2d_se_handles.is_empty());
    assert!(bank.last_footstep_handle.is_none());
    let amp_menu_only = process_and_measure_last(&mut manager, 3_200);
    assert!(
        (amp_menu_only - 0.10).abs() < 0.02,
        "only menu cancel chime (0.10) may survive stop_all_gameplay_se(), got {amp_menu_only}"
    );
    assert_eq!(menu_cancel_handle.state(), PlaybackState::Playing);
}

#[test]
fn sh2_452_voice_table_cap_prunes_stopped_and_enforces_32_slots() {
    let mut manager = mock_manager();
    let mut bank = empty_bank();

    // Fill the unified 32-slot table with 16 one-shots + 16 looping voices (`DAT_01d7f350..0x01d7f4d0`).
    let half = SE_2D_VOICE_TABLE_CAP / 2;
    for i in 0..half {
        assert!(bank.track_2d_se_handle(
            0x2000 + i as u32,
            manager.play(make_oneshot_sound(48_000)).unwrap(),
            false
        ));
        assert!(bank.track_2d_se_handle(
            0x4000 + i as u32,
            manager.play(make_loop_sound(48_000)).unwrap(),
            true
        ));
    }
    assert_eq!(
        bank.active_2d_se_handles.len() + bank.active_looping_2d_handles.len(),
        SE_2D_VOICE_TABLE_CAP
    );

    // Both one-shot and looping 33rd allocations must be rejected by the combined 32-slot cap.
    assert!(!bank.has_2d_se_slot_for(0x3000));
    assert!(!bank.track_2d_se_handle(
        0x3000,
        manager.play(make_oneshot_sound(48_000)).unwrap(),
        false
    ));
    assert!(!bank.track_2d_se_handle(0x3001, manager.play(make_loop_sound(48_000)).unwrap(), true));

    // Replacing an already-active ID in either map (even across maps) is still allowed (`FUN_00518620`).
    assert!(bank.has_2d_se_slot_for(0x2000));
    assert!(bank.has_2d_se_slot_for(0x4000));
    assert!(bank.track_2d_se_handle(0x2000, manager.play(make_loop_sound(48_000)).unwrap(), true));
    assert!(!bank.active_2d_se_handles.contains_key(&0x2000));
    assert!(bank.active_looping_2d_handles.contains_key(&0x2000));
    assert_eq!(
        bank.active_2d_se_handles.len() + bank.active_looping_2d_handles.len(),
        SE_2D_VOICE_TABLE_CAP
    );

    // Advance past the 1-second clips: pruning frees all 15 finished one-shot slots.
    advance_backend(&mut manager, 48_064);
    assert!(bank.has_2d_se_slot_for(0x3000));
    assert_eq!(bank.active_2d_se_handles.len(), 0);
    assert_eq!(bank.active_looping_2d_handles.len(), half + 1);
}

#[test]
fn sh2_452_looping_se_replaces_matching_active_2d_se_voice_in_mixer() {
    let mut manager = mock_manager();
    let mut bank = empty_bank();

    assert!(bank.track_2d_se_handle(
        0x4654,
        manager
            .play(make_dc_oneshot_sound(48_000 * 2, 0.30))
            .unwrap(),
        false
    ));
    assert!(bank.is_active_2d_se_playing(0x4654));
    let amp_initial = process_and_measure_last(&mut manager, 2_400);
    assert!((amp_initial - 0.30).abs() < 0.01);

    // Promoting `0x4654` to a looping handle (matching `play_looping_se_id` -> `track_2d_se_handle`)
    // must stop and remove the prior `active_2d_se_handles` voice rather than stacking to 0.60.
    assert!(bank.track_2d_se_handle(
        0x4654,
        manager.play(make_dc_loop_sound(48_000, 0.30)).unwrap(),
        true
    ));
    assert!(!bank.active_2d_se_handles.contains_key(&0x4654));
    assert!(bank.is_looping_2d_se_playing(0x4654));
    let amp_replaced = process_and_measure_last(&mut manager, 2_400);
    assert!(
        (amp_replaced - 0.30).abs() < 0.01,
        "looping replacement must silence prior active_2d_se_handles voice (got {amp_replaced})"
    );
}

#[test]
fn sh2_452_retail_sddata_354_and_356_decode_as_looping_and_stop_cleanly() {
    let data_dir = game_data_dir();
    if !data_dir.join("sound/sddata.bin").exists() {
        eprintln!(
            "Skipping retail sddata test: missing {}",
            data_dir.display()
        );
        return;
    }

    let mut bank = MenuAudioBank::load_from_dirs(&data_dir, None);
    for (se_id, expected_idx) in [(0x4a43u32, 354usize), (0x4654u32, 356usize)] {
        let meta = bank
            .get_sddata_meta(expected_idx)
            .unwrap_or_else(|| panic!("missing sddata[{expected_idx}]"));
        assert!(
            meta.loops,
            "sddata[{expected_idx}] (0x{se_id:04x}) must loop"
        );
        let prepared = bank
            .resolve_prepared_se_id(se_id)
            .unwrap_or_else(|| panic!("unresolved retail se_id 0x{se_id:04x}"));
        assert!(
            prepared.loop_region.is_some(),
            "0x{se_id:04x} PreparedSfx must have loop_region"
        );
        assert!(!prepared.frames.is_empty());
    }

    // Exercise real `AudioEngine` playback path when a host audio device is present.
    if let Ok(mut engine) = AudioEngine::new() {
        assert!(bank
            .play_se_id_mut(&mut engine, 0x4a43, 0.0)
            .expect("play_se_id_mut 0x4a43"));
        assert!(bank.is_looping_2d_se_playing(0x4a43));
        assert!(bank.stop_looping_se_id(0x4a43));
        assert!(!bank.is_looping_2d_se_playing(0x4a43));

        assert!(bank
            .play_looping_se_id(&mut engine, 0x4654, 0.0)
            .expect("play_looping_se_id 0x4654"));
        assert!(bank.set_looping_se_volume(&engine, 0x4654, 0.5));
        assert!(bank.is_looping_2d_se_playing(0x4654));
        assert!(bank.stop_looping_se_id(0x4654));
        assert!(!bank.is_looping_2d_se_playing(0x4654));

        // Verify `play_looping_se_id` stops and replaces a matching `active_2d_se_handles` entry.
        assert!(bank
            .play_se_id_mut(&mut engine, 0x2b17, 0.0)
            .expect("play_se_id_mut 0x2b17"));
        assert!(bank.active_2d_se_handles.contains_key(&0x2b17));
        assert!(bank
            .play_looping_se_id(&mut engine, 0x2b17, 0.0)
            .expect("play_looping_se_id 0x2b17"));
        assert!(!bank.active_2d_se_handles.contains_key(&0x2b17));
        assert!(bank.is_looping_2d_se_playing(0x2b17));
        assert!(bank.stop_looping_se_id(0x2b17));
    }
}

#[test]
fn missing_or_unresolved_bank_lookups_return_none_headlessly() {
    let bank = empty_bank();
    assert!(bank.get_or_prepare_sddata(9999).is_none());
    assert!(bank.resolve_prepared_se_id(0xDEAD).is_none());
    assert!(bank.footstep.is_none());
    assert!(bank.confirm.is_none());
    assert!(bank.cursor_move.is_none());
    assert!(bank.cancel.is_none());
}

#[test]
fn missing_or_unresolved_sfx_returns_none_without_synthetic_beep() {
    let Ok(mut engine) = AudioEngine::new() else {
        return;
    };
    let mut bank = empty_bank();

    let sd = bank
        .play_sddata_index(&mut engine, 9999, 1.0)
        .expect("missing sddata must not error");
    assert!(sd.is_none());

    let se = bank
        .play_se_id(&mut engine, 0xDEAD, 1.0)
        .expect("unresolved se_id must not error");
    assert!(se.is_none());

    let played = bank
        .play_se_id_mut(&mut engine, 0xDEAD, 1.0)
        .expect("unresolved se_id_mut must not error");
    assert!(!played);

    let (_, foot) = bank
        .play_footstep(&mut engine, false, SurfaceMaterial::Concrete, false, 1.0)
        .expect("missing footstep must not error");
    assert!(foot.is_none());
    assert!(bank.last_footstep_handle.is_none());

    assert!(bank
        .play(&mut engine, SoundCueKind::Confirm)
        .expect("missing cue")
        .is_none());
    assert!(
        crate::menu_sfx::play_menu_sound(&mut engine, None, SoundCueKind::Confirm)
            .expect("none bank")
            .is_none()
    );
}
