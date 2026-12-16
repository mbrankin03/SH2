//! Dialogue playback state and `.mes` subtitle page synchronization (`SH2-55`).
//!
//! Ground truth: `SLUS_202.28` `Font/font.c`:
//! - `fontNextMessage` (`0x001b9cb0:2961-2975`): decodes each page's trailing `end_ctrl` word into
//!   wait mode `(end_ctrl >> 12) & 0x7` and 60 Hz auto-advance frame count `end_ctrl & 0x0FFF`
//!   (modes `0` and `1` store `0xFFFF` and wait for player confirmation rather than auto-advancing).
//! - `fontEachTurn` (`0x001b93a0:2685-2700`): decrements `_DAT_01157cf0` by `shGetDF()` (60 Hz
//!   frames) and calls `fontNextMessage()` when it reaches `0` (or closes when bit `0x8000` is set).
//! - `fontPushButton` (`0x001b9900`): advances manual-confirm pages on player input.

use sh2_assets::DialogueMessage;
use std::time::Duration;

/// PS2/PC `.mes` `end_ctrl` auto-advance tick rate (`60.0` Hz, `fontNextMessage` `0x001b9cb0:2969`
/// `((uVar1 & 0xfff) * 0x3c) / 0x3c`, decremented by `shGetDF()` in `fontEachTurn` `0x001b93a0:2687`).
pub const MES_AUTO_ADVANCE_HZ: f64 = 60.0;

/// Active dialogue playback state tracking subtitle synchronization and voice timing.
#[derive(Debug, Clone)]
pub struct ActiveDialogue {
    /// Current dialogue message being spoken.
    pub message: DialogueMessage,
    /// Voice track identifier or index if known.
    pub voice_id: Option<u32>,
    /// Total duration of the voice line.
    pub total_duration: Duration,
    /// Elapsed playback time in seconds across the whole dialogue.
    pub elapsed: Duration,
    /// Elapsed time on the current `.mes` page (`SLUS_202.28` `fontEachTurn` `0x001b93a0:2686-2690`
    /// per-page `_DAT_01157cf0` countdown). Reset on every page transition.
    pub page_elapsed: Duration,
    /// Index of the current active page of subtitle text.
    pub current_page_index: usize,
    /// Whether this dialogue has completed playback.
    pub is_finished: bool,
}

impl ActiveDialogue {
    /// Returns the currently displayed subtitle page text, if any.
    pub fn current_subtitle(&self) -> Option<&str> {
        self.message
            .pages
            .get(self.current_page_index)
            .map(|s| s.as_str())
    }

    /// Manually advances to the next `.mes` page (matching `SLUS_202.28` `fontPushButton`
    /// `0x001b9900` for manual-confirm `end_mode` `0`/`1` pages). Marks `is_finished = true`
    /// when advancing past the final page.
    pub fn advance_page(&mut self) {
        if self.is_finished {
            return;
        }
        self.page_elapsed = Duration::ZERO;
        if self.current_page_index + 1 < self.message.pages.len() {
            self.current_page_index += 1;
        } else {
            self.is_finished = true;
        }
    }

    /// Advances the dialogue timer and updates the active subtitle page using exact per-page
    /// `.mes` `end_ctrl` auto-advance timings (`SLUS_202.28` `fontNextMessage` `0x001b9cb0:2963-2970`
    /// & `fontEachTurn` `0x001b93a0:2685-2700`).
    ///
    /// Pages with `MesPageMeta::auto_advance_frames == Some(frames)` advance after `frames / 60.0`
    /// seconds on that page (via `page_elapsed`, matching `_DAT_01157cf0` per-page countdown).
    /// Pages with `auto_advance_frames == None` (wait modes `0`/`1`, or messages without
    /// `page_meta`) hold on the current page until [`Self::advance_page`] or `total_duration` ends.
    pub fn update(&mut self, dt: Duration) {
        if self.is_finished {
            return;
        }

        self.elapsed += dt;
        if self.elapsed >= self.total_duration {
            self.is_finished = true;
            return;
        }

        if self.message.pages.is_empty() || self.message.page_meta.is_empty() {
            return;
        }

        self.page_elapsed += dt;

        // Advance per-page using `_DAT_01157cf0` (`end_ctrl & 0x0FFF` @ 60 Hz) per `fontEachTurn`
        // (`0x001b93a0:2686-2699`). Using per-page `page_elapsed` ensures timed pages following a
        // manual-confirm page (`0x1000`) always receive their full countdown after `advance_page()`.
        let last_idx = self.message.pages.len() - 1;
        while self.current_page_index <= last_idx {
            let Some(meta) = self.message.page_meta.get(self.current_page_index) else {
                break;
            };
            let Some(frames) = meta.auto_advance_frames else {
                // Modes `0` and `1`: `_DAT_01157cf0 = 0xFFFF` (manual confirmation wait).
                break;
            };
            let page_dur = Duration::from_secs_f64(f64::from(frames) / MES_AUTO_ADVANCE_HZ);
            if self.page_elapsed < page_dur {
                break;
            }
            self.page_elapsed -= page_dur;
            if meta.is_last_page || self.current_page_index == last_idx {
                self.is_finished = true;
                return;
            }
            self.current_page_index += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_assets::formats::mes::MesPageMeta;

    fn sample_dialogue(page_metas: Vec<MesPageMeta>, total_secs: f64) -> ActiveDialogue {
        let pages: Vec<String> = (0..page_metas.len()).map(|i| format!("Page {i}")).collect();
        ActiveDialogue {
            message: DialogueMessage {
                id: 0,
                pages,
                colored_pages: Vec::new(),
                page_meta: page_metas,
                text: String::new(),
            },
            voice_id: None,
            total_duration: Duration::from_secs_f64(total_secs),
            elapsed: Duration::ZERO,
            page_elapsed: Duration::ZERO,
            current_page_index: 0,
            is_finished: false,
        }
    }

    #[test]
    fn auto_advance_uses_exact_60hz_mes_end_ctrl_frames() {
        // Page 0: mode 2, 90 frames (1.50 s), not last.
        // Page 1: mode 2, 180 frames (3.00 s), not last (cumulative 4.50 s).
        // Page 2: mode 2, 60 frames (1.00 s), last (0x8000 | 0x2000 | 60, cumulative 5.50 s).
        let metas = vec![
            MesPageMeta::from_end_ctrl(0x2000 | 90, Vec::new()),
            MesPageMeta::from_end_ctrl(0x2000 | 180, Vec::new()),
            MesPageMeta::from_end_ctrl(0xA000 | 60, Vec::new()),
        ];
        let mut dlg = sample_dialogue(metas, 10.0);

        // At 1.40 s -> still Page 0 (unlike a uniform 10/3 = 3.33 s split).
        dlg.update(Duration::from_secs_f64(1.40));
        assert_eq!(dlg.current_page_index, 0);
        assert_eq!(dlg.current_subtitle(), Some("Page 0"));

        // At 1.55 s -> Page 1 (after 90 / 60 = 1.50 s).
        dlg.update(Duration::from_secs_f64(0.15));
        assert_eq!(dlg.current_page_index, 1);
        assert_eq!(dlg.current_subtitle(), Some("Page 1"));

        // At 4.40 s -> still Page 1 (90 + 180 = 270 frames = 4.50 s).
        dlg.update(Duration::from_secs_f64(2.85));
        assert_eq!(dlg.current_page_index, 1);

        // At 4.60 s -> Page 2.
        dlg.update(Duration::from_secs_f64(0.20));
        assert_eq!(dlg.current_page_index, 2);
        assert!(!dlg.is_finished);

        // At 5.55 s -> finished (is_last_page elapsed at 5.50 s).
        dlg.update(Duration::from_secs_f64(0.95));
        assert!(dlg.is_finished);
    }

    #[test]
    fn manual_wait_mode_does_not_auto_split_uniformly() {
        // Mode 1 (`0x1000`): manual confirm wait (`auto_advance_frames == None`).
        let metas = vec![
            MesPageMeta::from_end_ctrl(0x1000, Vec::new()),
            MesPageMeta::from_end_ctrl(0x9000, Vec::new()),
        ];
        let mut dlg = sample_dialogue(metas, 10.0);

        // Even at 8.0 s (> half of total_duration), manual page 0 does not auto-advance.
        dlg.update(Duration::from_secs_f64(8.0));
        assert_eq!(dlg.current_page_index, 0);
        assert!(!dlg.is_finished);

        dlg.advance_page();
        assert_eq!(dlg.current_page_index, 1);
        assert!(!dlg.is_finished);
    }

    #[test]
    fn manual_confirm_page_followed_by_timed_page_gets_full_countdown() {
        // Page 0: manual-confirm (`0x1000`); Page 1: timed last page (`0xA000 | 90` = 1.50 s).
        let metas = vec![
            MesPageMeta::from_end_ctrl(0x1000, Vec::new()),
            MesPageMeta::from_end_ctrl(0xA000 | 90, Vec::new()),
        ];
        let mut dlg = sample_dialogue(metas, 20.0);

        // Hold on manual page 0 for 5.0 s, then confirm.
        dlg.update(Duration::from_secs_f64(5.0));
        assert_eq!(dlg.current_page_index, 0);
        dlg.advance_page();
        assert_eq!(dlg.current_page_index, 1);
        assert_eq!(dlg.page_elapsed, Duration::ZERO);

        // Page 1 must remain visible for its full 1.50 s countdown (not expire immediately).
        dlg.update(Duration::from_secs_f64(1.40));
        assert_eq!(dlg.current_page_index, 1);
        assert!(!dlg.is_finished);

        // At 1.55 s on Page 1 -> finishes cleanly.
        dlg.update(Duration::from_secs_f64(0.15));
        assert!(dlg.is_finished);
    }
}
