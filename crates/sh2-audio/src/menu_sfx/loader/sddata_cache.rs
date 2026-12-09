//! Bounded LRU `sddata.bin` indexing, on-demand PCM reading, and 48 kHz [`PreparedSfx`] caching
//! for [`MenuAudioBank`] (`SH2-297`).

use sh2_assets::formats::sound::{read_sddata_entry_from_path, SddataEntryMeta, WavEntry};

use crate::dsp_resample::{prepare_wav_entry_48k, PreparedSfx};
use crate::menu_sfx::{MenuAudioBank, SfxSourceRef};
use crate::sfx_bank::resolve_se_id_to_sddata_index;

impl MenuAudioBank {
    /// Returns the number of indexed `sddata.bin` entries (`417` when retail/SH2:EE assets are present).
    #[inline]
    pub fn sddata_entry_count(&self) -> usize {
        self.sddata_meta.len()
    }

    /// Returns the sample rate in Hz of entry `0` in `sddata.bin` (`48000` for SH2:EE lossless,
    /// `16000`/`22050` for PS2/PC).
    #[inline]
    pub fn primary_sample_rate(&self) -> u32 {
        self.sddata_meta
            .first()
            .map(|m| m.sample_rate)
            .or_else(|| {
                self.cursor_move.as_ref().and_then(|src| match src {
                    SfxSourceRef::SddataIndex(idx) => {
                        self.sddata_meta.get(*idx).map(|m| m.sample_rate)
                    }
                    SfxSourceRef::VoiceAfsIndex(idx) => {
                        self.voice_afs_sfx.get(idx).map(|p| p.sample_rate)
                    }
                    SfxSourceRef::ExtraWav { wav, .. } => Some(wav.sample_rate),
                })
            })
            .unwrap_or(0)
    }

    /// Returns lightweight [`SddataEntryMeta`] for `sddata.bin[index]` without reading PCM bytes.
    #[inline]
    pub fn get_sddata_meta(&self, index: usize) -> Option<&SddataEntryMeta> {
        self.sddata_meta.get(index)
    }

    /// Loads the raw [`WavEntry`] for `sddata.bin[index]` on demand from `sddata_path` (or from
    /// in-memory synthetic test entries when no disk file is attached).
    pub fn load_sddata_wav(&self, index: usize) -> Option<WavEntry> {
        if let Some(inline) = self.inline_sddata_entries.get(index) {
            return Some(inline.clone());
        }
        let meta = self.sddata_meta.get(index)?;
        let path = self.sddata_path.as_ref()?;
        read_sddata_entry_from_path(path, meta).ok()
    }

    /// Loads a raw [`WavEntry`] on demand for a `sddata.bin`-backed `se_id` (used by
    /// `SE_CHAINSAW_IDLE_LOOP` `0x1642` byte-offset slicing without retaining all 417 WAVs in RAM).
    pub fn load_se_id_wav(&self, se_id: u32) -> Option<WavEntry> {
        let sd_idx = resolve_se_id_to_sddata_index(se_id)?;
        self.load_sddata_wav(sd_idx)
    }

    /// Lazily prepares and caches a 48 kHz [`PreparedSfx`] (`Arc<[Frame]>`) for `sddata.bin[index]`
    /// inside a bounded LRU cache ([`crate::menu_sfx::SDDATA_PREPARED_LRU_CAPACITY`]), returning a
    /// zero-copy `Arc::clone` on cache hits (`SH2-179`, `SH2-297`).
    pub fn get_or_prepare_sddata(&self, index: usize) -> Option<PreparedSfx> {
        if index >= self.sddata_meta.len() && index >= self.inline_sddata_entries.len() {
            return None;
        }
        if let Ok(mut cache) = self.prepared_sddata.lock() {
            if let Some(hit) = cache.get(&index) {
                return Some(hit.clone());
            }
        }
        let wav = self.load_sddata_wav(index)?;
        let prepared = prepare_wav_entry_48k(&wav);
        if let Ok(mut cache) = self.prepared_sddata.lock() {
            cache.put(index, prepared.clone());
        }
        Some(prepared)
    }

    /// Returns the number of currently cached `sddata.bin` [`PreparedSfx`] entries.
    #[must_use]
    pub fn prepared_sddata_cache_len(&self) -> usize {
        self.prepared_sddata.lock().map(|c| c.len()).unwrap_or(0)
    }

    /// Returns the 4 looping Pocket Radio static [`PreparedSfx`] tracks from `sddata.bin[360..=363]`
    /// (`sh2pc.exe` `FUN_00518680` `0x00518680` / `DAT_008a67cc..0x008a67dc`, `SH2-167`, `SH2-297`).
    pub fn radio_static_prepared(&self) -> Option<[PreparedSfx; 4]> {
        let [i0, i1, i2, i3] = crate::engine::RADIO_STATIC_SDDATA_INDICES;
        Some([
            self.get_or_prepare_sddata(i0)?,
            self.get_or_prepare_sddata(i1)?,
            self.get_or_prepare_sddata(i2)?,
            self.get_or_prepare_sddata(i3)?,
        ])
    }
}
