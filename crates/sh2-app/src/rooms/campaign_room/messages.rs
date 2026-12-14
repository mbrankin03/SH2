//! Retail `.mes` event message cache, pagination/dismiss lifecycle, and HUD subtitle rendering
//! for the unified Campaign Game Loop (`SH2-157`).
//!
//! Stage-to-`.mes` path mapping verified 1:1 against:
//! - `SLUS_202.28` `Event/stg_overlay.c` `StgOverlayGetFileID` (`0x00228300`, stages `2..=52`),
//! - `sh2pc.exe` `STRINGS.tsv` (`0x0066dc88..0x0066e1f4` *Born from a Wish* stages `53..=58`,
//!   `0x006724d4` `data/etc/message/common_msg_e.mes`),
//! - `SLUS_202.28` `Font/font.c` `fontPrintStrMain` (`0x001b4a10`) & `fontNextMessage` (`0x001b9cb0`).

use std::path::PathBuf;

use sh2_assets::formats::mes::{
    interpolate_mes_colored_spans, interpolate_mes_slots, MesLayoutOp, MesPageMeta, MessageTable,
};
use sh2_assets::AssetPathResolver;
use sh2_core::config::GameLanguage;

/// Relative path to the retail common message table (`sh2pc.exe` `0x006724d4`).
pub(crate) const COMMON_MES_REL_PATH: &str = "etc/message/common_msg_e.mes";

/// Default subtitle text color matching retail white (`SLUS_202.28` `fontSetColor(0)`
/// `0x001b73a0`, table `@1369` at `0x002baec0`: PS2 GS `0x808080` = unity `1.0` white).
pub(crate) const CAMPAIGN_SUBTITLE_RGBA: [u8; 4] = sh2_ui::atlas_font::PS2_SUBTITLE_COLOR_WHITE;

/// Outcome of routing a Confirm/Cancel input to [`CampaignMessageState::handle_dismiss_input`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MessageInputOutcome {
    /// No standalone (non-`ev_prog`) message was active; caller should handle normal interaction.
    NotActive,
    /// A multi-page message advanced to the next page and remains visible; `EventEngine` must NOT
    /// receive `message_dismissed = true` yet (`fontNextMessage` `0x001b9cb0`).
    AdvancedPage,
    /// The final page was confirmed and cleared; caller must signal `message_dismissed = true`
    /// (`fontGetStatus() == -2`, `0x001b9e30`).
    Dismissed,
}

/// Origin of an active campaign event message (`EventMainStandard` `0x001a7b50`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CampaignMessageSource {
    /// Active stage's `stage_<name>_msg_e.mes` table (`effects.stage_message`).
    Stage,
    /// Shared `common_msg_e.mes` table (`effects.common_message`).
    Common,
}

/// Active paginated message currently displayed on the campaign HUD.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ActiveCampaignMessage {
    /// Which `.mes` table supplied this message.
    pub source: CampaignMessageSource,
    /// Zero-based message ID within the `.mes` table.
    pub msg_id: u16,
    /// Decoded plain-text pages from `DialogueMessage::pages`.
    pub pages: Vec<String>,
    /// Decoded colored spans (`(fontSetColor idx, text)`) per page (`fontPrintStrMain` `0x001b4a10`).
    pub colored_pages: Vec<Vec<(u8, String)>>,
    /// Per-page `end_ctrl` and layout opcode metadata (`MesLayoutOp::YesNoPrompt`, etc.).
    pub page_meta: Vec<MesPageMeta>,
    /// Zero-based current page index (`0..pages.len()`).
    pub page_idx: usize,
    /// `true` when driven continuously by an active `StageProgramRunner` (`ev_prog`).
    pub driven_by_program: bool,
    /// Active Yes/No prompt selection (`Some(0)` = Yes, `Some(1)` = No) when the current page
    /// contains [`MesLayoutOp::YesNoPrompt`] (`0xFFF5` / `0xFFF6`, `fontSetYesNo` `0x001b5d00`).
    pub yes_no_selected: Option<u8>,
}

impl ActiveCampaignMessage {
    /// Returns the text of the currently visible page, if any.
    #[must_use]
    pub fn current_page_text(&self) -> Option<&str> {
        self.pages.get(self.page_idx).map(String::as_str)
    }

    /// Returns the colored spans of the currently visible page, if any.
    #[must_use]
    pub fn current_page_spans(&self) -> Option<&[(u8, String)]> {
        self.colored_pages.get(self.page_idx).map(Vec::as_slice)
    }

    /// Synchronizes [`Self::yes_no_selected`] from [`Self::page_meta`] for the current page
    /// (`fontPrintStrMain` `0x001b4a10:986-995`: `0xFFF5` defaults to No=`1`, `0xFFF6` to Yes=`0`).
    pub fn sync_yes_no_for_current_page(&mut self) {
        self.yes_no_selected = self.page_meta.get(self.page_idx).and_then(|meta| {
            meta.layout_ops.iter().find_map(|op| match op {
                MesLayoutOp::YesNoPrompt { default_no } => Some(u8::from(*default_no)),
                _ => None,
            })
        });
    }
}

/// Decoded `(pages, colored_pages, page_meta)` triple returned by
/// [`CampaignMessageState::resolve_pages_and_spans`].
pub(crate) type ResolvedMessagePages = (Vec<String>, Vec<Vec<(u8, String)>>, Vec<MesPageMeta>);

/// Cached `.mes` message tables (`common_msg_e.mes` + active stage `.mes`) and live HUD message
/// state for unified Campaign mode (`SH2-157`).
#[derive(Debug, Default)]
pub(crate) struct CampaignMessageState {
    common_table: Option<(bool, GameLanguage, MessageTable)>,
    stage_table: Option<(u16, bool, GameLanguage, MessageTable)>,
    active: Option<ActiveCampaignMessage>,
}

impl CampaignMessageState {
    /// Clears any active message without evicting cached `.mes` tables.
    pub fn clear_active(&mut self) {
        self.active = None;
    }

    /// Resets active message and cached tables when leaving or restarting a campaign session.
    pub fn reset(&mut self) {
        self.active = None;
        self.stage_table = None;
    }

    /// Returns the currently displayed message metadata, if any.
    #[cfg(test)]
    #[must_use]
    pub fn active(&self) -> Option<&ActiveCampaignMessage> {
        self.active.as_ref()
    }

    /// Returns `true` when a standalone (non-`ev_prog`) message is currently displayed on screen
    /// (e.g. `EventExecMessage` `0x001a9cc0` or `EventExecChizuFail` `0x001aae40`), during which
    /// James's controls remain locked via `SCNowPlayableEventSwitch(_sh2jms, 1)`.
    #[must_use]
    pub fn has_standalone_active(&self) -> bool {
        self.active.as_ref().is_some_and(|m| !m.driven_by_program)
    }

    /// Clears cached `.mes` tables so subsequent dialogue/prompt lookups immediately reload
    /// under a newly selected [`GameLanguage`] (`SH2-262`).
    pub(crate) fn invalidate_language_caches(&mut self) {
        self.common_table = None;
        self.stage_table = None;
    }

    /// Displays a standalone message from `data/etc/message/common_msg_<lang>.mes`
    /// (`fontMessageNum`, e.g. `EventExecChizuFail` `SLUS_202.28` `0x001aae40` / `sh2pc.exe`
    /// `0x0048c420` index `2`), falling back to English `_e.mes` or `fallback_text` if absent.
    pub fn show_common_message(
        &mut self,
        stage_id: u16,
        prefer_sh2ee: bool,
        language: GameLanguage,
        msg_id: u16,
        fallback_text: &str,
    ) {
        self.ensure_tables_loaded(stage_id, prefer_sh2ee, language);
        let (mut pages, mut colored_pages, mut page_meta) =
            self.resolve_pages_and_spans(CampaignMessageSource::Common, msg_id);
        if pages.is_empty() {
            pages.push(fallback_text.to_owned());
            colored_pages.push(vec![(0, fallback_text.to_owned())]);
            page_meta.push(MesPageMeta::default());
        }
        let mut msg = ActiveCampaignMessage {
            source: CampaignMessageSource::Common,
            msg_id,
            pages,
            colored_pages,
            page_meta,
            page_idx: 0,
            driven_by_program: false,
            yes_no_selected: None,
        };
        msg.sync_yes_no_for_current_page();
        self.active = Some(msg);
    }

    /// Returns the currently visible page text for HUD rendering, if any.
    #[must_use]
    pub fn active_page_text(&self) -> Option<&str> {
        self.active
            .as_ref()
            .and_then(ActiveCampaignMessage::current_page_text)
    }

    /// Returns the currently visible page colored spans for HUD rendering, if any.
    #[must_use]
    pub fn active_page_spans(&self) -> Option<&[(u8, String)]> {
        self.active
            .as_ref()
            .and_then(ActiveCampaignMessage::current_page_spans)
    }

    /// Returns the active Yes/No prompt selection (`Some(0)` = Yes, `Some(1)` = No), if the
    /// current message page displays a `0xFFF5` / `0xFFF6` Yes/No prompt.
    #[must_use]
    pub fn active_yes_no_selected(&self) -> Option<u8> {
        self.active.as_ref().and_then(|m| m.yes_no_selected)
    }

    /// Toggles the active Yes/No prompt selection (`0` <-> `1`) on Left/Right directional input.
    /// Returns `true` if a Yes/No prompt was active and consumed the input.
    pub fn toggle_yes_no_selection(&mut self) -> bool {
        if let Some(ref mut cur) = self.active {
            if let Some(ref mut sel) = cur.yes_no_selected {
                *sel = if *sel == 0 { 1 } else { 0 };
                return true;
            }
        }
        false
    }

    /// Ensures `common_msg_<lang>.mes` and the active stage's `stage_*_msg_<lang>.mes` are loaded
    /// and cached (`SLUS_202.28` `DataLoadMessage` `0x0022d0e0`, `DAT_0122b396`, `SH2-253`).
    pub fn ensure_tables_loaded(
        &mut self,
        stage_id: u16,
        prefer_sh2ee: bool,
        language: GameLanguage,
    ) {
        if self
            .common_table
            .as_ref()
            .is_none_or(|(pref, lang, _)| *pref != prefer_sh2ee || *lang != language)
        {
            if let Some(tbl) =
                load_mes_table_for_language(COMMON_MES_REL_PATH, prefer_sh2ee, language)
            {
                self.common_table = Some((prefer_sh2ee, language, tbl));
            }
        }
        if self.stage_table.as_ref().is_none_or(|(id, pref, lang, _)| {
            *id != stage_id || *pref != prefer_sh2ee || *lang != language
        }) {
            if let Some(rel) = stage_mes_rel_path(stage_id) {
                if let Some(tbl) = load_mes_table_for_language(rel, prefer_sh2ee, language) {
                    self.stage_table = Some((stage_id, prefer_sh2ee, language, tbl));
                }
            }
        }
    }

    /// Injects pre-parsed message tables directly (used by deterministic unit/integration tests).
    #[cfg(test)]
    pub fn set_tables_for_test(
        &mut self,
        stage_id: u16,
        stage_table: MessageTable,
        common_table: MessageTable,
    ) {
        self.stage_table = Some((stage_id, false, GameLanguage::English, stage_table));
        self.common_table = Some((false, GameLanguage::English, common_table));
    }

    /// Applies `CampaignEffects` message directives (`stage_message`, `common_message`,
    /// `clear_message`) using English (`_e.mes`) defaults.
    #[cfg(test)]
    pub fn apply_effects(
        &mut self,
        stage_id: u16,
        prefer_sh2ee: bool,
        stage_message: Option<u16>,
        common_message: Option<u16>,
        clear_message: bool,
        prog_running: bool,
    ) {
        let empty_slots: [Option<String>; 10] = Default::default();
        self.apply_effects_with_language(
            stage_id,
            prefer_sh2ee,
            GameLanguage::English,
            stage_message,
            common_message,
            &empty_slots,
            clear_message,
            prog_running,
        );
    }

    /// Applies `CampaignEffects` message directives (`stage_message`, `common_message`,
    /// `clear_message`, and `fontSetMes` `0xFFE0..=0xFFE9` `var_slots`) for the user's configured
    /// `language` (`SH2-253`, `SH2-258`).
    #[allow(clippy::too_many_arguments)]
    pub fn apply_effects_with_language(
        &mut self,
        stage_id: u16,
        prefer_sh2ee: bool,
        language: GameLanguage,
        stage_message: Option<u16>,
        common_message: Option<u16>,
        var_slots: &[Option<String>; 10],
        clear_message: bool,
        prog_running: bool,
    ) {
        if clear_message && stage_message.is_none() && common_message.is_none() {
            self.active = None;
            return;
        }

        let requested = if let Some(id) = stage_message {
            Some((CampaignMessageSource::Stage, id))
        } else {
            common_message.map(|id| (CampaignMessageSource::Common, id))
        };

        let Some((source, msg_id)) = requested else {
            return;
        };

        // Do not reset page index when `StageProgramRunner` re-emits the same message each tick.
        if let Some(ref mut cur) = self.active {
            if cur.source == source && cur.msg_id == msg_id {
                cur.driven_by_program = prog_running;
                return;
            }
        }

        self.ensure_tables_loaded(stage_id, prefer_sh2ee, language);
        let (raw_pages, raw_colored_pages, page_meta) =
            self.resolve_pages_and_spans(source, msg_id);
        let pages: Vec<String> = raw_pages
            .iter()
            .map(|p| interpolate_mes_slots(p, var_slots))
            .collect();
        let colored_pages: Vec<Vec<(u8, String)>> = raw_colored_pages
            .iter()
            .map(|spans| interpolate_mes_colored_spans(spans, var_slots))
            .collect();
        if pages.is_empty() {
            self.active = None;
            return;
        }

        let mut msg = ActiveCampaignMessage {
            source,
            msg_id,
            pages,
            colored_pages,
            page_meta,
            page_idx: 0,
            driven_by_program: prog_running,
            yes_no_selected: None,
        };
        msg.sync_yes_no_for_current_page();
        self.active = Some(msg);
    }

    /// Handles a confirm/dismiss keypress (`KeyE` / `Enter` / `Space` / `Backspace` or gamepad
    /// `South` / `East`) for an active campaign message.
    ///
    /// Advances to the next page when multi-page ([`MessageInputOutcome::AdvancedPage`]) for both
    /// standalone and `ev_prog`-driven messages (so multi-page `EvSubQuestion` prompts such as
    /// Stage 8 `#1` `stage_apart_e3fw_msg_e.mes` `msg[3]` display all pages before accepting
    /// Yes/No), or clears standalone messages on the final page ([`MessageInputOutcome::Dismissed`],
    /// matching PS2 `fontNextMessage` `0x001b9cb0` -> `fontGetStatus() == -2` `0x001b9e30`).
    pub fn handle_dismiss_input(&mut self) -> MessageInputOutcome {
        let Some(ref mut cur) = self.active else {
            return MessageInputOutcome::NotActive;
        };
        if cur.page_idx + 1 < cur.pages.len() {
            cur.page_idx += 1;
            cur.sync_yes_no_for_current_page();
            return MessageInputOutcome::AdvancedPage;
        }
        if cur.driven_by_program {
            // Final page of a `StageProgramRunner` message: caller routes Confirm/Cancel (or
            // Yes/No choice) into `PROG_KEY_A` / `PROG_KEY_B` so `ev_prog` owns dismissal.
            return MessageInputOutcome::NotActive;
        }
        self.active = None;
        MessageInputOutcome::Dismissed
    }

    /// Resolves decoded pages, colored spans, and page metadata for `(source, msg_id)`.
    #[must_use]
    pub fn resolve_pages_and_spans(
        &self,
        source: CampaignMessageSource,
        msg_id: u16,
    ) -> ResolvedMessagePages {
        let table = match source {
            CampaignMessageSource::Stage => self.stage_table.as_ref().map(|(_, _, _, t)| t),
            CampaignMessageSource::Common => self.common_table.as_ref().map(|(_, _, t)| t),
        };
        let Some(msg) = table.and_then(|t| t.get(usize::from(msg_id))) else {
            return (Vec::new(), Vec::new(), Vec::new());
        };
        if !msg.pages.is_empty() {
            let colored = if msg.colored_pages.len() == msg.pages.len() {
                msg.colored_pages.clone()
            } else {
                msg.pages.iter().map(|p| vec![(0, p.clone())]).collect()
            };
            let meta = if msg.page_meta.len() == msg.pages.len() {
                msg.page_meta.clone()
            } else {
                vec![MesPageMeta::default(); msg.pages.len()]
            };
            (msg.pages.clone(), colored, meta)
        } else if !msg.text.is_empty() {
            (
                vec![msg.text.clone()],
                vec![vec![(0, msg.text.clone())]],
                vec![MesPageMeta::default()],
            )
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        }
    }
}

/// Returns the canonical relative `.mes` path under `data/` or `sh2e/` for retail `stage_id`
/// (`1..=58`), verified 1:1 against `SLUS_202.28` `StgOverlayGetFileID` (`0x00228300`) and
/// `sh2pc.exe` `STRINGS.tsv` (`0x0066dc88..0x0066e1f4`).
#[must_use]
pub const fn stage_mes_rel_path(stage_id: u16) -> Option<&'static str> {
    match stage_id {
        1 | 3 => Some("etc/message/stage_observation_msg_e.mes"),
        2 => Some("etc/message/stage_toilet_msg_e.mes"),
        4 => Some("etc/message/stage_forest_msg_e.mes"),
        5 => Some("etc/message/stage_town_east_msg_e.mes"),
        6 => Some("etc/message/stage_apart_e1f_msg_e.mes"),
        7 => Some("etc/message/stage_apart_e2f_msg_e.mes"),
        8 => Some("etc/message/stage_apart_e3fw_msg_e.mes"),
        9 => Some("etc/message/stage_apart_e3fe_msg_e.mes"),
        10 => Some("etc/message/stage_apart_w1f_msg_e.mes"),
        11 => Some("etc/message/stage_apart_w2f_msg_e.mes"),
        12 => Some("etc/message/stage_apart_stair_msg_e.mes"),
        13 => Some("etc/message/stage_apart_out_msg_e.mes"),
        14 => Some("etc/message/stage_town_west_msg_e.mes"),
        15 => Some("etc/message/stage_bowling_msg_e.mes"),
        16 => Some("etc/message/stage_to_heaven_msg_e.mes"),
        17 => Some("etc/message/stage_heaven_night_msg_e.mes"),
        18 => Some("etc/message/stage_hospital_1f_f_msg_e.mes"),
        19 => Some("etc/message/stage_hospital_2f_f_msg_e.mes"),
        20 => Some("etc/message/stage_hospital_3f_f_msg_e.mes"),
        21 => Some("etc/message/stage_hospital_rf_f_msg_e.mes"),
        22 => Some("etc/message/stage_hospital_1fw_b_msg_e.mes"),
        23 => Some("etc/message/stage_hospital_1fe_b_msg_e.mes"),
        24 => Some("etc/message/stage_hospital_2f_b_msg_e.mes"),
        25 => Some("etc/message/stage_hospital_3f_b_msg_e.mes"),
        26 => Some("etc/message/stage_hospital_bf_b_msg_e.mes"),
        27 => Some("etc/message/stage_hospital_pass_msg_e.mes"),
        28 => Some("etc/message/stage_society_msg_e.mes"),
        29 => Some("etc/message/stage_delusion_2_msg_e.mes"),
        30 => Some("etc/message/stage_delusion_3_msg_e.mes"),
        31 => Some("etc/message/stage_prison_n_msg_e.mes"),
        32 => Some("etc/message/stage_prison_s_msg_e.mes"),
        33 => Some("etc/message/stage_prison_bf_msg_e.mes"),
        34 => Some("etc/message/stage_labyrinth_w_msg_e.mes"),
        35 => Some("etc/message/stage_labyrinth_e_msg_e.mes"),
        36 => Some("etc/message/stage_labyrinth_n_msg_e.mes"),
        37 => Some("etc/message/stage_eddie_boss_msg_e.mes"),
        38 => Some("etc/message/stage_lake_msg_e.mes"),
        39 => Some("etc/message/stage_hotel_bf_f_msg_e.mes"),
        40 => Some("etc/message/stage_hotel_1f_f_msg_e.mes"),
        41 => Some("etc/message/stage_hotel_2f_f_msg_e.mes"),
        42 => Some("etc/message/stage_hotel_3f_f_msg_e.mes"),
        43 => Some("etc/message/stage_hotel_bf_b_msg_e.mes"),
        44 => Some("etc/message/stage_hotel_1f_b_msg_e.mes"),
        45 => Some("etc/message/stage_hotel_2f_b_msg_e.mes"),
        46 => Some("etc/message/stage_hotel_3f_b_msg_e.mes"),
        47 => Some("etc/message/stage_hotel_fire_msg_e.mes"),
        48 => Some("etc/message/stage_end_recovery_msg_e.mes"),
        49 => Some("etc/message/stage_end_maria_msg_e.mes"),
        50 => Some("etc/message/stage_end_suicide_msg_e.mes"),
        51 => Some("etc/message/stage_end_rebirth_msg_e.mes"),
        52 => Some("etc/message/stage_end_dog_msg_e.mes"),
        53 => Some("etc/message/stage_x_heaven_msg_e.mes"),
        54 => Some("etc/message/stage_x_town_msg_e.mes"),
        55 => Some("etc/message/stage_x_mansion_1f_msg_e.mes"),
        56 => Some("etc/message/stage_x_mansion_2f_msg_e.mes"),
        57 => Some("etc/message/stage_x_mansion_bf_msg_e.mes"),
        58 => Some("etc/message/stage_x_apart_msg_e.mes"),
        _ => None,
    }
}

/// Loads and parses a localized `.mes` file for `language`, safely falling back to English
/// (`_e.mes`) if the localized file is absent on disk (`SH2-253`, `SH2-262`).
pub(crate) fn load_mes_table_for_language(
    en_rel_path: &str,
    prefer_sh2ee: bool,
    language: GameLanguage,
) -> Option<MessageTable> {
    let resolver = AssetPathResolver::resolve();
    let fallback_root =
        PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    let roots = [resolver.game_root.as_path(), fallback_root.as_path()];
    sh2_assets::formats::mes::load_localized_mes_table(
        &roots,
        en_rel_path,
        language.code(),
        prefer_sh2ee,
    )
}

/// Loads and parses a retail `.mes` file from `sh2e/` or `data/` depending on `prefer_sh2ee`.
#[cfg(test)]
pub(crate) fn load_mes_table(rel_path: &str, prefer_sh2ee: bool) -> Option<MessageTable> {
    let resolver = AssetPathResolver::resolve();
    let roots = [
        resolver.game_root,
        PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
    ];
    let subdirs: [&str; 2] = if prefer_sh2ee {
        ["sh2e", "data"]
    } else {
        ["data", "sh2e"]
    };
    for root in &roots {
        for sub in &subdirs {
            let path = root.join(sub).join(rel_path);
            if let Ok(bytes) = std::fs::read(&path) {
                if let Ok(table) = sh2_assets::formats::mes::parse_mes(&bytes) {
                    return Some(table);
                }
            }
        }
    }
    None
}

/// Renders an active campaign event message at the authentic bottom-centered subtitle band
/// (`SLUS_202.28` `fontPrintStrMain` `0x001b4a10` / `sh2pc.exe` `FUN_0047faa0` `0x0047faa0`
/// `0x8DC` Y-anchor, `30/480` line step, `1.25` 4:3 pixel aspect, and `(+1, +1)` virtual drop
/// shadow from `fontFlush` `0x001b7530`).
pub(crate) fn draw_campaign_message(rast: &mut sh2_ui::TextRasterizer, text: &str) {
    let clean = text.replace('\x0C', "\n");
    if clean.trim().is_empty() {
        return;
    }
    sh2_ui::atlas_font::draw_subtitle_ps2(rast, None, &clean, CAMPAIGN_SUBTITLE_RGBA);
}

/// Renders an active campaign event message with exact 1:1 `.mes` `fontSetColor` (`0x001b73a0`)
/// per-span colors (e.g., green `0x03` for item-of-interest names).
pub(crate) fn draw_campaign_message_spans(
    rast: &mut sh2_ui::TextRasterizer,
    spans: &[(u8, String)],
) {
    if spans.is_empty() {
        return;
    }
    sh2_ui::subtitle::draw_subtitle_spans_ps2(rast, None, spans, true);
}
