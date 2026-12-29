//! Shared [`SePoolManager`] (`Se2dManager` / `Se3dManager`), Pocket Radio 4-track (`shSdRadio`
//! `0x00291420`), Chainsaw (`ChainsawSoundController`), spatial enemy SFX, and `SD_VOICE_STOP`
//! (`0x03F4`) dispatchers for `sh2-app`.

mod campaign;
mod enemy_sfx;
mod se_pool;

pub(crate) use campaign::{
    collect_active_stage_se_ids, dispatch_campaign_stage_audio, tick_standalone_stage_audio,
};
pub(crate) use enemy_sfx::dispatch_enemy_sfx_events;
pub(crate) use se_pool::{
    dispatch_chainsaw_audio, dispatch_pocket_radio, dispatch_se_pool_actions, sync_se_pool_3d_bank,
};

use std::time::Duration;

use crate::state::AppState;

/// Fade-out duration passed to [`sh2_audio::AudioEngine::stop_voice`] when intercepting
/// `SD_VOICE_STOP` (`0x03F4`, `sh2pc.exe` `FUN_00515110` -> `FUN_00514b70` -> `ADXT_Stop` `0x0055c6a0`).
/// Matches `frame/room_loader.rs:181` & `story_stage_loader.rs:36` (`30 ms`, `native-upgrade`).
pub(crate) const SD_VOICE_STOP_FADE_MS: u64 = 30;

/// Routes a `shSdCall` / `SeCall` 2D sound ID through either the `voice.afs` stop opcode
/// (`SD_VOICE_STOP = 0x03F4`, `sh2pc.exe` `FUN_00515110` `0x00515110` -> `FUN_00514b70` `0x00514b70`
/// -> `ADXT_Stop` `0x0055c6a0`) or tracked [`sh2_audio::MenuAudioBank::play_se_id_mut`]
/// (`FUN_005148b0` -> `FUN_00518620`, stopping prior duplicates and never orphaning looping voices).
///
/// Returns `true` when `se_id` was intercepted as `SD_VOICE_STOP` (zero unresolved-SE warnings).
pub(crate) fn dispatch_sd_call_se(state: &mut AppState, se_id: u32, volume: f32) -> bool {
    if se_id == sh2_core::campaign::SD_VOICE_STOP {
        if let Some(ref mut eng) = state.audio_engine {
            eng.stop_voice(Duration::from_millis(SD_VOICE_STOP_FADE_MS));
        }
        return true;
    }
    if let (Some(eng), Some(bank)) = (state.audio_engine.as_mut(), state.audio_bank.as_mut()) {
        let _ = bank.play_se_id_mut(eng, se_id, volume);
    }
    false
}
