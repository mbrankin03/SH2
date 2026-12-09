use std::sync::Arc;

use sh2_assets::formats::sound::{index_sddata_file, SddataEntryMeta};

use super::*;
use crate::menu_sfx::VOICE_AFS_LRU_CAPACITY;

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

fn dummy_prepared(id: u32) -> PreparedSfx {
    prepare_wav_entry_48k(&dummy_wav(id))
}

fn empty_bank() -> MenuAudioBank {
    MenuAudioBank::new_empty(AudioPackPreference::Auto, SDDATA_PREPARED_LRU_CAPACITY)
}

fn build_synthetic_wav_bytes(sample_rate: u32, pcm: &[u8], trailing_loop: bool) -> Vec<u8> {
    let fmt_len = 16u32;
    let data_len = pcm.len() as u32;
    let riff_size = 4 + (8 + fmt_len) + (8 + data_len);
    let mut out = Vec::with_capacity(8 + riff_size as usize + 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&fmt_len.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(pcm);
    out.push(0);
    out.push(if trailing_loop { 1 } else { 0 });
    out
}

#[test]
fn voice_afs_cache_enforces_lru_cap_preserves_core_and_reuses_prepared_arc() {
    let mut bank = empty_bank();
    // Preload core entries as PreparedSfx
    for &core_idx in &CORE_VOICE_AFS_INDICES {
        bank.insert_voice_afs_entry(core_idx, dummy_prepared(core_idx as u32));
    }

    // Fill beyond VOICE_AFS_LRU_CAPACITY with non-core entries (100..120)
    for idx in 100..120 {
        bank.insert_voice_afs_entry(idx, dummy_prepared(idx as u32));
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

    // Repeated load_voice_afs_entry and resolve_prepared_se_id return the exact same Arc<[Frame]>
    let first = bank.load_voice_afs_entry(119).expect("cached entry 119");
    let second = bank.load_voice_afs_entry(119).expect("cached entry 119");
    assert!(Arc::ptr_eq(&first.frames, &second.frames));

    let save_1 = bank.resolve_prepared_se_id(10051).expect("save_sound 35");
    let save_2 = bank.resolve_prepared_se_id(10051).expect("save_sound 35");
    assert!(Arc::ptr_eq(&save_1.frames, &save_2.frames));

    // Stage transition clears non-core entries while retaining core entries
    bank.clear_non_core_voice_afs_cache();
    assert_eq!(bank.voice_afs_sfx.len(), CORE_VOICE_AFS_INDICES.len());
    assert!(!bank.voice_afs_sfx.contains_key(&119));
    for &core_idx in &CORE_VOICE_AFS_INDICES {
        assert!(bank.voice_afs_sfx.contains_key(&core_idx));
    }
}

#[test]
fn prepared_sddata_cache_reuses_arc_and_evicts_lru_entries() {
    let mut bank = MenuAudioBank::new_empty(AudioPackPreference::Auto, 4);
    let wavs: Vec<WavEntry> = (0..300).map(|i| dummy_wav(i as u32)).collect();
    bank.sddata_meta = wavs.iter().map(SddataEntryMeta::from_wav_entry).collect();
    bank.inline_sddata_entries = wavs;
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

    // Fill beyond the 4-entry LRU cap and verify bounded residency + eviction of oldest entry (293).
    for idx in [10, 11, 12, 13, 14] {
        let _ = bank.get_or_prepare_sddata(idx).expect("prepared entry");
        assert!(bank.prepared_sddata_cache_len() <= 4);
    }
    assert_eq!(bank.prepared_sddata_cache_len(), 4);
    let p3 = bank
        .get_or_prepare_sddata(293)
        .expect("re-prepared sddata[293] after eviction");
    assert!(!Arc::ptr_eq(&p1.frames, &p3.frames));

    // Standalone ExtraWav override also caches and reuses its prepared Arc<[Frame]>.
    let fl_ref = bank.flashlight_on.as_ref().expect("flashlight_on");
    let fl1 = bank.prepare_source_ref(fl_ref).expect("fl1");
    let fl2 = bank.prepare_source_ref(fl_ref).expect("fl2");
    assert!(Arc::ptr_eq(&fl1.frames, &fl2.frames));
}

#[test]
fn sddata_disk_offset_index_loads_entries_on_demand_without_inline_pcm() {
    let mut bin = Vec::new();
    let pcm0: Vec<u8> = (0..16i16).flat_map(|s| (s * 500).to_le_bytes()).collect();
    let pcm1: Vec<u8> = (0..24i16).flat_map(|s| (-s * 400).to_le_bytes()).collect();
    bin.extend_from_slice(&build_synthetic_wav_bytes(48_000, &pcm0, false));
    bin.extend_from_slice(&build_synthetic_wav_bytes(16_000, &pcm1, true));

    let tmp = std::env::temp_dir().join(format!(
        "sh2_sddata_index_test_{}_{:?}.bin",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::write(&tmp, &bin).unwrap();

    let meta = index_sddata_file(&tmp).expect("index synthetic sddata.bin");
    assert_eq!(meta.len(), 2);
    assert_eq!(meta[0].sample_rate, 48_000);
    assert!(!meta[0].loops);
    assert_eq!(meta[0].pcm_byte_len as usize, pcm0.len());
    assert_eq!(meta[1].sample_rate, 16_000);
    assert!(meta[1].loops);
    assert_eq!(meta[1].pcm_byte_len as usize, pcm1.len());

    let mut bank = empty_bank();
    bank.sddata_path = Some(tmp.clone());
    bank.sddata_meta = meta;
    assert!(bank.inline_sddata_entries.is_empty());

    let wav1 = bank.load_sddata_wav(1).expect("on-demand read entry 1");
    assert_eq!(wav1.data, pcm1);
    assert!(wav1.loops);

    let prep1 = bank
        .get_or_prepare_sddata(1)
        .expect("on-demand prepare entry 1");
    let prep1_hit = bank
        .get_or_prepare_sddata(1)
        .expect("cached prepare entry 1");
    assert_eq!(prep1.sample_rate, 48_000);
    assert!(Arc::ptr_eq(&prep1.frames, &prep1_hit.frames));

    let _ = std::fs::remove_file(&tmp);
}
