use super::*;
use kira::manager::backend::mock::{MockBackend, MockBackendSettings};
use kira::manager::{AudioManager, AudioManagerSettings};
use kira::sound::static_sound::{StaticSoundData, StaticSoundSettings};
use kira::Frame;
use sh2_core::AudioPackPreference;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

fn empty_bank() -> MenuAudioBank {
    MenuAudioBank {
        loaded_source: AudioPackPreference::Auto,
        sddata_path: None,
        voice_afs_path: None,
        voice_afs_index: None,
        data_root: None,
        ee_root: None,
        entries: Vec::new(),
        prepared_sddata: Vec::new(),
        voice_afs_sfx: HashMap::new(),
        voice_afs_lru: VecDeque::new(),
        cursor_move: None,
        confirm: None,
        cancel: None,
        game_start: None,
        save_sound: None,
        flashlight_on: None,
        flashlight_off: None,
        closet_bonus_audio: None,
        machi_steps_audio: None,
        footstep: None,
        step_parity: false,
        last_footstep_handle: None,
        active_cut_audio_handle: None,
        active_looping_2d_handles: HashMap::new(),
        active_spatial_handles: HashMap::new(),
        active_spatial_voices: HashMap::new(),
        spatial_handles_paused: false,
    }
}

#[test]
fn prune_stopped_spatial_handles_removes_finished_and_keeps_playing() {
    let mut manager = AudioManager::<MockBackend>::new(AudioManagerSettings {
        backend_settings: MockBackendSettings { sample_rate: 48000 },
        ..Default::default()
    })
    .expect("MockBackend audio manager");

    // Short 4-frame one-shot and long 48000-frame sound
    let short_sound = StaticSoundData {
        sample_rate: 48000,
        frames: Arc::from(vec![Frame::ZERO; 4]),
        settings: StaticSoundSettings::new(),
        slice: None,
    };
    let long_sound = StaticSoundData {
        sample_rate: 48000,
        frames: Arc::from(vec![Frame::ZERO; 48000]),
        settings: StaticSoundSettings::new(),
        slice: None,
    };

    let short_handle = manager.play(short_sound).expect("play short");
    let long_handle = manager.play(long_sound).expect("play long");

    let mut bank = empty_bank();
    bank.active_spatial_handles.insert(1001, short_handle);
    bank.active_spatial_handles.insert(1002, long_handle);
    assert_eq!(bank.active_spatial_handles.len(), 2);

    // Advance MockBackend by 64 samples so the 4-frame one-shot finishes (`PlaybackState::Stopped`)
    let backend = manager.backend_mut();
    backend.on_start_processing();
    for _ in 0..64 {
        let _ = backend.process();
    }

    bank.prune_stopped_spatial_handles();
    assert!(!bank.active_spatial_handles.contains_key(&1001));
    assert!(bank.active_spatial_handles.contains_key(&1002));
    assert_eq!(bank.active_spatial_handles.len(), 1);
}

#[test]
fn evaluate_world_occlusion_gated_skips_raycast_in_vanilla_ps2_mode() {
    let world = CollisionWorld::create_synthetic_room(6000.0, 6000.0, 2000.0, 600.0, 600.0);
    let listener = Vec3::new(0.0, 0.0, -1500.0);
    let source = Vec3::new(0.0, -400.0, 1500.0);

    // Vanilla PS2 mode (`occlusion_enabled = false`) skips raycasting and returns unoccluded params.
    let vanilla = evaluate_world_occlusion_gated(Some(&world), source, listener, false, false);
    assert_eq!(vanilla, OcclusionDspParams::unoccluded());

    // Enhanced occlusion mode (`occlusion_enabled = true`) raycasts the `.cld` pillar and attenuates.
    let enhanced = evaluate_world_occlusion_gated(Some(&world), source, listener, false, true);
    assert!(enhanced.occluded);
    assert!(enhanced.dry_cutoff_hz < OcclusionDspParams::unoccluded().dry_cutoff_hz);
    assert!(enhanced.dry_gain_scale < 1.0);
}

#[test]
fn managed_2d_play2d_looping_keeps_non_smpl_clip_playing_past_buffer_end() {
    use crate::se_manager::{
        SeBackendAction, SeListenerContext, SePoolManager, SE_FLAG_MANAGED_2D, SE_FLAG_NO_DISTANCE,
    };

    // 1. Verify `SePoolManager::call_pos` sets `looping: true` for managed 2D loops
    //    (e.g. `0x3E80` TV static and `0x3CF0` Toluca Lake) and `looping: false` for one-shots.
    let mut pool = SePoolManager::with_retail_change_list();
    let listener = SeListenerContext {
        camera_pos: Vec3::ZERO,
        player_pos: Vec3::ZERO,
        wvs_matrix: glam::Mat4::IDENTITY,
        room_id: 0x18,
    };
    let mut actions = Vec::new();
    let _ = pool.call_pos(
        0.3,
        0x3E80,
        Some(Vec3::new(-58_082.375, -356.5, 19_011.39)),
        SE_FLAG_NO_DISTANCE | SE_FLAG_MANAGED_2D,
        &listener,
        &mut actions,
    );
    assert!(matches!(
        actions[0],
        SeBackendAction::Play2d {
            se_id: 0x3E80,
            looping: true,
            ..
        }
    ));

    actions.clear();
    let _ = pool.call_pos(
        1.0,
        0x3CF0,
        None,
        SE_FLAG_NO_DISTANCE | SE_FLAG_MANAGED_2D,
        &listener,
        &mut actions,
    );
    assert!(matches!(
        actions[0],
        SeBackendAction::Play2d {
            se_id: 0x3CF0,
            looping: true,
            ..
        }
    ));

    actions.clear();
    let _ = pool.call_pos(1.0, 0x2716, None, 0, &listener, &mut actions);
    assert!(matches!(
        actions[0],
        SeBackendAction::Play2d {
            se_id: 0x2716,
            looping: false,
            ..
        }
    ));

    // 2. Verify Kira `MockBackend` keeps a non-`smpl` (`loop_region: None`) 16-frame clip
    //    in `PlaybackState::Playing` past its buffer end when `looping == true`, while a
    //    non-looping clip stops.
    let mut manager = AudioManager::<MockBackend>::new(AudioManagerSettings {
        backend_settings: MockBackendSettings { sample_rate: 48000 },
        ..Default::default()
    })
    .expect("MockBackend audio manager");

    let build_settings = |looping: bool| {
        let mut s = StaticSoundSettings::new();
        if looping {
            s = s.loop_region(..);
        }
        s
    };
    let managed_clip = StaticSoundData {
        sample_rate: 48000,
        frames: Arc::from(vec![Frame::ZERO; 16]),
        settings: build_settings(true),
        slice: None,
    };
    let oneshot_clip = StaticSoundData {
        sample_rate: 48000,
        frames: Arc::from(vec![Frame::ZERO; 16]),
        settings: build_settings(false),
        slice: None,
    };

    let managed_handle = manager.play(managed_clip).expect("play managed 2D loop");
    let oneshot_handle = manager.play(oneshot_clip).expect("play 2D oneshot");

    let mut bank = empty_bank();
    bank.active_spatial_handles.insert(0x3E80, managed_handle);
    bank.active_spatial_handles.insert(0x2716, oneshot_handle);

    let backend = manager.backend_mut();
    backend.on_start_processing();
    for _ in 0..256 {
        let _ = backend.process();
    }

    assert!(
        bank.is_2d_se_playing(0x3E80),
        "Non-smpl managed 2D loop 0x3E80 must remain Playing past its buffer end"
    );
    assert!(
        !bank.is_2d_se_playing(0x2716),
        "Non-looping one-shot 0x2716 must stop after its 16-frame buffer ends"
    );
}

#[test]
fn set_spatial_handles_paused_is_idempotent_across_per_frame_calls() {
    use kira::sound::PlaybackState;

    let mut manager = AudioManager::<MockBackend>::new(AudioManagerSettings {
        backend_settings: MockBackendSettings { sample_rate: 48000 },
        ..Default::default()
    })
    .expect("MockBackend audio manager");

    let long_sound = || StaticSoundData {
        sample_rate: 48000,
        frames: Arc::from(vec![Frame::ZERO; 48000 * 2]),
        settings: StaticSoundSettings::new(),
        slice: None,
    };

    let mut bank = empty_bank();
    bank.active_looping_2d_handles
        .insert(0x2742, manager.play(long_sound()).expect("play 2d loop"));
    bank.active_spatial_handles
        .insert(0x3E80, manager.play(long_sound()).expect("play spatial"));
    assert!(!bank.is_spatial_handles_paused());

    // Call `set_spatial_handles_paused(true)` every 16 ms (768 samples @ 48 kHz) across 6 frames
    // (~96 ms > 30 ms tween). If not idempotent, re-calling `pause(30ms)` every frame would reset
    // the tween and prevent handles from reaching `PlaybackState::Paused`.
    for _ in 0..6 {
        bank.set_spatial_handles_paused(true);
        let backend = manager.backend_mut();
        backend.on_start_processing();
        for _ in 0..768 {
            let _ = backend.process();
        }
    }

    assert!(bank.is_spatial_handles_paused());
    assert_eq!(
        bank.active_looping_2d_handles[&0x2742].state(),
        PlaybackState::Paused
    );
    assert_eq!(
        bank.active_spatial_handles[&0x3E80].state(),
        PlaybackState::Paused
    );

    // Call `set_spatial_handles_paused(false)` every 16 ms across 6 frames -> must reach `Playing`.
    for _ in 0..6 {
        bank.set_spatial_handles_paused(false);
        let backend = manager.backend_mut();
        backend.on_start_processing();
        for _ in 0..768 {
            let _ = backend.process();
        }
    }

    assert!(!bank.is_spatial_handles_paused());
    assert_eq!(
        bank.active_looping_2d_handles[&0x2742].state(),
        PlaybackState::Playing
    );
    assert_eq!(
        bank.active_spatial_handles[&0x3E80].state(),
        PlaybackState::Playing
    );
}
