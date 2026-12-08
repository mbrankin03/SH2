use super::*;

fn dummy_wav(id: u32) -> WavEntry {
    WavEntry {
        id,
        channels: 1,
        sample_rate: 22050,
        bits_per_sample: 16,
        loops: false,
        loop_start: 0,
        loop_end: 0,
        data: vec![0u8; 64],
    }
}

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
fn voice_afs_cache_enforces_lru_cap_preserves_core_and_reuses_arc() {
    let mut bank = empty_bank();
    // Preload core entries
    for &core_idx in &CORE_VOICE_AFS_INDICES {
        bank.insert_voice_afs_entry(core_idx, Arc::new(dummy_wav(core_idx as u32)));
    }

    // Fill beyond VOICE_AFS_LRU_CAPACITY with non-core entries (100..120)
    for idx in 100..120 {
        bank.insert_voice_afs_entry(idx, Arc::new(dummy_wav(idx as u32)));
        assert!(
            bank.voice_afs_sfx.len() <= VOICE_AFS_LRU_CAPACITY,
            "voice_afs_sfx exceeded LRU cap {} (got {})",
            VOICE_AFS_LRU_CAPACITY,
            bank.voice_afs_sfx.len()
        );
    }

    // Core entries must never be evicted while non-core entries exist
    for &core_idx in &CORE_VOICE_AFS_INDICES {
        assert!(
            bank.voice_afs_sfx.contains_key(&core_idx),
            "core voice.afs entry {core_idx} was unexpectedly evicted"
        );
    }

    // Most recent non-core entries remain, oldest (100) was evicted
    assert!(!bank.voice_afs_sfx.contains_key(&100));
    assert!(bank.voice_afs_sfx.contains_key(&119));

    // Repeated load_voice_afs_entry returns the exact same Arc allocation (no PCM clone)
    let first = bank.load_voice_afs_entry(119).expect("cached entry 119");
    let second = bank.load_voice_afs_entry(119).expect("cached entry 119");
    assert!(Arc::ptr_eq(&first, &second));

    // Stage transition clears non-core entries while retaining core entries
    bank.clear_non_core_voice_afs_cache();
    assert_eq!(bank.voice_afs_sfx.len(), CORE_VOICE_AFS_INDICES.len());
    assert!(!bank.voice_afs_sfx.contains_key(&119));
    for &core_idx in &CORE_VOICE_AFS_INDICES {
        assert!(bank.voice_afs_sfx.contains_key(&core_idx));
    }
}

#[test]
fn prepared_sddata_cache_reuses_arc_and_menu_cues_use_index_refs() {
    let mut bank = empty_bank();
    bank.entries = (0..300).map(|i| dummy_wav(i as u32)).collect();
    bank.prepared_sddata = (0..bank.entries.len()).map(|_| OnceLock::new()).collect();
    bank.cursor_move = Some(SfxSourceRef::SddataIndex(293));
    bank.flashlight_on = Some(SfxSourceRef::extra_wav(dummy_wav(900)));

    // Repeated sddata lookups return the exact same Arc<[Frame]> allocation (zero resampling/copy).
    let p1 = bank
        .get_or_prepare_sddata(293)
        .expect("prepared sddata[293]");
    let p2 = bank
        .resolve_prepared_se_id(10000)
        .expect("prepared se_id 10000 -> sddata[293]");
    assert_eq!(p1.sample_rate, 48_000);
    assert!(Arc::ptr_eq(&p1.frames, &p2.frames));

    // Standalone ExtraWav override also caches and reuses its prepared Arc<[Frame]>.
    let fl_ref = bank.flashlight_on.as_ref().expect("flashlight_on");
    let fl1 = bank.prepare_source_ref(fl_ref).expect("fl1");
    let fl2 = bank.prepare_source_ref(fl_ref).expect("fl2");
    assert!(Arc::ptr_eq(&fl1.frames, &fl2.frames));
}
