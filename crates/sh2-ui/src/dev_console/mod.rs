//! Interactive Developer Console, Checkpoint Warper & In-Game QA Launcher GUI rasterizer (`SH2-383`).
//!
//! Renders [`DevConsoleState`] into a [`TextRasterizer`] with:
//! - Header bar showing active stage and live assist badges (`NC`, `GOD`, `SPD`, `SKEL`, `OHK`).
//! - Tab bar (`[1] CHECKPOINTS`, `[2] STAGES (1-58)`, `[3] COMMANDS`, `[4] QA LAUNCHER`).
//! - Left scrollable selector pane (`Up`/`Down` + `Enter`, mouse click, or gamepad).
//! - Right pane showing Hotkeys/Commands (Tabs 1–3) or Live QA Status & Sweep Reports (Tab 4).
//! - Bottom output log and interactive command-line prompt (`> _`).

mod panes;
mod qa_launcher;
#[cfg(test)]
mod tests;

use sh2_debug::{
    DevConsoleState, DevConsoleTab, DevPlaytestAssists, QaLauncherContext, QaLauncherState,
};

use crate::font::TextRasterizer;

pub use qa_launcher::{
    dev_console_viewport_rect, hit_test_dev_console, window_to_dev_console_coords,
    DevConsoleHitTarget, DEV_CONSOLE_QA_VISIBLE_ROWS,
};

/// Logical pixel width of the `native-upgrade` Developer Console GUI surface (no PS2 counterpart).
pub const DEV_CONSOLE_WIDTH: usize = 960;

/// Logical pixel height of the `native-upgrade` Developer Console GUI surface (no PS2 counterpart).
pub const DEV_CONSOLE_HEIGHT: usize = 540;

/// Number of list rows visible in the `native-upgrade` left scrollable pane on Tabs 1–3.
pub const DEV_CONSOLE_VISIBLE_ROWS: usize = 18;

/// Header bar height (px) for the `native-upgrade` Developer Console GUI layout.
pub(crate) const HEADER_H: usize = 32;
/// Top Y offset (px) for the `native-upgrade` main tab strip (`math-derived` from `HEADER_H`).
pub(crate) const TAB_Y: usize = HEADER_H + 8;
/// Top Y offset (px) for the `native-upgrade` split-pane body (`math-derived` from `TAB_Y`).
pub(crate) const BODY_Y: usize = TAB_Y + 22;
/// Footer height (px) for the `native-upgrade` output log and command prompt box.
pub(crate) const FOOTER_H: usize = 112;
/// Row advance height (px) for the `native-upgrade` scrollable selector lists.
pub(crate) const ROW_H: usize = 18;

pub(crate) const BG_COLOR: [u8; 4] = [11, 14, 20, 236];
pub(crate) const PANEL_INNER_BG: [u8; 4] = [16, 21, 30, 240];
pub(crate) const OUTER_BORDER: [u8; 4] = [0, 0, 0, 240];
pub(crate) const INNER_BORDER: [u8; 4] = [155, 180, 205, 200];
pub(crate) const DIVIDER_COLOR: [u8; 4] = [85, 105, 130, 170];
pub(crate) const HEADER_BG: [u8; 4] = [22, 30, 44, 245];
pub(crate) const SELECTED_ROW_BG: [u8; 4] = [42, 74, 108, 230];
pub(crate) const INPUT_BG: [u8; 4] = [8, 11, 16, 245];

pub(crate) const TEXT_WHITE: [u8; 4] = [242, 246, 252, 255];
pub(crate) const TEXT_MUTED: [u8; 4] = [168, 182, 198, 255];
pub(crate) const TEXT_ACCENT: [u8; 4] = [255, 214, 102, 255];
pub(crate) const TEXT_CYAN: [u8; 4] = [120, 224, 240, 255];
pub(crate) const TEXT_GREEN: [u8; 4] = [126, 232, 148, 255];
pub(crate) const TEXT_RED: [u8; 4] = [255, 128, 128, 255];

/// Main tab strip descriptors (`DevConsoleTab`, rendered pill text).
pub(crate) const DEV_CONSOLE_TABS: [(DevConsoleTab, &str); 4] = [
    (DevConsoleTab::Checkpoints, "[1] CHECKPOINTS (24)"),
    (DevConsoleTab::Stages, "[2] STAGES (1-58)"),
    (DevConsoleTab::Commands, "[3] COMMANDS"),
    (DevConsoleTab::QaLauncher, "[4] QA LAUNCHER"),
];

/// Renders the Developer Console GUI (backwards-compatible wrapper with default QA launcher state).
pub fn draw_dev_console_gui(
    console: &DevConsoleState,
    assists: &DevPlaytestAssists,
    current_stage_id: Option<u16>,
    current_room_id: &str,
    rasterizer: &mut TextRasterizer,
) {
    let default_launcher = QaLauncherState::new();
    let ctx = QaLauncherContext {
        dev_enabled: console.enabled,
        active_tour: None,
        active_repro: None,
        assists,
        cutscene_active: false,
    };
    draw_dev_console_gui_with_qa(
        console,
        &default_launcher,
        &ctx,
        current_stage_id,
        current_room_id,
        rasterizer,
    );
}

/// Renders the full Developer Console + QA Launcher GUI into `rasterizer` (expected size
/// `DEV_CONSOLE_WIDTH` x `DEV_CONSOLE_HEIGHT`).
pub fn draw_dev_console_gui_with_qa(
    console: &DevConsoleState,
    qa_launcher: &QaLauncherState,
    qa_ctx: &QaLauncherContext<'_>,
    current_stage_id: Option<u16>,
    current_room_id: &str,
    rasterizer: &mut TextRasterizer,
) {
    let w = rasterizer.width;
    let h = rasterizer.height;
    if w < 320 || h < 200 {
        return;
    }

    rasterizer.clear();
    fill_rect(rasterizer, 0, 0, w, h, BG_COLOR);
    stroke_rect(rasterizer, 0, 0, w, h, OUTER_BORDER);
    stroke_rect(rasterizer, 1, 1, w - 2, h - 2, INNER_BORDER);

    draw_header_bar(
        console,
        qa_ctx.assists,
        current_stage_id,
        current_room_id,
        rasterizer,
        w,
    );
    draw_tab_strip(console, rasterizer, w);

    let (body_h, left_w, right_x, right_w) = split_pane_geometry(w, h);

    fill_rect(rasterizer, 12, BODY_Y, left_w, body_h, PANEL_INNER_BG);
    stroke_rect(rasterizer, 12, BODY_Y, left_w, body_h, DIVIDER_COLOR);

    fill_rect(rasterizer, right_x, BODY_Y, right_w, body_h, PANEL_INNER_BG);
    stroke_rect(rasterizer, right_x, BODY_Y, right_w, body_h, DIVIDER_COLOR);

    if console.active_tab == DevConsoleTab::QaLauncher {
        qa_launcher::draw_qa_launcher_left_pane(
            console,
            qa_launcher,
            qa_ctx,
            rasterizer,
            12,
            BODY_Y,
            left_w,
            body_h,
        );
        qa_launcher::draw_qa_launcher_right_pane(
            qa_launcher,
            qa_ctx,
            rasterizer,
            right_x,
            BODY_Y,
            right_w,
            body_h,
        );
    } else {
        panes::draw_left_pane(console, rasterizer, 12, BODY_Y, left_w, body_h);
        panes::draw_right_reference_pane(console, rasterizer, right_x, BODY_Y, right_w, body_h);
    }

    draw_footer(console, rasterizer, w, BODY_Y + body_h + 8);
}

pub(crate) fn split_pane_geometry(w: usize, h: usize) -> (usize, usize, usize, usize) {
    let body_h = h.saturating_sub(BODY_Y + FOOTER_H + 8);
    let left_w = ((w - 30) * 58) / 100;
    let right_x = 12 + left_w + 10;
    let right_w = w.saturating_sub(right_x + 12);
    (body_h, left_w, right_x, right_w)
}

fn draw_header_bar(
    console: &DevConsoleState,
    assists: &DevPlaytestAssists,
    current_stage_id: Option<u16>,
    current_room_id: &str,
    rasterizer: &mut TextRasterizer,
    w: usize,
) {
    fill_rect(rasterizer, 2, 2, w - 4, HEADER_H, HEADER_BG);
    draw_shadow_text(
        rasterizer,
        12,
        12,
        "SILENT HILL 2 // DEVELOPER CONSOLE",
        TEXT_ACCENT,
    );

    let stage_badge = match current_stage_id {
        Some(id) => format!("STG {id} ({current_room_id})"),
        None => format!("ROOM ({current_room_id})"),
    };
    draw_shadow_text(rasterizer, 320, 12, &stage_badge, TEXT_CYAN);

    let noclip_txt = if console.cheats.noclip {
        "[F4 NC:ON]"
    } else {
        "[F4 NC:OFF]"
    };
    let god_on = assists.god_mode_active(console.enabled);
    let god_txt = if god_on {
        "[F6 GOD:ON]"
    } else {
        "[F6 GOD:OFF]"
    };
    let scale = assists.effective_time_scale(console.enabled);
    let spd_txt = if assists.fast_forward_held && console.enabled {
        format!("[FF:{scale:.0}x]")
    } else {
        format!("[F7 SPD:{scale:.0}x]")
    };
    let skel_on = assists.skeleton_key_active(console.enabled);
    let ohk_on = assists.one_hit_kill_active(console.enabled);

    draw_shadow_text(
        rasterizer,
        468,
        12,
        noclip_txt,
        if console.cheats.noclip {
            TEXT_GREEN
        } else {
            TEXT_MUTED
        },
    );
    draw_shadow_text(
        rasterizer,
        566,
        12,
        god_txt,
        if god_on { TEXT_GREEN } else { TEXT_MUTED },
    );
    draw_shadow_text(
        rasterizer,
        670,
        12,
        &spd_txt,
        if scale > 1.05 {
            TEXT_ACCENT
        } else {
            TEXT_MUTED
        },
    );
    draw_shadow_text(
        rasterizer,
        782,
        12,
        if skel_on { "[SKEL:ON]" } else { "[SKEL:OFF]" },
        if skel_on { TEXT_GREEN } else { TEXT_MUTED },
    );
    draw_shadow_text(
        rasterizer,
        872,
        12,
        if ohk_on { "[OHK:ON]" } else { "[OHK:OFF]" },
        if ohk_on { TEXT_RED } else { TEXT_MUTED },
    );
    fill_rect(rasterizer, 2, HEADER_H + 2, w - 4, 1, DIVIDER_COLOR);
}

fn draw_tab_strip(console: &DevConsoleState, rasterizer: &mut TextRasterizer, w: usize) {
    let mut tab_x = 12;
    for (tab, label) in DEV_CONSOLE_TABS {
        let active = console.active_tab == tab;
        let tab_w = label.len() * 8 + 16;
        if active {
            fill_rect(rasterizer, tab_x, TAB_Y - 3, tab_w, 16, SELECTED_ROW_BG);
            stroke_rect(rasterizer, tab_x, TAB_Y - 3, tab_w, 16, TEXT_ACCENT);
        } else {
            fill_rect(rasterizer, tab_x, TAB_Y - 3, tab_w, 16, PANEL_INNER_BG);
            stroke_rect(rasterizer, tab_x, TAB_Y - 3, tab_w, 16, DIVIDER_COLOR);
        }
        draw_shadow_text(
            rasterizer,
            tab_x + 8,
            TAB_Y + 1,
            label,
            if active { TEXT_ACCENT } else { TEXT_MUTED },
        );
        tab_x += tab_w + 8;
    }
    draw_shadow_text(
        rasterizer,
        w.saturating_sub(248),
        TAB_Y + 1,
        "[Tab] Tab  [Enter/Click] Run",
        TEXT_MUTED,
    );
}

fn draw_footer(
    console: &DevConsoleState,
    rasterizer: &mut TextRasterizer,
    w: usize,
    footer_y: usize,
) {
    fill_rect(rasterizer, 12, footer_y, w - 24, 68, PANEL_INNER_BG);
    stroke_rect(rasterizer, 12, footer_y, w - 24, 68, DIVIDER_COLOR);

    let log_len = console.output_log.len();
    let start_log = log_len.saturating_sub(4);
    for (i, line) in console.output_log[start_log..].iter().enumerate() {
        let ly = footer_y + 7 + i * 15;
        let color = if line.starts_with("ERR:") || line.starts_with("Unknown") {
            TEXT_RED
        } else if line.starts_with('>') {
            TEXT_CYAN
        } else {
            TEXT_WHITE
        };
        let truncated = truncate_ascii(line, (w - 44) / 8);
        draw_shadow_text(rasterizer, 20, ly, &truncated, color);
    }

    let input_y = footer_y + 74;
    fill_rect(rasterizer, 12, input_y, w - 24, 24, INPUT_BG);
    stroke_rect(rasterizer, 12, input_y, w - 24, 24, TEXT_CYAN);
    let prompt = format!("> {}_", console.input_buffer);
    let prompt_trunc = truncate_ascii(&prompt, (w - 44) / 8);
    draw_shadow_text(rasterizer, 20, input_y + 8, &prompt_trunc, TEXT_ACCENT);
}

pub(crate) fn truncate_ascii(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else if max_chars > 2 {
        let mut out: String = s.chars().take(max_chars - 2).collect();
        out.push_str("..");
        out
    } else {
        s.chars().take(max_chars).collect()
    }
}

pub(crate) fn draw_shadow_text(
    rasterizer: &mut TextRasterizer,
    x: usize,
    y: usize,
    text: &str,
    color: [u8; 4],
) {
    rasterizer.draw_text(text, x, y, 1, color, true);
}

pub(crate) fn fill_rect(
    rasterizer: &mut TextRasterizer,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    color: [u8; 4],
) {
    let x_end = (x + w).min(rasterizer.width);
    let y_end = (y + h).min(rasterizer.height);
    for py in y..y_end {
        for px in x..x_end {
            rasterizer.blend_pixel(px, py, color);
        }
    }
}

pub(crate) fn stroke_rect(
    rasterizer: &mut TextRasterizer,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    color: [u8; 4],
) {
    if w == 0 || h == 0 {
        return;
    }
    fill_rect(rasterizer, x, y, w, 1, color);
    fill_rect(rasterizer, x, y + h - 1, w, 1, color);
    fill_rect(rasterizer, x, y, 1, h, color);
    fill_rect(rasterizer, x + w - 1, y, 1, h, color);
}
