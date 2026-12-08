//! Non-blocking in-gameplay ambient voice + 30 Hz localized `.mes` subtitle driver
//! (`sh2pc.exe` `FUN_004a02c0` `0x004a02c0` / `FUN_004a0300` `0x004a0300`, e.g. Stage 44
//! Room `0xba` `ru69` James & Mary corridor conversation `0xead8` = `voice.afs[120]`).

use std::time::Duration;

use sh2_assets::formats::mes::MessageTable;
use sh2_core::campaign::AmbientVoiceStream;
use sh2_core::config::GameLanguage;
use sh2_core::endings::evaluate_ambient_voice_subtitle_msg_id;

use crate::assets::load_cutscene_voice_wav_for_source;
use crate::rooms::campaign_room::messages::{load_mes_table_for_language, stage_mes_rel_path};
use crate::state::AppState;

/// Active non-blocking ambient voice stream & localized subtitle state (`SH2-259`).
#[derive(Debug, Default)]
pub(crate) struct CampaignAmbientVoiceState {
    stream: Option<AmbientVoiceStream>,
    messages: Option<MessageTable>,
    elapsed_frames_30hz: f32,
}

impl CampaignAmbientVoiceState {
    /// Starts streaming `cmd.voice_afs_index` (`voice.afs`) via the active audio pack resolver
    /// (`SH2-262`/`SH2-263`) and loads the localized stage `.mes` table for `cmd.stage_id`.
    ///
    /// Returns `true` if synchronous disk I/O occurred so the caller can reset `last_frame`.
    pub(crate) fn start(state: &mut AppState, cmd: AmbientVoiceStream) -> bool {
        let cfg = state.menu_ctrl.committed_config();
        let language: GameLanguage = cfg.game.language;
        let prefer_sh2ee =
            state.target_texture_quality() != sh2_core::config::WorldTextureQuality::OriginalPs2;
        let audio_pack = state.bgm_manager.audio_pack_source;

        let messages = stage_mes_rel_path(cmd.stage_id)
            .and_then(|en_rel| load_mes_table_for_language(en_rel, prefer_sh2ee, language));

        let mut loaded_from_disk = messages.is_some();
        if let Some(wav) = load_cutscene_voice_wav_for_source(cmd.voice_afs_index, audio_pack) {
            loaded_from_disk = true;
            if let Some(ref mut eng) = state.audio_engine {
                if let Err(err) = eng.play_cutscene_voice(&wav) {
                    tracing::warn!(
                        "[Ambient Voice] Failed to play voice.afs[{}] (se={:#06x}): {}",
                        cmd.voice_afs_index,
                        cmd.se_id,
                        err
                    );
                } else {
                    tracing::info!(
                        "[Ambient Voice] Started voice.afs[{}] (se={:#06x}, stage={}, msg_start={})",
                        cmd.voice_afs_index,
                        cmd.se_id,
                        cmd.stage_id,
                        cmd.msg_start
                    );
                }
            }
        } else {
            tracing::warn!(
                "[Ambient Voice] Missing voice.afs[{}] (se={:#06x})",
                cmd.voice_afs_index,
                cmd.se_id
            );
        }

        state.campaign_ambient_voice = Self {
            stream: Some(cmd),
            messages,
            elapsed_frames_30hz: 0.0,
        };
        loaded_from_disk
    }

    /// Stops any active ambient voice stream and clears its subtitle state.
    pub(crate) fn stop(state: &mut AppState) {
        if state.campaign_ambient_voice.stream.is_some() {
            if let Some(ref mut eng) = state.audio_engine {
                eng.stop_voice(Duration::from_millis(50));
            }
            state.campaign_ambient_voice.clear();
        }
    }

    /// Clears subtitle/stream tracking without touching `AudioEngine`.
    pub(crate) fn clear(&mut self) {
        self.stream = None;
        self.messages = None;
        self.elapsed_frames_30hz = 0.0;
    }

    /// Advances the 30 Hz subtitle clock (`FUN_004a0300` `0x004a0300`), preferring live
    /// `AudioEngine::voice_position_secs()` when available and automatically retiring once past
    /// the last subtitle window.
    pub(crate) fn tick(&mut self, dt_sec: f32, voice_pos_secs: Option<f32>) {
        let Some(stream) = self.stream else {
            return;
        };
        if let Some(pos_secs) = voice_pos_secs {
            self.elapsed_frames_30hz = pos_secs * 30.0;
        } else {
            self.elapsed_frames_30hz += dt_sec.max(0.0) * 30.0;
        }
        let max_end = stream
            .subtitle_windows
            .iter()
            .filter(|&&(s, e)| s >= 0 && e >= 0)
            .map(|&(_, e)| f32::from(e))
            .fold(0.0f32, f32::max);
        if max_end > 0.0 && self.elapsed_frames_30hz > max_end + 30.0 {
            self.clear();
        }
    }

    /// Returns the currently active localized subtitle text if a window matches `elapsed_frames_30hz`.
    #[must_use]
    pub(crate) fn active_subtitle_text(&self) -> Option<String> {
        let stream = self.stream?;
        let msg_id = evaluate_ambient_voice_subtitle_msg_id(
            stream.subtitle_windows,
            stream.msg_start,
            self.elapsed_frames_30hz,
        )?;
        self.messages
            .as_ref()
            .and_then(|m| m.get_text(usize::from(msg_id)))
            .map(|s| s.replace('\x0C', "\n"))
            .or_else(|| Some(format!("[Subtitle #{}]", msg_id)))
    }
}
