//! Timed cutscene audio restoration state machine (`PlayUnusedAudio.cpp` & `PlayWavSound.cpp`, `SH2-62`).

use super::catalog::{
    CS_APT_RPT_CLOSET_ID, CS_HSP_BOSS_FINISH_ID, CS_HTL_LAURA_PIANO_ID, R_HTL_RESTAURANT_ID,
};

/// A single timed voiceover slice of Mary's unused letter to Laura (`voice.afs` entry `119` / `SCENE_45`)
/// synchronized to the 11 text pages in `CS_HTL_LAURA_PIANO` (`PlayUnusedAudio.cpp`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LauraLetterVoiceSlice {
    /// 0-based page index (`0..=10`).
    pub page_index: usize,
    /// Start timestamp in seconds within `voice.afs[119]` (`SCENE_45`).
    pub start_sec: f32,
    /// End timestamp in seconds within `voice.afs[119]` (`SCENE_45`).
    pub end_sec: f32,
    /// Transcript line spoken by Mary in this slice.
    pub subtitle_excerpt: &'static str,
}

impl LauraLetterVoiceSlice {
    /// Duration of this voiceover slice in seconds (`end_sec - start_sec`).
    #[inline]
    pub const fn duration_sec(&self) -> f32 {
        self.end_sec - self.start_sec
    }
}

/// Exact 11-page timestamp table from SH2:EE `Patches/PlayUnusedAudio.cpp` (`seqStart[11]` / `seqEnd[11]`)
/// for restoring Mary's voiceover reading her letter to Laura in the Lakeview Hotel Restaurant (`voice.afs[119]` / `SCENE_45`).
pub const LAURA_LETTER_VOICEOVER_SLICES: [LauraLetterVoiceSlice; 11] = [
    LauraLetterVoiceSlice {
        page_index: 0,
        start_sec: 0.0,
        end_sec: 7.0,
        subtitle_excerpt: "My dearest Laura, I'm leaving this letter with Rachel to give to you after I'm gone.",
    },
    LauraLetterVoiceSlice {
        page_index: 1,
        start_sec: 7.2,
        end_sec: 12.4,
        subtitle_excerpt: "I'm far away now. In a quiet, beautiful place.",
    },
    LauraLetterVoiceSlice {
        page_index: 2,
        start_sec: 13.0,
        end_sec: 16.9,
        subtitle_excerpt: "Please forgive me for not saying goodbye before I left.",
    },
    LauraLetterVoiceSlice {
        page_index: 3,
        start_sec: 17.1,
        end_sec: 19.0,
        subtitle_excerpt: "Be well, Laura.",
    },
    LauraLetterVoiceSlice {
        page_index: 4,
        start_sec: 19.2,
        end_sec: 22.0,
        subtitle_excerpt: "Don't be too hard on the sisters.",
    },
    LauraLetterVoiceSlice {
        page_index: 5,
        start_sec: 22.5,
        end_sec: 34.5,
        subtitle_excerpt: "And Laura, about James... I know you hate him because you think he isn't nice to me, but please give him a chance.",
    },
    LauraLetterVoiceSlice {
        page_index: 6,
        start_sec: 35.2,
        end_sec: 46.2,
        subtitle_excerpt: "It's true he may be a little surly sometimes, and he doesn't laugh much. But underneath he's really a sweet person.",
    },
    LauraLetterVoiceSlice {
        page_index: 7,
        start_sec: 47.2,
        end_sec: 52.2,
        subtitle_excerpt: "Laura... I love you like my very own daughter.",
    },
    LauraLetterVoiceSlice {
        page_index: 8,
        start_sec: 53.4,
        end_sec: 60.2,
        subtitle_excerpt: "If things had worked out differently, I was hoping to adopt you.",
    },
    LauraLetterVoiceSlice {
        page_index: 9,
        start_sec: 61.2,
        end_sec: 63.5,
        subtitle_excerpt: "Happy 8th birthday, Laura.",
    },
    LauraLetterVoiceSlice {
        page_index: 10,
        start_sec: 64.0,
        end_sec: 67.2,
        subtitle_excerpt: "Your friend forever, Mary",
    },
];

/// Action emitted by [`CutAudioRestorer::tick`] when a restored cutscene cue should be played or stopped (`SH2-62`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutAudioRestoreAction {
    /// No state transition on this tick.
    None,
    /// Play slice `page_index` (`0..=10`) of `voice.afs[119]` (`SCENE_45` Mary's letter to Laura).
    PlayLauraLetterSlice(usize),
    /// Stop any currently playing `SCENE_45` voiceover slice (e.g. player skipped page or cutscene ended).
    StopLauraLetterVoiceover,
    /// Trigger `sh2e/sound/extra/sankaku_toujyou_2.wav` during `CS_APT_RPT_CLOSET` (`timer > 1900.0`).
    PlayClosetCutsceneBonusAudio,
    /// Trigger `sh2e/sound/extra/machi.wav` during `CS_HSP_BOSS_FINISH` (`R_TOWN_EAST`).
    PlayPostHospitalLyingFigureSteps,
}

/// Stateful controller replicating SH2:EE's `Patches/PlayUnusedAudio.cpp` and `ClosetCutsceneBonusAudio` (`PlayWavSound.cpp`) (`SH2-62`).
#[derive(Debug, Clone, Default)]
pub struct CutAudioRestorer {
    /// Whether the `CS_HTL_LAURA_PIANO` letter sequence is currently active.
    pub laura_letter_active: bool,
    /// Next letter page slice index (`0..=10`) awaiting playback, or `11` when all 11 pages have played.
    pub next_laura_slice_index: usize,
    /// Remaining playback time (in seconds) before the current letter slice finishes or advances.
    pub active_slice_remaining_sec: f32,
    /// Last seen `text_Wait_Status` (`0` = text typing/advancing, `1` = waiting at page prompt).
    pub last_text_wait_status: u8,
    /// Whether `sankaku_toujyou_2.wav` has already been triggered during the current `CS_APT_RPT_CLOSET` playback.
    pub closet_bonus_triggered: bool,
    /// Whether `machi.wav` has already been triggered during the current `CS_HSP_BOSS_FINISH` playback.
    pub machi_steps_triggered: bool,
}

impl CutAudioRestorer {
    /// Creates a new idle [`CutAudioRestorer`].
    pub const fn new() -> Self {
        Self {
            laura_letter_active: false,
            next_laura_slice_index: 0,
            active_slice_remaining_sec: 0.0,
            last_text_wait_status: 0,
            closet_bonus_triggered: false,
            machi_steps_triggered: false,
        }
    }

    /// Resets all tracked cutscene flags.
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Evaluates cutscene restoration triggers for the current frame (`SH2-62`):
    ///
    /// - When `enable_restored_cut_audio` is `false`, immediately resets state and returns [`CutAudioRestoreAction::None`]
    ///   (or [`CutAudioRestoreAction::StopLauraLetterVoiceover`] if toggled off mid-playback).
    /// - In `CS_HTL_LAURA_PIANO` (`0x3B`) inside `R_HTL_RESTAURANT` (`0x9E`):
    ///   - Starts slice `0` (`0.0s..2.5s`) once `cutscene_timer >= 1600.0` and `fade_state == 3`.
    ///   - Advances through slices `1..=10` as each text page advances (`text_wait_status` transitions `1 -> 0` or slice timer completes).
    /// - In `CS_APT_RPT_CLOSET` (`0x10`):
    ///   - Emits [`CutAudioRestoreAction::PlayClosetCutsceneBonusAudio`] once `cutscene_timer > 1900.0`.
    /// - In `CS_HSP_BOSS_FINISH` (`0x26`):
    ///   - Emits [`CutAudioRestoreAction::PlayPostHospitalLyingFigureSteps`] once `cutscene_timer > 100.0`.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        enable_restored_cut_audio: bool,
        cutscene_id: u32,
        room_id: u32,
        cutscene_timer: f32,
        fade_state: u8,
        text_wait_status: u8,
        dt_sec: f32,
    ) -> CutAudioRestoreAction {
        if !enable_restored_cut_audio {
            let was_active = self.laura_letter_active;
            self.reset();
            return if was_active {
                CutAudioRestoreAction::StopLauraLetterVoiceover
            } else {
                CutAudioRestoreAction::None
            };
        }

        // 1. Apartment Closet Cutscene Bonus Audio (`CS_APT_RPT_CLOSET`, `PlayWavSound.cpp`)
        if cutscene_id == CS_APT_RPT_CLOSET_ID {
            if cutscene_timer > 1900.0 && !self.closet_bonus_triggered {
                self.closet_bonus_triggered = true;
                return CutAudioRestoreAction::PlayClosetCutsceneBonusAudio;
            }
            return CutAudioRestoreAction::None;
        } else {
            self.closet_bonus_triggered = false;
        }

        // 2. Post-Hospital Lying Figure Street Footsteps (`CS_HSP_BOSS_FINISH`, `PlayWavSound.cpp`)
        if cutscene_id == CS_HSP_BOSS_FINISH_ID {
            if cutscene_timer > 100.0 && !self.machi_steps_triggered {
                self.machi_steps_triggered = true;
                return CutAudioRestoreAction::PlayPostHospitalLyingFigureSteps;
            }
            return CutAudioRestoreAction::None;
        } else {
            self.machi_steps_triggered = false;
        }

        // 3. Lakeview Hotel Restaurant Mary's Letter to Laura (`CS_HTL_LAURA_PIANO`, `PlayUnusedAudio.cpp`)
        if cutscene_id != CS_HTL_LAURA_PIANO_ID || room_id != R_HTL_RESTAURANT_ID {
            let was_active = self.laura_letter_active;
            self.laura_letter_active = false;
            self.next_laura_slice_index = 0;
            self.active_slice_remaining_sec = 0.0;
            self.last_text_wait_status = 0;
            return if was_active {
                CutAudioRestoreAction::StopLauraLetterVoiceover
            } else {
                CutAudioRestoreAction::None
            };
        }

        // Cutscene exited or jumped past letter reading (`cutscene_timer == 2069.0` or `0.0`)
        if (cutscene_timer - 2069.0).abs() < 0.5
            || (self.laura_letter_active && cutscene_timer < 1.0)
        {
            let was_active = self.laura_letter_active;
            self.laura_letter_active = false;
            self.next_laura_slice_index = LAURA_LETTER_VOICEOVER_SLICES.len();
            self.active_slice_remaining_sec = 0.0;
            return if was_active {
                CutAudioRestoreAction::StopLauraLetterVoiceover
            } else {
                CutAudioRestoreAction::None
            };
        }

        // Start slice 0 when `cutscene_timer >= 1600.0` and `fade_state == 3`
        if !self.laura_letter_active && cutscene_timer >= 1600.0 && fade_state == 3 {
            self.laura_letter_active = true;
            self.next_laura_slice_index = 1;
            self.active_slice_remaining_sec = LAURA_LETTER_VOICEOVER_SLICES[0].duration_sec();
            self.last_text_wait_status = text_wait_status;
            return CutAudioRestoreAction::PlayLauraLetterSlice(0);
        }

        if self.laura_letter_active {
            self.active_slice_remaining_sec =
                (self.active_slice_remaining_sec - dt_sec.max(0.0)).max(0.0);

            // Advance to next page slice when player advances text page (`last == 1 && current == 0`)
            // or for page 1 immediately after slice 0 finishes (`PlayUnusedAudio.cpp` lines 163-195).
            let page_turned = self.last_text_wait_status == 1 && text_wait_status == 0;
            let auto_chain_slice_1 =
                self.next_laura_slice_index == 1 && self.active_slice_remaining_sec <= 0.0;
            self.last_text_wait_status = text_wait_status;

            if (page_turned || auto_chain_slice_1)
                && self.next_laura_slice_index < LAURA_LETTER_VOICEOVER_SLICES.len()
            {
                let idx = self.next_laura_slice_index;
                self.next_laura_slice_index += 1;
                self.active_slice_remaining_sec = LAURA_LETTER_VOICEOVER_SLICES[idx].duration_sec();
                return CutAudioRestoreAction::PlayLauraLetterSlice(idx);
            }
        }

        CutAudioRestoreAction::None
    }
}
