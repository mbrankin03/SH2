//! Asset loading and sound-ID resolution (`sddata.bin`, `voice.afs`, `sh2e/sound/extra/*.wav`)
//! for [`MenuAudioBank`] (`SH2-61`, `SH2-62`, `SH2-167`, `SH2-297`).

mod sddata_cache;
mod voice_afs_cache;

pub use voice_afs_cache::slice_prepared_sfx_time_range;

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use sh2_assets::formats::sound::{
    decode_afs_slice_to_wav, index_sddata_file, parse_afs_index, parse_sddata, WavEntry,
};
use sh2_core::AudioPackPreference;

use super::{MenuAudioBank, SfxSourceRef, CORE_VOICE_AFS_INDICES, SDDATA_PREPARED_LRU_CAPACITY};
use crate::dsp_resample::{prepare_wav_entry_48k, PreparedSfx};
use crate::sfx_bank::{resolve_se_id_to_sddata_index, resolve_se_id_to_voice_afs_index};

impl MenuAudioBank {
    /// Attempts to load authentic 1:1 WAV and AFS sounds from the game directories,
    /// prioritizing SH2:EE 48 kHz lossless (`sh2e/sound/`) by default.
    pub fn load_from_dirs(data_root: &Path, ee_root: Option<&Path>) -> Self {
        Self::load_from_dirs_for_source(data_root, ee_root, AudioPackPreference::Auto)
    }

    /// Attempts to load authentic 1:1 WAV and AFS sounds from the game directories according to `source`:
    /// - `Auto` / `Sh2eeLossless`: prefers `sh2e/sound/sddata.bin`, `sh2e/sound/extra/*.wav`, and `sh2e/sound/adx/voice/voice.afs`, falling back to `data/sound/`.
    /// - `Ps2Original`: prefers `data/sound/sddata.bin` and `data/sound/adx/voice/voice.afs`, falling back to `sh2e/sound/`.
    pub fn load_from_dirs_for_source(
        data_root: &Path,
        ee_root: Option<&Path>,
        source: AudioPackPreference,
    ) -> Self {
        let mut sfx_bank = Self::new_empty(source, SDDATA_PREPARED_LRU_CAPACITY);
        sfx_bank.data_root = Some(data_root.to_path_buf());
        sfx_bank.ee_root = ee_root.map(|p| p.to_path_buf());

        let prefer_ee = matches!(
            source,
            AudioPackPreference::Auto | AudioPackPreference::Sh2eeLossless
        );

        // 1. Index all 417 entries in `sddata.bin` by file offset without retaining raw PCM in RAM (`SH2-297`)
        let sddata_candidates = if prefer_ee {
            [
                ee_root.map(|p| p.join("sound/sddata.bin")),
                Some(data_root.join("sound/sddata.bin")),
            ]
        } else {
            [
                Some(data_root.join("sound/sddata.bin")),
                ee_root.map(|p| p.join("sound/sddata.bin")),
            ]
        };

        for candidate in sddata_candidates.into_iter().flatten() {
            if candidate.exists() {
                if let Ok(meta) = index_sddata_file(&candidate) {
                    if meta.len() > 297 {
                        sfx_bank.footstep = Some(SfxSourceRef::SddataIndex(147));
                        sfx_bank.cancel = Some(SfxSourceRef::SddataIndex(291));
                        sfx_bank.flashlight_off = Some(SfxSourceRef::SddataIndex(292));
                        sfx_bank.cursor_move = Some(SfxSourceRef::SddataIndex(293));
                        sfx_bank.flashlight_on = Some(SfxSourceRef::SddataIndex(296));
                        sfx_bank.confirm = Some(SfxSourceRef::SddataIndex(297));
                        sfx_bank.sddata_meta = meta;
                        sfx_bank.sddata_path = Some(candidate.clone());
                        tracing::info!(
                            "Indexed authentic 1:1 SFX bank ({} entries, {:?}, LRU cap {}) from {:?}",
                            sfx_bank.sddata_meta.len(),
                            source,
                            SDDATA_PREPARED_LRU_CAPACITY,
                            candidate
                        );
                        break;
                    }
                }
            }
        }

        // 2. Preload core streamed SFX entries (`CORE_VOICE_AFS_INDICES`) as 48 kHz `PreparedSfx`
        let afs_candidates = if prefer_ee {
            [
                ee_root.map(|p| p.join("sound/adx/voice/voice.afs")),
                Some(data_root.join("sound/adx/voice/voice.afs")),
            ]
        } else {
            [
                Some(data_root.join("sound/adx/voice/voice.afs")),
                ee_root.map(|p| p.join("sound/adx/voice/voice.afs")),
            ]
        };

        for candidate in afs_candidates.into_iter().flatten() {
            if candidate.exists() {
                if let Ok(mut file) = File::open(&candidate) {
                    // Read first 2 KB to parse the 159-entry AFS directory header without reading the full 280 MB file
                    let mut header_buf = vec![0u8; 2048];
                    if let Ok(n) = file.read(&mut header_buf) {
                        header_buf.truncate(n);
                        if let Ok(afs_idx) = parse_afs_index(&header_buf) {
                            sfx_bank.voice_afs_path = Some(candidate.clone());
                            for &entry_idx in &CORE_VOICE_AFS_INDICES {
                                if let Some(desc) = afs_idx.get(entry_idx) {
                                    if desc.length > 0 && desc.length <= 16 * 1024 * 1024 {
                                        let mut slice = vec![0u8; desc.length as usize];
                                        if file.seek(SeekFrom::Start(desc.offset as u64)).is_ok()
                                            && file.read_exact(&mut slice).is_ok()
                                        {
                                            if let Ok(wav) =
                                                decode_afs_slice_to_wav(&slice, entry_idx as u32)
                                            {
                                                sfx_bank.insert_voice_afs_entry(
                                                    entry_idx,
                                                    prepare_wav_entry_48k(&wav),
                                                );
                                            }
                                        }
                                    }
                                }
                            }
                            sfx_bank.voice_afs_index = Some(afs_idx);
                            if sfx_bank.game_start.is_none()
                                && sfx_bank.voice_afs_sfx.contains_key(&24)
                            {
                                sfx_bank.game_start = Some(SfxSourceRef::VoiceAfsIndex(24));
                            }
                            if sfx_bank.save_sound.is_none()
                                && sfx_bank.voice_afs_sfx.contains_key(&35)
                            {
                                sfx_bank.save_sound = Some(SfxSourceRef::VoiceAfsIndex(35));
                            }
                            break;
                        }
                    }
                }
            }
        }

        // 3. Load SH2:EE standalone extra WAV overrides (`sh2e/sound/extra/*.wav`) when preferring SH2:EE (or as fallback)
        Self::load_extra_source_ref_override(
            data_root,
            ee_root,
            prefer_ee,
            "sound/extra/g_start.wav",
            &mut sfx_bank.game_start,
        );
        Self::load_extra_source_ref_override(
            data_root,
            ee_root,
            prefer_ee,
            "sound/extra/save_sound.wav",
            &mut sfx_bank.save_sound,
        );
        Self::load_extra_source_ref_override(
            data_root,
            ee_root,
            prefer_ee,
            "sound/extra/flashlight_on.wav",
            &mut sfx_bank.flashlight_on,
        );
        Self::load_extra_source_ref_override(
            data_root,
            ee_root,
            prefer_ee,
            "sound/extra/flashlight_off.wav",
            &mut sfx_bank.flashlight_off,
        );
        Self::load_extra_wav_override(
            data_root,
            ee_root,
            true,
            "sound/extra/sankaku_toujyou_2.wav",
            &mut sfx_bank.closet_bonus_audio,
        );
        Self::load_extra_wav_override(
            data_root,
            ee_root,
            true,
            "sound/extra/machi.wav",
            &mut sfx_bank.machi_steps_audio,
        );

        sfx_bank
    }

    pub(super) fn load_extra_source_ref_override(
        data_root: &Path,
        ee_root: Option<&Path>,
        prefer_ee: bool,
        rel_path: &str,
        slot: &mut Option<SfxSourceRef>,
    ) {
        if !prefer_ee && slot.is_some() {
            return;
        }
        let mut wav_slot = None;
        Self::load_extra_wav_override(data_root, ee_root, prefer_ee, rel_path, &mut wav_slot);
        if let Some(entry) = wav_slot {
            *slot = Some(SfxSourceRef::extra_wav(entry));
        }
    }

    pub(super) fn load_extra_wav_override(
        data_root: &Path,
        ee_root: Option<&Path>,
        prefer_ee: bool,
        rel_path: &str,
        slot: &mut Option<WavEntry>,
    ) {
        // When `Ps2Original` is explicitly requested and `slot` was already populated from `data/` (`sddata.bin` or `voice.afs`),
        // keep the original PS2/PC sound rather than overwriting it with an SH2:EE extra WAV.
        if !prefer_ee && slot.is_some() {
            return;
        }

        let candidates = if prefer_ee {
            [
                ee_root.map(|p| p.join(rel_path)),
                Some(data_root.join(rel_path)),
            ]
        } else {
            [
                Some(data_root.join(rel_path)),
                ee_root.map(|p| p.join(rel_path)),
            ]
        };

        for candidate in candidates.into_iter().flatten() {
            if candidate.exists() {
                if let Ok(bytes) = std::fs::read(&candidate) {
                    if let Ok(bank) = parse_sddata(&bytes) {
                        if let Some(entry) = bank.entries.into_iter().next() {
                            *slot = Some(entry);
                            return;
                        }
                    }
                }
            }
        }
    }

    /// Lazily prepares a 48 kHz [`PreparedSfx`] from a [`SfxSourceRef`], hitting the bounded LRU
    /// cache for `sddata.bin`, the pre-resampled `voice.afs` LRU cache, or standalone extra WAV
    /// overrides (`SH2-179`, `SH2-297`).
    pub fn prepare_source_ref(&self, src: &SfxSourceRef) -> Option<PreparedSfx> {
        match src {
            SfxSourceRef::SddataIndex(idx) => self.get_or_prepare_sddata(*idx),
            SfxSourceRef::VoiceAfsIndex(idx) => self.voice_afs_sfx.get(idx).cloned(),
            SfxSourceRef::ExtraWav { wav, prepared } => {
                Some(prepared.get_or_init(|| prepare_wav_entry_48k(wav)).clone())
            }
        }
    }

    /// Resolves any game `se_id` into a lazily cached 48 kHz [`PreparedSfx`] (`Arc<[Frame]>`) for
    /// zero-copy playback (`SH2-179`, `SH2-297`).
    pub fn resolve_prepared_se_id(&self, se_id: u32) -> Option<PreparedSfx> {
        match se_id {
            10000 => self
                .cursor_move
                .as_ref()
                .and_then(|s| self.prepare_source_ref(s))
                .or_else(|| self.get_or_prepare_sddata(293)),
            10002 => self
                .confirm
                .as_ref()
                .and_then(|s| self.prepare_source_ref(s))
                .or_else(|| self.get_or_prepare_sddata(297)),
            10003 => self
                .cancel
                .as_ref()
                .and_then(|s| self.prepare_source_ref(s))
                .or_else(|| self.get_or_prepare_sddata(291)),
            10051 => self
                .save_sound
                .as_ref()
                .and_then(|s| self.prepare_source_ref(s))
                .or_else(|| self.voice_afs_sfx.get(&35).cloned()),
            15002 => self
                .game_start
                .as_ref()
                .and_then(|s| self.prepare_source_ref(s))
                .or_else(|| self.voice_afs_sfx.get(&24).cloned()),
            _ => {
                if let Some(sd_idx) = resolve_se_id_to_sddata_index(se_id) {
                    if let Some(prepared) = self.get_or_prepare_sddata(sd_idx) {
                        return Some(prepared);
                    }
                }
                if let Some(afs_idx) = resolve_se_id_to_voice_afs_index(se_id) {
                    if let Some(prepared) = self.voice_afs_sfx.get(&afs_idx) {
                        return Some(prepared.clone());
                    }
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests;
