//! Bounded LRU `voice.afs` [`PreparedSfx`] cache and time-range frame slicing for [`MenuAudioBank`]
//! (`SH2-62`, `SH2-176`, `SH2-297`).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::sync::Arc;

use sh2_assets::formats::sound::{decode_afs_slice_to_wav, parse_afs_index};

use crate::dsp_resample::{prepare_wav_entry_48k, PreparedSfx};
use crate::menu_sfx::{MenuAudioBank, CORE_VOICE_AFS_INDICES, VOICE_AFS_LRU_CAPACITY};

/// Extracts a `[start_sec, end_sec)` time range from an already-prepared [`PreparedSfx`] without
/// re-decoding or re-resampling raw WAV bytes (`SH2-297`).
#[must_use]
pub fn slice_prepared_sfx_time_range(
    prepared: &PreparedSfx,
    start_sec: f32,
    end_sec: f32,
) -> PreparedSfx {
    let sr = prepared.sample_rate.max(1) as f64;
    let total = prepared.frames.len();
    let start_frame = ((start_sec.max(0.0) as f64) * sr).round() as usize;
    let end_frame = ((end_sec.max(0.0) as f64) * sr).round() as usize;
    let clamped_start = start_frame.min(total);
    let clamped_end = end_frame.clamp(clamped_start, total);
    PreparedSfx {
        sample_rate: prepared.sample_rate,
        frames: Arc::from(&prepared.frames[clamped_start..clamped_end]),
        loop_region: None,
    }
}

impl MenuAudioBank {
    /// Moves `entry_index` to the most-recently-used position in [`Self::voice_afs_lru`].
    fn touch_voice_afs_lru(&mut self, entry_index: usize) {
        if let Some(pos) = self
            .voice_afs_lru
            .iter()
            .position(|&idx| idx == entry_index)
        {
            self.voice_afs_lru.remove(pos);
        }
        self.voice_afs_lru.push_back(entry_index);
    }

    /// Inserts a pre-resampled 48 kHz [`PreparedSfx`] `voice.afs` entry into [`Self::voice_afs_sfx`],
    /// enforcing [`VOICE_AFS_LRU_CAPACITY`] by evicting the least-recently-used non-core entry
    /// (`SH2-176`, `SH2-297`).
    pub fn insert_voice_afs_entry(&mut self, entry_index: usize, prepared: PreparedSfx) {
        self.voice_afs_sfx.insert(entry_index, prepared);
        self.touch_voice_afs_lru(entry_index);
        while self.voice_afs_sfx.len() > VOICE_AFS_LRU_CAPACITY {
            let evict_pos = self
                .voice_afs_lru
                .iter()
                .position(|idx| !CORE_VOICE_AFS_INDICES.contains(idx))
                .unwrap_or(0);
            if let Some(evicted_idx) = self.voice_afs_lru.remove(evict_pos) {
                self.voice_afs_sfx.remove(&evicted_idx);
            } else {
                break;
            }
        }
    }

    /// Evicts all non-core cached `voice.afs` entries (retaining only [`CORE_VOICE_AFS_INDICES`])
    /// to reclaim multi-MB decoded voice/SFX buffers on room or stage transitions (`SH2-176`).
    pub fn clear_non_core_voice_afs_cache(&mut self) {
        self.voice_afs_sfx
            .retain(|idx, _| CORE_VOICE_AFS_INDICES.contains(idx));
        self.voice_afs_lru
            .retain(|idx| CORE_VOICE_AFS_INDICES.contains(idx));
    }

    /// Lazily loads, prepares to 48 kHz, and caches a single entry (`0..=158`) from `voice.afs`
    /// on disk (`SH2-62`, `SH2-176`, `SH2-297`).
    ///
    /// Reuses the cached [`sh2_assets::formats::sound::AfsArchiveIndex`] and returns a zero-copy
    /// [`PreparedSfx`] (`Arc<[Frame]>`) so repeated triggers perform zero resampling or PCM cloning.
    pub fn load_voice_afs_entry(&mut self, entry_index: usize) -> Option<PreparedSfx> {
        if let Some(cached) = self.voice_afs_sfx.get(&entry_index).cloned() {
            self.touch_voice_afs_lru(entry_index);
            return Some(cached);
        }
        let afs_path = self.voice_afs_path.as_ref()?.clone();
        let mut file = File::open(&afs_path).ok()?;
        if self.voice_afs_index.is_none() {
            let mut header_buf = vec![0u8; 2048];
            let n = file.read(&mut header_buf).ok()?;
            header_buf.truncate(n);
            self.voice_afs_index = Some(parse_afs_index(&header_buf).ok()?);
        }
        let desc = *self.voice_afs_index.as_ref()?.get(entry_index)?;
        if desc.length == 0 || desc.length > 32 * 1024 * 1024 {
            return None;
        }
        let mut slice = vec![0u8; desc.length as usize];
        file.seek(SeekFrom::Start(desc.offset as u64)).ok()?;
        file.read_exact(&mut slice).ok()?;
        let wav = decode_afs_slice_to_wav(&slice, entry_index as u32).ok()?;
        let prepared = prepare_wav_entry_48k(&wav);
        self.insert_voice_afs_entry(entry_index, prepared.clone());
        Some(prepared)
    }
}
