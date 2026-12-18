//! Framing border, blank-frame, and menu SFX dispatch checks for `--ui-sweep` (`SH2-382`).
//!
//! Catches regressions such as:
//! - Blank or all-black frames when a retail `.tex`/`.tbn2` fails to decode or blit.
//! - Unexpected 4-sided black borders ("letterbox-inside-pillarbox", e.g. `SH2-372`).
//! - Unexpected letterbox or pillarbox bars on native `4:3` (`640×480`) full-canvas views.
//! - Missing or unresolved menu SFX `se_id`s in `MenuAudioBank` (`sddata.bin` / `voice.afs`)
//!   and duplicate or mismatched `MenuSoundCue` dispatches on Confirm / Cancel / CursorMove.

use serde::{Deserialize, Serialize};
use sh2_assets::AssetPathResolver;
use sh2_audio::MenuAudioBank;
use sh2_core::events::EventFlags;
use sh2_core::InventoryManager;
use sh2_ui::inventory::{CornerButton, InventoryFocus, InventoryPlayerSnapshot, InventoryScreen};
use sh2_ui::map::{PaperMapViewer, CHIZU_PAPER_SE_ID};
use sh2_ui::memo::MemoReader;
use sh2_ui::menu::{MenuNavAction, MenuSoundCue, SaveAvailability, TitlePhase, TitleStateMachine};
use sh2_ui::pause::PauseMenu;

/// Luma threshold (`0..255`) at or below which a pixel is classified as black border / void.
pub const BLACK_PIXEL_LUMA_MAX: u8 = 4;

/// Minimum fraction of non-black pixels along a row/column before the edge scan stops.
const EDGE_CONTENT_ROW_RATIO: f32 = 0.02;

/// Minimum border thickness (in pixels) on an edge to treat it as an intentional bar/border.
pub const MIN_BORDER_PX: u32 = 8;

/// Minimum non-black pixel ratio required to consider a rendered UI frame non-blank.
pub const MIN_NON_BLACK_RATIO: f32 = 0.015;

/// Automated anomaly flags raised during a `--ui-sweep` audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiAnomalyFlag {
    /// Rendered frame is blank or almost entirely black (`non_black_ratio < 1.5%`).
    BlankFrame,
    /// All four edges (top, bottom, left, right) have solid black margins simultaneously
    /// (letterbox-inside-pillarbox regression, e.g. `SH2-372`).
    FourSidedBlackBorder,
    /// Unexpected black letterboxing on a native `4:3` viewport where content should fill vertically.
    UnexpectedLetterboxOn4x3,
    /// Required retail asset failed to load from disk.
    AssetLoadFailed,
    /// Menu SFX cue failed to resolve in `MenuAudioBank` (`sddata.bin` / `voice.afs`).
    SfxUnresolved,
    /// Menu state machine emitted an unexpected or duplicate `MenuSoundCue`.
    SfxDispatchMismatch,
}

/// Measured black-border thicknesses and luminance statistics for one rendered UI frame.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct FramingBorderMetrics {
    /// Contiguous black rows from the top edge.
    pub top_black_px: u32,
    /// Contiguous black rows from the bottom edge.
    pub bottom_black_px: u32,
    /// Contiguous black columns from the left edge.
    pub left_black_px: u32,
    /// Contiguous black columns from the right edge.
    pub right_black_px: u32,
    /// Fraction (`0.0..=1.0`) of pixels brighter than [`BLACK_PIXEL_LUMA_MAX`].
    pub non_black_ratio: f32,
    /// Mean BT.601 luminance (`0.0..=255.0`) across the entire frame.
    pub mean_luma: f32,
}

/// Scans an RGBA8 frame to measure contiguous black margins on all four sides and overall luma.
#[must_use]
pub fn analyze_frame_borders(rgba: &[u8], width: u32, height: u32) -> FramingBorderMetrics {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return FramingBorderMetrics::default();
    }

    let chunks = rgba.as_chunks::<4>().0;
    let mut non_black_total = 0usize;
    let mut luma_sum = 0.0_f64;

    let mut row_non_black = vec![0usize; h];
    let mut col_non_black = vec![0usize; w];

    for (y, row_count) in row_non_black.iter_mut().enumerate() {
        let row_off = y * w;
        for (x, col_count) in col_non_black.iter_mut().enumerate() {
            let px = chunks[row_off + x];
            let luma =
                0.299 * f32::from(px[0]) + 0.587 * f32::from(px[1]) + 0.114 * f32::from(px[2]);
            luma_sum += f64::from(luma);
            if luma > f32::from(BLACK_PIXEL_LUMA_MAX) {
                non_black_total += 1;
                *row_count += 1;
                *col_count += 1;
            }
        }
    }

    let row_thresh = ((w as f32) * EDGE_CONTENT_ROW_RATIO).ceil().max(1.0) as usize;
    let col_thresh = ((h as f32) * EDGE_CONTENT_ROW_RATIO).ceil().max(1.0) as usize;

    let top_black_px = row_non_black
        .iter()
        .take_while(|&&c| c < row_thresh)
        .count() as u32;
    let bottom_black_px = row_non_black
        .iter()
        .rev()
        .take_while(|&&c| c < row_thresh)
        .count() as u32;
    let left_black_px = col_non_black
        .iter()
        .take_while(|&&c| c < col_thresh)
        .count() as u32;
    let right_black_px = col_non_black
        .iter()
        .rev()
        .take_while(|&&c| c < col_thresh)
        .count() as u32;

    let total_px = (w * h) as f32;
    FramingBorderMetrics {
        top_black_px,
        bottom_black_px,
        left_black_px,
        right_black_px,
        non_black_ratio: (non_black_total as f32) / total_px,
        mean_luma: (luma_sum / f64::from(total_px)) as f32,
    }
}

/// Evaluates [`FramingBorderMetrics`] against blank-frame and 4-sided black-border invariants.
///
/// When `allow_four_sided_margins` is `false` (all full-screen cutaways, maps, memos, save/load),
/// having solid black margins simultaneously on both horizontal AND vertical sides (`>= MIN_BORDER_PX`
/// on all 4 edges) raises [`UiAnomalyFlag::FourSidedBlackBorder`], catching `SH2-372`-class
/// letterbox-inside-pillarbox framing bugs.
#[must_use]
pub fn evaluate_ui_framing(
    metrics: &FramingBorderMetrics,
    width: u32,
    height: u32,
    allow_four_sided_margins: bool,
) -> Vec<UiAnomalyFlag> {
    let mut flags = Vec::new();
    if metrics.non_black_ratio < MIN_NON_BLACK_RATIO {
        flags.push(UiAnomalyFlag::BlankFrame);
        return flags;
    }

    let has_horiz_bars =
        metrics.left_black_px >= MIN_BORDER_PX && metrics.right_black_px >= MIN_BORDER_PX;
    let has_vert_bars =
        metrics.top_black_px >= MIN_BORDER_PX && metrics.bottom_black_px >= MIN_BORDER_PX;

    if !allow_four_sided_margins && has_horiz_bars && has_vert_bars {
        flags.push(UiAnomalyFlag::FourSidedBlackBorder);
    }

    // On a native 4:3 viewport (e.g. 640x480), full-height 4:3 screens should not be letterboxed
    // top-and-bottom unless `allow_four_sided_margins` is explicitly set (e.g. Inventory HUD).
    let aspect = (width as f32) / (height.max(1) as f32);
    let is_4x3 = (aspect - (4.0 / 3.0)).abs() < 0.02;
    if is_4x3 && !allow_four_sided_margins && has_vert_bars && metrics.top_black_px > height / 10 {
        flags.push(UiAnomalyFlag::UnexpectedLetterboxOn4x3);
    }

    flags
}

/// Result of a single menu SFX resolution or state-machine dispatch audit check.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SfxDispatchCheckEntry {
    /// Human-readable check name (e.g. `"bank:CursorMove(10000)"`, `"pause:Confirm"`).
    pub check_name: String,
    /// Expected `se_id` (if verifying retail bank resolution) or `None` for FSM cue checks.
    pub expected_se_id: Option<u32>,
    /// Expected `MenuSoundCue` description.
    pub expected_cue: String,
    /// Observed outcome description.
    pub observed: String,
    /// Whether the check passed cleanly.
    pub passed: bool,
    /// Anomaly flag if failed.
    pub flag: Option<UiAnomalyFlag>,
}

/// Verifies both retail `MenuAudioBank` SE resolution (`sddata.bin` / `voice.afs`) and
/// single-dispatch `MenuSoundCue` invariants across Title, Pause, Memo, and Map state machines.
#[must_use]
pub fn run_menu_sfx_dispatch_checks(resolver: &AssetPathResolver) -> Vec<SfxDispatchCheckEntry> {
    let mut results = Vec::new();

    // 1. Retail MenuAudioBank SE ID resolution (`10000`, `10002`, `10003`, `15002`, `10051`, `0x2b17`)
    let bank = MenuAudioBank::load_from_dirs(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let bank_checks: [(&str, u32, bool); 6] = [
        ("bank:CursorMove", 10000, bank.cursor_move.is_some()),
        ("bank:Confirm", 10002, bank.confirm.is_some()),
        ("bank:Cancel", 10003, bank.cancel.is_some()),
        ("bank:GameStartTransition", 15002, bank.game_start.is_some()),
        ("bank:SavePoint", 10051, bank.save_sound.is_some()),
        (
            "bank:ChizuPaper",
            CHIZU_PAPER_SE_ID,
            bank.resolve_prepared_se_id(CHIZU_PAPER_SE_ID).is_some(),
        ),
    ];

    for (name, se_id, resolved) in bank_checks {
        results.push(SfxDispatchCheckEntry {
            check_name: format!("{name}(0x{se_id:04X})"),
            expected_se_id: Some(se_id),
            expected_cue: format!("resolved SE {se_id}"),
            observed: if resolved {
                "resolved in MenuAudioBank".to_string()
            } else {
                "MISSING / unresolved".to_string()
            },
            passed: resolved,
            flag: (!resolved).then_some(UiAnomalyFlag::SfxUnresolved),
        });
    }

    // 2. TitleStateMachine single-dispatch checks (CursorMove / Confirm / Cancel)
    let mut title = TitleStateMachine::new();
    title.set_save_availability(SaveAvailability::default());
    title.show_phase_immediately(TitlePhase::MainMenu);
    let title_move = title.handle_input(MenuNavAction::Down);
    push_cue_check(
        &mut results,
        "title:Down",
        MenuSoundCue::CursorMove,
        title_move,
    );
    let title_confirm = title.handle_input(MenuNavAction::Confirm);
    push_cue_check(
        &mut results,
        "title:Confirm",
        MenuSoundCue::Confirm,
        title_confirm,
    );

    // 3. PauseMenu single-dispatch checks (CursorMove / Confirm / Cancel)
    let mut pause = PauseMenu::new();
    pause.open(true, "Observation Deck", 120.0);
    let (pause_move, _) = pause.handle_nav(MenuNavAction::Down);
    push_cue_check(
        &mut results,
        "pause:Down",
        MenuSoundCue::CursorMove,
        pause_move,
    );
    let (pause_cancel, _) = pause.handle_nav(MenuNavAction::Cancel);
    push_cue_check(
        &mut results,
        "pause:Cancel",
        MenuSoundCue::Cancel,
        pause_cancel,
    );

    // 4. MemoReader single-dispatch checks (CursorMove / Confirm / Cancel)
    let mut flags = EventFlags::new();
    flags.set(50, true);
    flags.set(52, true);
    let mut memo = MemoReader::default();
    memo.open(&flags);
    let (memo_move, _) = memo.handle_nav(MenuNavAction::Down, &flags, None);
    push_cue_check(
        &mut results,
        "memo:Down",
        MenuSoundCue::CursorMove,
        memo_move,
    );
    let (memo_confirm, _) = memo.handle_nav(MenuNavAction::Confirm, &flags, None);
    push_cue_check(
        &mut results,
        "memo:Confirm",
        MenuSoundCue::Confirm,
        memo_confirm,
    );
    let (memo_cancel, _) = memo.handle_nav(MenuNavAction::Cancel, &flags, None);
    push_cue_check(
        &mut results,
        "memo:Cancel",
        MenuSoundCue::Cancel,
        memo_cancel,
    );

    // 5. PaperMapViewer single-dispatch check (Cancel closes cleanly without bogus Confirm)
    let mut map = PaperMapViewer::default();
    map.open(1, false);
    let (map_cancel, _) = map.handle_nav(MenuNavAction::Cancel, &flags);
    push_cue_check(&mut results, "map:Cancel", MenuSoundCue::Cancel, map_cancel);

    // 6. Live `ingame_menus` routing path checks (`trace_inventory_nav_sfx_dispatch`):
    //    verifies single-SFX emission and catches duplicate Confirm dispatches like `SH2-372`.
    let mut inv_mgr = InventoryManager::new();
    inv_mgr.restore_items(&[(1, 1), (4, 1), (6, 1)]);
    let mut inv_screen = InventoryScreen::new();
    inv_screen.open(&inv_mgr);
    let inv_snap = InventoryPlayerSnapshot {
        hp: 100.0,
        max_hp: 100.0,
        has_any_memo: true,
        ..Default::default()
    };

    let (carousel_cues, _) = crate::ingame_menus::trace_inventory_nav_sfx_dispatch(
        &mut inv_screen,
        &inv_mgr,
        &inv_snap,
        MenuNavAction::Right,
    );
    results.push(evaluate_single_sfx_dispatch(
        "ingame_menus:InventoryCarouselRight",
        MenuSoundCue::CursorMove,
        &carousel_cues,
    ));

    inv_screen.focus = InventoryFocus::Corner(CornerButton::Memo);
    let (open_memo_cues, _) = crate::ingame_menus::trace_inventory_nav_sfx_dispatch(
        &mut inv_screen,
        &inv_mgr,
        &inv_snap,
        MenuNavAction::Confirm,
    );
    results.push(evaluate_single_sfx_dispatch(
        "ingame_menus:InventoryOpenMemo(SH2-372)",
        MenuSoundCue::Confirm,
        &open_memo_cues,
    ));

    results
}

/// Evaluates a collected slice of emitted [`MenuSoundCue`]s against an expected single cue,
/// flagging duplicate emissions (e.g. `[Confirm, Confirm]`, `SH2-372`) or missing/mismatched cues.
#[must_use]
pub fn evaluate_single_sfx_dispatch(
    name: &str,
    expected: MenuSoundCue,
    emitted: &[MenuSoundCue],
) -> SfxDispatchCheckEntry {
    let passed = emitted.len() == 1 && emitted[0] == expected;
    let observed = if emitted.is_empty() {
        "None (0 cues)".to_string()
    } else if emitted.len() > 1 {
        format!("DUPLICATE ({} cues): {emitted:?}", emitted.len())
    } else {
        format!("{:?}", emitted[0])
    };
    SfxDispatchCheckEntry {
        check_name: name.to_string(),
        expected_se_id: None,
        expected_cue: format!("single {expected:?}"),
        observed,
        passed,
        flag: (!passed).then_some(UiAnomalyFlag::SfxDispatchMismatch),
    }
}

fn push_cue_check(
    out: &mut Vec<SfxDispatchCheckEntry>,
    name: &str,
    expected: MenuSoundCue,
    observed: MenuSoundCue,
) {
    let passed = expected == observed;
    out.push(SfxDispatchCheckEntry {
        check_name: name.to_string(),
        expected_se_id: None,
        expected_cue: format!("{expected:?}"),
        observed: format!("{observed:?}"),
        passed,
        flag: (!passed).then_some(UiAnomalyFlag::SfxDispatchMismatch),
    });
}

#[cfg(test)]
mod tests {
    use super::{analyze_frame_borders, evaluate_ui_framing, UiAnomalyFlag, BLACK_PIXEL_LUMA_MAX};

    fn make_solid_frame(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
        let mut buf = vec![0u8; (w * h * 4) as usize];
        for px in buf.as_chunks_mut::<4>().0 {
            px[0] = rgb[0];
            px[1] = rgb[1];
            px[2] = rgb[2];
            px[3] = 255;
        }
        buf
    }

    fn draw_box(buf: &mut [u8], w: u32, x0: u32, y0: u32, x1: u32, y1: u32, rgb: [u8; 3]) {
        for y in y0..y1 {
            for x in x0..x1 {
                let off = ((y * w + x) * 4) as usize;
                buf[off] = rgb[0];
                buf[off + 1] = rgb[1];
                buf[off + 2] = rgb[2];
                buf[off + 3] = 255;
            }
        }
    }

    #[test]
    fn detects_blank_frame() {
        let black = make_solid_frame(320, 240, [0, 0, 0]);
        let metrics = analyze_frame_borders(&black, 320, 240);
        assert!(metrics.mean_luma <= f32::from(BLACK_PIXEL_LUMA_MAX));
        let flags = evaluate_ui_framing(&metrics, 320, 240, false);
        assert_eq!(flags, vec![UiAnomalyFlag::BlankFrame]);
    }

    #[test]
    fn detects_four_sided_black_border_sh2_372() {
        // 16:9 viewport with both 80px pillarboxes AND 40px top/bottom letterboxes (SH2-372).
        let mut frame = make_solid_frame(640, 360, [0, 0, 0]);
        draw_box(&mut frame, 640, 80, 40, 560, 320, [140, 130, 120]);
        let metrics = analyze_frame_borders(&frame, 640, 360);
        assert_eq!(metrics.left_black_px, 80);
        assert_eq!(metrics.right_black_px, 80);
        assert_eq!(metrics.top_black_px, 40);
        assert_eq!(metrics.bottom_black_px, 40);
        let flags = evaluate_ui_framing(&metrics, 640, 360, false);
        assert!(flags.contains(&UiAnomalyFlag::FourSidedBlackBorder));
    }

    #[test]
    fn accepts_clean_4x3_pillarboxed_on_16x9() {
        // Clean 4:3 content (480x360) centered inside 640x360 (80px pillarboxes, 0px letterboxes).
        let mut frame = make_solid_frame(640, 360, [0, 0, 0]);
        draw_box(&mut frame, 640, 80, 0, 560, 360, [140, 130, 120]);
        let metrics = analyze_frame_borders(&frame, 640, 360);
        assert_eq!(metrics.left_black_px, 80);
        assert_eq!(metrics.right_black_px, 80);
        assert_eq!(metrics.top_black_px, 0);
        assert_eq!(metrics.bottom_black_px, 0);
        let flags = evaluate_ui_framing(&metrics, 640, 360, false);
        assert!(
            flags.is_empty(),
            "expected clean 16:9 pillarbox, got {flags:?}"
        );
    }

    #[test]
    fn accepts_clean_full_bleed_4x3() {
        let frame = make_solid_frame(640, 480, [120, 110, 100]);
        let metrics = analyze_frame_borders(&frame, 640, 480);
        let flags = evaluate_ui_framing(&metrics, 640, 480, false);
        assert!(flags.is_empty());
    }

    #[test]
    fn detects_duplicate_confirm_sfx_dispatch_sh2_372() {
        use super::evaluate_single_sfx_dispatch;
        use sh2_ui::menu::MenuSoundCue;

        let dup = evaluate_single_sfx_dispatch(
            "ingame_menus:InventoryOpenMemo",
            MenuSoundCue::Confirm,
            &[MenuSoundCue::Confirm, MenuSoundCue::Confirm],
        );
        assert!(!dup.passed);
        assert_eq!(dup.flag, Some(UiAnomalyFlag::SfxDispatchMismatch));
        assert!(dup.observed.contains("DUPLICATE"));

        let single = evaluate_single_sfx_dispatch(
            "ingame_menus:InventoryCarouselRight",
            MenuSoundCue::CursorMove,
            &[MenuSoundCue::CursorMove],
        );
        assert!(single.passed);
        assert_eq!(single.flag, None);
    }
}
