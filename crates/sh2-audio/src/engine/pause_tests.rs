use super::*;
use kira::manager::backend::mock::{MockBackend, MockBackendSettings};
use kira::manager::{AudioManager, AudioManagerSettings};
use kira::sound::static_sound::{StaticSoundData, StaticSoundSettings};
use kira::sound::PlaybackState;
use kira::Frame;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn mock_audio_engine() -> AudioEngine {
    AudioEngine {
        manager: None,
        bgm_track: None,
        fmv_track: None,
        sfx_track: None,
        sfx_dry_track: None,
        sfx_reverb_bus: None,
        voice_track: None,
        spatial_scene: None,
        listener: None,
        reverb_handle: None,
        spatial_reverb_handle: None,
        current_preset: EnvironmentalPreset::Off,
        current_acoustics: RoomAcousticsProfile::from_preset(EnvironmentalPreset::Off),
        spatial_audio_mode: SpatialAudioMode::ClassicPs2Stereo,
        speaker_config: sh2_core::config::SpeakerConfiguration::Stereo,
        binaural_hrtf_flag: Arc::new(AtomicBool::new(false)),
        acoustic_occlusion_enabled: false,
        occlusion_enabled_flag: Arc::new(AtomicBool::new(false)),
        dynamic_room_acoustics_enabled: false,
        output_ringbuffer: Arc::new(AudioRingBuffer::with_capacity(DEFAULT_RINGBUFFER_FRAMES)),
        active_bgm_handle: None,
        active_bgm_layers: Vec::new(),
        active_bgm_stream: None,
        bgm_paused: false,
        active_radio_tracks: [None, None, None, None],
        radio_paused: false,
        active_fmv_handle: None,
        active_fmv_stream: None,
        active_voice_handle: None,
        voice_paused: false,
        pending_voice_seek_secs: std::cell::Cell::new(None),
        active_dialogue: None,
        master_volume: 1.0,
        bgm_volume: 0.85,
        sfx_volume: 0.9,
        voice_volume: 1.0,
    }
}

fn long_mock_sound() -> StaticSoundData {
    StaticSoundData {
        sample_rate: 48_000,
        frames: Arc::from(vec![Frame::ZERO; 48_000 * 2]),
        settings: StaticSoundSettings::new(),
        slice: None,
    }
}

fn advance_mock_backend(manager: &mut AudioManager<MockBackend>, samples: usize) {
    let backend = manager.backend_mut();
    backend.on_start_processing();
    for _ in 0..samples {
        let _ = backend.process();
    }
}

#[test]
fn set_bgm_paused_is_idempotent_across_per_frame_calls() {
    let mut manager = AudioManager::<MockBackend>::new(AudioManagerSettings {
        backend_settings: MockBackendSettings {
            sample_rate: 48_000,
        },
        ..Default::default()
    })
    .expect("MockBackend audio manager");

    let mut engine = mock_audio_engine();
    engine.active_bgm_handle = Some(manager.play(long_mock_sound()).expect("play bgm"));
    engine.active_bgm_layers = vec![
        manager.play(long_mock_sound()).expect("play layer 0"),
        manager.play(long_mock_sound()).expect("play layer 1"),
    ];
    engine.active_fmv_handle = Some(manager.play(long_mock_sound()).expect("play fmv"));

    assert!(!engine.is_bgm_paused());

    // Call `set_bgm_paused(true)` every 16 ms (768 samples @ 48 kHz) across 8 frames (~128 ms > 40 ms).
    // If `set_bgm_paused` were NOT idempotent, re-issuing `pause(40ms)` every 16 ms would keep
    // resetting the tween and prevent handles from completing their transition to `Paused`.
    for _ in 0..8 {
        engine.set_bgm_paused(true);
        advance_mock_backend(&mut manager, 768);
    }

    assert!(engine.is_bgm_paused());
    assert_eq!(
        engine.active_bgm_handle.as_ref().unwrap().state(),
        PlaybackState::Paused
    );
    assert!(engine
        .active_bgm_layers
        .iter()
        .all(|h| h.state() == PlaybackState::Paused));
    assert_eq!(
        engine.active_fmv_handle.as_ref().unwrap().state(),
        PlaybackState::Paused
    );

    // Call `set_bgm_paused(false)` every 16 ms across 8 frames; all handles must reach `Playing`.
    for _ in 0..8 {
        engine.set_bgm_paused(false);
        advance_mock_backend(&mut manager, 768);
    }

    assert!(!engine.is_bgm_paused());
    assert_eq!(
        engine.active_bgm_handle.as_ref().unwrap().state(),
        PlaybackState::Playing
    );
    assert!(engine
        .active_bgm_layers
        .iter()
        .all(|h| h.state() == PlaybackState::Playing));
    assert_eq!(
        engine.active_fmv_handle.as_ref().unwrap().state(),
        PlaybackState::Playing
    );
}

#[test]
fn set_radio_paused_is_idempotent_across_all_four_tracks() {
    let mut manager = AudioManager::<MockBackend>::new(AudioManagerSettings {
        backend_settings: MockBackendSettings {
            sample_rate: 48_000,
        },
        ..Default::default()
    })
    .expect("MockBackend audio manager");

    let mut engine = mock_audio_engine();
    for slot in &mut engine.active_radio_tracks {
        *slot = Some(manager.play(long_mock_sound()).expect("play radio track"));
    }

    assert!(!engine.is_radio_paused());

    // Call `set_radio_paused(true)` every 16 ms across 6 frames (~96 ms > 30 ms tween).
    for _ in 0..6 {
        engine.set_radio_paused(true);
        advance_mock_backend(&mut manager, 768);
    }

    assert!(engine.is_radio_paused());
    for slot in &engine.active_radio_tracks {
        assert_eq!(slot.as_ref().unwrap().state(), PlaybackState::Paused);
    }

    // Resume across 6 per-frame calls; all 4 tracks must return to `Playing`.
    for _ in 0..6 {
        engine.set_radio_paused(false);
        advance_mock_backend(&mut manager, 768);
    }

    assert!(!engine.is_radio_paused());
    for slot in &engine.active_radio_tracks {
        assert_eq!(slot.as_ref().unwrap().state(), PlaybackState::Playing);
    }
}
